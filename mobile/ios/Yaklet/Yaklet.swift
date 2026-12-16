import SwiftUI
import UserNotifications

final class Notifications: NSObject, UIApplicationDelegate {
  static var registration: ((Result<String, Error>) -> Void)?

  func application(
    _ application: UIApplication, didRegisterForRemoteNotificationsWithDeviceToken token: Data
  ) {
    Self.registration?(.success(token.map { String(format: "%02x", $0) }.joined()))
  }

  func application(
    _ application: UIApplication, didFailToRegisterForRemoteNotificationsWithError error: Error
  ) {
    Self.registration?(.failure(error))
  }
}

@main struct Yaklet: App {
  @UIApplicationDelegateAdaptor(Notifications.self) var notifications
  @StateObject private var chat = Session()
  @AppStorage("theme") private var theme = "system"
  @Environment(\.scenePhase) var phase
  var body: some Scene {
    WindowGroup {
      Home().environmentObject(chat)
        .tint(theme == "tokyo" ? Color(red: 0.48, green: 0.64, blue: 0.97) : .accentColor)
        .preferredColorScheme(theme == "system" ? nil : theme == "light" ? .light : .dark)
        .onChange(of: phase) { _, v in
          if v == .background { chat.disconnect() }
          if v == .active {
            chat.connect()
            chat.refreshAlerts()
          }
        }
    }
  }
}

