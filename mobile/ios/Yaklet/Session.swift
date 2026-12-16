import Foundation
import Security
import SwiftUI
import UserNotifications

typealias JSON = [String: Any]
extension Dictionary where Key == String, Value == Any {
  func str(_ key: String) -> String { self[key] as? String ?? "" }
  func num(_ key: String) -> Int { self[key] as? Int ?? 0 }
  func rows(_ key: String) -> [JSON] { self[key] as? [JSON] ?? [] }
}
struct Room: Identifiable {
  let id, title, kind: String
  let members: [String]
  let archived: Bool
  init(_ row: JSON, me: String, people: [String: String]) {
    id = row.str("id")
    kind = row.str("kind")
    archived = row["archived"] as? Bool == true
    members = row["member_ids"] as? [String] ?? []
    let others = members.filter { $0 != me }.compactMap { people[$0] }.joined(separator: ", ")
    title =
      kind == "direct"
      ? (row.str("name").isEmpty ? (others.isEmpty ? "Notes to self" : others) : row.str("name"))
      : row.str("name")
  }
}
struct Post: Identifiable {
  var data: JSON
  var id: Int { data.num("id") }
  var author: String { data.str("author") }
  var body: String { data.str("body") }
  var count: Int { (data["replies"] as? JSON)?.num("count") ?? 0 }
  var time: Date { Date(timeIntervalSince1970: Double(data.num("sent_at_ms")) / 1000) }
}
enum Config {
  static func origin(_ name: String) -> URL? {
    guard let s = Bundle.main.infoDictionary?[name] as? String, let u = URL(string: s),
      u.host != nil, u.user == nil, u.password == nil, u.query == nil,
      u.fragment == nil, ["", "/"].contains(u.path)
    else { return nil }
    if u.scheme == "https" { return u }
    #if DEBUG
      if u.scheme == "http" && ["localhost", "127.0.0.1"].contains(u.host) { return u }
    #endif
    return nil
  }
  static func server(_ input: String) -> URL? {
    var value = input.trimmingCharacters(in: .whitespacesAndNewlines)
    if value.hasSuffix("/") { value.removeLast() }
    guard value.count <= 260,
      value.range(of: #"^(https?://)?[A-Za-z0-9.-]+(:[0-9]{1,5})?$"#, options: .regularExpression)
        != nil
    else { return nil }
    if !value.contains("://") { value = "https://" + value }
    guard let url = URL(string: value), let host = url.host, !host.isEmpty,
      (1...65535).contains(url.port ?? 443)
    else { return nil }
    if url.scheme == "https" { return url }
    #if DEBUG
      if ["localhost", "127.0.0.1"].contains(host) { return url }
    #endif
    return nil
  }
  static var selected: URL? { UserDefaults.standard.string(forKey: "serverOrigin").flatMap(server) }
  static var api: URL? { selected?.appendingPathComponent("mobile/v1") ?? origin("YAKLET_API") }
  static var web: URL? { selected ?? origin("YAKLET_WEB") }
  static func discover(_ address: URL) async -> Bool {
    let client = URLSession(configuration: .ephemeral, delegate: NoRedirect(), delegateQueue: nil)
    defer { client.invalidateAndCancel() }
    do {
      let request = URLRequest(
        url: address.appendingPathComponent(".well-known/yaklet.json"), timeoutInterval: 10)
      let (bytes, response) = try await client.bytes(for: request)
      guard (response as? HTTPURLResponse)?.statusCode == 200,
        response.mimeType == "application/json"
      else { return false }
      var data = Data()
      for try await byte in bytes {
        guard data.count < 4096 else { return false }
        data.append(byte)
      }
      return (try? JSONSerialization.jsonObject(with: data) as? JSON)?.num("yaklet") == 1
    } catch { return false }
  }
  static var local: Bool {
    #if DEBUG
      return api?.host == "localhost" && (api?.port == 8787 || api?.port == 3000)
    #else
      return false
    #endif
  }
}
private enum Vault {
  static var key: JSON {
    [
      kSecClass as String: kSecClassGenericPassword,
      kSecAttrService as String: "chat.yaklet.session",
      kSecAttrAccount as String: Config.api?.absoluteString ?? "",
    ]
  }
  static func read() -> String {
    var q = key
    q[kSecReturnData as String] = true
    var result: CFTypeRef?
    guard SecItemCopyMatching(q as CFDictionary, &result) == errSecSuccess,
      let data = result as? Data
    else { return "" }
    return String(decoding: data, as: UTF8.self)
  }
  static func save(_ token: String) {
    var q = key
    SecItemDelete(q as CFDictionary)
    if token.isEmpty { return }
    q[kSecValueData as String] = Data(token.utf8)
    q[kSecAttrAccessible as String] = kSecAttrAccessibleWhenUnlockedThisDeviceOnly
    SecItemAdd(q as CFDictionary, nil)
  }
}

private final class NoRedirect: NSObject, URLSessionTaskDelegate {
  func urlSession(
    _ session: URLSession, task: URLSessionTask,
    willPerformHTTPRedirection response: HTTPURLResponse, newRequest request: URLRequest,
    completionHandler: @escaping (URLRequest?) -> Void
  ) { completionHandler(nil) }
}

@MainActor final class Session: ObservableObject {
  @Published var teams = [JSON]()
  @Published var rooms = [Room]()
  @Published var people = [String: String]()
  @Published var team = ""
  @Published var me = ""
  @Published var name = ""
  @Published var error = ""
  @Published var connected = false
  @Published var busy = false
  @Published var codeSent = false
  @Published var room: Room?
  @Published var root: Post?
  @Published var tools: Tool?
  @Published var posts = [Post]()
  @Published var replies = [Post]()
  @Published var saved = Set<Int>()
  @Published var unread = Set<String>()
  @Published var more = false
  @Published var drafts = [String: String]()
  @Published var token = Vault.read()
  @Published var alerts = false
  @Published var changingAlerts = false
  private var alertTeams: Set<String> {
    get { Set(UserDefaults.standard.stringArray(forKey: "alertTeams") ?? []) }
    set { UserDefaults.standard.set(Array(newValue), forKey: "alertTeams") }
  }
  private var registrationTimeout: Task<Void, Never>?

