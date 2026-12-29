package io.github.hofheinz.prmp.data

import android.content.Context
import android.util.Log
import androidx.annotation.StringRes
import androidx.core.content.edit
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.API_VERSION
import io.github.hofheinz.prmp.api.ApiClient
import io.github.hofheinz.prmp.api.ApiException
import java.io.IOException
import java.time.LocalDate
import java.time.ZoneId
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** From when on photos are sent to a computer. */
enum class HandoverSince {
    TODAY,
    WEEK,
    MONTH,

    /** From the day on that is set for uploading to the player. */
    UPLOAD,
    EVER,
    ;

    /** In Unix seconds; [upload]: the day set for uploading (null: none). */
    fun seconds(upload: Long?, today: LocalDate = LocalDate.now(), zone: ZoneId = ZoneId.systemDefault()): Long {
        fun ago(days: Long) = today.minusDays(days).atStartOfDay(zone).toEpochSecond()
        return when (this) {
            TODAY -> ago(0)
            WEEK -> ago(6)
            MONTH -> ago(29)
            UPLOAD -> upload ?: MONTH.seconds(null, today, zone)
            EVER -> 0
        }
    }
}

/** Why photos do not get to a computer; [again]: worth another try with the same code. */
enum class HandoverProblem(@param:StringRes val text: Int, val again: Boolean = false) {
    NO_ANSWER(R.string.send_problem_no_answer, again = true),
    NOT_NEAR(R.string.send_problem_not_near),
    OLD_CODE(R.string.send_problem_old_code),
    OTHER_VERSION(R.string.send_problem_version),
    NO_ACCESS(R.string.upload_problem_access),
    DISK_FULL(R.string.send_problem_disk_full, again = true),
    OTHER(R.string.send_problem_other, again = true),
}

/**
 * How sending photos to the computer of [link] goes: first the app looks for
 * it, then it compares ([compared] of [photos] so far); then [missing] photos
 * wait for the user's word, are sent ([sent], but for [refused] ones that
 * cannot be read), and it is done.
 */
data class HandoverState(
    val link: ComputerLink,
    val step: Step = Step.CONNECTING,
    val photos: Int = 0,
    val compared: Int = 0,
    val missing: Int = 0,
    val sent: Int = 0,
    val refused: Int = 0,
    /** It does not answer at the moment; the app tries again. */
    val waiting: Boolean = false,
    /** Why it goes no further. */
    val problem: HandoverProblem? = null,
    /** What went wrong, for [HandoverProblem.OTHER]. */
    val detail: String? = null,
) {
    enum class Step { CONNECTING, COMPARING, READY, SENDING, DONE }

    /** Something is under way. */
    val busy: Boolean get() = problem == null && step != Step.READY && step != Step.DONE
}

/**
 * Sends photos of this device straight to the photo library on a computer in
 * the same network, without the player: to prmp Photos, which shows a QR code
 * for it ([ComputerLink]). Which folders they are from is set where uploading
 * to the player is ([uploads]), from when on here ([since]).
 *
 * The computer is told every few seconds how it goes, and shows it, too.
 */
