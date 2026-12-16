package chat.yaklet.mobile

import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.viewModels
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.*
import androidx.compose.material.icons.filled.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.*
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.*
import androidx.core.view.WindowCompat
import java.text.DateFormat
import java.util.Date

class MainActivity : ComponentActivity() {
    val chat by viewModels<Chat>()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        val bars = WindowCompat.getInsetsController(window, window.decorView)
        setContent {
            val dark =
                when (chat.mode) {
                    "dark",
                    "tokyo" -> true
                    "system" -> isSystemInDarkTheme()
                    else -> false
                }
            SideEffect {
                bars.isAppearanceLightStatusBars = !dark
                bars.isAppearanceLightNavigationBars = !dark
            }
            Yaklet(chat, dark)
        }
    }

    override fun onStart() {
        super.onStart()
        chat.resume()
    }

    override fun onStop() {
        chat.pause()
        super.onStop()
    }
}

private val colors
    @Composable get() = MaterialTheme.colorScheme
private val tokyo =
    darkColorScheme(
        primary = Color(0xff7aa2f7),
        background = Color(0xff1a1b26),
        surface = Color(0xff1a1b26),
        onSurface = Color(0xffc0caf5),
        onBackground = Color(0xffc0caf5),
        onSurfaceVariant = Color(0xffa9b1d6),
        surfaceVariant = Color(0xff24283b),
        outlineVariant = Color(0xff30354a),
    )

