package io.github.hofheinz.prmp.data

import android.net.Uri

/** A paired player: where it is, which certificate it has, and our token. */
data class ServerConfig(
    /** Host name or IP address, IPv6 without brackets. */
    val host: String,
    val port: Int,
    /** SHA-256 of the player's certificate (DER), lower-case hex. */
    val fingerprint: String,
    val token: String,
    val deviceId: Long,
    val role: String,
)

/** Contents of a `prmp://pair?h=…&p=…&fp=…&c=…` link (QR code of `prmpctl pair`). */
data class PairingInfo(val host: String, val port: Int, val fingerprint: String?, val code: String) {
    companion object {
        const val DEFAULT_PORT = 7443
        private val HEX64 = Regex("^[0-9a-fA-F]{64}$")

        fun parse(text: String): PairingInfo? = parse(
            runCatching { Uri.parse(text.trim()) }.getOrNull() ?: return null,
        )

        fun parse(uri: Uri): PairingInfo? {
            if (uri.scheme != "prmp" || uri.host != "pair") return null
            return fromParts(
                uri.getQueryParameter("h"),
                uri.getQueryParameter("p"),
                uri.getQueryParameter("fp"),
                uri.getQueryParameter("c"),
            )
        }

        /** Validates the individual fields (also used by tests without android.net.Uri). */
        fun fromParts(h: String?, p: String?, fp: String?, c: String?): PairingInfo? {
            val host = h?.trim()?.removePrefix("[")?.removeSuffix("]")?.takeIf { it.isNotEmpty() } ?: return null
            val port = p?.toIntOrNull()?.takeIf { it in 1..65535 } ?: DEFAULT_PORT
            val fingerprint = fp?.takeIf { HEX64.matches(it) }?.lowercase()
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
