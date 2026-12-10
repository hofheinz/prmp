package io.github.hofheinz.prmp.data

import io.github.hofheinz.prmp.api.EpisodeInfo
import io.github.hofheinz.prmp.api.VideoDetails
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.intOrNull
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.OkHttpClient
import okhttp3.Request
import java.io.IOException
import java.util.concurrent.TimeUnit

/** A poster image as downloaded (JPEG or PNG). */
class PosterImage(val bytes: ByteArray, val mime: String)

/**
 * Looks a film up by its IMDb ID in Wikidata (property P345) and reads the
 * Wikipedia summary in the user's language; the English Wikipedia article's
 * infobox image usually is the poster. Runs on the phone or tablet only when
 * asked; the player stays offline and just stores the result.
 */
class MovieLookup(private val userAgent: String) {
    private val http = OkHttpClient.Builder()
        .connectTimeout(15, TimeUnit.SECONDS)
        .callTimeout(40, TimeUnit.SECONDS)
        .build()
    private val json = Json { ignoreUnknownKeys = true }

    class NotFound(imdb: String) : IOException("$imdb is not in Wikidata")

    /** A film or series found by title: shown for the user to pick. */
    data class Hit(val qid: String, val imdb: String, val label: String, val description: String?, val year: Int?)

    /**
     * Films and series in Wikidata matching [query] (a title, perhaps with a
     * year), best first; only items with an IMDb ID, which the details are
     * then looked up by.
     */
    suspend fun search(query: String, lang: String): List<Hit> = withContext(Dispatchers.IO) {
        val q = query.replace(Regex("[\"\\\\]"), " ").trim()
        if (q.isEmpty()) return@withContext emptyList()
        fun find(text: String) = WikidataParse.searchHits(
            getJson(WIKIDATA, "action" to "query", "list" to "search", "srsearch" to "$text haswbstatement:P345", "srlimit" to "12"),
        )
        // A year helps only if Wikidata's texts mention it: else search without it.
        val withoutYear = q.replace(Regex("\\s*\\(?(19|20)\\d\\d\\)?$"), "")
        val ids = find(q).ifEmpty { if (withoutYear != q && withoutYear.isNotBlank()) find(withoutYear) else emptyList() }
        if (ids.isEmpty()) return@withContext emptyList()
        val langs = listOf(lang, "en").distinct()
        val entities = getJson(
            WIKIDATA, "action" to "wbgetentities", "ids" to ids.joinToString("|"),
            "props" to "labels|descriptions|claims", "languages" to langs.joinToString("|"),
        )
        WikidataParse.hits(entities, ids, langs)
    }

    /** Details in [lang] (falling back to English), and the poster if there is one. */
    suspend fun lookup(imdb: String, lang: String): Pair<VideoDetails, PosterImage?> = withContext(Dispatchers.IO) {
        val search = getJson(WIKIDATA, "action" to "query", "list" to "search", "srsearch" to "haswbstatement:P345=$imdb", "srlimit" to "1")
        val qid = WikidataParse.searchHit(search) ?: throw NotFound(imdb)
        val langs = listOf(lang, "en").distinct()
        val entity = getJson(
            WIKIDATA, "action" to "wbgetentities", "ids" to qid,
            "props" to "labels|descriptions|claims|sitelinks", "languages" to langs.joinToString("|"),
        )["entities"]!!.jsonObject[qid]!!.jsonObject
        val refs = WikidataParse.references(entity)
        val labels = if (refs.isEmpty()) emptyMap() else WikidataParse.labels(
            getJson(WIKIDATA, "action" to "wbgetentities", "ids" to refs.take(50).joinToString("|"), "props" to "labels", "languages" to langs.joinToString("|")),
            langs,
        )
        var details = WikidataParse.details(qid, entity, labels, langs).copy(imdb = imdb)
        // Wikipedia: the summary in the first language with an article.
        val sitelinks = entity["sitelinks"] as? JsonObject
        val article = langs.firstNotNullOfOrNull { l -> WikidataParse.sitelink(sitelinks, l)?.let { l to it } }
        var enSummary: JsonObject? = null
        if (article != null) {
            val s = summary(article.first, article.second)
            if (s != null) {
                details = details.copy(
                    summary = s["extract"]?.jsonPrimitive?.contentOrNull,
                    wikipediaUrl = (s["content_urls"] as? JsonObject)?.get("desktop")?.jsonObject?.get("page")?.jsonPrimitive?.contentOrNull,
                    language = article.first,
                )
                if (article.first == "en") enSummary = s
            }
        }
        if (enSummary == null) enSummary = WikidataParse.sitelink(sitelinks, "en")?.let { summary("en", it) }
        val poster = enSummary?.let(WikidataParse::posterUrl)?.let { runCatching { download(it) }.getOrNull() }
        details to poster
    }

