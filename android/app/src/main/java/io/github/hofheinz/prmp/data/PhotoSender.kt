package io.github.hofheinz.prmp.data

import android.content.Context
import android.provider.MediaStore
import androidx.core.content.edit
import io.github.hofheinz.prmp.api.ApiClient
import io.github.hofheinz.prmp.api.ApiException
import java.io.FileNotFoundException
import java.io.IOException
import java.io.InputStream
import java.security.MessageDigest
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.withContext
import okhttp3.MediaType
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.RequestBody
import okio.BufferedSink
import okio.source

/** So many photos are asked about at once. */
const val PHOTOS_AT_ONCE = 100

/** So much of a photo goes into its fingerprint. */
private const val BEGINNING = 64 * 1024

/**
 * Photos of this device on their way into a library, be it on a player or on
 * a computer: which of them are there, and sending one. They go as they are,
 * with their date and the place they were taken at; without the place if
 * Android does not give the app that ([PhonePhotos.open]). One way only:
 * nothing on this device is ever changed.
 */
class PhotoSender(
    private val ctx: Context,
    /** Which list of photos Android has: it changes when that is made anew. */
    private val list: () -> String = { MediaStore.getVersion(ctx) },
) {
    /** What the app remembers of the photos it dealt with. */
    val record = UploadRecord(ctx)
    private val prefs = ctx.getSharedPreferences("photo_uploads", Context.MODE_PRIVATE)

    /** The photos on this device (see [PhonePhotos.list], also for what it throws). Blocks. */
    @Synchronized
    fun photos(): List<PhonePhoto> {
        // With another list of photos in Android, the IDs mean other ones.
        val now = list()
        if (prefs.getString("media", null) != now) {
            record.clear()
            prefs.edit { putString("media", now) }
        }
        return PhonePhotos.list(ctx)
    }

    /**
     * Those of [photos] that the library of [api] has, or had once, by their
     * IDs. Only the beginning of each photo is read for that, and only once.
     */
    suspend fun known(api: ApiClient, photos: List<PhonePhoto>): Set<Long> {
        val prints = withContext(Dispatchers.IO) {
            photos.mapNotNull { p ->
                ensureActive()
                fingerprint(p)?.let { p.id to it }
            }
        }
        if (prints.isEmpty()) return emptySet()
        val there = api.knownPhotos(prints.map { it.second }.distinct())
        return prints.filter { it.second in there }.map { it.first }.toSet()
    }

    /**
     * Sends [p] to [api]; false if it will not have it as it is, null if the
     * photo is gone or cannot be read now: to be tried another time.
     */
    suspend fun send(api: ApiClient, p: PhonePhoto): Boolean? = try {
        val h = hash(p) ?: return null
        api.uploadPhoto(h.sha256, p.name, takenText(p.taken), PhotoBody(h.bytes) { PhonePhotos.open(ctx, p.id) })
        true
    } catch (e: ApiException) {
        when (e.status) {
            // No photo after all, or too large.
            413, 422 -> false
            // It changed while it was sent.
            400 -> null
            else -> throw e
        }
    } catch (_: FileNotFoundException) {
        null
    }

    /** What the libraries know [p] by; null if it cannot be read now. Blocks. */
    private fun fingerprint(p: PhonePhoto): String? {
        val places = PhotoAccess.places(ctx)
        record.print(p, places)?.let { return it }
        val print = try {
            PhonePhotos.open(ctx, p.id).use { fingerprint(p.size, it) }
        } catch (_: IOException) {
            return null
        }
        record.addPrint(p, places, print)
        return print
    }

    private class Hash(val sha256: String, val bytes: Long)

    private suspend fun hash(p: PhonePhoto): Hash? = withContext(Dispatchers.IO) {
        try {
            PhonePhotos.open(ctx, p.id).use { s ->
                val digest = MessageDigest.getInstance("SHA-256")
                val buffer = ByteArray(BEGINNING)
                var bytes = 0L
                while (true) {
                    ensureActive()
                    val n = s.read(buffer)
                    if (n < 0) break
                    digest.update(buffer, 0, n)
                    bytes += n
                }
                if (bytes == 0L) null else Hash(digest.digest().hex(), bytes)
            }
        } catch (_: IOException) {
            null
        }
    }
}

private fun ByteArray.hex(): String = joinToString("") { "%02x".format(it) }

/**
 * The fingerprint of a photo of [size] bytes that begins as [content]: its
 * size and the first half of the SHA-256 of its first 64 KiB, as the player
 * and prmp Photos make it.
 */
internal fun fingerprint(size: Long, content: InputStream): String {
    val beginning = ByteArray(BEGINNING)
    var end = 0
    while (end < BEGINNING) {
        val n = content.read(beginning, end, BEGINNING - end)
        if (n < 0) break
        end += n
    }
    val digest = MessageDigest.getInstance("SHA-256").apply { update(beginning, 0, end) }
    return "$size-${digest.digest().hex().take(32)}"
}

/** The bytes of a file, read as they are sent. */
private class PhotoBody(private val bytes: Long, private val open: () -> InputStream) : RequestBody() {
    override fun contentType(): MediaType = "application/octet-stream".toMediaType()
    override fun contentLength(): Long = bytes
    override fun writeTo(sink: BufferedSink) {
        open().source().use { sink.writeAll(it) }
    }
}

/** [ms] (since 1970) as a library wants it: this device's clock, `2026-07-12T12:39:10`. */
internal fun takenText(ms: Long?, zone: ZoneId = ZoneId.systemDefault()): String? =
    ms?.let { DateTimeFormatter.ofPattern("yyyy-MM-dd'T'HH:mm:ss").format(Instant.ofEpochMilli(it).atZone(zone)) }
