package chat.yaklet.mobile

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

// Keep the key in Android Keystore, bind the ciphertext to this deployment.
class Vault(private val ctx: Context) {
    private val preferences = ctx.getSharedPreferences("account", Context.MODE_PRIVATE)
    private val alias = "chat.yaklet.signin"

    private fun key(): SecretKey {
        val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (store.getKey(alias, null) as? SecretKey)?.let {
            return it
        }
        val spec =
            KeyGenParameterSpec.Builder(
                    alias,
                    KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT,
                )
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .build()
        return KeyGenerator.getInstance("AES", "AndroidKeyStore").apply { init(spec) }.generateKey()
    }

    private fun cipher() = Cipher.getInstance("AES/GCM/NoPadding")

    fun read(): String =
        runCatching {
                val data = Base64.decode(preferences.getString("data", "")!!, Base64.NO_WRAP)
                if (data.size <= 12) return ""
                val c = cipher()
                c.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(128, data, 0, 12))
                c.updateAAD(Server(ctx).identity.toByteArray())
                String(c.doFinal(data, 12, data.size - 12))
            }
            .getOrDefault("")

    fun save(token: String) {
        if (token.isEmpty()) {
            preferences.edit().remove("data").apply()
            return
        }
        val c = cipher()
        c.init(Cipher.ENCRYPT_MODE, key())
        c.updateAAD(Server(ctx).identity.toByteArray())
        preferences
            .edit()
            .putString(
                "data",
                Base64.encodeToString(c.iv + c.doFinal(token.toByteArray()), Base64.NO_WRAP),
            )
            .apply()
    }
}