class PhotoHandover(
    private val ctx: Context,
    private val scope: CoroutineScope,
    private val sender: PhotoSender,
    private val uploads: PhotoUploads,
    /** The way to an address of the code, null if that is not nearby. */
    private val way: (String) -> LocalNetwork.Way? = { LocalNetwork.way(ctx, it) },
) {
    private val prefs = ctx.getSharedPreferences("photo_uploads", Context.MODE_PRIVATE)

    private val _since = MutableStateFlow(
        HandoverSince.entries.firstOrNull { it.name == prefs.getString("handover_since", null) } ?: HandoverSince.UPLOAD,
    )
    val since: StateFlow<HandoverSince> = _since.asStateFlow()

    private val _state = MutableStateFlow<HandoverState?>(null)
    /** Null: no code was read yet. */
    val state: StateFlow<HandoverState?> = _state.asStateFlow()

    /** What is being done, and telling the computer about it. */
    private var work: Job? = null
    private var telling: Job? = null
    private var api: ApiClient? = null
    private var missing: List<PhonePhoto> = emptyList()

    /** Look for the computer of [link] and compare; [send]: without waiting for the user's word after that. */
    fun open(link: ComputerLink, send: Boolean = false) {
        close()
        _state.value = HandoverState(link)
        begin {
            val found = reach(link)
            api = found
            tell(found)
            compare(found)
            if (send && missing.isNotEmpty()) transfer(found)
        }
    }

    /** Other photos are wanted: compare those. */
    fun choose(s: HandoverSince = _since.value) {
        _since.value = s
        prefs.edit { putString("handover_since", s.name) }
        val api = api ?: return
        if (_state.value?.step == HandoverState.Step.SENDING) return
        begin { compare(api) }
    }

    /** Send those that are missing on the computer. */
    fun send() {
        val api = api ?: return
        begin { transfer(api) }
    }

    /** After a problem: go on where it was, with the code read before. */
    fun again() {
        val s = _state.value ?: return
        open(s.link, send = s.step == HandoverState.Step.SENDING)
    }

    /** No more of it. What was sent stays there. */
    fun close() {
        work?.cancel()
        telling?.cancel()
        api = null
        missing = emptyList()
        _state.value = null
    }

    private fun update(f: HandoverState.() -> HandoverState) = _state.update { it?.f() }

    /** Do [what] in place of what was being done. */
    private fun begin(what: suspend () -> Unit) {
        work?.cancel()
        update { copy(problem = null, detail = null, waiting = false) }
        work = scope.launch {
            fun problem(p: HandoverProblem, detail: String? = null) = update { copy(problem = p, detail = detail, waiting = false) }
            try {
                what()
            } catch (e: CancellationException) {
                throw e
            } catch (e: ApiException) {
                when {
                    e.status == 401 -> problem(HandoverProblem.OLD_CODE)
                    e.code == "disk_full" -> problem(HandoverProblem.DISK_FULL)
                    e.code == "old_app" || e.code == "no_route" -> problem(HandoverProblem.OTHER_VERSION)
                    else -> problem(HandoverProblem.OTHER, e.message)
                }
            } catch (e: NotNear) {
                problem(HandoverProblem.NOT_NEAR)
            } catch (e: IOException) {
                Log.i("prmp", "the computer does not answer", e)
                problem(HandoverProblem.NO_ANSWER, LocalNetwork.describe(e))
            } catch (_: SecurityException) {
                problem(HandoverProblem.NO_ACCESS)
            } catch (e: Exception) {
                // Android's list of photos may fail in many ways; the app goes on.
                problem(HandoverProblem.OTHER, e.toString())
            }
        }
    }

    private class NotNear : IOException("no address nearby")

    /** The computer, at that of its addresses that answers first. */
    private suspend fun reach(link: ComputerLink): ApiClient = coroutineScope {
        val ways = withContext(Dispatchers.IO) { link.hosts.mapNotNull { h -> way(h)?.let { h to it } } }
        if (ways.isEmpty()) throw NotNear()
        val answers = Channel<Result<ApiClient>>(ways.size)
        val tries = ways.map { (host, w) ->
            launch {
                val api = ApiClient(ServerConfig(host, link.port, link.fingerprint, Token(link.key), deviceId = 0, role = "control"), w.sockets)
                val answer = try {
                    val server = api.status().server
                    if (server != null && server.apiVersion != API_VERSION) throw ApiException(410, "old_app", "version ${server.version}")
                    Result.success(api)
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    Result.failure(e)
                }
                answers.send(answer)
            }
        }
        var why: Throwable? = null
        repeat(tries.size) {
            val a = answers.receive()
            a.getOrNull()?.let { api ->
                tries.forEach(Job::cancel)
                return@coroutineScope api
            }
            // What the computer itself says is more to the point than silence.
            val e = a.exceptionOrNull()
            if (why == null || e is ApiException) why = e
        }
        throw why!!
    }

    /** Somebody looks at it, or not any more. */
    private val shown = MutableStateFlow(false)
    fun shown(yes: Boolean) {
        shown.value = yes
    }

    /** Tells the computer how it goes, now and every few seconds. */
    private fun tell(api: ApiClient) {
        telling?.cancel()
        telling = scope.launch {
            while (true) {
                try {
                    report(api)
                } catch (e: CancellationException) {
                    throw e
                } catch (_: Exception) {
                    // Sending finds out, too, and says so.
                }
                delay(5000)
                // At rest, only while the user looks.
                if (_state.value?.busy != true) shown.first { it }
            }
        }
    }

    private suspend fun report(api: ApiClient) {
        val s = _state.value ?: return
        when (s.step) {
            HandoverState.Step.SENDING -> api.reportPhone(deviceName(ctx), s.missing, s.missing - s.sent - s.refused)
            HandoverState.Step.DONE -> api.reportPhone(deviceName(ctx), s.sent, 0)
            else -> api.reportPhone(deviceName(ctx), null, 0)
        }
    }

    /** What the computer lacks of the photos that are to go there. */
    private suspend fun compare(api: ApiClient) {
        missing = emptyList()
        update { HandoverState(link, HandoverState.Step.COMPARING) }
        // (Android may answer with an empty list instead.)
        if (PhotoAccess.of(ctx) == PhotoAccess.NONE) throw SecurityException("no access to the photos")
        val which = uploads.settings.value.copy(since = _since.value.seconds(uploads.settings.value.since))
        val photos = withContext(Dispatchers.IO) { photosToUpload(sender.photos(), which, emptyMap()) }
        update { copy(photos = photos.size) }
        val lacks = ArrayList<PhonePhoto>()
        for (some in photos.chunked(PHOTOS_AT_ONCE)) {
            val there = patiently { sender.known(api, some) }
            some.filterTo(lacks) { it.id !in there }
            update { copy(compared = compared + some.size, missing = lacks.size) }
        }
        missing = lacks
        update { copy(step = if (lacks.isEmpty()) HandoverState.Step.DONE else HandoverState.Step.READY) }
        tell(api)
    }

    /** Sends the [missing] ones, latest first. */
    private suspend fun transfer(api: ApiClient) {
        update { copy(step = HandoverState.Step.SENDING, missing = this@PhotoHandover.missing.size, sent = 0, refused = 0) }
        tell(api)
        for (p in missing) {
            val there = patiently { sender.send(api, p) } == true
            update { if (there) copy(sent = sent + 1) else copy(refused = refused + 1) }
        }
        missing = emptyList()
        update { copy(step = HandoverState.Step.DONE) }
        tell(api)
    }

    /** [ask], again for half a minute while the computer does not answer: Wi-Fi drops out now and then. */
    private suspend fun <T> patiently(ask: suspend () -> T): T {
        for (seconds in listOf(1, 2, 4, 8, 15)) {
            try {
                return ask().also { if (_state.value?.waiting == true) update { copy(waiting = false) } }
            } catch (e: ApiException) {
                throw e
            } catch (_: IOException) {
                update { copy(waiting = true) }
                delay(seconds * 1000L)
            }
        }
        return ask().also { update { copy(waiting = false) } }
    }
}
