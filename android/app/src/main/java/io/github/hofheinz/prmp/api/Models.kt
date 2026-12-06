package io.github.hofheinz.prmp.api

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json

/** JSON settings shared by the API client and the event stream. */
val ApiJson = Json {
    ignoreUnknownKeys = true
    explicitNulls = false
    coerceInputValues = true
}

@Serializable
data class Track(
    val id: Long,
    val title: String = "",
    val artist: String = "",
    val album: String = "",
    @SerialName("album_id") val albumId: String = "",
    val albumartist: String = "",
    @SerialName("track_no") val trackNo: Int? = null,
    @SerialName("disc_no") val discNo: Int? = null,
    @SerialName("duration_ms") val durationMs: Long? = null,
    val date: String? = null,
    val genre: String? = null,
)

@Serializable
data class Album(
    val id: String,
    val title: String = "",
    val albumartist: String = "",
    @SerialName("release_group_mbid") val releaseGroupMbid: String? = null,
    val date: String? = null,
    @SerialName("original_date") val originalDate: String? = null,
    val genre: String? = null,
    @SerialName("track_count") val trackCount: Int = 0,
    @SerialName("disc_count") val discCount: Int = 1,
    @SerialName("duration_ms") val durationMs: Long = 0,
) {
    /** Year for display: original release date if known. */
    val year: String? get() = (originalDate ?: date)?.take(4)
}

@Serializable
data class Artist(
    val name: String,
    @SerialName("sort_name") val sortName: String = "",
    val mbid: String? = null,
    @SerialName("album_count") val albumCount: Int = 0,
)

@Serializable
data class Page<T>(val items: List<T>, val total: Int, val offset: Int)

@Serializable
data class AlbumDetail(val album: Album, val tracks: List<Track>)

@Serializable
data class SearchResult(val albums: List<Album> = emptyList(), val tracks: List<Track> = emptyList())

@Serializable
data class LibraryStats(val tracks: Int = 0, val albums: Int = 0, val artists: Int = 0)

@Serializable
enum class PlayState {
    @SerialName("playing") PLAYING,
    @SerialName("paused") PAUSED,
    @SerialName("stopped") STOPPED,
}

@Serializable
enum class RepeatMode {
    @SerialName("off") OFF,
    @SerialName("all") ALL,
    @SerialName("one") ONE,
}

@Serializable
data class CurrentItem(
    @SerialName("item_id") val itemId: Long,
    val index: Int? = null,
    val track: Track? = null,
)

@Serializable
data class PowerInfo(
    val cec: Boolean = false,
    val tv: String? = null,
    @SerialName("active_source") val activeSource: Boolean = false,
)

@Serializable
data class ServerInfo(
    val name: String = "prmp",
    val version: String = "",
    @SerialName("api_version") val apiVersion: Int = 1,
    val capabilities: List<String> = emptyList(),
)

@Serializable
data class LibraryScan(val scanning: Boolean = false)

/** `GET /status`, also the `status` event. */
@Serializable
data class PlayerStatus(
    val state: PlayState = PlayState.STOPPED,
    val current: CurrentItem? = null,
    @SerialName("position_ms") val positionMs: Long = 0,
    @SerialName("duration_ms") val durationMs: Long? = null,
    val shuffle: Boolean = false,
    val repeat: RepeatMode = RepeatMode.OFF,
    val replaygain: String = "auto",
    val layout: String = "stereo",
    @SerialName("queue_version") val queueVersion: Long = 0,
    @SerialName("queue_length") val queueLength: Int = 0,
    val power: PowerInfo = PowerInfo(),
    val server: ServerInfo? = null,
    val library: LibraryScan? = null,
)

@Serializable
data class QueueEntry(val id: Long, val track: Track? = null)

@Serializable
data class Queue(
    val version: Long = 0,
    @SerialName("current_item") val currentItem: Long? = null,
    val items: List<QueueEntry> = emptyList(),
    @SerialName("play_order") val playOrder: List<Long>? = null,
) {
    /** Items in the order they will be played (shuffle order if shuffled). */
    fun inPlayOrder(): List<QueueEntry> {
        val order = playOrder ?: return items
        val byId = items.associateBy { it.id }
        return order.mapNotNull { byId[it] }
    }
}

@Serializable
data class Device(
    val id: Long,
    val name: String,
    val role: String,
    val created: Long = 0,
    @SerialName("last_seen") val lastSeen: Long? = null,
)

@Serializable
data class DeviceList(val devices: List<Device>)

@Serializable
data class PairResponse(val token: String, val device: Device, @SerialName("api_version") val apiVersion: Int = 1)

@Serializable
data class QueueAddResult(val version: Long = 0, @SerialName("first_item") val firstItem: Long = 0)

@Serializable
data class ApiErrorBody(val error: String = "", val message: String = "")

/** Queue insertion modes of `POST /queue`. */
enum class AddMode(val wire: String) { END("end"), NEXT("next"), REPLACE("replace") }

enum class AlbumSort(val wire: String) { ARTIST("artist"), TITLE("title"), YEAR("year"), ADDED("added") }