    /**
     * The episodes of a series from TVmaze (free, no account), by IMDb ID,
     * for [seasons] (all if empty). Texts are in English.
     */
    suspend fun episodes(imdb: String, seasons: Set<Int>): TvMazeShow = withContext(Dispatchers.IO) {
        val show = get("$TVMAZE/lookup/shows".toHttpUrl().newBuilder().addQueryParameter("imdb", imdb).build())
            ?: throw NotFound(imdb)
        val id = TvMazeParse.showId(json.parseToJsonElement(show).jsonObject) ?: throw NotFound(imdb)
        val list = get("$TVMAZE/shows/$id/episodes".toHttpUrl()) ?: return@withContext TvMazeShow(id, emptyList())
        TvMazeShow(id, TvMazeParse.episodes(json.parseToJsonElement(list).jsonArray).filter { seasons.isEmpty() || it.season in seasons })
    }

    /** The body, or null for 404. */
    private fun get(url: okhttp3.HttpUrl): String? {
        val req = Request.Builder().url(url).header("User-Agent", userAgent).build()
        return http.newCall(req).execute().use { r ->
            when {
                r.code == 404 -> null
                !r.isSuccessful -> throw IOException("${url.host}: HTTP ${r.code}")
                else -> r.body.string()
            }
        }
    }

    private fun summary(lang: String, title: String): JsonObject? {
        val url = "https://$lang.wikipedia.org/api/rest_v1/page/summary/".toHttpUrl().newBuilder().addPathSegment(title).build()
        val req = Request.Builder().url(url).header("User-Agent", userAgent).build()
        return http.newCall(req).execute().use { r -> if (r.isSuccessful) json.parseToJsonElement(r.body.string()).jsonObject else null }
    }

    private fun download(url: String): PosterImage? {
        val req = Request.Builder().url(url).header("User-Agent", userAgent).build()
        return http.newCall(req).execute().use { r ->
            if (!r.isSuccessful) return null
            val bytes = r.body.bytes()
            when {
                bytes.size > 8 shl 20 -> null
                bytes.size > 2 && bytes[0] == 0xff.toByte() && bytes[1] == 0xd8.toByte() -> PosterImage(bytes, "image/jpeg")
                bytes.size > 4 && bytes[0] == 0x89.toByte() && bytes[1] == 'P'.code.toByte() -> PosterImage(bytes, "image/png")
                else -> null
            }
        }
    }

    private fun getJson(base: String, vararg params: Pair<String, String>): JsonObject {
        val url = base.toHttpUrl().newBuilder().apply {
            params.forEach { (k, v) -> addQueryParameter(k, v) }
            addQueryParameter("format", "json")
        }.build()
        val req = Request.Builder().url(url).header("User-Agent", userAgent).build()
        return http.newCall(req).execute().use { r ->
            if (!r.isSuccessful) throw IOException("${url.host}: HTTP ${r.code}")
            json.parseToJsonElement(r.body.string()).jsonObject
        }
    }

