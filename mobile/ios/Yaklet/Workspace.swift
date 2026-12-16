import SwiftUI
import WebKit

struct Tool: Identifiable {
  let title: String
  let route: String
  var id: String { route }
  init(_ title: String, _ route: String) {
    self.title = title
    self.route = route
  }
}
struct Workspace: UIViewRepresentable {
  let url: URL
  let token: String
  let theme: String
  final class Guard: NSObject, WKNavigationDelegate {
    let origin: URL
    init(_ origin: URL) { self.origin = origin }
    func webView(
      _ webView: WKWebView, decidePolicyFor action: WKNavigationAction,
      decisionHandler: @escaping (WKNavigationActionPolicy) -> Void
    ) {
      guard let u = action.request.url, u.scheme == origin.scheme, u.host == origin.host,
        u.port == origin.port
      else {
        decisionHandler(.cancel)
        return
      }
      decisionHandler(.allow)
    }
    func webView(
      _ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!,
      withError error: Error
    ) {
      if (error as NSError).code != NSURLErrorCancelled {
        webView.loadHTMLString(
          "<p>Could not open workspace. Check the web origin and connection.</p>", baseURL: origin)
      }
    }
  }
  func makeCoordinator() -> Guard { Guard(url) }
  func makeUIView(context: Context) -> WKWebView {
    let config = WKWebViewConfiguration()
    config.websiteDataStore = .nonPersistent()
    config.applicationNameForUserAgent = "YakletMobile/1 " + theme
    config.allowsInlineMediaPlayback = true
    // Remote audio can arrive well after the explicit Join gesture.
    if URLComponents(url: url, resolvingAgainstBaseURL: true)?.queryItems?.contains(
      URLQueryItem(name: "desktop", value: "call")) == true {
      config.mediaTypesRequiringUserActionForPlayback = []
    }
    let view = WKWebView(frame: .zero, configuration: config)
    view.navigationDelegate = context.coordinator
    var req = URLRequest(url: url)
    req.setValue("Bearer " + token, forHTTPHeaderField: "Authorization")
    view.load(req)
    return view
  }
  func updateUIView(_ view: WKWebView, context: Context) {}
  static func dismantleUIView(_ view: WKWebView, coordinator: Guard) {
    view.stopLoading()
    view.pauseAllMediaPlayback(completionHandler: nil)
  }
}
