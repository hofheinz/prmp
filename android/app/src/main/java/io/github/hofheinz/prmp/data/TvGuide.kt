package io.github.hofheinz.prmp.data

import io.github.hofheinz.prmp.api.Channel
import io.github.hofheinz.prmp.api.Programme
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.addJsonObject
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonArray
import kotlinx.serialization.json.putJsonObject
import okhttp3.OkHttpClient
import okhttp3.Request
import org.xmlpull.v1.XmlPullParser
import java.io.BufferedInputStream
import java.io.FilterInputStream
import java.io.IOException
import java.io.InputStream
import java.util.concurrent.TimeUnit
import java.util.zip.GZIPInputStream

/** A free guide for Swiss channels (XMLTV, updated nightly; github.com/mathewmeconry/TV7_EPG_Data). */
const val DEFAULT_GUIDE_URL = "https://raw.githubusercontent.com/mathewmeconry/TV7_EPG_Data/master/tv7_epg.xml.gz"

/** Kept from this long ago... */
private const val GUIDE_PAST_S = 3 * 3600L

/** ...to this far ahead. */
private const val GUIDE_AHEAD_S = 7 * 86400L

/** A guide older than this is fetched again when the TV list is opened. */
const val GUIDE_STALE_S = 20 * 3600L

/** Largest download (compressed) and XML read. */
private const val MAX_DOWNLOAD = 64L shl 20
private const val MAX_XML = 768L shl 20
private const val MAX_TEXT = 2000

/**
 * Pairs the player's channels with the channels of a guide: by the
 * playlist's tvg-id, else by name ("SRF 1 HD" is "SRF 1").
 */
class GuideMatcher(channels: List<Channel>) {
    private val byEpgId = HashMap<String, MutableList<Long>>()
    private val byKey = HashMap<String, MutableList<Long>>()

    init {
        for (c in channels) {
            c.epgId?.trim()?.takeIf { it.isNotEmpty() }?.let { byEpgId.getOrPut(it.lowercase()) { mutableListOf() } += c.id }
            for (k in setOfNotNull(key(c.name), c.epgId?.let(::key))) byKey.getOrPut(k) { mutableListOf() } += c.id
        }
    }

    /** The player's channels shown by guide channel [id] with display names [names]. */
    fun match(id: String, names: List<String>): List<Long> {
        byEpgId[id.trim().lowercase()]?.let { return it }
        val found = LinkedHashSet<Long>()
        for (k in (names + id).mapNotNull(::key)) byKey[k]?.let(found::addAll)
        return found.toList()
    }

    companion object {
        /** iptv-org style ids: "ProSieben.ch". */
        private val COUNTRY = Regex("\\.[a-z]{2}$")

        /** Lowercase letters and digits, without a trailing "hd"/"uhd"/"4k" and ".ch"-like suffixes. */
        fun key(name: String): String? {
            var k = name.lowercase().substringBefore('@').replace(COUNTRY, "").filter { it.isLetterOrDigit() }
            for (suffix in listOf("uhd", "hd", "4k")) if (k.length > suffix.length + 1 && k.endsWith(suffix)) k = k.dropLast(suffix.length)
            return k.ifEmpty { null }
        }
    }
}

/** Reads XMLTV, keeping the programmes of matched channels between [from] and [to] (unix seconds). */
object XmlTv {
    class Result(val programmes: Map<Long, List<Programme>>, val guideChannels: Int)

    fun read(p: XmlPullParser, matcher: GuideMatcher, from: Long, to: Long): Result {
        val matched = HashMap<String, List<Long>>()
        val out = HashMap<Long, MutableList<Programme>>()
        var guideChannels = 0
        var ev = p.eventType
        while (ev != XmlPullParser.END_DOCUMENT) {
            if (ev == XmlPullParser.START_TAG && p.depth == 2) {
                when (p.name) {
                    "channel" -> {
                        val id = p.getAttributeValue(null, "id").orEmpty()
                        val names = mutableListOf<String>()
                        children(p) { if (p.name == "display-name") names += text(p) else skip(p) }
                        if (id.isNotEmpty()) {
                            guideChannels++
                            matched[id] = matcher.match(id, names)
                        }
                    }
                    "programme" -> {
                        val ch = p.getAttributeValue(null, "channel").orEmpty()
                        val ids = matched.getOrPut(ch) { matcher.match(ch, emptyList()) }
                        val start = time(p.getAttributeValue(null, "start"))
                        val stop = time(p.getAttributeValue(null, "stop"))
                        if (ids.isEmpty() || start == null || start >= to || (stop ?: start) < from) {
                            skip(p)
                        } else {
                            programme(p, start, stop)?.let { pr -> for (id in ids) out.getOrPut(id) { mutableListOf() } += pr }
                        }
                    }
                    else -> skip(p)
                }
            }
            ev = p.next()
        }
        // A missing stop: until the next programme starts.
        val done = out.mapValues { (_, list) ->
            list.sortBy { it.start }
            list.mapIndexedNotNull { i, pr ->
                val stop = if (pr.stop > pr.start) pr.stop else list.getOrNull(i + 1)?.start ?: return@mapIndexedNotNull null
                if (stop < from) null else pr.copy(stop = stop)
            }.distinctBy { it.start }
        }
        return Result(done, guideChannels)
    }