@Composable
private fun Yaklet(c: Chat, dark: Boolean) {
    val permission =
        rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) {
            if (it && !c.alerts) c.changeAlerts()
            else if (!it) c.error = "Allow notifications in Android settings to receive alerts."
        }
    val uriHandler = androidx.compose.ui.platform.LocalUriHandler.current
    fun visit(url: String) {
        runCatching { uriHandler.openUri(url) }
            .onFailure { c.error = "Open the link in a browser." }
    }
    val palette =
        when {
            c.mode == "tokyo" -> tokyo
            dark ->
                darkColorScheme(
                    primary = Color(0xffa2b6ff),
                    background = Color(0xff191a1e),
                    surface = Color(0xff191a1e),
                )
            else ->
                lightColorScheme(
                    primary = Color(0xff365aca),
                    surface = Color.White,
                    background = Color.White,
                    surfaceVariant = Color(0xfff2f3f6),
                    outlineVariant = Color(0xffe6e7ea),
                )
        }
    MaterialTheme(colorScheme = palette) {
        Surface(Modifier.fillMaxSize()) {
            Column(Modifier.safeDrawingPadding().imePadding()) {
                if (c.error.isNotEmpty()) {
                    Text(
                        c.error,
                        color = colors.error,
                        modifier = Modifier.fillMaxWidth().clickable { c.error = "" }.padding(12.dp),
                    )
                }
                when {
                    c.token.isEmpty() -> SignIn(c)
                    c.team.isEmpty() ->
                        Column(Modifier.padding(20.dp)) {
                            Text("Workspaces", fontSize = 22.sp, fontWeight = FontWeight.Bold)
                            c.teams.forEach { w ->
                                TextButton({ c.select(w.id) }) { Text(w.text("name")) }
                            }
                            if (!c.busy && c.teams.isEmpty())
                                TextButton({ c.login() }) { Text("Refresh") }
                            if (BuildConfig.YAKLET_DELETE_URL.startsWith("https://"))
                                TextButton({ visit(BuildConfig.YAKLET_DELETE_URL) }) {
                                    Text("Delete account…")
                                }
                            TextButton({ c.logout() }) { Text("Sign out") }
                        }
                    c.tool != null -> Workspace(c, c.tool!!)
                    else -> {
                        val room = c.room
                        fun back() {
                            when {
                                c.root != null -> c.thread(null)
                                room != null -> c.open(null)
                                c.teams.size > 1 -> c.select("")
                            }
                        }
                        BackHandler(room != null || c.teams.size > 1) { back() }
                        Row(
                            Modifier.height(54.dp).fillMaxWidth(),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            if (room != null)
                                IconButton({ back() }) {
                                    Icon(Icons.AutoMirrored.Filled.ArrowBack, "Back")
                                }
                            else
                                Actions("Account", Icons.Default.AccountCircle) {
                                    listOf(
                                            "system" to "System",
                                            "light" to "Light",
                                            "dark" to "Dark",
                                            "tokyo" to "Tokyo Night",
                                        )
                                        .forEach { (key, label) ->
                                            Option(label + if (key == c.mode) " ✓" else "") {
                                                c.theme(key)
                                            }
                                        }
                                    Option(
                                        if (c.alerts) "Turn off notifications"
                                        else "Notify me of DMs and mentions"
                                    ) {
                                        when {
                                            c.alerts -> c.changeAlerts()
                                            !BuildConfig.FCM_CONFIGURED ->
                                                c.error =
                                                    "Notifications are not configured for this build."
                                            Build.VERSION.SDK_INT >= 33 ->
                                                permission.launch(
                                                    android.Manifest.permission.POST_NOTIFICATIONS
                                                )
                                            else -> c.changeAlerts()
                                        }
                                    }
                                    if (c.teams.size > 1)
                                        Option("Switch workspace") { c.select("") }
                                    if (BuildConfig.YAKLET_PRIVACY_URL.startsWith("https://"))
                                        Option("Privacy policy") {
                                            visit(BuildConfig.YAKLET_PRIVACY_URL)
                                        }
                                    if (BuildConfig.YAKLET_DELETE_URL.startsWith("https://"))
                                        Option("Delete account…") {
                                            visit(BuildConfig.YAKLET_DELETE_URL)
                                        }
                                    Option("Sign out") { c.logout() }
                                }
                            Text(
                                when {
                                    c.root != null -> "Thread"
                                    room != null -> c.title(room)
                                    else -> c.workspace?.text("name") ?: "Yaklet"
                                },
                                Modifier.weight(1f),
                                fontSize = 18.sp,
                                fontWeight = FontWeight.SemiBold,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                            if (!c.connected)
                                CircularProgressIndicator(Modifier.size(18.dp), strokeWidth = 2.dp)
                            Actions(if (room == null) "Workspace tools" else "Conversation tools") {
                                if (room == null) {
                                    for (name in
                                        listOf(
                                            "Knowledge",
                                            "Support",
                                            "Workflows",
                                            "Integrations",
                                            "Settings",
                                        )) Option(name) {
                                        c.tool = Tool(name, "/" + name.lowercase())
                                    }
                                    Option("All workspace tools") { c.tool = Tool("Workspace", "") }
                                } else {
                                    if (
                                        !c.guest &&
                                            room.text("kind") == "direct" &&
                                            room.ids("member_ids").size == 2
                                    )
                                        Option("Call") {
                                            c.tool =
                                                Tool("Voice call", "?desktop=call&room=" + room.id)
                                        }
                                    if (!c.guest && room.text("kind") != "direct")
                                        Option("Checklist") {
                                            c.tool =
                                                Tool(
                                                    "Checklist",
                                                    "?desktop=checklist&room=" + room.id,
                                                )
                                        }
                                    Option("Chat, clips & scheduling") {
                                        c.tool = Tool(c.title(room), c.chatRoute)
                                    }
                                    Option("Files & search") {
                                        c.tool = Tool("Files & search", "?desktop=library")
                                    }
                                }
                            }
                        }
                        HorizontalDivider(color = colors.outlineVariant)
                        if (room == null) Directory(c) else Conversation(c, room)
                    }
                }
            }
        }
    }
}

private class Options(val close: () -> Unit) {
    @Composable
    fun Option(label: String, run: () -> Unit) {
        DropdownMenuItem(
            text = { Text(label) },
            onClick = {
                close()
                run()
            },
        )
    }
}

@Composable
private fun Actions(
    label: String,
    icon: androidx.compose.ui.graphics.vector.ImageVector = Icons.Default.MoreVert,
    options: @Composable Options.() -> Unit,
) {
    var open by remember { mutableStateOf(false) }
    Box {
        IconButton({ open = true }) { Icon(icon, label, tint = colors.primary) }
        DropdownMenu(open, { open = false }) { Options { open = false }.options() }
    }
}

