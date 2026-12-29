package io.github.hofheinz.prmp.data

import android.content.Context
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.core.net.toUri

/**
 * Contents of the QR code with which prmp Photos on a computer takes photos
 * from a phone, `prmp://photos?h=…&p=…&fp=…&k=…&n=…`: the addresses of the
 * computer ([hosts], the likeliest first), the [port], the certificate's
 * [fingerprint], the [key] that is good while the code is shown, and the
 * [name] of the library.
 */
data class ComputerLink(val hosts: List<String>, val port: Int, val fingerprint: String, val key: String, val name: String) {
    companion object {
        private val KEY = Regex("^[0-9a-f]{32}$")

        /** A scanned link; null if it is not one of prmp Photos. */
        fun parse(text: String): ComputerLink? = parse(runCatching { text.trim().toUri() }.getOrNull() ?: return null)

        fun parse(uri: Uri): ComputerLink? {
            if (uri.scheme != "prmp" || uri.host != "photos") return null
            fun part(name: String) = uri.getQueryParameter(name)
            return fromParts(part("h"), part("p"), part("fp"), part("k"), part("n"))
        }

        /** From its parts, all of which it needs; null if one is wrong. */
        fun fromParts(h: String?, p: String?, fp: String?, k: String?, n: String?): ComputerLink? {
            val hosts = h.orEmpty().split(',').map { it.trim() }.filter { it.isNotEmpty() }.distinct().take(8).ifEmpty { return null }
            val port = p?.toIntOrNull()?.takeIf { it in 1..65535 } ?: return null
            val fingerprint = PairingInfo.fingerprint(fp) ?: return null
            val key = k?.takeIf(KEY::matches) ?: return null
            val name = n.orEmpty().filterNot { it.isISOControl() || it.category == CharCategory.FORMAT }.trim().take(64).ifEmpty { return null }
            return ComputerLink(hosts, port, fingerprint, key, name)
        }
    }
}

/** What this device calls itself, for the player and computers. */
fun deviceName(ctx: Context): String =
    Settings.Global.getString(ctx.contentResolver, Settings.Global.DEVICE_NAME)?.takeIf { it.isNotBlank() } ?: Build.MODEL