    private fun programme(p: XmlPullParser, start: Long, stop: Long?): Programme? {
        var title: String? = null
        var subtitle: String? = null
        var desc: String? = null
        var category: String? = null
        var episode: String? = null
        var year: Int? = null
        children(p) {
            when (p.name) {
                "title" -> text(p).let { if (title == null) title = it }
                "sub-title" -> text(p).let { if (subtitle == null) subtitle = it }
                "desc" -> text(p).let { if (desc == null) desc = it }
                "category" -> text(p).let { if (category == null) category = it }
                "date" -> text(p).take(4).toIntOrNull()?.let { if (year == null) year = it }
                "episode-num" -> {
                    val system = p.getAttributeValue(null, "system")
                    val e = episodeNum(system, text(p))
                    if (e != null && (episode == null || system == "onscreen")) episode = e
                }
                else -> skip(p)
            }
        }
        val t = title?.let(::clip) ?: return null
        return Programme(start, stop ?: 0, t, subtitle?.let(::clip), desc?.let(::clip), category?.let(::clip), episode, year)
    }

    private fun clip(s: String): String? = s.trim().take(MAX_TEXT).ifEmpty { null }

    /** "1.4." (xmltv_ns, counting from 0) is "S2 E5"; onscreen numbers as they are. */
    fun episodeNum(system: String?, v: String): String? {
        val s = v.trim().ifEmpty { return null }
        if (system != "xmltv_ns") return s.take(40)
        val parts = s.split('.')
        fun num(i: Int) = parts.getOrNull(i)?.substringBefore('/')?.trim()?.toIntOrNull()?.plus(1)
        val season = num(0)
        val ep = num(1)
        return listOfNotNull(season?.let { "S$it" }, ep?.let { "E$it" }).joinToString(" ").ifEmpty { null }
    }

    /** "20261208203000 +0100" (or shorter, without zone: UTC) as unix seconds. */
    fun time(v: String?): Long? {
        val s = v?.trim() ?: return null
        val digits = s.takeWhile { it.isDigit() }
        if (digits.length < 8) return null
        fun f(a: Int, b: Int) = digits.substring(minOf(a, digits.length), minOf(b, digits.length)).toIntOrNull() ?: 0
        val y = f(0, 4)
        val mo = f(4, 6)
        val d = f(6, 8)
        if (mo !in 1..12 || d !in 1..31) return null
        val secs = days(y, mo, d) * 86400L + f(8, 10) * 3600L + f(10, 12) * 60L + f(12, 14)
        val zone = s.drop(digits.length).trim()
        val offset = Regex("^([+-])(\\d{2}):?(\\d{2})").find(zone)?.let { m ->
            val o = m.groupValues[2].toInt() * 3600L + m.groupValues[3].toInt() * 60L
            if (m.groupValues[1] == "-") -o else o
        } ?: 0L
        return secs - offset
    }

    /** Days since 1970-01-01 (proleptic Gregorian). */
    private fun days(y0: Int, m: Int, d: Int): Long {
        val y = if (m <= 2) y0 - 1 else y0
        val era = Math.floorDiv(y, 400)
        val yoe = y - era * 400
        val doy = (153 * (m + (if (m > 2) -3 else 9)) + 2) / 5 + d - 1
        val doe = yoe * 365 + yoe / 4 - yoe / 100 + doy
        return era * 146097L + doe - 719468L
    }

    /** Calls [each] at every child element's start tag; it must read or skip the element. */
    private inline fun children(p: XmlPullParser, each: () -> Unit) {
        val depth = p.depth
        while (true) {
            val ev = p.next()
            if (ev == XmlPullParser.END_DOCUMENT || (ev == XmlPullParser.END_TAG && p.depth == depth)) return
            if (ev == XmlPullParser.START_TAG) each()
        }
    }

    private fun text(p: XmlPullParser): String {
        val sb = StringBuilder()
        val depth = p.depth
        while (true) {
            val ev = p.next()
            if (ev == XmlPullParser.END_DOCUMENT || (ev == XmlPullParser.END_TAG && p.depth == depth)) break
            if (ev == XmlPullParser.TEXT && sb.length < MAX_TEXT * 2) sb.append(p.text)
        }
        return sb.toString().trim()
    }