@Composable
private fun SignIn(c: Chat) {
    var email by remember { mutableStateOf("") }
    var code by remember { mutableStateOf("") }
    var link by remember { mutableStateOf(false) }
    Column(
        Modifier.verticalScroll(rememberScrollState()).padding(24.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        Spacer(Modifier.height(32.dp))
        Image(
            androidx.compose.ui.res.painterResource(R.drawable.yaklet),
            "Yaklet",
            Modifier.size(48.dp),
        )
        var changing by remember { mutableStateOf(false) }
        val api = c.server.api
        if (changing || api == null) {
            ConnectServer(c, if (api != null) ({ changing = false }) else null) {
                changing = false
                email = ""
                code = ""
                link = false
            }
            return@Column
        }
        Text("Sign in to Yaklet", fontSize = 26.sp, fontWeight = FontWeight.Bold)
        TextButton({ changing = true }, enabled = !c.busy) { Text(api.host + " · Change server") }
        if (!link)
            OutlinedTextField(
                email,
                { email = it },
                Modifier.fillMaxWidth(),
                label = { Text("Work email") },
                singleLine = true,
                enabled = !c.requested,
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Email),
            )
        if (link || c.requested)
            OutlinedTextField(
                code,
                { code = it },
                Modifier.fillMaxWidth(),
                label = { Text(if (link) "Sign-in link or token" else "Email code") },
                singleLine = true,
                visualTransformation = PasswordVisualTransformation(),
            )
        Button(
            {
                when {
                    link -> c.login("/auth/link", json("link" to code))
                    c.requested -> c.login("/auth/verify", json("email" to email, "code" to code))
                    else -> c.login("/auth/code", json("email" to email))
                }
            },
            enabled =
                !c.busy &&
                    (if (link) code.isNotBlank()
                    else email.isNotBlank() && (!c.requested || code.isNotBlank())),
        ) {
            Text(if (link || c.requested) "Sign in" else "Email me a code")
        }
        TextButton({
            if (!c.requested) link = !link
            code = ""
            c.requested = false
        }) {
            Text(
                if (c.requested) "Change email" else if (link) "Use email" else "Use a sign-in link"
            )
        }
        if (local && api.host == "localhost") {
            HorizontalDivider()
            Text("Local test accounts", fontSize = 13.sp)
            listOf("Ana", "Bob").forEach { user ->
                OutlinedButton(
                    { c.login("/dev/sign-in", json("name" to user)) },
                    enabled = !c.busy,
                ) {
                    Text("Continue as " + user)
                }
            }
        }
    }
}

@Composable
private fun Directory(c: Chat) {
    var search by remember { mutableStateOf("") }
    LazyColumn(contentPadding = PaddingValues(bottom = 28.dp)) {
        item {
            BasicTextField(
                search,
                { search = it },
                Modifier.padding(14.dp)
                    .fillMaxWidth()
                    .background(colors.surfaceVariant, RoundedCornerShape(10.dp))
                    .padding(12.dp)
                    .testTag("Search"),
                textStyle = LocalTextStyle.current.copy(color = colors.onSurface),
                cursorBrush = SolidColor(colors.primary),
                singleLine = true,
                decorationBox = { inner ->
                    if (search.isEmpty())
                        Text("Channels and people", color = colors.onSurfaceVariant)
                    inner()
                },
            )
            if (search.isBlank()) {
                Entry("Inbox", "▤") { c.tool = Tool("Inbox", "?desktop=inbox") }
                Entry("Files & search", "⌕") { c.tool = Tool("Files & search", "?desktop=library") }
            }
        }
        for (direct in listOf(false, true)) {
            val matching =
                c.channels
                    .filter {
                        (it.text("kind") == "direct") == direct &&
                            c.title(it).contains(search, true)
                    }
                    .sortedBy { c.title(it).lowercase() }
            if (matching.isNotEmpty())
                item { Section(if (direct) "Direct messages" else "Channels") }
            items(matching, key = { it.id }) { room ->
                val label = c.title(room)
                Entry(
                    label,
                    when (room.text("kind")) {
                        "direct" -> label.take(1)
                        "private" -> "▣"
                        else -> "#"
                    },
                    room.id in c.unread,
                    "room-" + label,
                ) {
                    c.open(room)
                }
            }
        }
        val others =
            c.people.filter { (key, name) ->
                key != c.me &&
                    name.contains(search, true) &&
                    c.channels.none {
                        it.text("kind") == "direct" &&
                            it.ids("member_ids").size == 2 &&
                            key in it.ids("member_ids")
                    }
            }
        if (others.isNotEmpty()) item { Section("Start a conversation") }
        items(others.keys.sorted()) { id -> Entry(others[id].orEmpty(), "+") { c.direct(id) } }
    }
}

