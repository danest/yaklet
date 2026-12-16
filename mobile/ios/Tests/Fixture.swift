import CoreImage
// Compiled only by simulator.sh with YAKLET_FIXTURE=1, outside the app target.
// A single request file at a time in this disposable simulator sandbox.
import Foundation

@MainActor func runFixture(_ chat: Session) async {
  let dir = URL.documentsDirectory
  let input = dir.appending(path: "request.json")
  let output = dir.appending(path: "result.json")
  while !Task.isCancelled {
    try? await Task.sleep(for: .milliseconds(150))
    guard let data = try? Data(contentsOf: input),
      let q = (try? JSONSerialization.jsonObject(with: data)) as? JSON
    else { continue }
    try? FileManager.default.removeItem(at: input)
    let value = q.str("value")
    let match = { chat.visible.last { $0.body == value } }
    var ok = true
    chat.error = ""
    switch q.str("op") {
    case "qr":
      let file = dir.appending(path: "qr.png")
      let decoder = CIDetector(ofType: CIDetectorTypeQRCode, context: nil, options: nil)
      if let image = CIImage(contentsOf: file),
        let qr = decoder?.features(in: image).first as? CIQRCodeFeature,
        let raw = qr.messageString, raw == "http://localhost:3000", let server = Config.server(raw),
        await Config.discover(server),
        [
          "http://other.test", "https://alice@team.test", "https://team.test/a",
          "https://team.test?token=x", "file:///tmp",
        ].allSatisfy({ Config.server($0) == nil })
      {
        chat.clear()
        UserDefaults.standard.set(raw, forKey: "serverOrigin")
        ok = Config.api?.path == "/mobile/v1"
      } else {
        ok = false
      }
    case "login":
      if chat.name != value {
        chat.clear()
        await chat.login("/dev/sign-in", ["name": value])
      }
      if chat.team.isEmpty { chat.select("dev-team") }
    case "room":
      chat.thread(nil)
      chat.open(chat.rooms.first { $0.title == value })
    case "dm":
      if let id = chat.people.first(where: { $0.value == value })?.key {
        await chat.direct(id)
      } else {
        ok = false
      }
    case "send":
      if chat.connected && chat.room != nil {
        chat.drafts[chat.draftKey] = value
        chat.submit()
      } else {
        ok = false
      }
    case "thread": if let m = match() { chat.thread(m) } else { ok = false }
    case "back": if chat.root != nil { chat.thread(nil) } else { chat.open(nil) }
    case "tool":
      chat.tools = Tool(
        q.str("title"), value.replacingOccurrences(of: "ROOM", with: chat.room?.id ?? ""))
    case "close": chat.tools = nil
    case "theme": UserDefaults.standard.set(value, forKey: "theme")
    case "observe", "status": break
    case "reconnect":
      chat.disconnect()
      chat.connect()
    case "logout": chat.signOut()
    default:
      if let message = match(), ["edit", "pin", "react", "save", "delete"].contains(q.str("op")) {
        chat.action(message, q.str("op"), q["extra"] as? JSON ?? [:])
      } else {
        ok = false
      }
    }
    for _ in 0..<100 {
      if !chat.error.isEmpty || !ok { break }
      if q.str("op") == "login" || q.str("op") == "reconnect" {
        if chat.connected { break }
      } else if q.str("op") == "room" || q.str("op") == "dm" {
        if chat.room != nil { break }
      } else if q.str("op") == "observe" || q.str("op") == "send" {
        if match() != nil { break }
      } else {
        break
      }
      try? await Task.sleep(for: .milliseconds(100))
    }
    var result: JSON = [
      "ok": ok && chat.error.isEmpty, "name": chat.name, "ready": chat.connected,
      "room": chat.room?.title ?? "", "error": chat.error, "id": match()?.id ?? 0,
      "count": chat.visible.filter { $0.body == value }.count,
    ]
    if let m = match() {
      result["author"] = m.author
      result["pinned"] = m.data["pinned_by"] != nil
      result["saved"] = chat.saved.contains(m.id)
      result["reactions"] = m.data.rows("reactions").map { $0.str("emoji") }
      result["files"] = m.data.rows("files").map { $0.str("name") }
    }
    try? JSONSerialization.data(withJSONObject: result).write(to: output, options: .atomic)
  }
}