    private fun skip(p: XmlPullParser) {
        val depth = p.depth
        while (true) {
            val ev = p.next()
            if (ev == XmlPullParser.END_DOCUMENT || (ev == XmlPullParser.END_TAG && p.depth == depth)) return
        }
    }

    /** The upload for `PUT /tv/guide`. */
    fun upload(source: String, programmes: Map<Long, List<Programme>>): ByteArray = buildJsonObject {
        put("source", source)
        putJsonObject("channels") {
            for ((id, list) in programmes) putJsonArray(id.toString()) {
                for (pr in list) addJsonObject {
                    put("start", pr.start)
                    put("stop", pr.stop)
                    put("title", pr.title)
                    pr.subtitle?.let { put("subtitle", it) }
                    pr.desc?.let { put("desc", it) }
                    pr.category?.let { put("category", it) }
                    pr.episode?.let { put("episode", it) }
                    pr.year?.let { put("year", it) }
                }
            }
        }
    }.toString().toByteArray()
}

/** Fails once more than [max] bytes were read. */
private class Limited(input: InputStream, private val max: Long) : FilterInputStream(input) {
    private var count = 0L
    private fun add(n: Int): Int {
        if (n > 0) count += n
        if (count > max) throw IOException("guide too large")
        return n
    }
    override fun read(): Int = super.read().also { if (it >= 0) add(1) }
    override fun read(b: ByteArray, off: Int, len: Int): Int = add(super.read(b, off, len))
}

/** Plain or gzip-compressed. */
internal fun unpack(input: InputStream): InputStream {
    val b = BufferedInputStream(input, 64 * 1024)
    b.mark(2)
    val gz = b.read() == 0x1f && b.read() == 0x8b
    b.reset()
    return if (gz) GZIPInputStream(b, 64 * 1024) else b
}

data class GuideUpdate(
    val running: Boolean = false,
    val error: String? = null,
    /** Last result here: programmes for so many of the player's channels. */
    val channels: Int? = null,
    val programmes: Int? = null,
)

/**
 * Fetches the guide on this device (the player stays offline), keeps the
 * player's channels and the coming week, and sends that to the player.
 */
class TvGuideUpdater(
    private val repository: PlayerRepository,
    private val settings: UiSettings,
    private val scope: CoroutineScope,
    private val newParser: () -> XmlPullParser,
) {
    private val _state = MutableStateFlow(GuideUpdate())
    val state: StateFlow<GuideUpdate> = _state.asStateFlow()
    private val lock = Mutex()
    private var lastTry = 0L

    /** Update when switched on and the player's guide is older than [GUIDE_STALE_S] (at most hourly). */
    fun updateIfStale(fetched: Long) {
        val now = System.currentTimeMillis() / 1000
        if (!settings.state.value.tvGuide || now - fetched < GUIDE_STALE_S || now - lastTry < 3600) return
        update()
    }

    fun update() {
        if (lock.isLocked) return
        lastTry = System.currentTimeMillis() / 1000
        scope.launch {
            lock.withLock {
                _state.update { it.copy(running = true, error = null) }
                try {
                    val stats = run()
                    _state.value = GuideUpdate(channels = stats.channels, programmes = stats.programmes)
                } catch (e: Exception) {
                    if (e is kotlinx.coroutines.CancellationException) throw e
                    _state.value = GuideUpdate(error = e.message ?: e.toString())
                }
            }
        }
    }

    private suspend fun run(): io.github.hofheinz.prmp.api.GuideStats {
        val api = repository.api ?: throw IOException("not paired")
        val channels = api.channels().channels
        if (channels.isEmpty()) throw IOException("no channels")
        val url = settings.state.value.tvGuideUrl.trim().ifEmpty { DEFAULT_GUIDE_URL }
        val body = withContext(Dispatchers.IO) {
            val now = System.currentTimeMillis() / 1000
            val http = OkHttpClient.Builder().connectTimeout(20, TimeUnit.SECONDS).readTimeout(60, TimeUnit.SECONDS)
                .callTimeout(5, TimeUnit.MINUTES).build()
            val result = http.newCall(Request.Builder().url(url).build()).execute().use { r ->
                if (!r.isSuccessful) throw IOException("HTTP ${r.code}")
                if (r.body.contentLength() > MAX_DOWNLOAD) throw IOException("guide too large")
                Limited(unpack(Limited(r.body.byteStream(), MAX_DOWNLOAD)), MAX_XML).use { xml ->
                    val p = newParser()
                    p.setInput(xml, null)
                    XmlTv.read(p, GuideMatcher(channels), now - GUIDE_PAST_S, now + GUIDE_AHEAD_S)
                }
            }
            if (result.guideChannels == 0 && result.programmes.isEmpty()) throw IOException("not an XMLTV guide")
            if (result.programmes.isEmpty()) throw IOException("no matching channels")
            XmlTv.upload(url, result.programmes)
        }
        return api.putGuide(body)
    }
}