@Composable
private fun Section(label: String) {
    Text(
        label,
        Modifier.padding(start = 18.dp, top = 18.dp, bottom = 6.dp),
        color = colors.onSurfaceVariant,
        fontSize = 13.sp,
        fontWeight = FontWeight.Medium,
    )
}

@Composable
private fun Entry(
    label: String,
    mark: String,
    unread: Boolean = false,
    tag: String = label,
    action: () -> Unit,
) {
    Row(
        Modifier.fillMaxWidth()
            .testTag(tag)
            .clickable(onClick = action)
            .padding(horizontal = 18.dp, vertical = 11.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            mark,
            Modifier.width(32.dp),
            color = colors.primary,
            fontWeight = FontWeight.Medium,
            fontSize = 18.sp,
        )
        Text(
            label,
            Modifier.weight(1f),
            fontWeight = if (unread) FontWeight.Bold else FontWeight.Normal,
        )
        if (unread) Text("●", color = colors.primary, fontSize = 12.sp)
    }
}

@Composable
private fun ColumnScope.Conversation(c: Chat, room: Row) {
    val state = rememberLazyListState()
    val rows = c.items
    val key = c.key
    val draft = c.drafts[key].orEmpty()
    LaunchedEffect(key, rows.lastOrNull()?.mid) {
        if (rows.isNotEmpty())
            state.scrollToItem(rows.lastIndex + if (c.more && c.root == null) 1 else 0, 100000)
    }
    LazyColumn(Modifier.weight(1f).fillMaxWidth(), state) {
        if (c.more && c.root == null && rows.isNotEmpty())
            item { TextButton({ c.history(rows.first().mid) }) { Text("Earlier messages") } }
        items(rows, key = { it.mid }) { m ->
            Post(c, m)
            if (m.mid == c.root?.mid) HorizontalDivider(color = colors.outlineVariant)
        }
    }
    HorizontalDivider(color = colors.outlineVariant)
    Row(
        Modifier.fillMaxWidth().padding(vertical = 5.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        IconButton({ c.tool = Tool("Attachments & clips", c.chatRoute) }) {
            Icon(Icons.Default.Add, "Attachments", tint = colors.primary)
        }
        BasicTextField(
            draft,
            { c.drafts[key] = it },
            Modifier.weight(1f).padding(vertical = 10.dp).testTag("composer"),
            textStyle = LocalTextStyle.current.copy(color = colors.onSurface),
            maxLines = 5,
            cursorBrush = SolidColor(colors.primary),
            decorationBox = { inner ->
                if (draft.isEmpty())
                    Text(
                        if (c.root == null) "Message " + c.title(room) else "Reply",
                        color = colors.onSurfaceVariant,
                    )
                inner()
            },
        )
        IconButton(
            { c.submit() },
            enabled = c.connected && draft.isNotBlank() && draft.length <= 4000,
        ) {
            Icon(
                Icons.AutoMirrored.Filled.Send,
                "Send",
                tint =
                    if (c.connected && draft.isNotBlank()) colors.primary
                    else colors.onSurfaceVariant,
            )
        }
    }
}

@Composable
private fun Post(c: Chat, m: Row) {
    val author = m.text("author")
    val mine = m.text("author_id") == c.me
    val pin = m.has("pinned_by")
    val saved = m.mid in c.saved
    var dialog by remember { mutableStateOf("") }
    fun react(emoji: String) {
        val on =
            m.rows("reactions").none { it.text("emoji") == emoji && c.me in it.ids("user_ids") }
        c.action(m, "react", json("emoji" to emoji, "on" to on))
    }
    Row(Modifier.fillMaxWidth().padding(start = 14.dp, end = 4.dp, top = 8.dp, bottom = 8.dp)) {
        Box(
            Modifier.padding(top = 3.dp)
                .size(34.dp)
                .background(colors.primary.copy(alpha = .12f), RoundedCornerShape(9.dp)),
            contentAlignment = Alignment.Center,
        ) {
            Text(author.take(1), color = colors.primary, fontWeight = FontWeight.Bold)
        }
        Column(Modifier.weight(1f).padding(start = 10.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    author,
                    fontWeight = FontWeight.SemiBold,
                    fontSize = 15.sp,
                    maxLines = 1,
                    modifier = Modifier.weight(1f, false),
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    DateFormat.getTimeInstance(DateFormat.SHORT)
                        .format(Date(m.optLong("sent_at_ms"))),
                    Modifier.padding(start = 8.dp),
                    fontSize = 12.sp,
                    color = colors.onSurfaceVariant,
                )
            }
            if (pin || saved || m.has("edited_at_ms"))
                Text(
                    listOfNotNull(
                            if (pin) "Pinned" else null,
                            if (saved) "Saved" else null,
                            if (m.has("edited_at_ms")) "Edited" else null,
                        )
                        .joinToString(" · "),
                    fontSize = 12.sp,
                    color = colors.onSurfaceVariant,
                )
            if (m.body.isNotEmpty()) SelectionContainer { Text(m.body, lineHeight = 21.sp) }
            for (f in m.rows("files") + m.rows("images")) TextButton({ c.tools(m) }) {
                Text(f.text("name").ifBlank { "View image" })
            }
            if (m.rows("reactions").isNotEmpty())
                Row(Modifier.horizontalScroll(rememberScrollState())) {
                    for (r in m.rows("reactions")) TextButton({ react(r.text("emoji")) }) {
                        Text(r.text("emoji") + " " + r.ids("user_ids").size)
                    }
                }
            val n = m.optJSONObject("replies")?.optInt("count") ?: 0
            if (n > 0 && c.root == null)
                Text(
                    if (n == 1) "1 reply" else n.toString() + " replies",
                    color = colors.primary,
                    fontWeight = FontWeight.Medium,
                    fontSize = 14.sp,
                    modifier = Modifier.clickable { c.thread(m) }.padding(vertical = 6.dp),
                )
        }
        Actions("Message actions") {
            if (c.root == null) Option("Reply in thread") { c.thread(m) }
            for (emoji in listOf("👍", "✅", "❤️")) Option("React " + emoji) { react(emoji) }
            Option(if (saved) "Unsave" else "Save for later") {
                c.action(m, "save", json("saved" to !saved))
            }
            Option(if (pin) "Unpin" else "Pin") { c.action(m, "pin", json("pinned" to !pin)) }
            Option("Forward, remind & more") { c.tools(m) }
            if (mine) {
                Option("Edit") { dialog = "Edit" }
                Option("Delete") { dialog = "Delete" }
            }
        }
    }
    if (dialog.isNotEmpty()) {
        var text by remember { mutableStateOf(m.body) }
        AlertDialog(
            onDismissRequest = { dialog = "" },
            title = { Text(dialog + " message") },
            text = {
                if (dialog == "Edit") OutlinedTextField(text, { text = it })
                else Text("Delete this message?")
            },
            dismissButton = { TextButton({ dialog = "" }) { Text("Cancel") } },
            confirmButton = {
                TextButton({
                    if (dialog == "Edit") c.action(m, "edit", json("body" to text))
                    else c.action(m, "delete")
                    dialog = ""
                }) {
                    Text(if (dialog == "Edit") "Save" else "Delete")
                }
            },
        )
    }
}