struct Home: View {
  @EnvironmentObject var chat: Session
  @AppStorage("theme") var theme = "system"
  @State var input = ""
  @State var code = ""
  @State var link = ""
  @State var filter = ""
  @State var showLink = false
  @State var changingServer = false
  @AppStorage("serverOrigin") private var selectedServer = ""
  @ViewBuilder var accountLinks: some View {
    if let address = Bundle.main.object(forInfoDictionaryKey: "YAKLET_PRIVACY_URL") as? String,
      let url = URL(string: address), url.scheme == "https"
    {
      Link("Privacy policy", destination: url)
    }
    if let address = Bundle.main.object(forInfoDictionaryKey: "YAKLET_DELETE_URL") as? String,
      let url = URL(string: address), url.scheme == "https"
    {
      Link("Delete account…", destination: url)
    }
  }
  var ground: Color {
    theme == "tokyo"
      ? Color(red: 0.102, green: 0.106, blue: 0.149) : Color(uiColor: .systemBackground)
  }
  var body: some View {
    NavigationStack {
      VStack(spacing: 0) {
        if !chat.error.isEmpty {
          HStack {
            Text(chat.error).font(.callout).foregroundStyle(.red)
            Spacer()
            Button("Dismiss") { chat.error = "" }
          }.padding(12)
        }
        if chat.token.isEmpty {
          login
        } else if chat.team.isEmpty {
          List {
            Section("Workspaces") {
              ForEach(chat.teams, id: \.selfID) { w in
                Button(w.str("name")) { chat.select(w.str("id")) }
              }
            }
            if chat.teams.isEmpty && !chat.busy {
              Text("No workspace available.")
              Button("Refresh") { Task { await chat.login() } }
            }
            accountLinks
            Button("Sign out", role: .destructive) { chat.signOut() }
          }
        } else {
          if !chat.connected { ProgressView("Connecting…").font(.caption).padding(6) }
          if chat.room == nil { directory } else { Conversation() }
        }
      }
      .background(ground)
      .navigationTitle(chat.root != nil ? "Thread" : chat.room?.title ?? chat.label)
      .navigationBarTitleDisplayMode(.inline)
      .toolbar(chat.token.isEmpty ? .hidden : .visible, for: .navigationBar)
      .toolbar {
        if let room = chat.room {
          ToolbarItem(placement: .topBarLeading) {
            Button {
              if chat.root != nil { chat.thread(nil) } else { chat.open(nil) }
            } label: {
              Label("Back", systemImage: "chevron.left")
            }
          }
          ToolbarItem(placement: .topBarTrailing) {
            Menu {
              if !chat.guest {
                if room.kind == "direct" && room.members.count == 2 {
                  Button("Call") {
                    chat.tools = Tool("Voice call", "?desktop=call&room=" + room.id)
                  }
                }
                if room.kind != "direct" {
                  Button("Checklist") {
                    chat.tools = Tool("Checklist", "?desktop=checklist&room=" + room.id)
                  }
                }
              }
              Button("Chat, clips & scheduling") {
                chat.tools = Tool(room.title, chat.chatRoute)
              }
              Button("Files & search") { chat.tools = Tool("Files & search", "?desktop=library") }
            } label: {
              Label("Conversation tools", systemImage: "ellipsis.circle")
            }
          }
        } else if !chat.team.isEmpty {
          ToolbarItem(placement: .topBarLeading) {
            Menu {
              Text(chat.name)
              Picker("Appearance", selection: $theme) {
                Text("System").tag("system")
                Text("Light").tag("light")
                Text("Dark").tag("dark")
                Text("Tokyo Night").tag("tokyo")
              }
              Button(chat.alerts ? "Turn off notifications" : "Notify me of DMs and mentions") {
                Task { await chat.changeAlerts() }
              }.disabled(chat.changingAlerts || !chat.connected)
              if chat.teams.count > 1 { Button("Switch workspace") { chat.select("") } }
              accountLinks
              Button("Sign out", role: .destructive) { chat.signOut() }
            } label: {
              Label("Account", systemImage: "person.crop.circle")
            }
          }
          ToolbarItem(placement: .topBarTrailing) {
            Menu {
              ForEach([
                Tool("Knowledge", "/knowledge"), Tool("Support", "/support"),
                Tool("Workflows", "/workflows"), Tool("Integrations", "/integrations"),
                Tool("Settings", "/settings"), Tool("All workspace tools", ""),
              ]) { tool in
                Button(tool.title) { chat.tools = tool }
              }
            } label: {
              Label("Workspace tools", systemImage: "square.grid.2x2")
            }
          }
        }
      }
    }
    .task {
      if !chat.token.isEmpty { await chat.login() }
      #if YAKLET_TEST && targetEnvironment(simulator)
        if Config.local { await runFixture(chat) }
      #endif
    }
    .sheet(item: $chat.tools) { tool in
      NavigationStack {
        Group {
          if let origin = Config.web,
            let url = URL(string: "/desktop/w/" + chat.team + tool.route, relativeTo: origin)?
              .absoluteURL
          {
            Workspace(url: url, token: chat.token, theme: theme)
          } else {
            Text("Configure YAKLET_WEB to open workspace tools.")
          }
        }
        .navigationTitle(tool.title).navigationBarTitleDisplayMode(.inline)
        .toolbar { Button("Done") { chat.tools = nil } }
      }
    }
  }
  private var mark: Image {
    // The command-line simulator build includes a loose PNG instead of a compiled catalog.
    if let path = Bundle.main.path(forResource: "YakletMark", ofType: "png"),
      let image = UIImage(contentsOfFile: path)
    {
      return Image(uiImage: image)
    }
    return Image("YakletMark")
  }
  var login: some View {
    ScrollView {
      VStack(alignment: .leading, spacing: 16) {
        mark.resizable().scaledToFit().frame(width: 54, height: 54)
          .clipShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
          .accessibilityHidden(true)
        if let api = Config.api, !changingServer {
          Text("Sign in to Yaklet").font(.title.bold())
          Button((api.host ?? "") + " · Change server") { changingServer = true }
          if showLink {
            SecureField("Sign-in link or token", text: $link)
            Button("Sign in") {
              Task {
                await chat.login("/auth/link", ["link": link])
                link = ""
              }
            }.buttonStyle(.borderedProminent).disabled(link.isEmpty)
          } else {
            TextField("Work email", text: $input).keyboardType(.emailAddress).textContentType(
              .emailAddress
            ).disabled(chat.codeSent)
            if chat.codeSent { TextField("Email code", text: $code).textContentType(.oneTimeCode) }
            Button(chat.codeSent ? "Sign in" : "Email me a code") {
              Task {
                if chat.codeSent {
                  await chat.login("/auth/verify", ["email": input, "code": code])
                  code = ""
                } else {
                  await chat.login("/auth/code", ["email": input])
                }
              }
            }.buttonStyle(.borderedProminent).disabled(
              input.isEmpty || (chat.codeSent && code.isEmpty))
            if chat.codeSent {
              Button("Change email") {
                chat.codeSent = false
                code = ""
              }
            }
          }
          Button(showLink ? "Use email" : "Use a sign-in link") { showLink.toggle() }
          if Config.local {
            Divider()
            Text("Local test accounts").font(.caption).foregroundStyle(.secondary)
            HStack {
              ForEach(["Ana", "Bob"], id: \.self) { user in
                Button("Continue as " + user) {
                  Task { await chat.login("/dev/sign-in", ["name": user]) }
                }.buttonStyle(.bordered)
              }
            }
          }
        } else {
          ServerSetup(canCancel: Config.api != nil) { url in
            if let url {
              selectedServer = url.absoluteString
              input = ""
              link = ""
              code = ""
              showLink = false
              chat.codeSent = false
              chat.error = ""
            }
            changingServer = false
          }
        }
      }.textInputAutocapitalization(.never).autocorrectionDisabled().textFieldStyle(.roundedBorder)
        .disabled(chat.busy).frame(maxWidth: 420, alignment: .leading)
        .padding(.horizontal, 24).padding(.vertical, 36).frame(maxWidth: .infinity)
    }
  }
  var directory: some View {
    List {
      if filter.isEmpty {
        Button {
          chat.tools = Tool("Inbox", "?desktop=inbox")
        } label: {
          Label("Inbox", systemImage: "tray")
        }.listRowBackground(ground)
        Button {
          chat.tools = Tool("Files & search", "?desktop=library")
        } label: {
          Label("Files & search", systemImage: "doc.text.magnifyingglass")
        }.listRowBackground(ground)
      }
      ForEach(["Channels", "Direct messages"], id: \.self) { group in
        Section(group) {
          ForEach(
            chat.rooms.filter {
              ($0.kind == "direct") == (group == "Direct messages")
                && (filter.isEmpty || $0.title.localizedCaseInsensitiveContains(filter))
            }
          ) { room in
            Button {
              chat.open(room)
            } label: {
              HStack {
                Image(
                  systemName: room.kind == "direct"
                    ? "person.crop.circle" : room.kind == "private" ? "lock" : "number"
                ).foregroundStyle(.secondary).frame(width: 22)
                Text(room.title).fontWeight(chat.unread.contains(room.id) ? .bold : .regular)
                Spacer()
                if chat.unread.contains(room.id) { Circle().fill(.tint).frame(width: 8, height: 8) }
              }.foregroundStyle(.primary).contentShape(Rectangle())
            }.buttonStyle(.plain).accessibilityIdentifier("room-" + room.title).listRowBackground(
              ground)
          }
        }
      }
      Section("Start a conversation") {
        ForEach(
          chat.people.keys.sorted().filter { key in
            !chat.rooms.contains {
              $0.kind == "direct" && $0.members.count == 2 && $0.members.contains(key)
            } && key != chat.me
              && (filter.isEmpty || chat.people[key]!.localizedCaseInsensitiveContains(filter))
          }, id: \.self
        ) { key in
          Button {
            Task { await chat.direct(key) }
          } label: {
            Label(chat.people[key] ?? "", systemImage: "plus.bubble")
          }.listRowBackground(ground)
        }
      }
    }.listStyle(.plain).scrollContentBackground(.hidden).searchable(
      text: $filter, prompt: "Channels and people")
  }
}
extension Dictionary where Key == String, Value == Any { var selfID: String { str("id") } }

