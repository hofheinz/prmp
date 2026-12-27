package io.github.hofheinz.prmp.smart

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.int
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.long

/**
 * One library track as the catalogue lists it (indices refer to [Catalog]'s
 * tables). On the wire a positional array:
 * `[id, key, title, artist, album, genre, year, duration_s]`.
 */
data class CatalogTrack(
    val id: Long,
    /** Stable key (recording MBID or `path:…`), as for favourites. */
    val key: String,
    val title: String,
    /** Index into [Catalog.artists] (the track's artist). */
    val artist: Int,
    /** Index into [Catalog.albums]. */
    val album: Int,
    /** −1 if none. */
    val genre: Int,
    /** 0 if unknown. */
    val year: Int,
    val durationS: Int,
)

/** An album of the catalogue: library album id, title, index of its album artist in [Catalog.artists]. */
data class CatalogAlbum(val id: String, val title: String, val artist: Int)

/**
 * The whole library in compact form (`GET /music/catalog`), cached by
 * [SmartShuffle] in one file per player and fetched again only when its
 * [version] changed. Immutable.
 */
class Catalog(
    val version: String,
    val artists: List<String>,
    val genres: List<String>,
    val albums: List<CatalogAlbum>,
    val tracks: List<CatalogTrack>,
) {
    /** Tracks by library track id (built on first use). */
    val byId: Map<Long, CatalogTrack> by lazy { tracks.associateBy { it.id } }

    /** [t]'s artist name ("" if the index is out of range); its album, its genre (null: none). */
    fun artistOf(t: CatalogTrack): String = artists.getOrElse(t.artist) { "" }
    fun albumOf(t: CatalogTrack): CatalogAlbum? = albums.getOrNull(t.album)
    fun genreOf(t: CatalogTrack): String? = if (t.genre >= 0) genres.getOrNull(t.genre) else null

    companion object {
        private val json = Json { ignoreUnknownKeys = true }

        /**
         * Parses the catalogue, or returns null for an "unchanged" answer.
         * Throws (SerializationException, IllegalArgumentException,
         * NullPointerException) for text that is not a catalogue.
         */
        fun parse(text: String): Catalog? {
            val o = json.parseToJsonElement(text).jsonObject
            if (o["unchanged"]?.jsonPrimitive?.content == "true") return null
            return fromJson(o)
        }

        private fun strings(o: JsonObject, name: String): List<String> =
            (o[name] as? JsonArray)?.map { it.jsonPrimitive.content }.orEmpty()

        private fun fromJson(o: JsonObject): Catalog {
            val albums = (o["albums"] as? JsonArray).orEmpty().map {
                val a = it.jsonObject
                CatalogAlbum(a["id"]!!.jsonPrimitive.content, a["title"]?.jsonPrimitive?.content.orEmpty(), a["artist"]!!.jsonPrimitive.int)
            }
            val tracks = (o["tracks"] as? JsonArray).orEmpty().map {
                val r = it.jsonArray
                CatalogTrack(
                    id = r[0].jsonPrimitive.long,
                    key = r[1].jsonPrimitive.content,
                    title = r[2].jsonPrimitive.content,
                    artist = r[3].jsonPrimitive.int,
                    album = r[4].jsonPrimitive.int,
                    genre = r[5].jsonPrimitive.int,
                    year = r[6].jsonPrimitive.int,
                    durationS = r[7].jsonPrimitive.int,
                )
            }
            return Catalog(o["version"]?.jsonPrimitive?.content.orEmpty(), strings(o, "artists"), strings(o, "genres"), albums, tracks)
        }
    }
}
