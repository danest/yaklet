package chat.yaklet.mobile

import android.app.Application
import androidx.compose.runtime.*
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import java.util.UUID
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.*
import okhttp3.*
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.RequestBody.Companion.toRequestBody
import org.json.JSONObject

typealias Row = JSONObject

fun json(vararg items: Pair<String, Any>) = Row(mapOf(*items))

fun Row.text(key: String) = if (isNull(key)) "" else optString(key)

fun Row.rows(key: String) =
    optJSONArray(key)?.let { a -> List(a.length()) { a.getJSONObject(it) } }.orEmpty()

fun Row.ids(key: String) =
    optJSONArray(key)?.let { a -> List(a.length()) { a.getString(it) } }.orEmpty()

val Row.id
    get() = text("id")
val Row.body
    get() = text("body")
val Row.mid
    get() = optLong("id")

data class Tool(val title: String, val route: String)

fun origin(value: String): HttpUrl? =
    value.toHttpUrlOrNull()?.takeIf {
        (it.isHttps || (BuildConfig.DEBUG && it.host in setOf("localhost", "127.0.0.1"))) &&
            it.encodedPath == "/" &&
            it.username.isEmpty() &&
            it.password.isEmpty() &&
            it.query == null &&
            it.fragment == null
    }

val local
    get() = BuildConfig.DEBUG && BuildConfig.YAKLET_API == "http://localhost:8787"

class Chat(app: Application) : AndroidViewModel(app) {
    private val vault = Vault(app)
    private val subscriptions = Subscriptions(app)
    var alerts by mutableStateOf(false)
    var changingAlerts by mutableStateOf(false)

    fun changeAlerts() {
        if (team.isEmpty() || !connected || changingAlerts) return
        val selected = team
        val session = token
        changingAlerts = true
        if (alerts) {
            viewModelScope.launch {
                try {
                    request(
                        "/workspaces/$selected/push",
                        json("action" to "remove-native"),
                        session,
                    )
                    if (session == token) {
                        subscriptions.teams -= selected
                        if (selected == team) alerts = false
                    }
                } catch (e: Exception) {
                    error = "Could not turn off notifications. Check your connection."
                } finally {
                    changingAlerts = false
                }
            }
        } else {
            subscriptions.token(
                { device ->
                    viewModelScope.launch {
                        try {
                            if (token != session) return@launch
                            withContext(Dispatchers.IO) {
                                subscriptions.register(selected, device, session)
                            }
                            if (token == session) {
                                subscriptions.teams += selected
                                if (selected == team) alerts = true
                            }
                        } catch (e: Exception) {
                            error =
                                "Could not enable alerts. Check the server configuration and connection."
                        } finally {
                            changingAlerts = false
                        }
                    }
                },
                {
                    changingAlerts = false
                    error = "Check notification permissions and Google Play services."
                },
            )
        }
    }

    private fun refreshAlerts() {
        if (subscriptions.teams.isEmpty() || token.isEmpty()) return
        val session = token
        subscriptions.token(
            { device ->
                viewModelScope.launch {
                    for (id in subscriptions.teams) {
                        if (session != token || id !in subscriptions.teams) continue
                        withContext(Dispatchers.IO) {
                            runCatching { subscriptions.register(id, device, session) }
                        }
                    }
                }
            },
            {},
        )
    }

