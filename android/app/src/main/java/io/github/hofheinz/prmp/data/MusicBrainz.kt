package io.github.hofheinz.prmp.data

import android.util.LruCache
import io.github.hofheinz.prmp.R
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.intOrNull
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.longOrNull
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.OkHttpClient
import okhttp3.Request
import java.io.IOException
import java.util.concurrent.TimeUnit

/** MusicBrainz entity types the in-app browser shows. */
enum class MbKind(val path: String, val inc: String) {
    ARTIST("artist", "url-rels+tags+genres"),
    RELEASE_GROUP("release-group", "artist-credits+releases+url-rels+tags+genres"),
    RELEASE("release", "artist-credits+labels+recordings+release-groups+url-rels+tags+genres"),
    RECORDING("recording", "artist-credits+releases+isrcs+url-rels+work-rels+tags+genres"),
    WORK("work", "artist-rels+url-rels+tags"),
    ;

    fun webUrl(id: String) = "https://musicbrainz.org/$path/$id"

    companion object {
        fun of(path: String) = entries.firstOrNull { it.path == path }
    }
}

/** A labelled value; [label] is a string resource. */
data class MbFact(val label: Int, val value: String)

/** A link to another site; [type] the relation as MusicBrainz names it ("official homepage", ...). */
data class MbLink(val type: String, val url: String)

/** Another entity the page links to. */
data class MbEntry(val kind: MbKind, val id: String, val title: String, val subtitle: String = "")

/** A titled list of entries; [title] is a string resource, [arg] fills its placeholder. */
data class MbSection(val title: Int, val entries: List<MbEntry>, val arg: String? = null)

/** One entity, ready to show. */
data class MbPage(
    val kind: MbKind,
    val id: String,
    val title: String,
    val subtitle: String = "",
    val disambiguation: String = "",
    val facts: List<MbFact> = emptyList(),
    val tags: List<String> = emptyList(),
    val links: List<MbLink> = emptyList(),
    val sections: List<MbSection> = emptyList(),
)

/** Where fetched pages are kept for every device: the player's metadata folder. */
interface MbStore {
    /** The stored page (`{"entity":…, "groups":…}`), or null. */
    suspend fun load(kind: String, id: String): String?
    /** Keep a fetched page for every device; [MusicBrainz] ignores failures. */
    suspend fun save(kind: String, id: String, json: String)
}

/**
 * Reads musicbrainz.org's web service (ws/2, JSON) from the tablet (the
 * player itself stays offline), once per page: what was fetched goes to
 * the player ([store]) and is read from there afterwards. Requests are
 * spaced at least 1.1 s apart (MusicBrainz allows one per second).
 */
class MusicBrainz(
    private val userAgent: String,
    private val base: String = "https://musicbrainz.org/ws/2/",
    private val store: MbStore? = null,
) {
    private val http = OkHttpClient.Builder()
        .connectTimeout(15, TimeUnit.SECONDS)
        .callTimeout(30, TimeUnit.SECONDS)
        .build()
    private val json = Json { ignoreUnknownKeys = true }
    private val gate = Mutex()
    private var last = 0L
    private val cache = LruCache<String, MbPage>(64)

    suspend fun page(kind: MbKind, id: String): MbPage {
        val key = "${kind.path}/$id"
        cache.get(key)?.let { return it }
        val stored = runCatching { store?.load(kind.path, id) }.getOrNull()
            ?.let { runCatching { json.parseToJsonElement(it).jsonObject }.getOrNull() }
        val entity = stored?.get("entity") as? JsonObject
        if (stored != null && entity != null) {
            return MbParse.page(kind, id, entity, stored["groups"] as? JsonObject).also { cache.put(key, it) }
        }
        val obj = get(kind.path + "/" + id, mapOf("inc" to kind.inc))
        val groups = if (kind == MbKind.ARTIST) {
            get("release-group", mapOf("artist" to id, "limit" to "100"))
        } else {
            null
        }
        val saved = kotlinx.serialization.json.buildJsonObject {
            put("entity", obj)
            groups?.let { put("groups", it) }
        }
        runCatching { store?.save(kind.path, id, saved.toString()) }
        return MbParse.page(kind, id, obj, groups).also { cache.put(key, it) }
    }

    private suspend fun get(path: String, params: Map<String, String>): JsonObject = withContext(Dispatchers.IO) { fetch(path, params) }

    private suspend fun fetch(path: String, params: Map<String, String>): JsonObject {
        val url = (base + path).toHttpUrl().newBuilder().apply {
            params.forEach { (k, v) -> addQueryParameter(k, v) }
            addQueryParameter("fmt", "json")
        }.build()
        val req = Request.Builder().url(url).header("User-Agent", userAgent).header("Accept", "application/json").build()
        var attempt = 0
        while (true) {
            gate.withLock {
                val wait = last + 1100 - System.currentTimeMillis()
                if (wait > 0) delay(wait)
                last = System.currentTimeMillis()
            }
            http.newCall(req).execute().use { r ->
                when {
                    r.isSuccessful -> return json.parseToJsonElement(r.body.string()).jsonObject
                    r.code == 503 && attempt++ < 2 -> delay(2000)
                    r.code == 404 -> throw MbException(R.string.mb_not_found)
                    else -> throw IOException("musicbrainz.org: HTTP ${r.code}")
                }
            }
        }
    }
}