struct Conversation: View {
  @EnvironmentObject var chat: Session
  @State var editing: Post?
  @State var deleting: Post?
  @State var revised = ""
  @FocusState var typing: Bool
  var body: some View {
    VStack(spacing: 0) {
      ScrollViewReader { scroll in
        ScrollView {
          LazyVStack(alignment: .leading, spacing: 0) {
            if chat.root == nil, chat.more, let first = chat.posts.first, let room = chat.room {
              Button("Earlier messages") {
                chat.send(["type": "load_history", "channel_id": room.id, "before": first.id])
              }.padding()
            }
            ForEach(chat.visible) { m in
              MessageRow(m: m, editing: $editing, deleting: $deleting, revised: $revised).id(m.id)
              if chat.root?.id == m.id { Divider().padding(.horizontal) }
            }
          }
        }
        .scrollDismissesKeyboard(.interactively)
        .onChange(of: chat.visible.last?.id, initial: true) { _, last in
          if let last { scroll.scrollTo(last, anchor: .bottom) }
        }
      }
      Divider()
      HStack(alignment: .bottom, spacing: 10) {
        Button {
          chat.tools = Tool("Attachments & clips", chat.chatRoute)
        } label: {
          Label("Attachments", systemImage: "plus.circle")
        }.labelStyle(.iconOnly).font(.title2)
        TextField(
          chat.root == nil ? "Message " + (chat.room?.title ?? "") : "Reply",
          text: Binding(
            get: { chat.drafts[chat.draftKey] ?? "" }, set: { chat.drafts[chat.draftKey] = $0 }),
          axis: .vertical
        )
        .lineLimit(1...5).focused($typing).accessibilityIdentifier("composer")
        Button {
          chat.submit()
        } label: {
          Label("Send", systemImage: "arrow.up.circle.fill")
        }.labelStyle(.iconOnly).font(.title2)
          .disabled(
            !chat.connected
              || chat.drafts[chat.draftKey, default: ""].trimmingCharacters(
                in: .whitespacesAndNewlines
              ).isEmpty || chat.drafts[chat.draftKey, default: ""].count > 4000)
      }.padding(14)
    }
    .alert(
      "Edit message",
      isPresented: Binding(get: { editing != nil }, set: { if !$0 { editing = nil } }),
      presenting: editing
    ) { m in
      TextField("Message", text: $revised)
      Button("Save") { chat.action(m, "edit", ["body": revised]) }
      Button("Cancel", role: .cancel) {}
    }
    .confirmationDialog(
      "Delete message?",
      isPresented: Binding(get: { deleting != nil }, set: { if !$0 { deleting = nil } }),
      presenting: deleting
    ) { m in
      Button("Delete", role: .destructive) { chat.action(m, "delete") }
    }
  }
}
struct MessageRow: View {
  @EnvironmentObject var chat: Session
  let m: Post
  @Binding var editing: Post?
  @Binding var deleting: Post?
  @Binding var revised: String
  func react(_ emoji: String) {
    let mine = m.data.rows("reactions").contains {
      $0.str("emoji") == emoji && ($0["user_ids"] as? [String] ?? []).contains(chat.me)
    }
    chat.action(m, "react", ["emoji": emoji, "on": !mine])
  }
  func actions() {
    var at = m.data.str("channel_id") + "." + String(m.id)
    if m.data.num("parent_id") > 0 { at += "." + String(m.data.num("parent_id")) }
    chat.tools = Tool("Message tools", "?desktop=actions&at=" + at)
  }
  var body: some View {
    HStack(alignment: .top, spacing: 10) {
      Text(String(m.author.prefix(1))).font(.subheadline.bold()).foregroundStyle(.tint).frame(
        width: 32, height: 32
      ).background(.tint.opacity(0.12), in: RoundedRectangle(cornerRadius: 9))
      VStack(alignment: .leading, spacing: 5) {
        HStack {
          Text(m.author).font(.subheadline.bold())
          Text(m.time, style: .time).font(.caption).foregroundStyle(.secondary)
          if !m.data.str("pinned_by").isEmpty { Image(systemName: "pin.fill").font(.caption) }
          if chat.saved.contains(m.id) { Image(systemName: "bookmark.fill").font(.caption) }
          Spacer()
          Menu {
            if chat.root == nil { Button("Reply in thread") { chat.thread(m) } }
            ForEach(["👍", "✅", "❤️"], id: \.self) { v in Button("React " + v) { react(v) } }
            Button(chat.saved.contains(m.id) ? "Unsave" : "Save for later") {
              chat.action(m, "save", ["saved": !chat.saved.contains(m.id)])
            }
            Button(m.data.str("pinned_by").isEmpty ? "Pin" : "Unpin") {
              chat.action(m, "pin", ["pinned": m.data.str("pinned_by").isEmpty])
            }
            Button("Forward, remind & more") { actions() }
            if m.data.str("author_id") == chat.me {
              Button("Edit") {
                revised = m.body
                editing = m
              }
              Button("Delete", role: .destructive) { deleting = m }
            }
          } label: {
            Label("Message actions", systemImage: "ellipsis").labelStyle(.iconOnly).frame(
              width: 36, height: 28)
          }.foregroundStyle(.secondary)
        }
        if !m.body.isEmpty { Text(m.body).textSelection(.enabled).font(.body) }
        if m.data.num("edited_at_ms") > 0 {
          Text("Edited").font(.caption2).foregroundStyle(.secondary)
        }
        ForEach(m.data.rows("files") + m.data.rows("images"), id: \.selfID) { file in
          Button {
            actions()
          } label: {
            Label(
              file.str("name").isEmpty ? "View image" : file.str("name"), systemImage: "paperclip")
          }
        }
        if !m.data.rows("reactions").isEmpty {
          ScrollView(.horizontal, showsIndicators: false) {
            HStack {
              ForEach(m.data.rows("reactions"), id: \.emojiID) { r in
                Button(r.str("emoji") + " " + String((r["user_ids"] as? [String] ?? []).count)) {
                  react(r.str("emoji"))
                }.buttonStyle(.bordered).controlSize(.small)
              }
            }
          }
        }
        if m.count > 0 && chat.root == nil {
          Button(m.count == 1 ? "1 reply" : "\(m.count) replies") { chat.thread(m) }.font(
            .subheadline.weight(.medium))
        }
      }
    }.padding(.horizontal, 14).padding(.vertical, 8)
  }
}
extension Dictionary where Key == String, Value == Any { var emojiID: String { str("emoji") } }
