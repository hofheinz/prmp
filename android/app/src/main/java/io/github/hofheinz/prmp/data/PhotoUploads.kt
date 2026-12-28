package io.github.hofheinz.prmp.data

import android.content.Context
import android.provider.MediaStore
import androidx.annotation.StringRes
import androidx.core.content.edit
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.ApiClient
import io.github.hofheinz.prmp.api.ApiException
import java.io.FileNotFoundException
import java.io.IOException
import java.io.InputStream
import java.security.MessageDigest
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import okhttp3.MediaType
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.RequestBody
import okio.BufferedSink
import okio.source

/**
 * What of this device's photos goes to a player by itself: if [on], those in
 * [folders] (paths as in [PhonePhoto]; null: the camera's) that came to the
 * device at [since] (Unix seconds, 0: at any time; null: not chosen yet) or
 * later, to the paired player [server] (0: the one operated).
 */
data class UploadSettings(
    val on: Boolean = false,
    val server: Long = 0,
    val folders: Set<String>? = null,
    val since: Long? = null,
    val wifiOnly: Boolean = true,
) {
    fun takes(path: String): Boolean = if (folders == null) isCameraFolder(path) else path in folders
}

/** Of [photos], those to upload with [s], latest first; [done]: what is dealt with already. */
fun photosToUpload(photos: List<PhonePhoto>, s: UploadSettings, done: Map<Long, UploadMark>): List<PhonePhoto> = photos
    .filter { it.added >= (s.since ?: 0) && s.takes(it.path) && it.size <= MAX_BYTES && done[it.id] != UploadMark(it.modified, it.size) }
    .sortedWith(compareByDescending<PhonePhoto> { it.added }.thenByDescending { it.id })

/** What the player takes at most of one file. */
private const val MAX_BYTES = 300L * 1024 * 1024

/** [photos] in groups to ask the player about at once: as many as are read quickly. */
internal fun batches(photos: List<PhonePhoto>, count: Int = 20, bytes: Long = 100L * 1024 * 1024): Sequence<List<PhonePhoto>> = sequence {
    var at = 0
    while (at < photos.size) {
        var end = at
        var sum = 0L
        while (end < photos.size && end - at < count && (end == at || sum + photos[end].size <= bytes)) sum += photos[end++].size
        yield(photos.subList(at, end))
        at = end
    }
}

/** Why photos were not uploaded; [later]: worth another try without anyone doing something about it. */
enum class UploadProblem(@param:StringRes val text: Int, val later: Boolean = false) {
    NO_ACCESS(R.string.upload_problem_access),
    SOME_ACCESS(R.string.upload_problem_some),
    LOCAL_NETWORK(R.string.upload_problem_local_network),
    NOT_PAIRED(R.string.upload_problem_pairing),
    UNREACHABLE(R.string.upload_problem_unreachable, later = true),
    OFF(R.string.upload_problem_off),
    DISK_FULL(R.string.error_disk_full),
    OTHER(R.string.upload_problem_other, later = true),
}

/**
 * How uploading goes: how many photos the player has got ([uploaded]) and is
 * to get ([waiting]; null: not counted yet), and when all went well last
 * ([last], Unix seconds, 0: never).
 */
data class UploadState(
    val running: Boolean = false,
    val uploaded: Int = 0,
    val waiting: Int? = null,
    val last: Long = 0,
    val problem: UploadProblem? = null,
    /** What went wrong, for [UploadProblem.OTHER]. */
    val detail: String? = null,
)

/**
 * Sends new photos of this device to a player ([settings]). One way only:
 * nothing is ever changed or deleted, neither here nor there. The photos go
 * as they are, with their date and the place they were taken at; without the
 * place if Android does not give the app that ([PhonePhotos.open]).
 *
 * [PhotoUploadJob] runs it in the background, [now] at once.
 */
