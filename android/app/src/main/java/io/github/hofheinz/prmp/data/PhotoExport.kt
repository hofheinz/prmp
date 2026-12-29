package io.github.hofheinz.prmp.data

import android.content.ClipData
import android.content.ClipDescription
import android.content.ClipboardManager
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.provider.MediaStore
import android.system.ErrnoException
import android.system.OsConstants
import androidx.core.content.FileProvider
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.ApiClient
import io.github.hofheinz.prmp.api.Photo
import java.io.File
import java.io.IOException
import java.io.InputStream
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.receiveAsFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** Where photos go that leave the app. */
enum class PhotoTarget {
    /** Another app, chosen in Android's share sheet. */
    APP,

    /** The clipboard: one photo. */
    CLIPBOARD,

    /** The photos on this device. */
    DEVICE,
}

/** Photos on their way out: [done] of [all] have come from the player. */
data class PhotosLeaving(val done: Int, val all: Int)

/**
 * Takes photos out of the app. They come from the player in full size, turned
 * and cropped as the album shows them.
 */
class PhotoExport(private val ctx: Context, private val repo: PlayerRepository, private val scope: CoroutineScope) {
    private val _state = MutableStateFlow<PhotosLeaving?>(null)

    /** Null: none are on their way. */
    val state: StateFlow<PhotosLeaving?> = _state.asStateFlow()

    private val _ready = Channel<Intent>(Channel.CONFLATED)

    /** What is ready for Android's share sheet. */
    val ready: Flow<Intent> = _ready.receiveAsFlow()

    private var job: Job? = null

    /** A photo in a file of the app's own, for other apps to read. */
    private class Out(val name: String, val type: String, val uri: Uri)

    /** Sends [photos] to [target], one after the other; those that are missing stay out. */
    fun start(photos: List<Photo>, target: PhotoTarget) {
        val all = photos.filterNot { it.missing }
        val api = repo.api ?: return
        if (all.isEmpty()) return
        if (target != PhotoTarget.DEVICE && all.size > TOGETHER) {
            repo.message(R.string.photos_share_many, TOGETHER)
            return
        }
        job?.cancel()
        job = scope.launch {
            var done = 0
            _state.value = PhotosLeaving(0, all.size)
            try {
                suspend fun <T> each(what: suspend (Photo) -> T): List<T> = all.map { p ->
                    what(p).also { _state.value = PhotosLeaving(++done, all.size) }
                }
                when (target) {
                    PhotoTarget.DEVICE -> each { save(api, it) }
                    else -> {
                        val dir = withContext(Dispatchers.IO) { newFolder() }
                        val names = HashSet<String>()
                        val out = each { fetch(api, it, dir, names) }
                        if (target == PhotoTarget.CLIPBOARD) copy(out.first()) else _ready.send(sending(out))
                    }
                }
            } catch (_: NoRoom) {
                repo.message(R.string.photos_no_room)
            } catch (e: IOException) {
                repo.report(e)
            } finally {
                // (Not that of the next one, which took this one's place.)
                if (job == coroutineContext[Job]) _state.value = null
                if (target == PhotoTarget.DEVICE && done > 0) {
                    repo.message(ctx.resources.getQuantityString(R.plurals.photos_saved, done, done))
                }
            }
        }
    }

    fun cancel() {
        job?.cancel()
    }

    /** A new folder for what is shared or copied; those of the days before go. */
    private fun newFolder(): File {
        val all = File(ctx.cacheDir, "shared")
        val old = System.currentTimeMillis() - TimeUnit.DAYS.toMillis(1)
        all.listFiles()?.filter { it.lastModified() < old }?.forEach { it.deleteRecursively() }
        return File(all, System.currentTimeMillis().toString()).also { if (!it.mkdirs()) throw NoRoom() }
    }