/** A failure with a user-visible explanation ([text] is a string resource). */
class MbException(val text: Int) : IOException()

/** Turns ws/2 JSON into [MbPage]s (separate for tests). */
object MbParse {
    private fun JsonElement?.str(): String? = (this as? JsonPrimitive)?.contentOrNull?.takeIf { it.isNotBlank() }
    private fun JsonObject.s(key: String): String? = this[key].str()
    private fun JsonObject.o(key: String): JsonObject? = this[key] as? JsonObject
    private fun JsonObject.a(key: String): List<JsonObject> = (this[key] as? JsonArray)?.mapNotNull { it as? JsonObject }.orEmpty()

    fun credit(o: JsonObject): String =
        o.a("artist-credit").joinToString("") {
            (it.s("name") ?: it.o("artist")?.s("name").orEmpty()) + (it["joinphrase"] as? JsonPrimitive)?.contentOrNull.orEmpty()
        }

    private fun creditEntries(o: JsonObject): List<MbEntry> = o.a("artist-credit").mapNotNull { c ->
        val a = c.o("artist") ?: return@mapNotNull null
        MbEntry(MbKind.ARTIST, a.s("id") ?: return@mapNotNull null, a.s("name").orEmpty(), a.s("disambiguation").orEmpty())
    }

    fun duration(ms: Long?): String? = ms?.let {
        val s = it / 1000
        if (s >= 3600) "%d:%02d:%02d".format(s / 3600, s / 60 % 60, s % 60) else "%d:%02d".format(s / 60, s % 60)
    }

    private fun tags(o: JsonObject): List<String> {
        val all = o.a("genres") + o.a("tags")
        return all.sortedByDescending { (it["count"] as? JsonPrimitive)?.intOrNull ?: 0 }
            .mapNotNull { it.s("name") }.distinct().take(12)
    }

    private fun links(o: JsonObject): List<MbLink> = o.a("relations")
        .filter { it.s("target-type") == "url" }
        .mapNotNull { r -> r.o("url")?.s("resource")?.let { MbLink(r.s("type").orEmpty(), it) } }
        .distinctBy { it.url }
        .sortedBy { linkOrder(it.type) }

    private fun linkOrder(type: String) = when (type) {
        "official homepage" -> 0
        "wikipedia" -> 1
        "wikidata" -> 2
        "discogs" -> 3
        "allmusic" -> 4
        "bandcamp" -> 5
        else -> 10
    }

    private fun year(d: String?) = d?.take(4)

    private fun releaseSubtitle(r: JsonObject) =
        listOfNotNull(r.s("date"), r.s("country"), r.s("status"), r.s("disambiguation")).joinToString(" · ")

    fun page(kind: MbKind, id: String, o: JsonObject, groups: JsonObject? = null): MbPage = when (kind) {
        MbKind.ARTIST -> artist(id, o, groups)
        MbKind.RELEASE_GROUP -> releaseGroup(id, o)
        MbKind.RELEASE -> release(id, o)
        MbKind.RECORDING -> recording(id, o)
        MbKind.WORK -> work(id, o)
    }

