package io.github.hofheinz.prmp.data

import android.content.Context
import android.content.SharedPreferences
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
 * Stores the paired players (any number) and which one is operated. The
 * device tokens are encrypted with an AES key that lives in the Android
 * Keystore and cannot be exported; app data is also excluded from backups.
 *
 * Where: the private shared preferences "servers", format [FORMAT]:
 * `format`, `active` (a pairing's id, 0: none), `next_id`, `ids` (the ids
 * in the order paired, comma-separated) and per pairing `<id>.host`,
 * `.port`, `.fingerprint`, `.device_id`, `.role`, `.name`, `.label` in
 * plain text and `.token` as Base64 of a 12-byte GCM IV followed by the
 * AES-256-GCM ciphertext and tag; key alias `prmp-token-key`.
 *
 * Format 1 (before 0.8.9) was the preferences "server" with the one
 * pairing's fields without prefix; it becomes pairing 1, operated, and
 * the old preferences are removed ([migrate]).
 *
 * Any thread, except where the Keystore works, which can take long:
 * [add] encrypts, and [Token.text] of a pairing decrypts when first asked
 * for. Neither belongs on the main thread. Writes go to memory at once and
 * to disk in the background.
 */
class ServerStore(private val context: Context) {
    private val prefs: SharedPreferences = context.getSharedPreferences("servers", Context.MODE_PRIVATE).also { migrate(it) }

    /** Moves a format-1 pairing over, once. */
    private fun migrate(p: SharedPreferences) = migrate(p, context.getSharedPreferences("server", Context.MODE_PRIVATE))

    private fun ids(): List<Long> = prefs.getString("ids", "").orEmpty().split(',').mapNotNull { it.toLongOrNull() }

    /**
     * The pairing [id], or null if there is none or a field is missing. The
     * token may turn out not to decrypt (the Keystore key lost, e.g. after a
     * restore onto another device): requests then fail as if it had been
     * revoked (401), and the user pairs again.
     */
    fun load(id: Long): ServerConfig? {
        val host = prefs.getString("$id.host", null) ?: return null
        val token = prefs.getString("$id.token", null) ?: return null
        return ServerConfig(
            host = host,
            port = prefs.getInt("$id.port", PairingInfo.DEFAULT_PORT),
            fingerprint = prefs.getString("$id.fingerprint", null) ?: return null,
            token = Token(token, ::decrypt),
            deviceId = prefs.getLong("$id.device_id", 0),
            role = prefs.getString("$id.role", "control") ?: "control",
            id = id,
            name = prefs.getString("$id.name", "").orEmpty(),
            label = prefs.getString("$id.label", "").orEmpty(),
        )
    }

    /** Every usable pairing, in the order paired. */
    fun all(): List<ServerConfig> = ids().mapNotNull(::load)

    /** The id of the pairing operated now (0: none). */
    val active: Long get() = prefs.getLong("active", 0)

    /** Operate pairing [id] from now on. */
    fun activate(id: Long) = prefs.edit { putLong("active", id) }

    /**
     * Stores a new pairing: one with the same player (the same certificate
     * fingerprint) is replaced and keeps its id and name given here, else
     * the pairing gets the next id. Returns it as stored. Not on the main
     * thread.
     */
    fun add(s: ServerConfig): ServerConfig {
        val same = all().firstOrNull { it.fingerprint == s.fingerprint }
        val id = same?.id ?: prefs.getLong("next_id", 1)
        val stored = s.copy(
            token = if (s.token.stored != null) s.token else Token(encrypt(s.token.text), ::decrypt),
            id = id,
            label = same?.label ?: s.label,
            name = s.name.ifEmpty { same?.name.orEmpty() },
        )
        prefs.edit {
            write(stored)
            if (same == null) {
                putLong("next_id", id + 1)
                putString("ids", (ids() + id).joinToString(","))
            }
        }
        return stored
    }

    /** Writes [s]'s fields (a stored pairing, changed). */
    fun update(s: ServerConfig) = prefs.edit { write(s) }

    private fun SharedPreferences.Editor.write(s: ServerConfig) {
        val id = s.id
        putString("$id.host", s.host)
        putInt("$id.port", s.port)
        putString("$id.fingerprint", s.fingerprint)
        s.token.stored?.let { putString("$id.token", it) }
        putLong("$id.device_id", s.deviceId)
        putString("$id.role", s.role)
        putString("$id.name", s.name)
        putString("$id.label", s.label)
    }

    /** Forgets pairing [id] (the Keystore key stays, for the others). Not the active one's choice: see [activate]. */
    fun remove(id: Long) = prefs.edit {
        prefs.all.keys.filter { it.startsWith("$id.") }.forEach { remove(it) }
        putString("ids", ids().filter { it != id }.joinToString(","))
        if (prefs.getLong("active", 0) == id) putLong("active", 0)
    }

    /** The Keystore key, made on first use (AES-256, GCM, no padding; not exportable). */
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

    /** The Keystore fails for a moment now and then: tried again before it counts. */
    private fun decrypt(enc: String): String {
        repeat(2) {
            runCatching { decryptOnce(enc) }.onSuccess { return it }
            Thread.sleep(300)
        }
        return decryptOnce(enc)
    }

    private fun decryptOnce(enc: String): String {
        val data = Base64.decode(enc, Base64.NO_WRAP)
        val c = Cipher.getInstance("AES/GCM/NoPadding")
        c.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(128, data, 0, 12))
        return String(c.doFinal(data, 12, data.size - 12))
    }

    companion object {
        /** Format of the stored pairings (see the class); 1 was the single pairing before 0.8.9. */
        const val FORMAT = 2
        private const val KEY_ALIAS = "prmp-token-key"

        /**
         * Brings [p] up to [FORMAT]: the format-1 pairing in [old] (the
         * token as it is, still encrypted) becomes pairing 1, operated, and
         * [old] is emptied. Nothing if [p] is up to date.
         */
        internal fun migrate(p: SharedPreferences, old: SharedPreferences) {
            if (p.getInt("format", 0) >= FORMAT) return
            p.edit(commit = true) {
                val host = old.getString("host", null)
                val token = old.getString("token", null)
                val fingerprint = old.getString("fingerprint", null)
                if (host != null && token != null && fingerprint != null) {
                    putString("1.host", host)
                    putInt("1.port", old.getInt("port", PairingInfo.DEFAULT_PORT))
                    putString("1.fingerprint", fingerprint)
                    putString("1.token", token)
                    putLong("1.device_id", old.getLong("device_id", 0))
                    putString("1.role", old.getString("role", "control"))
                    putString("ids", "1")
                    putLong("active", 1)
                    putLong("next_id", 2)
                }
                putInt("format", FORMAT)
            }
            old.edit(commit = true) { clear() }
        }
    }
}
