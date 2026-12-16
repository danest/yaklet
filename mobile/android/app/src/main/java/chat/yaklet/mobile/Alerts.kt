package chat.yaklet.mobile

import android.app.Application
import android.app.NotificationChannel
import android.app.NotificationManager
import android.content.Context
import androidx.core.app.NotificationManagerCompat
import com.google.firebase.messaging.FirebaseMessaging
import com.google.firebase.messaging.FirebaseMessagingService
import java.util.TimeZone
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody

// Foreground messages arrive on the chat socket. The OS handles background
// notifications and this service only renews opted-in device registrations.
class Alerts : FirebaseMessagingService() {
    override fun onNewToken(token: String) {
        val alerts = Subscriptions(application)
        if (alerts.teams.isEmpty()) return
        val auth = Vault(application).read()
        if (auth.isBlank()) return
        for (team in alerts.teams) {
            if (team !in alerts.teams) continue
            runCatching { alerts.register(team, token, auth) }
        }
    }
}

class Subscriptions(private val app: Application) {
    private val preferences = app.getSharedPreferences("subscriptions", Context.MODE_PRIVATE)
    var teams: Set<String>
        get() = preferences.getStringSet("teams", emptySet()).orEmpty()
        set(value) {
            preferences.edit().putStringSet("teams", value).apply()
        }

    fun clear() {
        teams = emptySet()
        app.getSystemService(NotificationManager::class.java).cancelAll()
    }

    fun token(success: (String) -> Unit, failure: () -> Unit) {
        val manager = app.getSystemService(NotificationManager::class.java)
        manager.createNotificationChannel(
            NotificationChannel("messages", "Messages", NotificationManager.IMPORTANCE_DEFAULT)
        )
        if (
            !BuildConfig.FCM_CONFIGURED ||
                !NotificationManagerCompat.from(app).areNotificationsEnabled() ||
                manager.getNotificationChannel("messages").importance ==
                    NotificationManager.IMPORTANCE_NONE
        )
            return failure()
        runCatching {
                FirebaseMessaging.getInstance()
                    .token
                    .addOnSuccessListener { success(it) }
                    .addOnFailureListener { failure() }
            }
            .onFailure { failure() }
    }

    // Called on a worker thread both by Firebase and by the opt-in screen.
    fun register(team: String, token: String, session: String) {
        val url =
            checkNotNull(origin(BuildConfig.YAKLET_API))
                .newBuilder()
                .addPathSegments("workspaces")
                .addPathSegment(team)
                .addPathSegment("push")
                .build()
        val body =
            json(
                "action" to "add",
                "endpoint" to "fcm:$token",
                "offset" to -TimeZone.getDefault().getOffset(System.currentTimeMillis()) / 60000,
            )
        val request =
            Request.Builder()
                .url(url)
                .header("Authorization", "Bearer $session")
                .post(body.toString().toRequestBody("application/json".toMediaType()))
                .build()
        client.newCall(request).execute().use { check(it.isSuccessful) }
    }

    companion object {
        private val client =
            OkHttpClient.Builder()
                .followRedirects(false)
                .followSslRedirects(false)
                .callTimeout(8, java.util.concurrent.TimeUnit.SECONDS)
                .build()
    }
}