    private fun artist(id: String, o: JsonObject, groups: JsonObject?): MbPage {
        val life = o.o("life-span")
        val span = listOfNotNull(life?.s("begin"), life?.s("end")).joinToString(" – ")
            .let { if (life?.s("begin") != null && life.s("end") == null && life["ended"] != JsonPrimitive(true)) "$it –" else it }
        val facts = listOfNotNull(
            o.s("type")?.let { MbFact(R.string.mb_type, it) },
            span.takeIf { it.isNotEmpty() }?.let { MbFact(R.string.mb_active, it) },
            (o.o("area")?.s("name") ?: o.s("country"))?.let { MbFact(R.string.mb_area, it) },
            o.o("begin-area")?.s("name")?.let { MbFact(R.string.mb_begin_area, it) },
            o.s("gender")?.let { MbFact(R.string.mb_gender, it) },
        )
        val rgs = groups?.a("release-groups").orEmpty()
            .sortedWith(compareBy({ it.s("first-release-date") ?: "9999" }, { it.s("title") }))
        fun section(title: Int, pick: (JsonObject) -> Boolean) = rgs.filter(pick).map { g ->
            val secondary = (g["secondary-types"] as? JsonArray)?.mapNotNull { it.str() }.orEmpty()
            MbEntry(
                MbKind.RELEASE_GROUP,
                g.s("id").orEmpty(),
                g.s("title").orEmpty(),
                (listOfNotNull(year(g.s("first-release-date"))) + secondary).joinToString(" · "),
            )
        }.takeIf { it.isNotEmpty() }?.let { MbSection(title, it) }
        val studio = { g: JsonObject -> (g["secondary-types"] as? JsonArray).isNullOrEmpty() }
        return MbPage(
            MbKind.ARTIST, id, o.s("name").orEmpty(),
            subtitle = o.s("sort-name").takeIf { it != o.s("name") }.orEmpty(),
            disambiguation = o.s("disambiguation").orEmpty(),
            facts = facts,
            tags = tags(o),
            links = links(o),
            sections = listOfNotNull(
                section(R.string.mb_albums) { it.s("primary-type") == "Album" && studio(it) },
                section(R.string.mb_eps) { it.s("primary-type") == "EP" && studio(it) },
                section(R.string.mb_singles) { it.s("primary-type") == "Single" && studio(it) },
                section(R.string.mb_other_releases) {
                    !(studio(it) && it.s("primary-type") in setOf("Album", "EP", "Single"))
                },
            ),
        )
    }

    private fun releaseGroup(id: String, o: JsonObject): MbPage {
        val secondary = (o["secondary-types"] as? JsonArray)?.mapNotNull { it.str() }.orEmpty()
        val releases = o.a("releases").sortedBy { it.s("date") ?: "9999" }.map { r ->
            MbEntry(MbKind.RELEASE, r.s("id").orEmpty(), r.s("title").orEmpty(), releaseSubtitle(r))
        }
        return MbPage(
            MbKind.RELEASE_GROUP, id, o.s("title").orEmpty(),
            subtitle = credit(o),
            disambiguation = o.s("disambiguation").orEmpty(),
            facts = listOfNotNull(
                (listOfNotNull(o.s("primary-type")) + secondary).joinToString(" · ").takeIf { it.isNotEmpty() }?.let { MbFact(R.string.mb_type, it) },
                o.s("first-release-date")?.let { MbFact(R.string.mb_first_release, it) },
            ),
            tags = tags(o),
            links = links(o),
            sections = listOfNotNull(
                creditEntries(o).takeIf { it.isNotEmpty() }?.let { MbSection(R.string.mb_artists, it) },
                releases.takeIf { it.isNotEmpty() }?.let { MbSection(R.string.mb_releases, it) },
            ),
        )
    }

