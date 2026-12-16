package chat.yaklet.mobile

import android.content.Context
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import com.journeyapps.barcodescanner.ScanContract
import com.journeyapps.barcodescanner.ScanOptions
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import okhttp3.OkHttpClient
import okhttp3.Request

// A scanned origin is never a bearer credential or a redirect instruction.
fun serverAddress(raw: String): String? {
    val text = raw.trim().removeSuffix("/")
    if (text.length !in 1..260 || !Regex("(https?://)?[A-Za-z0-9.-]+(:[0-9]{1,5})?").matches(text))
        return null
    val value = if ("://" in text) text else "https://" + text
    val base = origin(value) ?: return null
    if (base.host != value.substringAfter("://").substringBefore(":").lowercase()) return null
    return base.toString().removeSuffix("/")
}

class Server(private val context: Context) {
    private val prefs = context.getSharedPreferences("deployment", Context.MODE_PRIVATE)
    var selected by mutableStateOf(prefs.getString("origin", null)?.let(::serverAddress))
        private set

    val web
        get() = origin(selected ?: BuildConfig.YAKLET_WEB)

    val api
        get() = if (selected == null) origin(BuildConfig.YAKLET_API) else web?.resolve("/mobile/v1")

    val identity
        get() = if (selected == null) BuildConfig.YAKLET_API else api.toString()

    fun url(path: String) =
        api?.newBuilder()?.encodedPath((if (selected != null) "/mobile/v1" else "") + path)?.build()

    fun choose(value: String) {
        selected = checkNotNull(serverAddress(value))
        prefs.edit().putString("origin", selected).apply()
    }

    suspend fun discover(value: String) =
        withContext(Dispatchers.IO) {
            val address = serverAddress(value) ?: return@withContext null
            val req = Request.Builder().url(address + "/.well-known/yaklet.json").build()
            runCatching {
                    probe.newCall(req).execute().use { response ->
                        if (
                            response.code == 200 &&
                                response.body?.contentType()?.subtype == "json" &&
                                Row(response.peekBody(4096).string()).optInt("yaklet") == 1
                        )
                            address
                        else null
                    }
                }
                .getOrNull()
        }

    companion object {
        private val probe =
            OkHttpClient.Builder()
                .followRedirects(false)
                .followSslRedirects(false)
                .callTimeout(10, TimeUnit.SECONDS)
                .build()
    }
}

@Composable
fun ConnectServer(c: Chat, cancel: (() -> Unit)?, done: () -> Unit) {
    var address by remember { mutableStateOf("") }
    var pending by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }
    var problem by remember { mutableStateOf("") }
    val scope = rememberCoroutineScope()
    fun check(value: String) {
        val origin = serverAddress(value)
        if (origin == null) {
            problem = "Enter the HTTPS address shown in Yaklet."
            return
        }
        address = origin
        busy = true
        problem = ""
        scope.launch {
            pending = c.server.discover(origin)
            if (pending == null)
                problem = "Could not find Yaklet at this address. Check the server and connection."
            busy = false
        }
    }
    val scan =
        rememberLauncherForActivityResult(ScanContract()) { result ->
            result.contents?.let(::check)
        }
    Text("Connect to Yaklet", style = MaterialTheme.typography.headlineSmall)
    Text(
        "On your computer, open Yaklet and choose Connect phone.",
        color = MaterialTheme.colorScheme.onSurfaceVariant,
    )
    Button(
        {
            scan.launch(
                ScanOptions()
                    .setDesiredBarcodeFormats(ScanOptions.QR_CODE)
                    .setBeepEnabled(false)
                    .setPrompt("Scan the code from Yaklet")
                    .setOrientationLocked(false)
            )
        },
        enabled = !busy,
        modifier = Modifier.fillMaxWidth(),
    ) {
        Text("Scan QR code")
    }
    OutlinedTextField(
        address,
        {
            address = it
            problem = ""
        },
        Modifier.fillMaxWidth().testTag("server-url"),
        label = { Text("Server address") },
        placeholder = { Text("chat.example.com") },
        singleLine = true,
        enabled = !busy,
    )
    if (problem.isNotEmpty()) Text(problem, color = MaterialTheme.colorScheme.error)
    OutlinedButton(
        { check(address) },
        enabled = !busy && address.isNotBlank(),
        modifier = Modifier.fillMaxWidth(),
    ) {
        Text(if (busy) "Checking…" else "Continue")
    }
    if (cancel != null) TextButton(cancel) { Text("Cancel") }
    pending?.let { host ->
        AlertDialog(
            onDismissRequest = { pending = null },
            title = { Text("Connect to this server?") },
            text = {
                Text(
                    host + "\n\nConfirm this matches the address your team uses before signing in."
                )
            },
            confirmButton = {
                TextButton({
                    if (c.token.isEmpty() && !c.busy) {
                        c.server.choose(host)
                        c.requested = false
                        c.error = ""
                        done()
                    }
                }) {
                    Text("Connect")
                }
            },
            dismissButton = { TextButton({ pending = null }) { Text("Cancel") } },
        )
    }
}
