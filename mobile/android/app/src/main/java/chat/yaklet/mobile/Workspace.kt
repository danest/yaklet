package chat.yaklet.mobile

import android.Manifest
import android.app.Activity
import android.net.Uri
import android.webkit.*
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull

@Composable
fun ColumnScope.Workspace(chat: Chat, tool: Tool) {
    val base = origin(BuildConfig.YAKLET_WEB)
    BackHandler { chat.tool = null }
    Row(
        Modifier.fillMaxWidth().padding(horizontal = 16.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(tool.title, Modifier.weight(1f), style = MaterialTheme.typography.titleMedium)
        TextButton({ chat.tool = null }) { Text("Done") }
    }
    if (base == null) {
        Text("Configure the HTTPS workspace origin.")
        return
    }
    fun trusted(url: String): Boolean {
        val parsed = url.toHttpUrlOrNull() ?: return false
        return parsed.scheme == base.scheme && parsed.host == base.host && parsed.port == base.port
    }
    var picker by remember { mutableStateOf<ValueCallback<Array<Uri>>?>(null) }
    val chooser =
        rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { result
            ->
            picker?.onReceiveValue(
                if (result.resultCode == Activity.RESULT_OK)
                    WebChromeClient.FileChooserParams.parseResult(result.resultCode, result.data)
                else null
            )
            picker = null
        }
    var media by remember { mutableStateOf<PermissionRequest?>(null) }
    val permissions =
        mapOf(
            PermissionRequest.RESOURCE_AUDIO_CAPTURE to Manifest.permission.RECORD_AUDIO,
            PermissionRequest.RESOURCE_VIDEO_CAPTURE to Manifest.permission.CAMERA,
        )
    val ask =
        rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) {
            grants ->
            media?.let { req ->
                if (
                    trusted(req.origin.toString()) &&
                        req.resources.all { grants[permissions[it]] == true }
                )
                    req.grant(req.resources)
                else req.deny()
            }
            media = null
        }
    var alive by remember { mutableStateOf(true) }
    val cookies = CookieManager.getInstance()
    DisposableEffect(Unit) {
        onDispose {
            alive = false
            picker?.onReceiveValue(null)
            picker = null
            media?.deny()
            media = null
            cookies.removeAllCookies(null)
        }
    }
    AndroidView(
        modifier = Modifier.weight(1f).fillMaxWidth(),
        factory = { context ->
            WebView(context).apply {
                layoutParams = android.view.ViewGroup.LayoutParams(-1, -1)
                settings.useWideViewPort = true
                settings.mediaPlaybackRequiresUserGesture = !tool.route.startsWith("?desktop=call&")
                settings.javaScriptEnabled = true
                settings.domStorageEnabled = true
                settings.allowFileAccess = false
                settings.allowContentAccess = false
                settings.mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
                settings.userAgentString = settings.userAgentString + " YakletMobile/1 " + chat.mode
                cookies.setAcceptThirdPartyCookies(this, false)
                webViewClient =
                    object : WebViewClient() {
                        override fun shouldOverrideUrlLoading(
                            view: WebView,
                            r: WebResourceRequest,
                        ) = !trusted(r.url.toString())

                        override fun onReceivedError(
                            view: WebView,
                            request: WebResourceRequest,
                            error: WebResourceError,
                        ) {
                            if (request.isForMainFrame && alive)
                                chat.error = "Could not load workspace. Check the connection."
                        }
                    }
                webChromeClient =
                    object : WebChromeClient() {
                        override fun onShowFileChooser(
                            view: WebView,
                            callback: ValueCallback<Array<Uri>>,
                            params: FileChooserParams,
                        ): Boolean {
                            if (!trusted(view.url.orEmpty()) || picker != null) return false
                            picker = callback
                            try {
                                chooser.launch(params.createIntent())
                            } catch (_: android.content.ActivityNotFoundException) {
                                picker = null
                                callback.onReceiveValue(null)
                            }
                            return true
                        }

                        override fun onPermissionRequest(request: PermissionRequest) {
                            if (
                                !alive ||
                                    media != null ||
                                    !trusted(request.origin.toString()) ||
                                    request.resources.any { it !in permissions }
                            ) {
                                request.deny()
                                return
                            }
                            media = request
                            ask.launch(
                                request.resources.map { permissions.getValue(it) }.toTypedArray()
                            )
                        }

                        override fun onPermissionRequestCanceled(request: PermissionRequest) {
                            if (media === request) media = null
                        }
                    }
                val url = base.resolve("/desktop/w/" + chat.team + tool.route)
                if (url != null && trusted(url.toString())) {
                    cookies.removeAllCookies {
                        if (alive)
                            loadUrl(
                                url.toString(),
                                mapOf("Authorization" to "Bearer " + chat.token),
                            )
                    }
                }
            }
        },
        onRelease = { view ->
            view.stopLoading()
            view.destroy()
        },
    )
}