    private fun release(id: String, o: JsonObject): MbPage {
        val albumCredit = credit(o)
        val labels = o.a("label-info").mapNotNull { li ->
            listOfNotNull(li.o("label")?.s("name"), li.s("catalog-number")).joinToString(" ").takeIf { it.isNotEmpty() }
        }.distinct()
        val media = o.a("media")
        val tracklists = media.mapIndexed { i, m ->
            val entries = m.a("tracks").mapNotNull { t ->
                val rec = t.o("recording") ?: return@mapNotNull null
                val c = credit(t).ifEmpty { credit(rec) }
                MbEntry(
                    MbKind.RECORDING,
                    rec.s("id") ?: return@mapNotNull null,
                    "${t.s("number") ?: t["position"]?.str().orEmpty()}. ${t.s("title") ?: rec.s("title").orEmpty()}",
                    listOfNotNull(duration((t["length"] as? JsonPrimitive)?.longOrNull), c.takeIf { it.isNotEmpty() && it != albumCredit }).joinToString(" · "),
                )
            }
            val name = listOfNotNull(m.s("format"), m.s("title")).joinToString(" · ")
            MbSection(
                if (media.size > 1) R.string.mb_medium_n else R.string.mb_tracklist,
                entries,
                arg = if (media.size > 1) listOf("${i + 1}", name).filter { it.isNotEmpty() }.joinToString(" – ") else null,
            )
        }
        val group = o.o("release-group")?.let { g ->
            MbEntry(MbKind.RELEASE_GROUP, g.s("id").orEmpty(), g.s("title").orEmpty(), year(g.s("first-release-date")).orEmpty())
        }
        val formats = media.mapNotNull { it.s("format") }.groupingBy { it }.eachCount()
            .entries.joinToString(" + ") { (f, n) -> if (n > 1) "$n×$f" else f }
        return MbPage(
            MbKind.RELEASE, id, o.s("title").orEmpty(),
            subtitle = albumCredit,
            disambiguation = o.s("disambiguation").orEmpty(),
            facts = listOfNotNull(
                o.s("date")?.let { MbFact(R.string.mb_date, it) },
                o.s("country")?.let { MbFact(R.string.mb_country, it) },
                formats.takeIf { it.isNotEmpty() }?.let { MbFact(R.string.mb_format, it) },
                labels.takeIf { it.isNotEmpty() }?.let { MbFact(R.string.mb_label, it.joinToString(", ")) },
                o.s("status")?.let { MbFact(R.string.mb_status, it) },
                o.s("barcode")?.let { MbFact(R.string.mb_barcode, it) },
                o.s("packaging")?.let { MbFact(R.string.mb_packaging, it) },
            ),
            tags = tags(o),
            links = links(o),
            sections = listOfNotNull(
                creditEntries(o).takeIf { it.isNotEmpty() }?.let { MbSection(R.string.mb_artists, it) },
                group?.let { MbSection(R.string.mb_release_group, listOf(it)) },
            ) + tracklists.filter { it.entries.isNotEmpty() },
        )
    }

    private fun recording(id: String, o: JsonObject): MbPage {
        val isrcs = (o["isrcs"] as? JsonArray)?.mapNotNull { it.str() }.orEmpty()
        val works = o.a("relations").filter { it.s("target-type") == "work" }.mapNotNull { r ->
            val w = r.o("work") ?: return@mapNotNull null
            MbEntry(MbKind.WORK, w.s("id") ?: return@mapNotNull null, w.s("title").orEmpty(), r.s("type").orEmpty())
        }.distinctBy { it.id }
        val releases = o.a("releases").sortedBy { it.s("date") ?: "9999" }.map { r ->
            MbEntry(MbKind.RELEASE, r.s("id").orEmpty(), r.s("title").orEmpty(), releaseSubtitle(r))
        }.distinctBy { it.id }
        return MbPage(
            MbKind.RECORDING, id, o.s("title").orEmpty(),
            subtitle = credit(o),
            disambiguation = o.s("disambiguation").orEmpty(),
            facts = listOfNotNull(
                duration((o["length"] as? JsonPrimitive)?.longOrNull)?.let { MbFact(R.string.mb_length, it) },
                o.s("first-release-date")?.let { MbFact(R.string.mb_first_release, it) },
                isrcs.takeIf { it.isNotEmpty() }?.let { MbFact(R.string.mb_isrc, it.joinToString(", ")) },
            ),
            tags = tags(o),
            links = links(o),
            sections = listOfNotNull(
                creditEntries(o).takeIf { it.isNotEmpty() }?.let { MbSection(R.string.mb_artists, it) },
                works.takeIf { it.isNotEmpty() }?.let { MbSection(R.string.mb_works, it) },
                releases.takeIf { it.isNotEmpty() }?.let { MbSection(R.string.mb_appears_on, it) },
            ),
        )
    }

    private fun work(id: String, o: JsonObject): MbPage {
        val people = o.a("relations").filter { it.s("target-type") == "artist" }.mapNotNull { r ->
            val a = r.o("artist") ?: return@mapNotNull null
            MbEntry(MbKind.ARTIST, a.s("id") ?: return@mapNotNull null, a.s("name").orEmpty(), r.s("type").orEmpty())
        }
        val langs = (o["languages"] as? JsonArray)?.mapNotNull { it.str() }.orEmpty().ifEmpty { listOfNotNull(o.s("language")) }
        return MbPage(
            MbKind.WORK, id, o.s("title").orEmpty(),
            disambiguation = o.s("disambiguation").orEmpty(),
            facts = listOfNotNull(
                o.s("type")?.let { MbFact(R.string.mb_type, it) },
                langs.takeIf { it.isNotEmpty() }?.let { MbFact(R.string.mb_language, it.joinToString(", ")) },
            ),
            tags = tags(o),
            links = links(o),
            sections = listOfNotNull(people.takeIf { it.isNotEmpty() }?.let { MbSection(R.string.mb_people, it) }),
        )
    }
}