    private suspend fun fetch(api: ApiClient, p: Photo, dir: File, names: MutableSet<String>): Out =
        // As JPEG where another app might not know what to do with it.
        api.photoFile(p, common = true) { type, bytes ->
            val name = exportName(p.name, type, names).also { names += it.lowercase() }
            val file = File(dir, name)
            writing { file.outputStream().use { bytes.copyTo(it) } }
            Out(name, type, FileProvider.getUriForFile(ctx, "${ctx.packageName}.photos", file))
        }

    /** What the share sheet takes: the photos, which the app chosen there may then read. */
    private fun sending(out: List<Out>): Intent {
        val i = if (out.size == 1) {
            Intent(Intent.ACTION_SEND).putExtra(Intent.EXTRA_STREAM, out[0].uri)
        } else {
            Intent(Intent.ACTION_SEND_MULTIPLE).putParcelableArrayListExtra(Intent.EXTRA_STREAM, ArrayList(out.map { it.uri }))
        }
        i.type = out.map { it.type }.distinct().singleOrNull() ?: "image/*"
        i.clipData = ClipData(ClipDescription(null, arrayOf(i.type)), ClipData.Item(out[0].uri)).apply {
            out.drop(1).forEach { addItem(ClipData.Item(it.uri)) }
        }
        return i.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
    }

    private fun copy(p: Out) {
        ctx.getSystemService(ClipboardManager::class.java)?.setPrimaryClip(ClipData.newUri(ctx.contentResolver, p.name, p.uri))
        // Newer versions of Android show by themselves what was copied.
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) repo.message(R.string.photos_copied)
    }

    /** Puts [p] among the photos on this device: its file, unless the album has turned or cropped it. */
    private suspend fun save(api: ApiClient, p: Photo) = api.photoFile(p, common = false) { type, bytes -> store(exportName(p.name, type), type, bytes) }

    private fun store(name: String, type: String, bytes: InputStream) {
        val to = ctx.contentResolver
        fun values(pending: Int) = ContentValues().apply { put(MediaStore.Images.Media.IS_PENDING, pending) }
        val uri = try {
            to.insert(
                MediaStore.Images.Media.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY),
                values(1).apply {
                    put(MediaStore.Images.Media.DISPLAY_NAME, name)
                    put(MediaStore.Images.Media.MIME_TYPE, type)
                    put(MediaStore.Images.Media.RELATIVE_PATH, PhonePhotos.SAVED)
                },
            )
        } catch (e: IllegalStateException) {
            // The storage is not there.
            throw IOException(e)
        } ?: throw NoRoom()
        try {
            writing { (to.openOutputStream(uri) ?: throw NoRoom()).use { bytes.copyTo(it) } }
            // Other apps see it from now on.
            to.update(uri, values(0), null, null)
        } catch (e: Exception) {
            to.delete(uri, null, null)
            throw e
        }
    }

    /** This device has no more room. */
    private class NoRoom : IOException()

    private fun writing(block: () -> Unit) = try {
        block()
    } catch (e: IOException) {
        throw if ((e.cause as? ErrnoException)?.errno == OsConstants.ENOSPC) NoRoom() else e
    }

    private companion object {
        /** So many photos can be shared at once. Each is written to this device before. */
        const val TOGETHER = 100
    }
}

/** What photo [name] is called as a file of [type], other than those in [taken] (in small letters): `IMG_1.heic` as JPEG is `IMG_1.jpg`. */
internal fun exportName(name: String, type: String, taken: Set<String> = emptySet()): String {
    val ends = when (type) {
        "image/png" -> listOf("png")
        "image/webp" -> listOf("webp")
        "image/heic", "image/heif" -> listOf("heic", "heif")
        "image/avif" -> listOf("avif")
        else -> listOf("jpg", "jpeg")
    }
    val old = name.substringAfterLast('.', "")
    val end = if (old.lowercase() in ends) old else ends[0]
    val base = name.substringBeforeLast('.').ifEmpty { "photo" }
    return generateSequence(1) { it + 1 }.map { n -> if (n == 1) "$base.$end" else "$base ($n).$end" }.first { it.lowercase() !in taken }
}
