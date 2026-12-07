package io.github.hofheinz.prmp.data

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import androidx.core.content.edit
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * Stores the paired player. The device token is encrypted with an AES key
 * that lives in the Android Keystore and cannot be exported; app data is
 * also excluded from backups.
 */
class ServerStore(context: Context) {
    private val prefs = context.getSharedPreferences("server", Context.MODE_PRIVATE)

    fun load(): ServerConfig? {
        val host = prefs.getString("host", null) ?: return null
        val token = prefs.getString("token", null)?.let { runCatching { decrypt(it) }.getOrNull() } ?: return null
        return ServerConfig(
            host = host,
            port = prefs.getInt("port", PairingInfo.DEFAULT_PORT),
            fingerprint = prefs.getString("fingerprint", null) ?: return null,
            token = token,
            deviceId = prefs.getLong("device_id", 0),
            role = prefs.getString("role", "control") ?: "control",
        )
    }

    fun save(s: ServerConfig) = prefs.edit(commit = true) {
        putString("host", s.host)
        putInt("port", s.port)
        putString("fingerprint", s.fingerprint)
        putString("token", encrypt(s.token))
        putLong("device_id", s.deviceId)
        putString("role", s.role)
    }

    /** Update only the address (e.g. the player got a new DHCP lease). */
    fun updateAddress(host: String, port: Int) = prefs.edit(commit = true) {
        putString("host", host)
        putInt("port", port)
    }

    /** Update only the role (an admin or `prmpctl role` changed it). */
    fun updateRole(role: String) = prefs.edit(commit = true) { putString("role", role) }

    fun clear() = prefs.edit(commit = true) { clear() }

    private fun key(): SecretKey {
        val ks = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (ks.getKey(KEY_ALIAS, null) as? SecretKey)?.let { return it }
        val gen = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
        gen.init(
            KeyGenParameterSpec.Builder(KEY_ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .build(),
        )
        return gen.generateKey()
    }

    private fun encrypt(plain: String): String {
        val c = Cipher.getInstance("AES/GCM/NoPadding")
        c.init(Cipher.ENCRYPT_MODE, key())
        val out = c.iv + c.doFinal(plain.toByteArray())
        return Base64.encodeToString(out, Base64.NO_WRAP)
    }

    private fun decrypt(enc: String): String {
        val data = Base64.decode(enc, Base64.NO_WRAP)
        val c = Cipher.getInstance("AES/GCM/NoPadding")
        c.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(128, data, 0, 12))
        return String(c.doFinal(data, 12, data.size - 12))
    }

    private companion object {
        const val KEY_ALIAS = "prmp-token-key"
    }
}