    companion object {
        const val WIKIDATA = "https://www.wikidata.org/w/api.php"
        const val TVMAZE = "https://api.tvmaze.com"
    }
}

/** A series at TVmaze: its id and the episodes asked for. */
data class TvMazeShow(val id: Long, val episodes: List<EpisodeInfo>)

/** Reading TVmaze answers (pure, for tests). */
object TvMazeParse {
    fun showId(o: JsonObject): Long? = o["id"]?.jsonPrimitive?.contentOrNull?.toLongOrNull()

    fun episodes(a: JsonArray): List<EpisodeInfo> = a.mapNotNull { e ->
        val o = e as? JsonObject ?: return@mapNotNull null
        fun str(k: String) = (o[k] as? kotlinx.serialization.json.JsonPrimitive)?.contentOrNull?.takeIf { it.isNotBlank() }
        val season = str("season")?.toIntOrNull() ?: return@mapNotNull null
        val number = str("number")?.toIntOrNull() ?: return@mapNotNull null
        EpisodeInfo(
            season = season,
            number = number,
            name = str("name"),
            summary = str("summary")?.let(::plainText)?.takeIf { it.isNotEmpty() }?.take(2000),
            airdate = str("airdate"),
            runtimeMin = str("runtime")?.toIntOrNull(),
        )
    }

    /** TVmaze summaries are HTML (`<p>…</p>`): plain text, paragraphs kept. */
    fun plainText(html: String): String = html
        .replace(Regex("(?i)</p>\\s*<p>|<br\\s*/?>"), "\n")
        .replace(Regex("<[^>]*>"), "")
        .replace("&nbsp;", " ").replace("&quot;", "\"").replace("&#39;", "'").replace("&apos;", "'")
        .replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
        .lines().joinToString("\n") { it.trim() }.trim()
}

/** Reading Wikidata and Wikipedia answers (pure, for tests). */
object WikidataParse {
    private const val DIRECTOR = "P57"
    private const val CAST = "P161"
    private const val GENRE = "P136"
    private const val COUNTRY = "P495"
    private const val DURATION = "P2047"
    private const val PUBLISHED = "P577"
    private const val IMDB = "P345"
    private const val MAX_CAST = 12

    fun searchHit(o: JsonObject): String? = searchHits(o).firstOrNull()

    fun searchHits(o: JsonObject): List<String> =
        ((o["query"] as? JsonObject)?.get("search") as? JsonArray).orEmpty()
            .mapNotNull { (it as? JsonObject)?.get("title")?.jsonPrimitive?.contentOrNull?.takeIf { t -> t.startsWith("Q") } }

    /** Search hits in the search's order, each with its IMDb ID (title IDs only) and year. */
    fun hits(entities: JsonObject, order: List<String>, langs: List<String>): List<MovieLookup.Hit> {
        val all = entities["entities"] as? JsonObject ?: return emptyList()
        return order.mapNotNull { qid ->
            val e = all[qid] as? JsonObject ?: return@mapNotNull null
            val imdb = claims(e, IMDB).firstNotNullOfOrNull { value(it)?.jsonPrimitive?.contentOrNull?.takeIf { v -> v.startsWith("tt") } }
                ?: return@mapNotNull null
            val label = label(e, "labels", langs) ?: return@mapNotNull null
            val year = claims(e, PUBLISHED).mapNotNull { c ->
                ((value(c) as? JsonObject)?.get("time")?.jsonPrimitive?.contentOrNull)?.trimStart('+')?.take(4)?.toIntOrNull()
            }.minOrNull()
            MovieLookup.Hit(qid, imdb, label, label(e, "descriptions", langs), year)
        }
    }

    private fun claims(entity: JsonObject, prop: String): JsonArray =
        (entity["claims"] as? JsonObject)?.get(prop) as? JsonArray ?: JsonArray(emptyList())