  func changeAlerts() async {
    guard !changingAlerts, !team.isEmpty, connected else { return }
    let selected = team
    changingAlerts = true
    defer { if Notifications.registration == nil { changingAlerts = false } }
    do {
      if alerts {
        _ = try await request(path + "/push", ["action": "remove-native"])
        alertTeams.remove(selected)
        if selected == team { alerts = false }
        return
      }
      guard
        try await UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .sound])
      else {
        error = "Allow notifications in Settings to receive alerts."
        return
      }
      if selected == team { registerAlerts([selected], interactive: true) }
    } catch { self.error = error.localizedDescription }
  }

  func refreshAlerts() {
    let optedIn = alertTeams.intersection(teams.map { $0.str("id") })
    if !optedIn.isEmpty && !changingAlerts && Notifications.registration == nil {
      registerAlerts(optedIn, interactive: false)
    }
  }

  private func registerAlerts(_ ids: Set<String>, interactive: Bool) {
    let session = token
    changingAlerts = true
    registrationTimeout?.cancel()
    Notifications.registration = { [weak self] result in
      Notifications.registration = nil
      guard let self, self.token == session else { return }
      self.registrationTimeout?.cancel()
      Task { @MainActor in
        defer { if self.token == session { self.changingAlerts = false } }
        for id in ids where self.token == session && (interactive || self.alertTeams.contains(id)) {
          do {
            var endpoint = "apns:" + (try result.get())
            let route = "/workspaces/" + id + "/push"
            let configured = Bundle.main.infoDictionary?["YAKLET_RELAY_ORIGIN"] as? String ?? ""
            if !configured.isEmpty {
              // Never take a token destination from a workspace or QR code.
              guard let relay = Config.origin("YAKLET_RELAY_ORIGIN"), relay.scheme == "https"
              else { throw URLError(.badURL) }
              let challenge = try await self.request(route, ["action": "relay"])
              guard challenge.str("origin") == configured, self.token == session
              else { throw URLError(.badServerResponse) }
              let result = try await self.request(
                "v1/register", ["endpoint": endpoint, "binding": challenge.str("binding")],
                auth: "", base: relay)
              endpoint = result.str("endpoint")
              guard endpoint.hasPrefix("relay:"), self.token == session,
                interactive || self.alertTeams.contains(id)
              else { throw URLError(.badServerResponse) }
            }
            _ = try await self.request(
              route,
              [
                "action": "add", "endpoint": endpoint,
                "offset": -TimeZone.current.secondsFromGMT() / 60,
              ])
            guard self.token == session else { return }
            self.alertTeams.insert(id)
            if self.team == id { self.alerts = true }
          } catch {
            if interactive {
              self.error =
                "Could not enable alerts. Check the app’s push configuration and connection."
            }
          }
        }
      }
    }
    registrationTimeout = Task { [weak self] in
      try? await Task.sleep(for: .seconds(25))
      guard !Task.isCancelled else { return }
      Notifications.registration = nil
      self?.changingAlerts = false
      if interactive { self?.error = "Notification registration timed out. Try again." }
    }
    UIApplication.shared.registerForRemoteNotifications()
  }

  private let http = URLSession(
    configuration: .ephemeral, delegate: NoRedirect(), delegateQueue: nil)
  private var socket: URLSessionWebSocketTask?, connection: Task<Void, Never>?,
    heartbeat: Task<Void, Never>?
  private var channels = [JSON](), pending = [String: (String, String)]()
  var path: String { "/workspaces/" + team }
  var chatRoute: String {
    "?desktop=chat&room=" + (room?.id ?? "") + (root.map { "&thread=" + String($0.id) } ?? "")
  }
  var draftKey: String { (room?.id ?? "") + "." + String(root?.id ?? 0) }
  var visible: [Post] { root.map { [$0] + replies } ?? posts }
  var label: String { teams.first { $0.str("id") == team }?.str("name") ?? "Yaklet" }
  var guest: Bool { teams.first { $0.str("id") == team }?["guest"] != nil }

  private func request(
    _ route: String, _ data: JSON? = nil, auth: String? = nil, base: URL? = Config.api
  ) async throws
    -> JSON
  {
    guard let url = base?.appendingPathComponent(route) else { throw URLError(.badURL) }
    var req = URLRequest(url: url, timeoutInterval: 20)
    let credential = auth ?? token
    if !credential.isEmpty {
      req.setValue("Bearer " + credential, forHTTPHeaderField: "Authorization")
    }
    if let data {
      req.httpMethod = "POST"
      req.setValue("application/json", forHTTPHeaderField: "Content-Type")
      req.httpBody = try JSONSerialization.data(withJSONObject: data)
    }
    let (bytes, response) = try await http.data(for: req)
    let object = (try? JSONSerialization.jsonObject(with: bytes)) as? JSON ?? [:]
    let status = (response as? HTTPURLResponse)?.statusCode ?? 0
    if status == 401 && !credential.isEmpty && credential == token { clear() }
    guard (200..<300).contains(status) else {
      throw NSError(
        domain: "Yaklet", code: status,
        userInfo: [
          NSLocalizedDescriptionKey: object["error"] as? String ?? "Couldn’t connect to Yaklet."
        ])
    }
    return object
  }
  func login(_ route: String = "", _ data: JSON = [:]) async {
    guard !busy else { return }
    busy = true
    error = ""
    defer { busy = false }
    do {
      if !route.isEmpty {
        let result = try await request(route, data, auth: "")
        if route == "/auth/code" {
          codeSent = true
          return
        }
        token = result.str("token")
        Vault.save(token)
      }
      guard !token.isEmpty else { return }
      let session = token
      let result = try await request("/me")
      guard session == token else { return }
      name = (result["user"] as? JSON)?.str("name") ?? ""
      teams = result.rows("workspaces")
      if teams.count == 1 { select(teams[0].str("id")) }
      refreshAlerts()
    } catch { self.error = error.localizedDescription }
  }
  func select(_ id: String) {
    disconnect()
    room = nil
    root = nil
    posts = []
    replies = []
    drafts = [:]
    saved = []
    unread = []
    rooms = []
    people = [:]
    channels = []
    tools = nil
    me = ""
    team = id
    alerts = alertTeams.contains(id)
    error = ""
    if !id.isEmpty { connect() }
  }
  func clear() {
    Notifications.registration = nil
    registrationTimeout?.cancel()
    changingAlerts = false
    alertTeams = []
    UNUserNotificationCenter.current().removeAllDeliveredNotifications()
    select("")
    teams = []
    name = ""
    token = ""
    Vault.save("")
    codeSent = false
  }
  func signOut() {
    let old = token
    let base = Config.api
    clear()
    Task { _ = try? await request("/auth/logout", [:], auth: old, base: base) }
  }
  func direct(_ id: String) async {
    let previous = team
    do {
      let row = try await request(path + "/dms", ["user_id": id])
      guard team == previous else { return }
      addRoom(row)
      open(rooms.first { $0.id == row.str("id") })
    } catch { self.error = error.localizedDescription }
  }
  func disconnect() {
    connection?.cancel()
    connection = nil
    heartbeat?.cancel()
    socket?.cancel(with: .goingAway, reason: nil)
    socket = nil
    connected = false
    for (_, value) in pending where drafts[value.0, default: ""].isEmpty {
      drafts[value.0] = value.1
    }
    pending.removeAll()
  }
  func connect() {
    guard connection == nil, !team.isEmpty, let api = Config.api else { return }
    connection = Task {
      while !Task.isCancelled {
        var parts = URLComponents(
          url: api.appendingPathComponent(path + "/ws"), resolvingAgainstBaseURL: false)!
        parts.scheme = api.scheme == "https" ? "wss" : "ws"
        var req = URLRequest(url: parts.url!)
        req.setValue("Bearer " + token, forHTTPHeaderField: "Authorization")
        let ws = http.webSocketTask(with: req)
        socket = ws
        ws.resume()
        heartbeat = Task {
          while !Task.isCancelled {
            do {
              try await Task.sleep(for: .seconds(20))
              try await ws.send(.string("ping"))
            } catch { return }
          }
        }
        do {
          while !Task.isCancelled {
            let packet = try await ws.receive()
            guard socket === ws else { return }
            if case .string(let s) = packet, s != "pong",
              let event = try JSONSerialization.jsonObject(with: Data(s.utf8)) as? JSON
            {
              receive(event)
            }
          }
        } catch {
          guard socket === ws else { return }
          heartbeat?.cancel()
          connected = false
          if let response = ws.response as? HTTPURLResponse,
            [401, 403, 404].contains(response.statusCode)
          {
            select("")
            self.error = "Workspace access changed. Check your account."
            return
          }
          try? await Task.sleep(for: .seconds(2))
        }
      }
    }
  }
  func send(_ event: JSON) {
    guard let ws = socket, connected, let bytes = try? JSONSerialization.data(withJSONObject: event)
    else { return }
    Task {
      do { try await ws.send(.string(String(decoding: bytes, as: UTF8.self))) } catch {
        if self.socket === ws { ws.cancel(with: .goingAway, reason: nil) }
      }
    }
  }
  func open(_ next: Room?) {
    room = next
    root = nil
    posts = []
    replies = []
    more = false
    if let next { send(["type": "load_history", "channel_id": next.id]) }
  }
  func thread(_ parent: Post?) {
    root = parent
    replies = []
    if let parent, let room {
      send(["type": "load_thread", "channel_id": room.id, "parent_id": parent.id])
    }
  }
  func submit() {
    let body = drafts[draftKey, default: ""].trimmingCharacters(in: .whitespacesAndNewlines)
    guard let room, !body.isEmpty, connected, body.count <= 4000 else { return }
    let id = UUID().uuidString
    var event: JSON = ["type": "send", "channel_id": room.id, "body": body, "client_id": id]
    if let root { event["parent_id"] = root.id }
    pending[id] = (draftKey, body)
    drafts[draftKey] = ""
    send(event)
  }
  func action(_ post: Post, _ type: String, _ extra: JSON = [:]) {
    guard let room else { return }
    send(["type": type, "channel_id": room.id, "message_id": post.id].merging(extra) { a, _ in a })
  }
  func addRoom(_ c: JSON) {
    channels.removeAll { $0.str("id") == c.str("id") }
    channels.append(c)
    rebuild()
  }
  private func rebuild() {
    rooms = channels.map { Room($0, me: me, people: people) }.filter {
      !$0.archived && ($0.kind == "public" || $0.members.contains(me))
    }.sorted { $0.title.localizedCaseInsensitiveCompare($1.title) == .orderedAscending }
    if let id = room?.id, !rooms.contains(where: { $0.id == id }) {
      open(nil)
      tools = nil
    }
  }
  private func change(_ id: Int, _ edit: (inout JSON) -> Void) {
    if let i = posts.firstIndex(where: { $0.id == id }) { edit(&posts[i].data) }
    if let i = replies.firstIndex(where: { $0.id == id }) { edit(&replies[i].data) }
    if root?.id == id { edit(&root!.data) }
  }
  private func read(_ id: Int) {
    guard let room, tools == nil, id > 0 else { return }
    unread.remove(room.id)
    send(["type": "read", "channel_id": room.id, "message_id": id])
    if root != nil {
      let route = path + "/inbox"
      Task { _ = try? await request(route, ["action": "seen", "channel": room.id, "id": id]) }
    }
  }
  private func receive(_ e: JSON) {
    let channel = e.str("channel_id")
    let id = e.num("message_id")
    let msg = Post(data: e)
    let current = room?.id == channel
    switch e.str("type") {
    case "hello":
      me = e.str("user_id")
      people = [:]
      for p in e.rows("people") where p["removed"] as? Bool != true {
        people[p.str("user_id")] = p.str("name")
      }
      saved = Set(e["saved"] as? [Int] ?? [])
      unread = Set(e.rows("unread").map { $0.str("channel_id") })
      channels = e.rows("channels")
      rebuild()
      connected = true
      if let room {
        send(["type": "load_history", "channel_id": room.id])
        if let root { thread(root) }
      }
      if !pending.isEmpty {
        for (_, value) in pending where drafts[value.0, default: ""].isEmpty {
          drafts[value.0] = value.1
        }
        pending.removeAll()
        error = "Delivery uncertain. Check the conversation before resending."
      }
    case "channel": addRoom(e)
    case "channel_gone":
      channels.removeAll { $0.str("id") == channel }
      rebuild()
    case "person":
      people[e.str("user_id")] = e["removed"] as? Bool == true ? nil : e.str("name")
      rebuild()
    case "history" where current:
      let batch = e.rows("messages").map(Post.init)
      if e.num("before") > 0 {
        let seen = Set(posts.map(\.id))
        posts.insert(contentsOf: batch.filter { !seen.contains($0.id) }, at: 0)
      } else {
        posts = batch
        if root == nil { read(posts.last?.id ?? 0) }
      }
      more = e["more"] as? Bool == true
    case "thread" where current:
      guard let parent = e["parent"] as? JSON, root?.id == parent.num("id") else { return }
      root = Post(data: parent)
      replies = e.rows("replies").map(Post.init)
      if let last = replies.last { read(last.id) }
    case "message":
      pending.removeValue(forKey: e.str("client_id"))
      if !current || tools != nil { if e.str("author_id") != me { unread.insert(channel) } }
      guard current else { return }
      if e.num("parent_id") == 0 {
        if !posts.contains(where: { $0.id == msg.id }) { posts.append(msg) }
        if root == nil { read(msg.id) }
      } else if root?.id == e.num("parent_id") {
        if !replies.contains(where: { $0.id == msg.id }) { replies.append(msg) }
        read(msg.id)
      }
    case "edited" where current: change(msg.id) { $0 = e }
    case "deleted" where current:
      if root?.id == id { thread(nil) }
      posts.removeAll { $0.id == id }
      replies.removeAll { $0.id == id }
    case "saved": if e["saved"] as? Bool == true { saved.insert(id) } else { saved.remove(id) }
    case "read": if e["unread"] == nil { unread.remove(channel) }
    case "pinned" where current: change(id) { $0["pinned_by"] = e["pinned_by"] }
    case "reactions" where current: change(id) { $0["reactions"] = e["reactions"] }
    case "replies" where current: change(id) { $0["replies"] = e["replies"] }
    case "error":
      error = e.str("message")
      if let value = pending.removeValue(forKey: e.str("client_id")),
        drafts[value.0, default: ""].isEmpty
      {
        drafts[value.0] = value.1
      }
    default: break
    }
  }
}