    private val prefs = app.getSharedPreferences("appearance", 0)
    private val http =
        OkHttpClient.Builder()
            .followRedirects(false)
            .followSslRedirects(false)
            .connectTimeout(12, TimeUnit.SECONDS)
            .build()
    private var socket: WebSocket? = null
    private var pulse: Job? = null
    private var retry: Job? = null
    private var active = false
    private val pending = mutableMapOf<String, Pair<String, String>>()
    var mode by mutableStateOf(prefs.getString("mode", "system")!!)
    var token by mutableStateOf(vault.read())
    var team by mutableStateOf("")
    var name by mutableStateOf("")
    var me by mutableStateOf("")
    var error by mutableStateOf("")
    var connected by mutableStateOf(false)
    var busy by mutableStateOf(false)
    var requested by mutableStateOf(false)
    var teams by mutableStateOf(listOf<Row>())
    var channels by mutableStateOf(listOf<Row>())
    var people by mutableStateOf(mapOf<String, String>())
    var posts by mutableStateOf(listOf<Row>())
    var replies by mutableStateOf(listOf<Row>())
    var unread by mutableStateOf(setOf<String>())
    var saved by mutableStateOf(setOf<Long>())
    var room by mutableStateOf<Row?>(null)
    var root by mutableStateOf<Row?>(null)
    var tool by mutableStateOf<Tool?>(null)
    var more by mutableStateOf(false)
    val drafts = mutableStateMapOf<String, String>()
    val chatRoute
        get() =
            "?desktop=chat&room=" + room?.id.orEmpty() + (root?.let { "&thread=" + it.mid } ?: "")

    val key
        get() = room?.id.orEmpty() + "." + (root?.mid ?: 0)

    val items
        get() = root?.let { listOf(it) + replies } ?: posts

    val path
        get() = "/workspaces/" + team

    val workspace
        get() = teams.firstOrNull { it.id == team }

    val guest
        get() = workspace?.has("guest") == true

    fun title(c: Row): String =
        c.text("name").ifBlank {
            c.ids("member_ids")
                .filter { it != me }
                .mapNotNull { people[it] }
                .joinToString()
                .ifBlank { "Notes to self" }
        }

    fun theme(v: String) {
        mode = v
        prefs.edit().putString("mode", v).apply()
    }

    init {
        if (token.isNotEmpty()) login()
    }

    private suspend fun request(route: String, body: Row? = null, auth: String = token): Row {
        val api =
            origin(BuildConfig.YAKLET_API)
                ?: error("Set the company HTTPS API origin before building.")
        val req = Request.Builder().url(api.newBuilder().encodedPath(route).build())
        if (auth.isNotEmpty()) req.header("Authorization", "Bearer " + auth)
        body?.let { req.post(it.toString().toRequestBody("application/json".toMediaType())) }
        val (code, result) =
            withContext(Dispatchers.IO) {
                http.newCall(req.build()).execute().use { res ->
                    val text = res.body?.string().orEmpty()
                    res.code to if (text.startsWith("{")) Row(text) else Row()
                }
            }
        if (code == 401 && auth.isNotEmpty() && auth == token) clear()
        if (code !in 200..299) error(result.optString("error", "Yaklet returned HTTP " + code))
        return result
    }

    fun login(route: String = "", body: Row = Row()) {
        if (busy) return
        busy = true
        error = ""
        viewModelScope.launch {
            try {
                if (route.isNotEmpty()) {
                    val session = request(route, body, "")
                    if (route == "/auth/code") {
                        requested = true
                        return@launch
                    }
                    val value = session.text("token")
                    check(value.isNotEmpty())
                    vault.save(value)
                    token = value
                }
                val before = token
                val profile = request("/me")
                if (token != before) return@launch
                name = profile.getJSONObject("user").text("name")
                teams = profile.rows("workspaces")
                teams.singleOrNull()?.let { select(it.id) }
            } catch (e: Exception) {
                error = e.message ?: "Could not sign in"
            } finally {
                busy = false
            }
        }
    }

    fun select(id: String) {
        stop()
        team = id
        alerts = id in subscriptions.teams
        channels = emptyList()
        people = emptyMap()
        unread = emptySet()
        saved = emptySet()
        open(null)
        drafts.clear()
        me = ""
        tool = null
        error = ""
        if (active) connect()
    }

    fun clear() {
        select("")
        subscriptions.clear()
        vault.save("")
        token = ""
        name = ""
        teams = emptyList()
        requested = false
        android.webkit.CookieManager.getInstance().removeAllCookies(null)
        android.webkit.WebStorage.getInstance().deleteAllData()
    }

    fun logout() {
        val old = token
        clear()
        viewModelScope.launch { runCatching { request("/auth/logout", Row(), old) } }
    }

