package io.github.hofheinz.prmp.data

import android.net.Uri

/**
 * A paired player: where it is, which certificate it has, and our token.
 * Stored by [ServerStore] (the token encrypted), several at a time;
 * [PlayerRepository.server] holds the one operated now. The token is a
 * secret: never log or show it.
 */
data class ServerConfig(
    /** Host name or IP address, IPv6 without brackets. */
    val host: String,
    /** TCP port of the API (default [PairingInfo.DEFAULT_PORT]). */
    val port: Int,
    /** SHA-256 of the player's certificate (DER), lower-case hex. */
    val fingerprint: String,
    /** Device token from pairing, sent as `Authorization: Bearer`; revoked on the player when the device is removed. */
    val token: Token,
    /** This device's id on the player (for [io.github.hofheinz.prmp.api.ApiClient.revoke]). */
    val deviceId: Long,
    /** "admin" or "control" as last seen; the player decides, this only hides what would be refused. */
    val role: String,
    /** This pairing's number on this device, given by [ServerStore.add] (0: not stored yet). */
    val id: Long = 0,
    /** The name the player gives itself (its host name), as last seen; "" until known. */
    val name: String = "",
    /** The name given on this device (Settings → Player); "" if none. */
    val label: String = "",
) {
    /** What to call the player: the name given here, else its own, else its address. */
    val title: String get() = label.ifBlank { name.ifBlank { host } }
}

/**
 * A device token, a secret. One from [ServerStore] is decrypted only when
 * [text] is first asked for: the Android Keystore answers in milliseconds
 * on a good day and in seconds on a bad one, too long for the main thread
 * when the app starts.
 */
class Token private constructor(
    /** As stored: encrypted, in Base64. Null for one just received. */
    val stored: String?,
    private val plain: String?,
    private val decrypt: (String) -> String,
) {
    /** A token as the player gave it. */
    constructor(text: String) : this(null, text, { it })

    /** A [stored] one; [decrypt] throws if the key for it is gone. */
    constructor(stored: String, decrypt: (String) -> String) : this(stored, null, decrypt)

    /** The token itself. Not on the main thread; throws if it does not decrypt (and tries again when asked again). */
    val text: String by lazy { plain ?: decrypt(stored!!) }

    override fun equals(other: Any?): Boolean = other is Token && other.stored == stored && other.plain == plain
    /** Differs with every pairing, as each is encrypted with a salt of its own. */
    override fun hashCode(): Int = (stored ?: plain).hashCode()
    override fun toString(): String = "Token"
}

/**
 * Contents of a `prmp://pair?h=…&p=…&fp=…&c=…` link (QR code of `prmpctl
 * pair`), or of manual entry: [host], [port], the certificate
 * [fingerprint] (null on manual entry: to be read with
 * `ApiClient.probeFingerprint` and compared by the user) and the
 * normalised 10-character pairing [code], a one-time secret valid for a
 * few minutes.
 */
data class PairingInfo(val host: String, val port: Int, val fingerprint: String?, val code: String) {
    companion object {
        const val DEFAULT_PORT = 7443
        private val HEX64 = Regex("^[0-9a-fA-F]{64}$")

        /** The fingerprint of a certificate in a link, in lower case; null if it is none. */
        internal fun fingerprint(text: String?): String? = text?.takeIf { HEX64.matches(it) }?.lowercase()

        /** A scanned or pasted link; null if it is not a valid pairing link. */
        fun parse(text: String): PairingInfo? = parse(
            runCatching { Uri.parse(text.trim()) }.getOrNull() ?: return null,
        )

        /** A `prmp://pair` link that opened the app; null if not one or invalid. */
        fun parse(uri: Uri): PairingInfo? {
            if (uri.scheme != "prmp" || uri.host != "pair") return null
            return fromParts(
                uri.getQueryParameter("h"),
                uri.getQueryParameter("p"),
                uri.getQueryParameter("fp"),
                uri.getQueryParameter("c"),
            )
        }

        /**
         * Validates the individual fields (also used by tests without
         * android.net.Uri): a host (brackets of an IPv6 address removed), a
         * port 1…65535 (else the default), a fingerprint of 64 hex digits if
         * given (lower-cased; a malformed one rejects the link) and a code of
         * 10 characters after [normalizeCode]. Null if any is wrong.
         */
        fun fromParts(h: String?, p: String?, fp: String?, c: String?): PairingInfo? {
            val host = h?.trim()?.removePrefix("[")?.removeSuffix("]")?.takeIf { it.isNotEmpty() } ?: return null
            val port = p?.toIntOrNull()?.takeIf { it in 1..65535 } ?: DEFAULT_PORT
            val fingerprint = fingerprint(fp)
            if (fp != null && fingerprint == null) return null
            val code = c?.let(::normalizeCode)?.takeIf { it.length == 10 } ?: return null
            return PairingInfo(host, port, fingerprint, code)
        }

        /** Same rules as the player: Crockford base32, case-insensitive, I/L→1, O→0, separators ignored. */
        fun normalizeCode(code: String): String = code.uppercase()
            .filter { it in 'A'..'Z' || it in '0'..'9' }
            .map { when (it) { 'I', 'L' -> '1'; 'O' -> '0'; else -> it } }
            .joinToString("")
    }
}
