import AVFoundation
import SwiftUI

struct ServerSetup: View {
  let canCancel: Bool
  let done: (URL?) -> Void
  @State private var address = ""
  @State private var checking = false
  @State private var problem = ""
  @State private var scanning = false
  @State private var pending: URL?

  private func check(_ raw: String) {
    guard let url = Config.server(raw) else {
      problem = "Enter the HTTPS address shown in Yaklet."
      return
    }
    address = url.absoluteString
    problem = ""
    checking = true
    Task {
      if await Config.discover(url) {
        pending = url
      } else {
        problem = "Could not find Yaklet at this address. Check the server and connection."
      }
      checking = false
    }
  }
  var body: some View {
    VStack(alignment: .leading, spacing: 6) {
      Text("Connect to Yaklet").font(.title.bold())
      Text("Open Yaklet on your computer and choose **Connect phone**.")
        .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
    }
    Button {
      Task {
        if AVCaptureDevice.default(for: .video) != nil
          && AVCaptureDevice.authorizationStatus(for: .video) != .denied
        {
          let granted = await AVCaptureDevice.requestAccess(for: .video)
          if granted {
            scanning = true
            return
          }
        }
        problem =
          "Camera unavailable. Enter the server address below or allow camera access in Settings."
      }
    } label: {
      Label("Scan QR code", systemImage: "qrcode.viewfinder").font(.headline).frame(
        maxWidth: .infinity)
    }
    .buttonStyle(.borderedProminent).controlSize(.large).disabled(checking)
    .sheet(isPresented: $scanning) {
      NavigationStack {
        Scanner { value in
          scanning = false
          if let value {
            check(value)
          } else {
            problem = "Camera unavailable. Enter the address instead."
          }
        }.navigationTitle("Scan your Yaklet code").navigationBarTitleDisplayMode(.inline)
          .toolbar { Button("Cancel") { scanning = false } }
      }
    }
    HStack(spacing: 12) {
      Rectangle().frame(height: 1).foregroundStyle(.quaternary)
      Text("or").font(.subheadline).foregroundStyle(.secondary).fixedSize()
      Rectangle().frame(height: 1).foregroundStyle(.quaternary)
    }
    VStack(alignment: .leading, spacing: 7) {
      Text("Server address").font(.subheadline.weight(.medium))
      TextField("chat.company.com", text: $address).keyboardType(.URL).textContentType(.URL)
        .textFieldStyle(.plain).padding(.horizontal, 14).frame(minHeight: 50)
        .overlay(RoundedRectangle(cornerRadius: 12).stroke(.secondary.opacity(0.45)))
        .disabled(checking).submitLabel(.continue)
        .accessibilityLabel("Server address").accessibilityIdentifier("server-url")
        .onSubmit { if !checking && !address.isEmpty { check(address) } }
    }
    if !problem.isEmpty { Text(problem).foregroundStyle(.red).font(.callout) }
    Button {
      check(address)
    } label: {
      Text(checking ? "Checking…" : "Continue").font(.headline).frame(maxWidth: .infinity)
    }
    .buttonStyle(.bordered).controlSize(.large).disabled(address.isEmpty || checking)
    .alert(
      "Connect to this server?",
      isPresented: Binding(get: { pending != nil }, set: { if !$0 { pending = nil } }),
      presenting: pending
    ) { server in
      Button("Cancel", role: .cancel) {}
      Button("Connect") { done(server) }
    } message: { server in
      Text(
        server.absoluteString
          + "\n\nConfirm this matches the address your team uses before signing in.")
    }
    if canCancel { Button("Cancel") { done(nil) } }
  }
}

private struct Scanner: UIViewControllerRepresentable {
  let receive: (String?) -> Void
  func makeUIViewController(context: Context) -> Reader { Reader(receive) }
  func updateUIViewController(_ uiViewController: Reader, context: Context) {}
  static func dismantleUIViewController(_ c: Reader, coordinator: ()) { c.stop() }
  final class Reader: UIViewController, AVCaptureMetadataOutputObjectsDelegate {
    let camera = AVCaptureSession()
    let queue = DispatchQueue(label: "chat.yaklet.scan")
    lazy var preview = AVCaptureVideoPreviewLayer(session: camera)
    var receive: ((String?) -> Void)?
    init(_ callback: @escaping (String?) -> Void) {
      receive = callback
      super.init(nibName: nil, bundle: nil)
    }
    required init?(coder: NSCoder) { nil }
    override func viewDidLoad() {
      super.viewDidLoad()
      let output = AVCaptureMetadataOutput()
      guard let device = AVCaptureDevice.default(for: .video),
        let input = try? AVCaptureDeviceInput(device: device),
        camera.canAddInput(input), camera.canAddOutput(output)
      else {
        DispatchQueue.main.async { self.receive?(nil) }
        return
      }
      camera.addInput(input)
      camera.addOutput(output)
      output.setMetadataObjectsDelegate(self, queue: .main)
      output.metadataObjectTypes = [.qr]
      preview.videoGravity = .resizeAspectFill
      view.layer.addSublayer(preview)
      queue.async { [camera] in camera.startRunning() }
    }
    override func viewDidLayoutSubviews() {
      super.viewDidLayoutSubviews()
      preview.frame = view.bounds
    }
    func stop() {
      receive = nil
      queue.async { [camera] in camera.stopRunning() }
    }
    func metadataOutput(
      _ output: AVCaptureMetadataOutput, didOutput objects: [AVMetadataObject],
      from connection: AVCaptureConnection
    ) {
      if let value = (objects.first as? AVMetadataMachineReadableCodeObject)?.stringValue {
        let callback = receive
        stop()
        callback?(value)
      }
    }
  }
}