    fun direct(id: String) {
        val before = team
        viewModelScope.launch {
            try {
                val dm = request(path + "/dms", json("user_id" to id))
                if (before == team) {
                    updateChannel(dm)
                    open(dm)
                }
            } catch (e: Exception) {
                error = e.message ?: "Could not start conversation"
            }
        }
    }

    fun resume() {
        active = true
        refreshAlerts()
        connect()
    }

    fun pause() {
        active = false
        stop()
    }

    override fun onCleared() {
        pause()
    }

    private fun stop() {
        pulse?.cancel()
        retry?.cancel()
        val old = socket
        socket = null
        old?.cancel()
        connected = false
        for ((k, v) in pending.values) if (drafts[k].isNullOrBlank()) drafts[k] = v
        pending.clear()
    }

    private fun connect() {
        if (!active || team.isEmpty() || socket != null) return
        val url =
            origin(BuildConfig.YAKLET_API)?.newBuilder()?.encodedPath(path + "/ws")?.build()
                ?: return
        val req = Request.Builder().url(url).header("Authorization", "Bearer " + token).build()
        socket =
            http.newWebSocket(
                req,
                object : WebSocketListener() {
                    override fun onMessage(webSocket: WebSocket, text: String) {
                        if (text == "pong") return
                        viewModelScope.launch {
                            if (webSocket === socket)
                                runCatching { receive(Row(text)) }
                                    .onFailure { error = "Could not read workspace update" }
                        }
                    }

                    override fun onClosing(webSocket: WebSocket, code: Int, reason: String) {
                        webSocket.close(1000, null)
                        lost(webSocket, null)
                    }

                    override fun onFailure(
                        webSocket: WebSocket,
                        t: Throwable,
                        response: Response?,
                    ) {
                        lost(webSocket, response?.code)
                    }
                },
            )
        pulse =
            viewModelScope.launch {
                while (isActive) {
                    delay(20000)
                    socket?.send("ping")
                }
            }
    }

    private fun lost(ws: WebSocket, status: Int?) {
        viewModelScope.launch {
            if (socket !== ws) return@launch
            if (status in setOf(401, 403, 404)) {
                select("")
                error = "Workspace access changed. Check your account."
            } else {
                val uncertain = pending.isNotEmpty()
                stop()
                if (uncertain)
                    error = "Delivery uncertain. Check the conversation before resending."
                retry =
                    viewModelScope.launch {
                        delay(2000)
                        connect()
                    }
            }
        }
    }

    private fun send(row: Row): Boolean = connected && socket?.send(row.toString()) == true

    fun open(c: Row?) {
        room = c
        root = null
        posts = emptyList()
        replies = emptyList()
        more = false
        c?.let { history() }
    }

    fun history(before: Long? = null) {
        val q = json("type" to "load_history", "channel_id" to (room?.id ?: return))
        if (before != null) q.put("before", before)
        send(q)
    }

    fun thread(parent: Row?) {
        root = parent
        replies = emptyList()
        if (parent != null)
            send(
                json(
                    "type" to "load_thread",
                    "parent_id" to parent.mid,
                    "channel_id" to (room?.id ?: return),
                )
            )
    }

    fun submit() {
        val body = drafts[key]?.trim().orEmpty()
        if (body.isBlank() || body.length > 4000) return
        val id = UUID.randomUUID().toString()
        val q =
            json(
                "type" to "send",
                "body" to body,
                "client_id" to id,
                "channel_id" to (room?.id ?: return),
            )
        root?.let { q.put("parent_id", it.mid) }
        if (send(q)) {
            pending[id] = key to body
            drafts[key] = ""
        }
    }

    fun action(m: Row, op: String, extra: Row = Row()) {
        send(extra.put("type", op).put("message_id", m.mid).put("channel_id", room?.id ?: return))
    }

    fun tools(m: Row) {
        val at =
            m.text("channel_id") +
                "." +
                m.mid +
                (if (m.has("parent_id")) "." + m.optLong("parent_id") else "")
        tool = Tool("Message tools", "?desktop=actions&at=" + at)
    }