    private fun value(claim: JsonElement): JsonElement? =
        (claim as? JsonObject)?.get("mainsnak")?.jsonObject?.get("datavalue")?.jsonObject?.get("value")

    private fun itemIds(entity: JsonObject, prop: String, max: Int): List<String> =
        claims(entity, prop).mapNotNull { (value(it) as? JsonObject)?.get("id")?.jsonPrimitive?.contentOrNull }.distinct().take(max)

    /** Entities whose names we need: directors, cast, genres, countries. */
    fun references(entity: JsonObject): List<String> =
        (itemIds(entity, DIRECTOR, 5) + itemIds(entity, CAST, MAX_CAST) + itemIds(entity, GENRE, 5) + itemIds(entity, COUNTRY, 3)).distinct()

    fun label(entity: JsonObject, field: String, langs: List<String>): String? {
        val m = entity[field] as? JsonObject ?: return null
        return langs.firstNotNullOfOrNull { (m[it] as? JsonObject)?.get("value")?.jsonPrimitive?.contentOrNull }
    }

    fun labels(o: JsonObject, langs: List<String>): Map<String, String> =
        (o["entities"] as? JsonObject).orEmpty().mapNotNull { (id, e) -> label(e.jsonObject, "labels", langs)?.let { id to it } }.toMap()

    fun sitelink(sitelinks: JsonObject?, lang: String): String? =
        (sitelinks?.get("${lang}wiki") as? JsonObject)?.get("title")?.jsonPrimitive?.contentOrNull

    fun details(qid: String, entity: JsonObject, labels: Map<String, String>, langs: List<String>): VideoDetails {
        fun names(prop: String, max: Int) = itemIds(entity, prop, max).mapNotNull(labels::get)
        // Running time: an amount in minutes (Q7727), seconds (Q11574) or hours (Q25235).
        val minutes = claims(entity, DURATION).firstNotNullOfOrNull { c ->
            val v = value(c) as? JsonObject ?: return@firstNotNullOfOrNull null
            val amount = v["amount"]?.jsonPrimitive?.contentOrNull?.toDoubleOrNull() ?: return@firstNotNullOfOrNull null
            when (v["unit"]?.jsonPrimitive?.contentOrNull?.substringAfterLast('/')) {
                "Q7727" -> amount
                "Q11574" -> amount / 60
                "Q25235" -> amount * 60
                else -> null
            }
        }?.let { Math.round(it).toInt() }
        // The earliest publication date, as precise as stated.
        val date = claims(entity, PUBLISHED).mapNotNull { c ->
            val v = value(c) as? JsonObject ?: return@mapNotNull null
            val t = v["time"]?.jsonPrimitive?.contentOrNull?.trimStart('+') ?: return@mapNotNull null
            when (v["precision"]?.jsonPrimitive?.intOrNull ?: 11) {
                in 11..14 -> t.take(10)
                10 -> t.take(7)
                else -> t.take(4)
            }
        }.minOrNull()
        return VideoDetails(
            wikidata = qid,
            language = langs.first(),
            label = label(entity, "labels", langs),
            description = label(entity, "descriptions", langs),
            directors = names(DIRECTOR, 5),
            cast = names(CAST, MAX_CAST),
            genres = names(GENRE, 5),
            countries = names(COUNTRY, 3),
            durationMin = minutes,
            releaseDate = date,
        )
    }

    /** The article's lead image (the poster on English Wikipedia), not too large, never SVG. */
    fun posterUrl(summary: JsonObject): String? {
        fun img(k: String) = summary[k] as? JsonObject
        val original = img("originalimage")
        val thumb = img("thumbnail")
        val pick = original?.takeIf { (it["width"]?.jsonPrimitive?.intOrNull ?: 0) in 1..1600 } ?: thumb ?: return null
        return pick["source"]?.jsonPrimitive?.contentOrNull?.takeUnless { it.endsWith(".svg", ignoreCase = true) }
    }
}