class PhotoUploads(
    private val ctx: Context,
    private val repo: PlayerRepository,
    private val scope: CoroutineScope,
    /** Which list of photos Android has: it changes when that is made anew. */
    private val list: () -> String = { MediaStore.getVersion(ctx) },
) {
    private val prefs = ctx.getSharedPreferences("photo_uploads", Context.MODE_PRIVATE)
    private val record = UploadRecord(ctx)

    private val _settings = MutableStateFlow(
        UploadSettings(
            on = prefs.getBoolean("on", false),
            server = prefs.getLong("server", 0),
            folders = prefs.getStringSet("folders", null)?.toSet(),
            since = if (prefs.contains("since")) prefs.getLong("since", 0) else null,
            wifiOnly = prefs.getBoolean("wifi_only", true),
        ),
    )
    val settings: StateFlow<UploadSettings> = _settings.asStateFlow()

    private val _state = MutableStateFlow(
        UploadState(
            last = prefs.getLong("last", 0),
            problem = prefs.getString("problem", null)?.let { p -> UploadProblem.entries.firstOrNull { it.name == p } },
            detail = prefs.getString("problem_detail", null),
        ),
    )
    val state: StateFlow<UploadState> = _state.asStateFlow()

    private val one = Mutex()

    /** Photos came while others were being uploaded: look again. */
    private var again = false

    /** At the app's start: see to it that the jobs are there. */
    fun start() {
        if (_settings.value.on) scope.launch(Dispatchers.Default) { PhotoUploadJob.schedule(ctx, _settings.value, anew = false) }
    }

    /** Change the settings; what is to be uploaded by them goes soon. */
    fun change(f: UploadSettings.() -> UploadSettings) {
        val s = _settings.value.f()
        _settings.value = s
        prefs.edit {
            putBoolean("on", s.on)
            putLong("server", s.server)
            if (s.folders == null) remove("folders") else putStringSet("folders", s.folders)
            if (s.since == null) remove("since") else putLong("since", s.since)
            putBoolean("wifi_only", s.wifiOnly)
        }
        PhotoUploadJob.schedule(ctx, s, anew = true)
        refresh()
    }

    /** New photos on this device (or changed ones). */
    fun photosCame() {
        if (_state.value.running) again = true else PhotoUploadJob.upload(ctx, _settings.value)
    }

    /** Upload while the app runs, on any network. */
    fun now() {
        scope.launch { run() }
    }

    /** Count what is uploaded and waiting. */
    fun refresh() {
        if (_state.value.running) return
        scope.launch {
            val server = server()
            val waiting = try {
                server?.takeIf { PhotoAccess.of(ctx) != PhotoAccess.NONE }?.let { waiting(it) }
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                null
            }
            val uploaded = server?.let { withContext(Dispatchers.IO) { record.count(it) } } ?: 0
            _state.update { if (it.running) it else it.copy(uploaded = uploaded, waiting = waiting?.size) }
        }
    }

    /** The folders of this device that have photos, for the settings; empty without the permission. */
    suspend fun folders(): List<PhoneFolder> = withContext(Dispatchers.IO) {
        try {
            phoneFolders(PhonePhotos.list(ctx))
        } catch (_: Exception) {
            emptyList()
        }
    }

    /**
     * Uploads what is waiting; whether it should be tried again later.
     * Cancelled, it stops where it is: what is done is done.
     */
    suspend fun run(): Boolean = one.withLock {
        if (!_settings.value.on) return@withLock false
        _state.update { it.copy(running = true) }
        var problem: UploadProblem?
        var detail: String? = null
        try {
            do {
                again = false
                problem = upload()
            } while (again && (problem == null || problem == UploadProblem.SOME_ACCESS))
        } catch (e: ApiException) {
            problem = when {
                e.code == "no_photo_uploads" || e.code == "no_photos" -> UploadProblem.OFF
                e.code == "disk_full" -> UploadProblem.DISK_FULL
                e.status == 401 -> UploadProblem.NOT_PAIRED
                else -> UploadProblem.OTHER
            }
            if (problem == UploadProblem.OTHER) detail = e.message
        } catch (_: IOException) {
            problem = UploadProblem.UNREACHABLE
        } catch (_: SecurityException) {
            problem = UploadProblem.NO_ACCESS
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            // Android's list of photos may fail in many ways; the app goes on.
            problem = UploadProblem.OTHER
            detail = e.toString()
        } finally {
            _state.update { it.copy(running = false) }
        }
        val last = if (problem == null || problem == UploadProblem.SOME_ACCESS) System.currentTimeMillis() / 1000 else _state.value.last
        _state.update { it.copy(last = last, problem = problem, detail = detail) }
        prefs.edit {
            putLong("last", last)
            putString("problem", problem?.name)
            putString("problem_detail", detail)
        }
        problem?.later == true
    }

    private fun server(): Long? = _settings.value.server.takeIf { it != 0L } ?: repo.server.value?.id

    private suspend fun waiting(server: Long): List<PhonePhoto> = withContext(Dispatchers.IO) {
        // With another list of photos in Android, the IDs mean other ones.
        val now = list()
        if (prefs.getString("media", null) != now) {
            record.clear()
            prefs.edit { putString("media", now) }
        }
        photosToUpload(PhonePhotos.list(ctx), _settings.value, record.done(server))
    }

    private suspend fun upload(): UploadProblem? {
        val access = PhotoAccess.of(ctx)
        if (access == PhotoAccess.NONE) return UploadProblem.NO_ACCESS
        if (LocalNetwork.missing(ctx)) return UploadProblem.LOCAL_NETWORK
        val settings = _settings.value
        val server = server() ?: return UploadProblem.NOT_PAIRED
        val api = repo.apiFor(server) ?: return UploadProblem.NOT_PAIRED
        val photos = waiting(server)
        val uploaded = withContext(Dispatchers.IO) { record.count(server) }
        _state.update { it.copy(uploaded = uploaded, waiting = photos.size) }
        // Before reading any: is the player there at all?
        if (photos.isNotEmpty()) api.photos()
        for (batch in batches(photos)) {
            if (_settings.value != settings) {
                // Others are to be uploaded now, or none.
                again = _settings.value.on
                break
            }
            send(api, server, batch)
        }
        return UploadProblem.SOME_ACCESS.takeIf { access == PhotoAccess.SOME }
    }

    private suspend fun send(api: ApiClient, server: Long, batch: List<PhonePhoto>) {
        // One that is gone meanwhile, or cannot be read now, is left for the next time.
        val read = batch.mapNotNull { p -> hash(p)?.let { p to it } }
        if (read.isEmpty()) return
        val wanted = api.wantedPhotos(read.map { (_, h) -> h.sha256 to h.bytes }.distinct())
        for ((p, h) in read) {
            val there = if (h.sha256 !in wanted) true else (put(api, p, h) ?: continue)
            withContext(Dispatchers.IO) { record.add(server, p, there) }
            _state.update { it.copy(uploaded = it.uploaded + if (there) 1 else 0, waiting = it.waiting?.let { n -> (n - 1).coerceAtLeast(0) }) }
        }
    }

    /** Sends [p]; false if the player will not have it as it is, null if it is to be tried another time. */
    private suspend fun put(api: ApiClient, p: PhonePhoto, h: Hash): Boolean? = try {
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

    private class Hash(val sha256: String, val bytes: Long)

    private suspend fun hash(p: PhonePhoto): Hash? = withContext(Dispatchers.IO) {
        try {
            PhonePhotos.open(ctx, p.id).use { s ->
                val digest = MessageDigest.getInstance("SHA-256")
                val buffer = ByteArray(1 shl 16)
                var bytes = 0L
                while (true) {
                    ensureActive()
                    val n = s.read(buffer)
                    if (n < 0) break
                    digest.update(buffer, 0, n)
                    bytes += n
                }
                if (bytes == 0L) null else Hash(digest.digest().joinToString("") { "%02x".format(it) }, bytes)
            }
        } catch (_: IOException) {
            null
        }
    }
}

/** The bytes of a file, read as they are sent. */
private class PhotoBody(private val bytes: Long, private val open: () -> InputStream) : RequestBody() {
    override fun contentType(): MediaType = "application/octet-stream".toMediaType()
    override fun contentLength(): Long = bytes
    override fun writeTo(sink: BufferedSink) {
        open().source().use { sink.writeAll(it) }
    }
}

/** [ms] (since 1970) as the player wants it: this device's clock, `2026-07-12T12:39:10`. */
internal fun takenText(ms: Long?, zone: ZoneId = ZoneId.systemDefault()): String? =
    ms?.let { DateTimeFormatter.ofPattern("yyyy-MM-dd'T'HH:mm:ss").format(Instant.ofEpochMilli(it).atZone(zone)) }
