
package io.github.hofheinz.prmp.media

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.Uri
import androidx.media3.common.util.BitmapLoader
import androidx.media3.common.util.UnstableApi
import androidx.media3.common.util.Util
import com.google.common.util.concurrent.ListenableFuture
import io.github.hofheinz.prmp.data.PlayerRepository
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.guava.future
import okhttp3.Request
import java.io.IOException

/**
 * Loads notification artwork through the pinned, authenticated client of
 * the current pairing (covers, posters, station logos: the addresses
 * [RemotePlayer] puts into the media metadata). Futures run on [scope]:
 * downloads on IO, decoding on Default; they fail with an IOException when
 * not paired, on an HTTP error or an undecodable image, and are cancelled
 * with [scope].
 */
@androidx.annotation.OptIn(UnstableApi::class)
class AuthBitmapLoader(private val repo: PlayerRepository, private val scope: CoroutineScope) : BitmapLoader {
    override fun supportsMimeType(mimeType: String): Boolean = Util.isBitmapFactorySupportedMimeType(mimeType)

    override fun decodeBitmap(data: ByteArray): ListenableFuture<Bitmap> = scope.future(Dispatchers.Default) {
        decode(data)
    }

    override fun loadBitmap(uri: Uri): ListenableFuture<Bitmap> = scope.future(Dispatchers.IO) {
        val http = repo.api?.http ?: throw IOException("not paired")
        http.newCall(Request.Builder().url(uri.toString()).build()).execute().use { res ->
            if (!res.isSuccessful) throw IOException("HTTP ${res.code}")
            decode(res.body.bytes())
        }
    }

    private fun decode(data: ByteArray): Bitmap =
        BitmapFactory.decodeByteArray(data, 0, data.size) ?: throw IOException("cannot decode image")
}
