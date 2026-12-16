package chat.yaklet.mobile

import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import java.util.UUID
import org.junit.*
import org.junit.Assert.*
import org.junit.Assume.assumeTrue

class ConversationTest {
    @get:Rule val ui = createAndroidComposeRule<MainActivity>()
    private val chat
        get() = ui.activity.chat

    private fun waitFor(check: () -> Boolean) {
        ui.waitUntil(30000) { check() }
    }

    private fun enter() {
        assumeTrue(local)
        waitFor { !chat.busy }
        if (chat.token.isEmpty())
            ui.onNodeWithText(
                    "Continue as " + InstrumentationRegistry.getArguments().getString("user", "Bob")
                )
                .performClick()
        waitFor { chat.connected }
        ui.onNodeWithTag("room-general").performClick()
        waitFor { chat.room?.text("name") == "general" }
    }

    @Test
    fun connectServer() {
        assumeTrue(local)
        assumeTrue(InstrumentationRegistry.getArguments().getString("qr") == "true")
        waitFor { !chat.busy }
        if (chat.token.isNotBlank()) ui.runOnUiThread { chat.logout() }
        waitFor { chat.token.isEmpty() }
        val png = File(ui.activity.filesDir, "qr.png")
        val img = android.graphics.BitmapFactory.decodeFile(png.absolutePath)
        val pixels = IntArray(img.width * img.height)
        img.getPixels(pixels, 0, img.width, 0, 0, img.width, img.height)
        val source = com.google.zxing.RGBLuminanceSource(img.width, img.height, pixels)
        val decoded =
            com.google.zxing.qrcode
                .QRCodeReader()
                .decode(
                    com.google.zxing.BinaryBitmap(com.google.zxing.common.HybridBinarizer(source))
                )
                .text
        assertEquals("http://localhost:3000", decoded)
        assertEquals(decoded, serverAddress(decoded))
        for (bad in
            listOf(
                "http://other.test",
                "https://alice@team.test",
                "https://team.test/a",
                "https://team.test?token=x",
                "file:///tmp",
            )) assertNull(serverAddress(bad))
        ui.onNodeWithText("Change server", substring = true).performClick()
        ui.onNodeWithText("Scan QR code").assertIsDisplayed()
        ui.onNodeWithTag("server-url").performTextInput(decoded)
        ui.onNodeWithText("Continue").performClick()
        waitFor { ui.onAllNodesWithText("Connect").fetchSemanticsNodes().isNotEmpty() }
        ui.onNodeWithText("Connect").performClick()
        waitFor { chat.server.selected == decoded }
        enter()
        assertEquals("Bob", chat.name)
        assertEquals("/mobile/v1", chat.server.api?.encodedPath)
    }

    @Test
    fun channelAndReply() {
        enter()
        val message = "Android QA " + UUID.randomUUID().toString().take(6)
        ui.onNodeWithTag("composer").performTextInput(message)
        ui.onNodeWithContentDescription("Send").performClick()
        waitFor { chat.posts.any { it.body == message } }
        ui.onNodeWithText(message).assertIsDisplayed()
        ui.onAllNodesWithContentDescription("Message actions").onLast().performClick()
        ui.onNodeWithText("Reply in thread").performClick()
        ui.onNodeWithText("Thread").assertExists()
        ui.onNodeWithTag("composer").performTextInput("Reply from Android")
        ui.onNodeWithContentDescription("Send").performClick()
        waitFor { chat.replies.any { it.body == "Reply from Android" } }
        ui.onNodeWithText("Reply from Android").assertIsDisplayed()
    }

    // Only the instrumentation APK reads fixture commands from its own app sandbox.
    @Test
    fun pair() {
        assumeTrue(InstrumentationRegistry.getArguments().getString("pair") == "true")
        enter()
        val folder = ui.activity.filesDir
        val request = File(folder, "request.json")
        val output = File(folder, "result.json")
        val limit = System.currentTimeMillis() + 20 * 60 * 1000
        while (System.currentTimeMillis() < limit) {
            if (!request.exists()) {
                ui.waitForIdle()
                Thread.sleep(150)
                continue
            }
            val q = Row(request.readText())
            request.delete()
            val value = q.text("value")
            val op = q.text("op")
            if (op == "finish") return
            fun match() = chat.items.lastOrNull { it.body == value }
            var ok = true
            ui.runOnUiThread {
                chat.error = ""
                when (op) {
                    "room" -> chat.open(chat.channels.find { chat.title(it) == value })
                    "dm" -> chat.direct(chat.people.entries.first { it.value == value }.key)
                    "thread" -> chat.thread(checkNotNull(match()))
                    "theme" -> chat.theme(value)
                    "back" -> if (chat.root != null) chat.thread(null) else chat.open(null)
                    "tool" ->
                        chat.tool =
                            Tool(q.text("title"), value.replace("ROOM", chat.room?.id.orEmpty()))
                    "close" -> chat.tool = null
                    "reconnect" -> {
                        chat.pause()
                        chat.resume()
                    }
                    "send",
                    "observe",
                    "status" -> Unit
                    "edit",
                    "react",
                    "pin",
                    "save",
                    "delete" ->
                        chat.action(checkNotNull(match()), op, q.optJSONObject("extra") ?: Row())
                    else -> ok = false
                }
            }
            if (op == "send") {
                ui.onNodeWithTag("composer").performTextReplacement(value)
                ui.onNodeWithContentDescription("Send").performClick()
            }
            if (op == "observe" || op == "send")
                waitFor { match() != null || chat.error.isNotBlank() }
            if (op == "reconnect") waitFor { chat.connected }
            if (op == "dm" || op == "room") waitFor { chat.room?.let { chat.title(it) } == value }
            ui.waitForIdle()
            val result =
                ui.runOnUiThread {
                    val m = match()
                    json(
                        "ok" to (ok && chat.error.isEmpty()),
                        "id" to (m?.mid ?: 0),
                        "error" to chat.error,
                        "ready" to chat.connected,
                        "name" to chat.name,
                        "room" to (chat.room?.let { chat.title(it) } ?: ""),
                        "author" to (m?.text("author") ?: ""),
                        "count" to chat.items.count { it.body == value },
                        "saved" to (m?.mid in chat.saved),
                        "pinned" to (m?.has("pinned_by") ?: false),
                        "reactions" to m?.rows("reactions").orEmpty().map { it.text("emoji") },
                        "files" to m?.rows("files").orEmpty().map { it.text("name") },
                    )
                }
            File(folder, "response.tmp").apply {
                writeText(result.toString())
                renameTo(output)
            }
        }
        fail("Two-client fixture did not receive finish")
    }
}
