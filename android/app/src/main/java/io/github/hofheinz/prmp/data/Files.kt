package io.github.hofheinz.prmp.data

import android.content.Context
import android.net.Uri
import io.github.hofheinz.prmp.R
import java.io.ByteArrayOutputStream
import java.io.IOException
import java.io.InputStream
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** A file the user picked cannot be used: [text] says why, in the app's language. */
class FileException(val text: Int) : IOException()

/** The text in the file the user picked at [uri], of at most [max] bytes. */
@Throws(FileException::class)
suspend fun Context.readText(uri: Uri, max: Int): String = withContext(Dispatchers.IO) {
    val bytes = try {
        contentResolver.openInputStream(uri)?.use { it.readAtMost(max) }
    } catch (_: IOException) {
        null
    } catch (_: SecurityException) {
        null
    }
    if (bytes == null) throw FileException(R.string.file_unreadable)
    if (bytes.size > max) throw FileException(R.string.file_too_large)
    bytes.toString(Charsets.UTF_8)
}

/** Writes [text] to the file the user picked at [uri]; whether that worked. */
suspend fun Context.writeText(uri: Uri, text: String): Boolean = withContext(Dispatchers.IO) {
    try {
        contentResolver.openOutputStream(uri, "wt")?.use { it.write(text.toByteArray()) } != null
    } catch (_: IOException) {
        false
    } catch (_: SecurityException) {
        false
    }
}

/** The first [max] bytes, and at least one more if there are more. */
fun InputStream.readAtMost(max: Int): ByteArray {
    val out = ByteArrayOutputStream()
    val buf = ByteArray(16 * 1024)
    while (out.size() <= max) {
        val n = read(buf)
        if (n < 0) break
        out.write(buf, 0, n)
    }
    return out.toByteArray()
}