    private fun updateChannel(c: Row) {
        channels =
            (channels.filterNot { it.id == c.id } + c).filter {
                !it.optBoolean("archived") &&
                    (it.text("kind") == "public" || me in it.ids("member_ids"))
            }
        if (room?.id == c.id && channels.none { it.id == c.id }) {
            open(null)
            tool = null
        }
    }

    private fun read(id: Long) {
        val c = room?.id ?: return
        if (tool != null || id == 0L) return
        unread -= c
        send(json("type" to "read", "channel_id" to c, "message_id" to id))
        if (root != null)
            viewModelScope.launch {
                runCatching {
                    request(path + "/inbox", json("action" to "seen", "channel" to c, "id" to id))
                }
            }
    }

    private fun receive(e: Row) {
        val c = e.text("channel_id")
        val id = e.optLong("message_id")
        val t = e.text("type")
        val here = room?.id == c
        when (t) {
            "hello" -> {
                me = e.text("user_id")
                people =
                    e.rows("people")
                        .filterNot { it.optBoolean("removed") }
                        .associate { it.text("user_id") to it.text("name") }
                channels =
                    e.rows("channels").filter {
                        !it.optBoolean("archived") &&
                            (it.text("kind") == "public" || me in it.ids("member_ids"))
                    }
                saved = e.ids("saved").map { it.toLong() }.toSet()
                unread = e.rows("unread").map { it.text("channel_id") }.toSet()
                connected = true
                if (room != null) {
                    val current = channels.find { it.id == room?.id }
                    if (current == null) {
                        open(null)
                        tool = null
                    } else {
                        room = current
                        history()
                        thread(root)
                    }
                }
            }
            "person" -> {
                val uid = e.text("user_id")
                people =
                    if (e.optBoolean("removed")) people - uid else people + (uid to e.text("name"))
            }
            "channel" -> updateChannel(e)
            "channel_gone" -> {
                channels = channels.filterNot { it.id == c }
                if (here) {
                    open(null)
                    tool = null
                }
            }
            "history" ->
                if (here) {
                    val batch = e.rows("messages")
                    posts = if (e.has("before")) (batch + posts).distinctBy { it.mid } else batch
                    more = e.optBoolean("more")
                    if (root == null) posts.lastOrNull()?.let { read(it.mid) }
                }
            "thread" ->
                if (here && root?.mid == e.optJSONObject("parent")?.mid) {
                    root = e.getJSONObject("parent")
                    replies = e.rows("replies")
                    replies.lastOrNull()?.let { read(it.mid) }
                }
            "message" -> {
                pending.remove(e.text("client_id"))
                if ((!here || tool != null) && e.text("author_id") != me) unread += c
                if (here) {
                    if (!e.has("parent_id")) {
                        if (posts.none { it.mid == e.mid }) posts += e
                        if (root == null) read(e.mid)
                    } else if (root?.mid == e.optLong("parent_id")) {
                        if (replies.none { it.mid == e.mid }) replies += e
                        read(e.mid)
                    }
                }
            }
            "saved" -> saved = if (e.optBoolean("saved")) saved + id else saved - id
            "read" -> if (!e.has("unread")) unread -= c
            "deleted" ->
                if (here) {
                    posts = posts.filterNot { it.mid == id }
                    replies = replies.filterNot { it.mid == id }
                    if (root?.mid == id) thread(null)
                }
            "reactions",
            "pinned",
            "replies",
            "edited" ->
                if (here) {
                    fun change(m: Row): Row {
                        if (t == "edited") return if (m.mid == e.mid) e else m
                        if (m.mid != id) return m
                        val field = if (t == "pinned") "pinned_by" else t
                        return Row(m.toString()).put(field, e.opt(field))
                    }
                    posts = posts.map(::change)
                    replies = replies.map(::change)
                    root = root?.let(::change)
                }
            "error" -> {
                error = e.text("message")
                pending.remove(e.text("client_id"))?.let { (k, v) ->
                    if (drafts[k].isNullOrEmpty()) drafts[k] = v
                }
            }
        }
    }
}
