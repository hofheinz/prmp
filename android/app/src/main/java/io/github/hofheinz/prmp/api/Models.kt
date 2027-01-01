package io.github.hofheinz.prmp.api

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonPrimitive

/**
 * JSON settings shared by the API client and the event stream. Fields the
 * app does not know are ignored; absent fields, nulls for non-null fields
 * and unknown enum values take the default declared here. So every field
 * the player may leave out has a default, and its absence must mean "none",
 * "not supported" or "unknown".
 *
 * The classes below mirror the player's JSON (snake_case names mapped with
 * [SerialName]), without the fields the app has no use for. Times are Unix
 * seconds and durations or positions milliseconds (`…Ms`) unless a field
 * says otherwise.
 */
val ApiJson = Json {
    ignoreUnknownKeys = true
    explicitNulls = false
    coerceInputValues = true
}

/**
 * A music track of the library. Text fields are the tags as tagged (empty
 * if untagged); [id] stays while the file is unchanged, but not across a
 * rebuilt index.
 */
@Serializable
data class Track(
    val id: Long,
    val title: String = "",
    val artist: String = "",
    val album: String = "",
    /** [Album.id] of its album. */
    @SerialName("album_id") val albumId: String = "",
    /** ALBUMARTIST, else the track artist. */
    val albumartist: String = "",
    @SerialName("track_no") val trackNo: Int? = null,
    @SerialName("disc_no") val discNo: Int? = null,
    /** Null if unknown. */
    @SerialName("duration_ms") val durationMs: Long? = null,
    /** As tagged: "1999", "1999-04-01", ... */
    val date: String? = null,
    /** When it first came out, as tagged ([date] can be a reissue's). */
    @SerialName("original_date") val originalDate: String? = null,
    /** Several genres are joined with "; ". */
    val genre: String? = null,
    /** Relative to the library root. */
    val path: String = "",
    /** MUSICBRAINZ_TRACKID, which despite its name is the recording's ID. */
    @SerialName("recording_mbid") val recordingMbid: String? = null,
    @SerialName("release_mbid") val releaseMbid: String? = null,
    @SerialName("release_group_mbid") val releaseGroupMbid: String? = null,
    @SerialName("artist_mbid") val artistMbid: String? = null,
    /** Codec: opus, vorbis, flac, mp3, aac or aax. */
    val format: String? = null,
) {
    /** Key of a track favourite (same rule as the player). */
    val favoriteKey: String get() = recordingMbid ?: "path:$path"
}

/** An album of the library: the tracks sharing an album ID. */
@Serializable
data class Album(
    /** Stable: the release MBID if tagged, else a hash of artist, title and folder. */
    val id: String,
    val title: String = "",
    val albumartist: String = "",
    @SerialName("release_mbid") val releaseMbid: String? = null,
    @SerialName("release_group_mbid") val releaseGroupMbid: String? = null,
    /** The earliest DATE of its tracks. */
    val date: String? = null,
    /** The earliest ORIGINALDATE (or ORIGINALYEAR) of its tracks. */
    @SerialName("original_date") val originalDate: String? = null,
    /** One GENRE of its tracks, if they differ. */
    val genre: String? = null,
    @SerialName("track_count") val trackCount: Int = 0,
    /** The highest disc number (1 if untagged). */
    @SerialName("disc_count") val discCount: Int = 1,
    /** Total length; tracks of unknown length count as 0. */
    @SerialName("duration_ms") val durationMs: Long = 0,
) {
    /** Year for display: original release date if known. */
    val year: String? get() = (originalDate ?: date)?.take(4)

    /** Key of an album favourite (same rule as the player). */
    val favoriteKey: String get() = releaseGroupMbid ?: "album:$id"
}

/**
 * An album artist of the library. [name] is exactly as tagged and is the
 * key for the artist's albums and picture.
 */
@Serializable
data class Artist(
    val name: String,
    @SerialName("sort_name") val sortName: String = "",
    val mbid: String? = null,
    @SerialName("album_count") val albumCount: Int = 0,
    /** A picture of the artist (from its folder, or downloaded by the player). */
    @SerialName("has_image") val hasImage: Boolean = false,
    /** A wide backdrop (fanart.jpg in the artist's folder). */
    @SerialName("has_fanart") val hasFanart: Boolean = false,
    /** Changes with the picture (for the image cache). */
    @SerialName("image_version") val imageVersion: Long = 0,
    /** Up to four albums with a cover, newest first: shown without a picture. */
    val covers: List<String> = emptyList(),
) {
    /** Key of an artist favourite (same rule as the player). */
    val favoriteKey: String get() = mbid ?: "name:$name"
}

/** One artist with where its picture is from (`GET /music/artist`). */
@Serializable
data class ArtistInfo(
    val artist: Artist,
    /** "folder", "download" or null (no picture). */
    val source: String? = null,
    /** What the player downloaded, or that nothing was found / it was removed. */
    val download: ArtistDownload? = null,
)

/** A downloaded picture of an artist and where it is from (Wikimedia Commons). */
@Serializable
data class ArtistDownload(
    val name: String = "",
    /** "image", "none" (looked up, nothing found) or "removed". */
    val state: String = "image",
    val mbid: String? = null,
    val reason: String? = null,
    val file: String? = null,
    /** The file's page on Commons (author, licence). */
    val page: String? = null,
    val license: String? = null,
    @SerialName("license_url") val licenseUrl: String? = null,
    val author: String? = null,
    /** When it was looked up (Unix seconds). */
    val fetched: Long = 0,
)

/** What a picture lookup for an artist stored ([ApiClient.lookupArtistImage]). */
@Serializable
data class ArtistLookup(val download: ArtistDownload? = null)

/** A picture of an artist to choose from. */
@Serializable
data class ArtistCandidate(
    val mbid: String,
    /** The MusicBrainz artist's name and disambiguation. */
    val artist: String,
    val disambiguation: String? = null,
    val wikidata: String = "",
    val file: String,
    val page: String? = null,
    val license: String? = null,
    val author: String? = null,
)

/** Pictures of an artist to choose from. */
@Serializable
data class ArtistCandidates(val candidates: List<ArtistCandidate> = emptyList())

/** One page of a longer list: [items] from [offset] of [total]. */
@Serializable
data class Page<T>(val items: List<T>, val total: Int, val offset: Int)

/** An album with its tracks in disc and track order. */
@Serializable
data class AlbumDetail(val album: Album, val tracks: List<Track>)

/** Artists, albums and tracks matching a library search. */
@Serializable
data class SearchResult(val artists: List<Artist> = emptyList(), val albums: List<Album> = emptyList(), val tracks: List<Track> = emptyList())

/** How many tracks, albums and album artists the library holds. */
@Serializable
data class LibraryStats(val tracks: Int = 0, val albums: Int = 0, val artists: Int = 0)

/** The music's state; a video, radio or web page has its own (see [PlayerStatus.mode]). */
@Serializable
enum class PlayState {
    @SerialName("playing") PLAYING,
    @SerialName("paused") PAUSED,
    @SerialName("stopped") STOPPED,
}

/** Repeat mode of the queue: off, the whole queue, or the current track. */
@Serializable
enum class RepeatMode {
    @SerialName("off") OFF,
    @SerialName("all") ALL,
    @SerialName("one") ONE,
}

/**
 * The current queue item: [itemId] the queue item (not the track), [index]
 * its place in [Queue.items] (insertion order, also while shuffled), and
 * [track] null if the track left the library.
 */
@Serializable
data class CurrentItem(
    @SerialName("item_id") val itemId: Long,
    val index: Int? = null,
    val track: Track? = null,
)

/**
 * HDMI-CEC state: [cec] whether the player has CEC at all; [tv] the TV's
 * power as last reported ("on", "standby", "to_on", "to_standby",
 * "unknown"; null if not known); [activeSource] whether the TV shows the
 * player.
 */
@Serializable
data class PowerInfo(
    val cec: Boolean = false,
    val tv: String? = null,
) {
    /** The TV says it is off. */
    val tvOff: Boolean get() = tv == "standby" || tv == "to_standby"
}

/** The channel [ApiClient.tvPlay] goes back to with `previous`. */
@Serializable
data class PreviousChannel(val id: Long, val number: Int = 0, val name: String = "")

/** The player's own volume: [level] 0–100 and mute. */
@Serializable
data class PlayerVolume(val level: Int = 100, val muted: Boolean = false)

/**
 * How the player controls the volume ([kind]): `cec` (the TV or soundbar,
 * no level known), `software` (with [level] 0–100) or `none`.
 */
@Serializable
data class VolumeInfo(
    val kind: String = "cec",
    val level: Int? = null,
    val muted: Boolean = false,
    /** The player's own volume: the software volume, or with CEC the level on top of the TV's. */
    val player: PlayerVolume? = null,
) {
    /** Whether volume commands do anything. */
    val adjustable: Boolean get() = kind == "cec" || kind == "software"
    /** Whether the player itself is mute: with CEC, whatever the TV's volume. */
    val silent: Boolean get() = muted || player?.muted == true
    /** Whether the player's own gain is the volume (so [level] is known). */
    val software: Boolean get() = kind == "software"
}

/** A part of the player that is switched on, or not. The app shows only those that are. */
enum class Part(val wire: String) {
    MUSIC("music"),
    /** The video library. */
    VIDEOS("videos"),
    /** Videos of any kind can play (live TV, online videos too): the settings of the picture apply. */
    VIDEO_OUTPUT("video_output"),
    TV("tv"),
    TELETEXT("teletext"),
    RECORDINGS("recordings"),
    ONLINE_VIDEO("online_video"),
    MEDIATHEK("mediathek"),
    RADIO("radio"),
    WEB("web"),
    INFO_PAGES("info_pages"),
    /** The photo library, its albums and the slideshow. */
    PHOTOS("photos"),
    /** Devices may send their photos to the player. */
    PHOTO_UPLOADS("photo_uploads"),
    /** The player keeps copies of the photo libraries on people's computers. */
    PHOTO_LIBRARIES("photo_libraries"),
    LIGHTS("lights"),
    /** The keys of remote controls can be assigned. */
    KEYS("keys"),
    /** The player may download things. */
    DOWNLOADS("downloads"),
}

/**
 * The player itself: [version] its version (e.g. "0.8.5"), [apiVersion] the
 * interface's (see [API_VERSION]), [capabilities] the names of the [parts]
 * that are switched on. Sent only with `GET /status` and the first event;
 * [io.github.hofheinz.prmp.data.PlayerRepository] keeps it for later
 * statuses.
 */
@Serializable
data class ServerInfo(
    val name: String = "prmp",
    val version: String = "",
    @SerialName("api_version") val apiVersion: Int = API_VERSION,
    val capabilities: List<String> = emptyList(),
) {
    val parts: Set<Part> by lazy(LazyThreadSafetyMode.PUBLICATION) { Part.entries.filterTo(mutableSetOf()) { it.wire in capabilities } }
}

/** Whether the player is scanning the music library (only in `GET /status`). */
@Serializable
data class MusicScan(val scanning: Boolean = false)

/**
 * What lies over the picture on the TV ([kind]), and where in it the TV is:
 * for [TELETEXT] the [channel], [page], [sub] and [mode] (page or mix), for
 * [INFO_PAGE] the [page] and the [item] of it filling the screen (null: all
 * of them), with its [view] and [step], all from 0. For [PHOTOS] the [title]
 * of the slideshow, the [album] or [folder] it shows (or neither), the
 * [photo] on the TV, which is number [index] (from 0) of [count], and whether
 * it is [paused] or in random order ([shuffle]).
 */
@Serializable
data class Overlay(
    val kind: String,
    val channel: Long = 0,
    val page: Int = 0,
    val sub: Int? = null,
    val mode: String = "page",
    val item: Int? = null,
    val view: Int = 0,
    val step: Int = 0,
    val title: String = "",
    val album: String? = null,
    val folder: String? = null,
    val index: Int = 0,
    val count: Int = 0,
    val paused: Boolean = false,
    val shuffle: Boolean = false,
    val photo: Photo? = null,
) {
    companion object {
        const val TELETEXT = "teletext"
        const val INFO_PAGE = "info_page"
        const val PHOTOS = "photos"
    }
}

/**
 * `GET /status`, also the `status` event and the answer of transport
 * commands. [state], [current], [positionMs] and [durationMs] are the
 * music's, which keeps its place while a video, the radio or a web page
 * plays; [mode] says what is on.
 */
@Serializable
data class PlayerStatus(
    val state: PlayState = PlayState.STOPPED,
    val current: CurrentItem? = null,
    /** At the time the status was made; see [io.github.hofheinz.prmp.data.StatusSnapshot]. */
    @SerialName("position_ms") val positionMs: Long = 0,
    /** The current track's length; null if unknown or none. */
    @SerialName("duration_ms") val durationMs: Long? = null,
    val shuffle: Boolean = false,
    val repeat: RepeatMode = RepeatMode.OFF,
    /** ReplayGain: auto, track, album or off. */
    val replaygain: String = "auto",
    /** The speaker layout the music is sent as: stereo or 5.1. */
    val layout: String = "stereo",
    /** The upmix preset (or "custom"); see [UpmixInfo]. */
    val upmix: String = "natural",
    /** The upmix settings in effect (field → value). */
    @SerialName("upmix_params") val upmixParams: Map<String, Float> = emptyMap(),
    /** What happens when the TV goes to standby: pause, stop or rewake. */
    @SerialName("tv_standby") val tvStandby: String = "pause",
    /** What starts when the TV comes back on: live_tv, resume or blank. */
    @SerialName("tv_on") val tvOn: String = "live_tv",
    /** What starts when the TV comes on and nothing was on: blank, live_tv or radio. */
    @SerialName("tv_on_idle") val tvOnIdle: String = "blank",
    /** The volume is shown on the TV when it changes. */
    @SerialName("volume_on_tv") val volumeOnTv: Boolean = true,
    /** Subtitles at the start of a video: off, forced or on. */
    val subtitles: String = "forced",
    /** The display mode for videos: "auto" or a fixed mode like 1920x1080@50.00. */
    @SerialName("video_mode") val videoMode: String = "auto",
    /** When black bars are removed by themselves: never, always or dvd. */
    @SerialName("black_bars") val blackBars: String = "dvd",
    /** Whether a playlist of online videos goes on to its next video by itself. */
    @SerialName("online_autoplay") val onlineAutoplay: Boolean = true,
    /** Rises with every status the player makes: the newest wins. */
    val seq: Long = 0,
    /** Changes with every change of the queue; compare with [Queue.version]. */
    @SerialName("queue_version") val queueVersion: Long = 0,
    val power: PowerInfo = PowerInfo(),
    val volume: VolumeInfo = VolumeInfo(),
    /** "music", "video" while mpv plays [video], "radio" while [radio] plays, or "web" while a [web] page is open. */
    val mode: String = "music",
    val video: VideoNow? = null,
    /** A video, channel or recording being started. */
    val starting: Starting? = null,
    /** The internet radio station playing (or paused, reconnecting, failed). */
    val radio: RadioNow? = null,
    /** The web page open on the TV. */
    val web: WebNow? = null,
    /** What lies over the picture: the TV guide, teletext, an information page or a slideshow. */
    val overlay: Overlay? = null,
    /** Only in `GET /status` and the first event; see [ServerInfo]. */
    val server: ServerInfo? = null,
    /** Only in `GET /status`. */
    @SerialName("music_scan") val musicScan: MusicScan? = null,
) {
    /** The parts of the player that are switched on; null: not known yet. */
    val parts: Set<Part>? get() = server?.parts

    /**
     * The track that plays or is paused. None once the music was stopped,
     * like a film: the queue keeps its place, [current], to go on from.
     */
    val track: Track? get() = current?.track?.takeIf { state != PlayState.STOPPED }

    /** What does not play yet, but will: what is being [starting], or the [video] that is still being opened. */
    val begins: Starting? get() = starting ?: video?.takeIf { it.loading }?.let(Starting::of)

    /** Whether [part] is switched on, as far as is known. */
    fun has(part: Part): Boolean = parts?.contains(part) == true

    /** The teletext page on the TV, if any. */
    val teletext: Overlay? get() = overlay?.takeIf { it.kind == Overlay.TELETEXT }

    /** The information page on the TV, if any. */
    val infoPage: Overlay? get() = overlay?.takeIf { it.kind == Overlay.INFO_PAGE }

    /** The slideshow of photos on the TV, if any. */
    val slideshow: Overlay? get() = overlay?.takeIf { it.kind == Overlay.PHOTOS }

    /**
     * Whether the power button switches the TV on: it is off, or the player
     * does not know (a TV that was off when the player started may not have
     * been heard of yet) and nothing is on.
     */
    val tvPowerOn: Boolean
        get() = power.tvOff ||
            (power.tv == null || power.tv == "unknown") &&
            state != PlayState.PLAYING && video == null && radio == null && web == null && slideshow == null
}

/** One adjustable upmix setting (`GET /player/upmix`). */
@Serializable
data class UpmixField(val name: String, val min: Float, val max: Float, val step: Float = 0f, val unit: String = "")

/** A named upmix preset with its settings (field → value). */
@Serializable
data class UpmixPreset(val name: String, val params: Map<String, Float> = emptyMap())

/** Upmix presets, fields and the current settings. */
@Serializable
data class UpmixInfo(
    val presets: List<UpmixPreset> = emptyList(),
    val fields: List<UpmixField> = emptyList(),
    val current: String = "natural",
    val params: Map<String, Float> = emptyMap(),
    val custom: Map<String, Float>? = null,
)

/** Lyrics as the player knows them (library file/tag, or the shared cache). */
@Serializable
data class PlayerLyrics(
    val found: Boolean = false,
    /** True if an app looked them up online before (even if none were found). */
    val cached: Boolean = false,
    val text: String? = null,
    val synced: Boolean = false,
    val instrumental: Boolean = false,
    val source: String? = null,
)

/** What the library has for one MusicBrainz ID. */
@Serializable
data class MbidMatches(
    val albums: List<Album> = emptyList(),
    val tracks: List<Track> = emptyList(),
    val artist: String? = null,
)

/** A queue item: [id] the item's own ID (unique in the queue), [track] null if it left the library. */
@Serializable
data class QueueEntry(val id: Long, val track: Track? = null)

/**
 * `GET /queue` and the `queue` event. [items] are in insertion order;
 * [playOrder] lists item IDs in the order they play while shuffle is on
 * (null otherwise). [version] changes with every change, so a command can
 * name the version it was based on (HTTP 412 `version_conflict` if stale).
 */
@Serializable
data class Queue(
    val version: Long = 0,
    @SerialName("current_item") val currentItem: Long? = null,
    val items: List<QueueEntry> = emptyList(),
    @SerialName("play_order") val playOrder: List<Long>? = null,
) {
    /** Items in the order they will be played (shuffle order if shuffled). */
    fun inPlayOrder(): List<QueueEntry> = ordered

    /** Put in order once (asked for with every status, and queues can be long). */
    private val ordered: List<QueueEntry> by lazy(LazyThreadSafetyMode.PUBLICATION) {
        val order = playOrder ?: return@lazy items
        val byId = items.associateBy { it.id }
        order.mapNotNull { byId[it] }
    }
}

/**
 * A paired device (`GET /devices`): [name] as given when pairing (at most
 * 64 characters), [role] "admin" or "control", [created] when it paired,
 * [lastSeen] its last request (updated at most every five minutes; null:
 * none since pairing).
 */
@Serializable
data class Device(
    val id: Long,
    val name: String,
    val role: String,
    val created: Long = 0,
    @SerialName("last_seen") val lastSeen: Long? = null,
)

/** All paired devices, by ID. */
@Serializable
data class DeviceList(val devices: List<Device>)

/**
 * The answer to `POST /pair`: [token], the bearer token for every later
 * request (secret; stored by [io.github.hofheinz.prmp.data.ServerStore]),
 * and the new [device].
 */
@Serializable
data class PairResponse(val token: String, val device: Device, @SerialName("api_version") val apiVersion: Int = 1)

/**
 * What `POST /queue` did: the queue's new [version], and [firstItem] the ID
 * of the first item added (the others follow with consecutive IDs).
 */
@Serializable
data class QueueAddResult(val version: Long = 0, @SerialName("first_item") val firstItem: Long = 0)

/**
 * The body of an error answer: [error] a stable code for the app
 * (`unauthorized`, `version_conflict`, ...), [message] a text for people
 * (English).
 */
@Serializable
data class ApiErrorBody(val error: String = "", val message: String = "")

/** Queue insertion modes of `POST /queue`. */
enum class AddMode(val wire: String) { END("end"), NEXT("next"), REPLACE("replace") }

/** Sort orders of `GET /music/albums`: by artist, title, year, or newest added first. */
enum class AlbumSort(val wire: String) { ARTIST("artist"), TITLE("title"), YEAR("year"), ADDED("added") }

/** `GET /music/tracks/{id}`: the track and all its tags. */
@Serializable
data class TrackDetail(val track: Track, val tags: List<List<String>> = emptyList())

/** A plain list of tracks. */
@Serializable
data class TrackList(val tracks: List<Track> = emptyList())

/**
 * A playlist without its entries: [version] changes with every change (for
 * edits, as with [Queue.version]); [length] entries, [durationMs] their
 * stored lengths added up; [created] and [modified] in Unix seconds.
 */
@Serializable
data class PlaylistSummary(
    val id: Long,
    val name: String,
    val created: Long = 0,
    val version: Long = 0,
    val length: Int = 0,
    @SerialName("duration_ms") val durationMs: Long = 0,
)

/** All playlists (`GET /playlists`). */
@Serializable
data class PlaylistList(val playlists: List<PlaylistSummary> = emptyList())

/** A playlist entry; [track] is null if it is not (or no longer) in the library. */
@Serializable
data class PlaylistEntry(
    val index: Int,
    val title: String? = null,
    val artist: String? = null,
    @SerialName("duration_ms") val durationMs: Long? = null,
    val path: String? = null,
    val track: Track? = null,
)

/** A playlist with its entries in order. */
@Serializable
data class PlaylistDetail(val playlist: PlaylistSummary, val entries: List<PlaylistEntry> = emptyList())

/**
 * What queueing a playlist did: as [QueueAddResult], plus [itemIds] the
 * queue item of each entry (null for one not in the library) and [missing]
 * how many those were.
 */
@Serializable
data class PlaylistQueueResult(
    val version: Long = 0,
    @SerialName("first_item") val firstItem: Long = 0,
    @SerialName("item_ids") val itemIds: List<Long?> = emptyList(),
    val missing: Int = 0,
)

/** An imported playlist and how many of its entries are not in the library. */
@Serializable
data class ImportResult(val playlist: PlaylistSummary, val missing: Int = 0)

/** The three kinds of favourites, with their names in the API. */
enum class FavKind(val wire: String) { TRACK("track"), ALBUM("album"), ARTIST("artist") }

/**
 * One favourite: [key] as [Track.favoriteKey], [Album.favoriteKey] or
 * [Artist.favoriteKey]; [title] and [subtitle] as stored when it was
 * added (so it shows even if no longer in the library); [track], [album]
 * or [artist] the library's, null if not found.
 */
@Serializable
data class Favorite(
    val key: String,
    val title: String = "",
    val subtitle: String? = null,
    val added: Long = 0,
    val track: Track? = null,
    val album: Album? = null,
    val artist: Artist? = null,
)

/** All favourites by kind (`GET /favorites`), newest first. */
@Serializable
data class Favorites(
    val tracks: List<Favorite> = emptyList(),
    val albums: List<Favorite> = emptyList(),
    val artists: List<Favorite> = emptyList(),
) {
    /** Every favourite as "track:key", "album:key" or "artist:key", for quick lookups. */
    val keys: Set<String> by lazy {
        tracks.map { "track:${it.key}" }.toSet() + albums.map { "album:${it.key}" } + artists.map { "artist:${it.key}" }
    }
}

// ---- videos ----

/** One entry of the video library (`GET /videos`). */
@Serializable
data class Video(
    val id: Long,
    val path: String = "",
    /** bluray, dvd or file. */
    val kind: String = "file",
    val title: String = "",
    @SerialName("original_title") val originalTitle: String? = null,
    val year: Int? = null,
    val plot: String? = null,
    val imdb: String? = null,
    /** In bytes. */
    val size: Long = 0,
    val added: Long = 0,
    /** Where playback stopped last time; null: from the start. */
    @SerialName("resume_ms") val resumeMs: Long? = null,
    /** The disc title [resumeMs] belongs to. */
    @SerialName("resume_title") val resumeTitle: Long? = null,
    /** How long that title (or the file) is, where the player saw it. */
    @SerialName("resume_length_ms") val resumeLengthMs: Long? = null,
    val watched: Boolean = false,
    @SerialName("has_poster") val hasPoster: Boolean = false,
    @SerialName("has_details") val hasDetails: Boolean = false,
    /** A disc of a TV series, with season and disc number from its .nfo file or name. */
    val series: Boolean = false,
    val season: Int? = null,
    /** A disc of several seasons ("S5+6D2"): the last of them, [season] the first. */
    @SerialName("last_season") val lastSeason: Int? = null,
    val disc: Int? = null,
    /** The .nfo file the player read, relative to the video folder. */
    val nfo: String? = null,
    /** Why the .nfo gave nothing (unreadable, not XML, no IMDb ID). */
    @SerialName("nfo_problem") val nfoProblem: String? = null,
) {
    /**
     * Videos with the same key are one entry of the library: the
     * same IMDb ID (a series' discs, a film's discs, its copies as DVD and
     * Blu-ray); without one, a series' discs by title, a film's by title
     * and year (without a year it stands alone).
     */
    val groupKey: String get() = imdb ?: when {
        series -> "title:$title"
        year != null -> "film:${title.lowercase()}|$year"
        else -> "id:$id"
    }
}

/** The video library (`GET /videos`); [scanning] while the player scans it. */
@Serializable
data class VideoList(val videos: List<Video> = emptyList(), val scanning: Boolean = false)

/** One video with the details stored for it (null: none). */
@Serializable
data class VideoInfo(val video: Video, val details: VideoDetails? = null)

/**
 * Details the app looked up by IMDb ID (Wikidata, Wikipedia) and stored on
 * the player, so that every device sees them.
 */
@Serializable
data class VideoDetails(
    val source: String = "wikidata",
    val wikidata: String? = null,
    /** The IMDb ID the details were found by (also when the disc has none and the user picked the film). */
    val imdb: String? = null,
    /** Language of the texts below (de, en). */
    val language: String? = null,
    val label: String? = null,
    val description: String? = null,
    val directors: List<String> = emptyList(),
    val cast: List<String> = emptyList(),
    val genres: List<String> = emptyList(),
    val countries: List<String> = emptyList(),
    @SerialName("duration_min") val durationMin: Int? = null,
    @SerialName("release_date") val releaseDate: String? = null,
    val summary: String? = null,
    @SerialName("wikipedia_url") val wikipediaUrl: String? = null,
    /** Episodes of a series (from TVmaze), for the seasons in the library. */
    val episodes: List<EpisodeInfo> = emptyList(),
    /** Set by the player: when it was stored (Unix seconds). */
    val fetched: Long? = null,
) {
    fun episode(season: Int?, number: Int?): EpisodeInfo? =
        if (season == null || number == null) null else episodes.firstOrNull { it.season == season && it.number == number }

    /**
     * The guide with its episodes renumbered into the discs' seasons by
     * [order]: where the guide numbers seasons otherwise (by
     * year), its episodes in broadcast order laid over the discs' seasons.
     */
    fun inSeriesOrder(order: SeriesOrder?): VideoDetails {
        if (order == null || order.seasons.isEmpty()) return this
        val inOrder = episodes.filter { it.number >= 1 }.sortedWith(compareBy({ it.season }, { it.number }))
        val laid = order.seasons.filter { it.size == 3 }.flatMap { (season, first, last) ->
            (first..last).mapNotNull { p -> inOrder.getOrNull(p - 1)?.copy(season = season, number = p - first + 1) }
        }
        return copy(episodes = laid)
    }

    /** The name of episodes [first] to [last] as one title holds them ("Pilot" for "Pilot (1)" and "Pilot (2)"). */
    fun episodesName(season: Int?, first: Int?, last: Int?): String? {
        if (last == null || first == null || last <= first) return episode(season, first)?.name
        val names = (first..last).map { episode(season, it)?.name ?: return episode(season, first)?.name }
        return combinedEpisodeName(names)
    }
}

/**
 * One name for several episodes the guide lists as parts: what their names
 * share when the rest of each is a part number ("Pilot (1)", "Pilot (2)" →
 * "Pilot"; "The Cage: Part One", "… Part Two" → "The Cage"), else all of them.
 */
fun combinedEpisodeName(names: List<String>): String? {
    if (names.isEmpty()) return null
    if (names.distinct().size == 1) return names[0]
    val part = """(part|teil|pt\.?|partie|parte)"""
    val number = """(\d+|one|two|three|four|five|i{1,3}|iv|v|eins|zwei|drei|vier|fünf)"""
    val marker = Regex("""(?i)^[\s,:;.\-–—(\[#]*($part[\s.#]*)?$number[\s)\]]*$""")
    val trailing = Regex("""(?i)[\s,:;.\-–—(\[#]*($part)?[\s.#]*$""")
    var prefix = names.reduce { a, b -> a.commonPrefixWith(b, ignoreCase = true) }
    while (prefix.isNotEmpty()) {
        val p = prefix
        if (names.all { marker.matches(it.substring(p.length)) }) {
            val name = trailing.replace(names[0].substring(0, p.length), "")
            return if (name.length >= 2) name else names.joinToString(" / ")
        }
        prefix = prefix.dropLast(1)
    }
    return names.joinToString(" / ")
}

/** An episode as TVmaze describes it. */
@Serializable
data class EpisodeInfo(
    val season: Int,
    val number: Int,
    val name: String? = null,
    val summary: String? = null,
    val airdate: String? = null,
)

/**
 * Where the episode guide numbers a series' seasons otherwise than its discs
 * (by year): per season of the discs `[season, first, last]`, the places of
 * its episodes in the guide's broadcast order (from 1).
 */
@Serializable
data class SeriesOrder(
    val seasons: List<List<Int>> = emptyList(),
    /** The discs' numbers were counted or set, not estimated. */
    val exact: Boolean = true,
    /** Episodes in the guide. */
    val guide: Int = 0,
    /** The guide's first and last season, as it numbers them. */
    @SerialName("guide_seasons") val guideSeasons: List<Int> = emptyList(),
)

/** The titles of a disc (`GET /videos/{id}/titles`). */
@Serializable
data class DiscTitles(
    /** The titles could be read (always for DVDs; Blu-rays once mpv opened them). */
    val known: Boolean = false,
    /** The guide numbers seasons otherwise: its episodes laid over the discs' seasons. */
    @SerialName("series_order") val seriesOrder: SeriesOrder? = null,
    val titles: List<TitleInfo> = emptyList(),
    @SerialName("first_episode") val firstEpisode: Int? = null,
    /** set, counted or guessed. */
    @SerialName("first_episode_from") val firstEpisodeFrom: String? = null,
    /** The earlier discs of the season the first number was counted over. */
    @SerialName("episode_basis") val episodeBasis: List<DiscEpisodes> = emptyList(),
    /** A film disc: the title played by default. */
    @SerialName("main_title") val mainTitle: Long? = null,
    /** The user chose it (else it is guessed from the lengths). */
    @SerialName("main_title_set") val mainTitleSet: Boolean = false,
    /** Several titles are about as long as the guessed main title. */
    @SerialName("main_ambiguous") val mainAmbiguous: Boolean = false,
    /** The ids are Blu-ray playlist numbers (else titles count from 0). */
    val playlists: Boolean = false,
    /** Episode numbers were set for single titles. */
    @SerialName("episodes_set") val episodesSet: Boolean = false,
    /** The season's episodes in the episode guide and on its discs in the library. */
    @SerialName("season_count") val seasonCount: SeasonCount? = null,
) {
    /** Episodes by number (else in the order on the disc), episodes of other seasons last. */
    val episodes: List<TitleInfo> get() = titles.filter { it.role == "episode" }
        .sortedWith(compareBy({ it.season != null }, { it.season ?: 0 }, { it.episode ?: Int.MAX_VALUE }))
    val others: List<TitleInfo> get() = titles.filter { it.role != "episode" && it.role != "main" }
}

/**
 * One title of a disc: [id] the title number (from 0) or Blu-ray playlist
 * number (see [DiscTitles.playlists]); [lengthMs] null if unknown;
 * [chapters] how many; [episode] its episode number, if one.
 */
@Serializable
data class TitleInfo(
    val id: Long,
    @SerialName("length_ms") val lengthMs: Long? = null,
    val chapters: Int = 0,
    /** main, episode, play_all or extra. */
    val role: String = "extra",
    val episode: Int? = null,
    /** Set only for an episode of another season than the disc's. */
    val season: Int? = null,
    /** A title that holds several episodes: the last of them. */
    @SerialName("last_episode") val lastEpisode: Int? = null,
    /** The name given to the title in the app. */
    val name: String? = null,
    @SerialName("resume_ms") val resumeMs: Long? = null,
    val watched: Boolean = false,
) {
    /** Episodes the title holds. */
    val episodeCount: Int get() = if (episode != null && lastEpisode != null) lastEpisode - episode + 1 else 1
}

/** How many episodes the episode guide lists for a season, and how many its discs in the library hold. */
@Serializable
data class SeasonCount(
    val guide: Int = 0,
    /** The discs whose titles are known. */
    val discs: Int = 0,
    val episodes: Int = 0,
)

/** How an earlier disc of the season counts towards a disc's first episode number. */
@Serializable
data class DiscEpisodes(
    val disc: Int,
    /** The disc in the library; null: not in the library. */
    val video: Long? = null,
    val episodes: Int = 0,
    val first: Int = 0,
    val last: Int = 0,
    /** Their seasons, on a disc without a season of its own. */
    @SerialName("first_season") val firstSeason: Int? = null,
    @SerialName("last_season") val lastSeason: Int? = null,
    /** set (numbered on that disc), counted or guessed. */
    val from: String = "counted",
    /** The disc's first and last season, where they are not this disc's. */
    val seasons: List<Int>? = null,
)

/** A film or series found by title (`GET /videos/lookup/search`), for the user to pick. */
@Serializable
data class VideoHit(val qid: String, val imdb: String, val label: String, val description: String? = null, val year: Int? = null)

/** Films and series found by title. */
@Serializable
data class VideoHits(val hits: List<VideoHit> = emptyList())

/** What `POST /videos/{id}/lookup` stored: the details, and whether a new poster. */
@Serializable
data class VideoLookup(val details: VideoDetails? = null, val poster: Boolean = false)

/**
 * A job of the player's that fetches what its library lacks: details of
 * videos (`/videos/lookup-missing`) or pictures of artists
 * (`/music/artists/images-missing`).
 */
@Serializable
data class FillJob(
    val running: Boolean = false,
    /** Films and series, or artists, handled so far, of [total]. */
    val done: Int = 0,
    val total: Int = 0,
    val found: Int = 0,
    val failed: Int = 0,
    val finished: Boolean = false,
    val cancelled: Boolean = false,
    /** Why the job stopped early. */
    val error: String? = null,
)

/** What `POST /videos/export-metadata` did. */
@Serializable
data class MetadataExport(
    /** The export folder on the player. */
    val folder: String = "",
    /** The video library on the player. */
    val library: String = "",
    val written: Int = 0,
    val unchanged: Int = 0,
    val removed: Int = 0,
    val files: List<ExportedFile> = emptyList(),
    val failed: List<ExportFailure> = emptyList(),
)

/**
 * One metadata file of [MetadataExport]: [video] relative to the library,
 * [file] relative to the export folder, [nfo] the .nfo it replaces.
 */
@Serializable
data class ExportedFile(val id: Long, val video: String = "", val file: String = "", val nfo: String? = null)

/** A video whose .nfo file could not be written, and why. */
@Serializable
data class ExportFailure(val video: String = "", val error: String = "")

/**
 * An audio or subtitle track of the playing video, as mpv lists it: [id]
 * mpv's track ID (counted per [type]), [type] "audio" or "sub", [lang] the
 * language code in the file ("deu", "en", ...), [channels] for audio;
 * [selected] the track in use.
 */
@Serializable
data class VideoTrack(
    val id: Long,
    val type: String,
    val lang: String? = null,
    val title: String? = null,
    val codec: String? = null,
    val channels: Int? = null,
    val selected: Boolean = false,
    val default: Boolean = false,
    val forced: Boolean = false,
    /** An audio description or another version for accessibility. */
    val accessible: Boolean = false,
)

/** A chapter of the playing video and where it starts. */
@Serializable
data class VideoChapter(val title: String? = null, @SerialName("start_ms") val startMs: Long = 0)

/** A title of the disc being played (see [TitleInfo] for [id]). */
@Serializable
data class DiscTitle(val id: Long, @SerialName("length_ms") val lengthMs: Long? = null)

/**
 * What the player is starting (`status.starting`): [kind] video, channel,
 * recording, online, web, music, radio, test or tv; [id] its number, or the
 * online video's address; [phase] preparing, tv or opening.
 */
@Serializable
data class Starting(
    val kind: String = "video",
    val id: kotlinx.serialization.json.JsonElement? = null,
    val name: String = "",
    val phase: String = "preparing",
) {
    private val primitive get() = id as? kotlinx.serialization.json.JsonPrimitive
    val number: Long? get() = primitive?.content?.toLongOrNull()
    val url: String? get() = primitive?.takeIf { it.isString }?.content

    /** Whether this starts video [video] of the library. */
    fun isVideo(video: Long) = kind == "video" && number == video
    fun isRecording(recording: Long) = kind == "recording" && number == recording
    fun isOnline(address: String) = kind == "online" && url == address

    /** It can take a while (a disc, a file on a sleeping disk, a site that makes it wait): no channel, no sound. */
    val takesLong: Boolean get() = kind == "online" || kind == "video" || kind == "recording"

    companion object {
        /** [v] while it is still being opened. */
        fun of(v: VideoNow): Starting = when {
            v.channel != null -> Starting("channel", JsonPrimitive(v.channel.id), v.title, "opening")
            v.online != null -> Starting("online", JsonPrimitive(v.online.url), v.title, "opening")
            v.recording != null -> Starting("recording", JsonPrimitive(v.recording), v.title, "opening")
            else -> Starting("video", JsonPrimitive(v.id), v.title, "opening")
        }
    }
}

/** The video mpv is playing (`status.video`). */
@Serializable
data class VideoNow(
    val id: Long,
    val title: String = "",
    val year: Int? = null,
    val kind: String = "file",
    @SerialName("has_poster") val hasPoster: Boolean = false,
    /** loading, playing, paused, or buffering (playing, but seeking or waiting for data); see [running]. */
    val state: String = "loading",
    /** While it loads: the site sends it only after so many ms (as long as an ad would take). */
    @SerialName("wait_ms") val waitMs: Long? = null,
    /** Null until known (while loading). */
    @SerialName("position_ms") val positionMs: Long? = null,
    @SerialName("duration_ms") val durationMs: Long? = null,
    val tracks: List<VideoTrack> = emptyList(),
    val chapters: List<VideoChapter> = emptyList(),
    /** mpv's current chapter: an index into [chapters]. */
    val chapter: Int? = null,
    /** The disc title being played (a Blu-ray playlist number if [playlists]). */
    @SerialName("disc_title") val discTitle: Long? = null,
    @SerialName("disc_titles") val discTitles: List<DiscTitle> = emptyList(),
    /** The titles are Blu-ray playlists, by number (else they count from 0). */
    val playlists: Boolean = false,
    val season: Int? = null,
    val disc: Int? = null,
    /** The disc title being played. */
    @SerialName("playing_title") val playingTitle: Long? = null,
    /** Episodes of the disc that follow this one. */
    @SerialName("episodes_left") val episodesLeft: Int = 0,
    /** Episode number of the title being played (discs of a series). */
    val episode: Int? = null,
    /** Its season, where it is known (else the disc's [season]). */
    @SerialName("episode_season") val episodeSeason: Int? = null,
    /** The TV channel, when live TV plays. */
    val channel: Channel? = null,
    /** The channel watched before it (null: none yet). */
    @SerialName("previous_channel") val previousChannel: PreviousChannel? = null,
    /** The online video (YouTube, …) and its list, when one plays. */
    val online: OnlineNow? = null,
    /** False: the picture is switched off, the sound plays on. */
    val picture: Boolean = true,
    /** The recording, when one plays. */
    val recording: Long? = null,
    /** How the picture is decoded (absent without a picture). */
    val decoder: VideoDecoder? = null,
    /** The display mode and mpv profiles the video is shown with. */
    val output: VideoOutput? = null,
    /** Deinterlacing, aspect, zoom, quality. */
    val view: VideoView? = null,
) {
    /** Whether this is video [video] of the library (not a channel, recording or online video). */
    fun isVideo(video: Long) = id == video && video > 0 && channel == null && online == null && recording == null

    /** It is being opened, and has not played yet. */
    val loading: Boolean get() = state == "loading"

    /** Playing, or meant to play but standing still for a moment (seeking, waiting for data). */
    val running: Boolean get() = state == "playing" || state == "buffering"

    /** It stands still for its data: it is being opened, or did not keep up. */
    val waiting: Boolean get() = loading || state == "buffering"
}

/** How mpv decodes the picture (`status.video.decoder`): [hwdec] "no" is software decoding. */
@Serializable
data class VideoDecoder(
    val hwdec: String = "no",
    val codec: String? = null,
    val width: Int? = null,
    val height: Int? = null,
    val pixfmt: String? = null,
    /** Frames dropped by the output (too late) and by the decoder. */
    val dropped: Long = 0,
    @SerialName("decoder_dropped") val decoderDropped: Long = 0,
) {
    val software: Boolean get() = hwdec.isBlank() || hwdec == "no"

    /** More than 8 bits per sample (yuv420p10, p010, …). */
    val tenBit: Boolean get() = pixfmt?.let { p -> listOf("10", "12", "p016").any { it in p } } == true

    /** "HEVC 3840×2160 10-bit" */
    val picture: String get() = listOfNotNull(
        codec?.uppercase(),
        if (width != null && height != null) "$width×$height" else null,
        if (tenBit) "10-bit" else null,
    ).joinToString(" ")
}

/** `status.video.output`: [mode] null keeps the TV's mode as it is. */
@Serializable
data class VideoOutput(
    val mode: String? = null,
    val setting: String = "auto",
    val profiles: List<String> = emptyList(),
)

/** `status.video.view`: how the picture is shown; each setting is changed with `PUT /player/video`. */
@Serializable
data class VideoView(
    /** off, auto or on. */
    val deinterlace: String = "off",
    /** auto, 16:9, 4:3, 1.85:1 or 2.35:1. */
    val aspect: String = "auto",
    /** normal, bars (black bars removed) or fill. */
    val zoom: String = "normal",
    /** fast, normal or high. */
    val quality: String = "normal",
    @SerialName("audio_delay_ms") val audioDelayMs: Long = 0,
    /** mpv's statistics on the TV. */
    val statistics: Boolean = false,
) {
    companion object {
        val DEINTERLACE = listOf("off", "auto", "on")
        val ASPECTS = listOf("auto", "16:9", "4:3", "1.85:1", "2.35:1")
        val ZOOMS = listOf("normal", "bars", "fill")
        val QUALITIES = listOf("fast", "normal", "high")
    }
}

/** `GET /player/video-modes`: the TV's display modes and the setting. */
@Serializable
data class VideoModes(
    /** "auto" or a mode's [DisplayMode.name]. */
    val setting: String = "auto",
    val modes: List<DisplayMode> = emptyList(),
)

/**
 * A progressive display mode of the TV: [name] as "1920x1080@50.00",
 * [width] and [height] in pixels, [refresh] in Hz (to 0.001), [preferred]
 * the TV's own choice.
 */
@Serializable
data class DisplayMode(
    val name: String,
    val width: Int = 0,
    val height: Int = 0,
    val refresh: Double = 0.0,
    val preferred: Boolean = false,
)

/** "1920x1080@23.98" → "1920×1080 · 23.98 Hz" */
fun displayModeLabel(name: String): String {
    val (size, rate) = name.split('@').let { it[0] to it.getOrNull(1) }
    return listOfNotNull(size.replace('x', '×'), rate?.let { "$it Hz" }).joinToString(" · ")
}

/** A live TV channel; [number] counts the visible channels from 1 (0: hidden). */
@Serializable
data class Channel(
    val id: Long,
    val number: Int = 0,
    val name: String,
    val url: String = "",
    val logo: String? = null,
    val group: String? = null,
    val hidden: Boolean = false,
    /** The playlist's tvg-id: the channel's id in programme guides. */
    @SerialName("epg_id") val epgId: String? = null,
    /** What runs now and next, from the guide (in `GET /tv/channels`). */
    val upcoming: List<Programme> = emptyList(),
)

/** A recording of a TV programme on the player; times in Unix seconds. */
@Serializable
data class Recording(
    val id: Long,
    @SerialName("channel_id") val channelId: Long = 0,
    val channel: String = "",
    val title: String = "",
    val desc: String? = null,
    /** Planned, without the extra minutes before and after. */
    val start: Long = 0,
    val stop: Long = 0,
    /** scheduled, recording, done or failed. */
    val state: String = "scheduled",
    val file: String? = null,
    val bytes: Long = 0,
    val began: Long? = null,
    val ended: Long? = null,
    val error: String? = null,
    @SerialName("resume_ms") val resumeMs: Long? = null,
)

/** Bytes: recordings take [used]; [free] on the disk; at most [max]; [keepFree] stay free. */
@Serializable
data class RecordingSpace(
    val used: Long = 0,
    val free: Long = 0,
    val max: Long = 0,
)

/** `GET /recordings`: all recordings and the disk space. */
@Serializable
data class RecordingList(
    val recordings: List<Recording> = emptyList(),
    val space: RecordingSpace = RecordingSpace(),
    /** The recording playing now. */
    val playing: Long? = null,
)

/** A programme in the TV guide; times in Unix seconds. */
@Serializable
data class Programme(
    val start: Long,
    val stop: Long,
    val title: String,
    val subtitle: String? = null,
    val desc: String? = null,
    val category: String? = null,
    /** As shown, e.g. "S2 E5". */
    val episode: String? = null,
    val year: Int? = null,
    /** `film`, `series`, `documentary`, `news`, `sport`, `show`, `magazine`, `children` or `music`, if known. */
    val kind: String? = null,
    /** A picture of it (from the ARD guide, or the guide's own address). */
    val image: String? = null,
    /** The player has (or makes) a small one: its ID, for [ApiClient.guideImageUrl]. */
    @SerialName("small_image") val smallImage: String? = null,
    /** Shown with subtitles; with audio description. */
    val subtitles: Boolean = false,
    @SerialName("audio_description") val audioDescription: Boolean = false,
    /** Its video in the ARD Mediathek. */
    val mediathek: MediathekRef? = null,
    /** The channel it is on: only in search results ([GuideHits]). */
    val channel: Long? = null,
    /** In search results: only the description has all words looked for. */
    @SerialName("in_text") val inText: Boolean = false,
) {
    fun runsAt(t: Long): Boolean = t in start until stop

    /** Its video can be watched now: it has begun, and is (as far as known) in the Mediathek. */
    fun inMediathek(t: Long): Boolean {
        val m = mediathek ?: return false
        return start <= t && (m.from ?: start) <= t && (m.to ?: Long.MAX_VALUE) > t
    }
}

/** A programme's video in the ARD Mediathek: its id there, and when it can be watched (Unix seconds). */
@Serializable
data class MediathekRef(val id: String, val from: Long? = null, val to: Long? = null)

/** When the player's guide was sent (Unix seconds; 0: no guide), and from where. */
@Serializable
data class GuideInfo(val fetched: Long = 0, val source: String? = null)

/** `GET /tv/guide?channel=`: one channel's programmes. */
@Serializable
data class ChannelGuide(
    val channel: Long = 0,
    val fetched: Long = 0,
    val source: String? = null,
    val programmes: List<Programme> = emptyList(),
)

/** `GET /tv/guide/day`: the visible channels' programmes, descriptions cut short. */
@Serializable
data class GuideDay(
    val fetched: Long = 0,
    val from: Long = 0,
    val to: Long = 0,
    /** The guide knows nothing from here on. */
    val until: Long = 0,
    /** In the order of the channel list; those without programmes are left out. */
    val channels: List<GuideDayChannel> = emptyList(),
)

@Serializable
data class GuideDayChannel(val channel: Long, val programmes: List<Programme> = emptyList())

/** `GET /tv/guide/search`: programmes to come, by time, those found by their description last; each with its channel. */
@Serializable
data class GuideHits(val fetched: Long = 0, val programmes: List<Programme> = emptyList())

/** The last time the player fetched its guide (Unix seconds). */
@Serializable
data class GuideAttempt(
    val at: Long = 0,
    val url: String = "",
    val ok: Boolean = false,
    val error: String? = null,
    /** So many of the player's channels got so many programmes... */
    val channels: Int = 0,
    val programmes: Int = 0,
    /** ...of so many channels in the guide. */
    @SerialName("guide_channels") val guideChannels: Int = 0,
    /** So many channels got programmes from the ARD guide, or why it failed. */
    @SerialName("ard_channels") val ardChannels: Int = 0,
    @SerialName("ard_error") val ardError: String? = null,
    /** So many channels got programmes from the cable signal; what failed there. */
    @SerialName("dvb_channels") val dvbChannels: Int = 0,
    @SerialName("dvb_error") val dvbError: String? = null,
)

/** `GET /tv/guide/source`: where the player fetches its guide, and how that went. */
@Serializable
data class GuideSource(
    /** XMLTV address; null: the player fetches no guide. */
    val url: String? = null,
    /** Fetch again whenever the guide is older than [everyHours]. */
    val auto: Boolean = false,
    @SerialName("every_hours") val everyHours: Int = 12,
    /** Details from the ARD programme guide on top. */
    val ard: Boolean = true,
    /** Details from the guide in the cable signal, for FRITZ!Box channels. */
    val dvb: Boolean = true,
    /** So many channels are still to be read from the cable signal, once the box is free. */
    @SerialName("dvb_waiting") val dvbWaiting: Int = 0,
    /** The player makes the guide's pictures small, ahead of time; so many are still to be made ready. */
    @SerialName("small_images") val smallImages: Boolean = false,
    @SerialName("images_left") val imagesLeft: Int = 0,
    /** Ahead of time only for the first so many channels of the list, 0: for all. */
    @SerialName("small_images_channels") val smallImagesChannels: Int = 0,
    /** False: `[downloads] enabled = false` on the player. */
    val downloads: Boolean = true,
    val running: Boolean = false,
    /** Of the update running: `download`, then `signal` (the cable signal, for minutes; the rest is there by then). */
    val stage: String? = null,
    /** When the stored guide was fetched (0: none), and from where. */
    val fetched: Long = 0,
    val source: String? = null,
    val last: GuideAttempt? = null,
    /** The next automatic update (Unix seconds). */
    val next: Long? = null,
)

/** `GET /tv/channels`: all channels in list order. */
@Serializable
data class ChannelList(
    val channels: List<Channel> = emptyList(),
    /** Playing now. */
    val current: Long? = null,
    /** Watched last. */
    val last: Long? = null,
    val guide: GuideInfo = GuideInfo(),
)

/**
 * What importing a channel playlist did: [channels] in the playlist, of
 * which [kept] were known before (keeping their ID, place and hidden flag)
 * and [added] new; [removed] from the list; [skipped] playlist entries
 * that are no playable stream (or over the limit).
 */
@Serializable
data class ChannelImport(
    val channels: Int = 0,
    val kept: Int = 0,
    /** New in the list. */
    val added: Int = 0,
    val removed: Int = 0,
    val skipped: Int = 0,
)

/** The channel just added. */
@Serializable
data class ChannelAdded(val channel: Channel)

/** A channel as edited in the app (empty: none). */
data class ChannelEdit(
    val name: String = "",
    val url: String = "",
    val group: String = "",
    val epgId: String = "",
    val logo: String = "",
) {
    companion object {
        fun of(c: Channel) = ChannelEdit(c.name, c.url, c.group.orEmpty(), c.epgId.orEmpty(), c.logo.orEmpty())
    }
}

/** A channel of the programme guide, with the player's channels it is paired with now. */
@Serializable
data class GuideChannel(val id: String, val names: List<String> = emptyList(), val paired: List<Long> = emptyList())

/** The guide's channels, and when the guide was fetched (Unix seconds; 0: none). */
@Serializable
data class GuideChannels(val channels: List<GuideChannel> = emptyList(), val fetched: Long = 0)

/** Lights: music settings, Zigbee devices and groups (`GET /lights`). */
@Serializable
data class LightsInfo(
    val enabled: Boolean = false,
    /** Follow the music with this room's lights. */
    val room: Long? = null,
    val settings: LightsSettings = LightsSettings(),
    val status: LightsStatus = LightsStatus(),
    /** Seconds in which new devices may still join. */
    @SerialName("permit_join") val permitJoin: Int = 0,
    val devices: List<LightDevice> = emptyList(),
    val groups: List<LightGroup> = emptyList(),
    /** After assigning a remote: why binding it failed (asleep?). */
    @SerialName("bind_error") val bindError: String? = null,
    /** After creating a group or scene: its ID. */
    val group: Long? = null,
    val scene: Long? = null,
    /** Palettes for atmospheres, in order (those prmp comes with first, unless deleted). */
    val palettes: List<LightPalette> = emptyList(),
    /** After creating a palette: its ID. */
    val palette: String? = null,
    /** Routines. */
    val routines: List<LightRoutine> = emptyList(),
    /** After creating a routine: its ID. */
    val routine: Long? = null,
    /** The player's clock. */
    val clock: LightsClock? = null,
) {
    /** The groups that are rooms. */
    val rooms: List<LightGroup> get() = groups.filter { it.room }
    fun device(ieee: String) = devices.firstOrNull { it.ieee == ieee }
    fun byName(name: String) = devices.firstOrNull { it.name == name }
    fun group(id: Long) = groups.firstOrNull { it.id == id }
    fun palette(id: String) = palettes.firstOrNull { it.id == id }
    fun routineById(id: Long) = routines.firstOrNull { it.id == id }
    /** The routine running in a room, if any. */
    fun runningIn(room: Long) = routines.firstOrNull { it.running != null && room in it.rooms }
}

/** Whether the player's clock is synchronised ([synced] null: unknown), and its time now (Unix seconds). */
@Serializable
data class LightsClock(val synced: Boolean? = null, val now: Long = 0)

/**
 * A routine: [action] in [rooms] at [time] on [days] (ISO weekdays, 1 =
 * Monday) or on [date]; without a time only by hand.
 */
@Serializable
data class LightRoutine(
    val id: Long = 0,
    val name: String = "",
    val enabled: Boolean = true,
    val rooms: List<Long> = emptyList(),
    val action: RoutineAction = RoutineAction(),
    /** "HH:MM". */
    val time: String? = null,
    val days: List<Int> = emptyList(),
    /** "YYYY-MM-DD": once. */
    val date: String? = null,
    @SerialName("only_if_off") val onlyIfOff: Boolean = false,
    /** Minutes after the end after which the rooms go off, unless touched. */
    @SerialName("off_after") val offAfter: Int? = null,
    val next: RoutineNext? = null,
    /** The next run is skipped; [after] is the one after it. */
    val skipped: Boolean = false,
    val after: RoutineNext? = null,
    val running: RoutineRunning? = null,
) {
    val fades: Boolean get() = action.kind == RoutineAction.WAKE_UP || action.kind == RoutineAction.SLEEP
}

/**
 * What a routine does: [kind] wake_up (fade in over [minutes] from
 * [startBrightness] to [brightness] and [colorTemp] mired), sleep (fade
 * out over [minutes]), scene ([scene]), atmosphere ([palette]) or off.
 */
@Serializable
data class RoutineAction(
    val kind: String = OFF,
    val minutes: Int? = null,
    val brightness: Int? = null,
    @SerialName("color_temp") val colorTemp: Int? = null,
    @SerialName("start_brightness") val startBrightness: Int? = null,
    val scene: Long? = null,
    val palette: String? = null,
) {
    companion object {
        const val WAKE_UP = "wake_up"
        const val SLEEP = "sleep"
        const val SCENE = "scene"
        const val ATMOSPHERE = "atmosphere"
        const val OFF = "off"
    }
}

/** A run: the fade's start and [at] its end (Unix seconds). */
@Serializable
data class RoutineNext(val at: Long = 0, val start: Long = 0)

/** A run under way; [progress] 0–1 of the fade; [tryIt] a try, the lights are put back after it. */
@Serializable
data class RoutineRunning(
    @SerialName("start_ms") val startMs: Long = 0,
    @SerialName("end_ms") val endMs: Long = 0,
    @SerialName("off_ms") val offMs: Long? = null,
    @SerialName("try") val tryIt: Boolean = false,
    val progress: Double = 0.0,
)

/**
 * How the lights follow the music: [effect] scene, ambient, pulse or mood;
 * [intensity] 0–1; [lights] Zigbee2MQTT names in the order they stand;
 * [leadMs] how much earlier than the sound commands are sent (−1000…2000;
 * negative if the soundbar is slower than the lights).
 */
@Serializable
data class LightsSettings(
    val effect: String = "scene",
    val intensity: Float = 0.6f,
    val lights: List<String> = emptyList(),
    @SerialName("lead_ms") val leadMs: Int = 120,
)

/** GET lights/diagnostics: what happens to the light commands. */
@Serializable
data class LightsDiagnostics(
    /** Zigbee problems are sent as `lights_problem` events. */
    val debug: Boolean = false,
    @SerialName("debug_left_s") val debugLeftS: Long? = null,
    val settings: DiagSettings? = null,
    val music: MusicStats? = null,
    val test: LightsTest? = null,
    /** Only with prmp's own coordinator. */
    val zigbee: ZigbeeDiag? = null,
)

/** The settings the diagnostics were taken with (see [LightsSettings]). */
@Serializable
data class DiagSettings(
    val enabled: Boolean = false,
    val effect: String = "scene",
    @SerialName("lead_ms") val leadMs: Int = 0,
    val lights: List<String> = emptyList(),
)

/** Counts of light commands while following the music, over [seconds]. */
@Serializable
data class MusicStats(
    val seconds: Long = 0,
    val sent: Long = 0,
    @SerialName("dropped_late") val droppedLate: Long = 0,
    @SerialName("dropped_budget") val droppedBudget: Long = 0,
    val deferred: Long = 0,
    @SerialName("dropped_pace") val droppedPace: Long = 0,
    val slowed: Long = 0,
    @SerialName("pace_ms") val paceMs: Long = 0,
    val effect: EffectStats = EffectStats(),
    val grid: GridInfo? = null,
)

/** Counts of what the effect heard and did (onsets, pulses). */
@Serializable
data class EffectStats(
    val onsets: Long = 0,
    @SerialName("strong_onsets") val strongOnsets: Long = 0,
    @SerialName("grid_pulses") val gridPulses: Long = 0,
    @SerialName("onset_pulses") val onsetPulses: Long = 0,
    @SerialName("onset_pulses_behind") val onsetPulsesBehind: Long = 0,
    @SerialName("too_close") val tooClose: Long = 0,
)

/** The beat grid found: [bpm], [confidence] 0–1, [used] whether it is good enough to follow. */
@Serializable
data class GridInfo(val bpm: Double = 0.0, val confidence: Double = 0.0, val used: Boolean = false)

/** A test of the lights (`POST /lights/test`) and its result so far; [seconds] of [length]. */
@Serializable
data class LightsTest(
    /** sync or rate. */
    val kind: String = "",
    /** running, done, stopped, interrupted, no_sound, no_lights. */
    val state: String = "",
    val seconds: Double = 0.0,
    val length: Double = 0.0,
    val done: Int = 0,
    val changes: Int = 0,
    @SerialName("lead_ms") val leadMs: Int = 0,
    val steps: List<TestStep> = emptyList(),
)

/** One step of a rate test: commands per second ([rate]) and what became of them. */
@Serializable
data class TestStep(
    val rate: Double = 0.0,
    val due: Int = 0,
    val sent: Int = 0,
    val delivered: Int = 0,
    val failed: Int = 0,
    val unconfirmed: Int = 0,
    val late: Int = 0,
    val missed: Int = 0,
    val errors: Map<String, Int> = emptyMap(),
    val latency: Latency = Latency(),
    val readback: List<Readback> = emptyList(),
)

/** Delivery times in ms; null without data. */
@Serializable
data class Latency(
    @SerialName("median_ms") val medianMs: Long? = null,
    @SerialName("p90_ms") val p90Ms: Long? = null,
    @SerialName("max_ms") val maxMs: Long? = null,
)

/** A light's level read back after a test, against the one expected. */
@Serializable
data class Readback(
    val light: String = "",
    val level: Int? = null,
    val expected: Int? = null,
    val ok: Boolean? = null,
    val error: String? = null,
)

/** prmp's own Zigbee coordinator: what was sent, delivered and failed over [seconds]. */
@Serializable
data class ZigbeeDiag(
    val connected: Boolean = false,
    val seconds: Long = 0,
    val sent: Long = 0,
    val delivered: Long = 0,
    /** Failures by kind (no_aps_ack, channel_busy, no_route, …). */
    val failed: Map<String, Long> = emptyMap(),
    val latency: Latency = Latency(),
    @SerialName("slot_waits") val slotWaits: Long = 0,
    /** Changes merged into one still waiting to be sent. */
    val merged: Long = 0,
    val disconnects: Int = 0,
    val devices: List<ZigbeeDeviceDiag> = emptyList(),
    val problems: List<ZigbeeProblem> = emptyList(),
)

/** One Zigbee device's counts and radio quality ([lqi] 0–255, [rssi] in dBm). */
@Serializable
data class ZigbeeDeviceDiag(
    val name: String = "",
    val sent: Long = 0,
    val delivered: Long = 0,
    val failed: Long = 0,
    val latency: Latency = Latency(),
    val lqi: Int? = null,
    val rssi: Int? = null,
    @SerialName("heard_s_ago") val heardSAgo: Long? = null,
)

/** [at]: Unix milliseconds. */
@Serializable
data class ZigbeeProblem(val at: Long = 0, val target: String = "", val what: String = "")

/**
 * [connected] to Zigbee2MQTT or the coordinator; [active] the lights are
 * being driven by the music; [suspended] handed back for now (e.g. during
 * a video); [bpm] the tempo followed, if one was found.
 */
@Serializable
data class LightsStatus(
    val connected: Boolean = false,
    val active: Boolean = false,
    val suspended: Boolean = false,
    val bpm: Double? = null,
)

/** A Zigbee device known to the player, by its Zigbee2MQTT [name] and [ieee] address. */
@Serializable
data class LightDevice(
    val name: String,
    val ieee: String = "",
    /** light, remote, switch, sensor or other. */
    val kind: String = "other",
    val vendor: String? = null,
    val model: String? = null,
    val description: String? = null,
    val color: Boolean = false,
    val brightness: Boolean = false,
    /** Colour temperature range [min, max] in mired. */
    @SerialName("color_temp") val colorTemp: List<Int>? = null,
    val battery: Boolean = false,
    /** A remote's or switch's actions as Zigbee2MQTT names them (on, brightness_move_up, ...). */
    val actions: List<String> = emptyList(),
    /** False: Zigbee2MQTT does not know the model. */
    val supported: Boolean = true,
    /** False: the device has not finished joining. */
    val interviewed: Boolean = true,
    val state: LightState? = null,
    /** The room (group ID) it is in. */
    val room: Long? = null,
) {
    val isLight: Boolean get() = kind == "light"
    val isRemote: Boolean get() = kind == "remote"
    val switchable: Boolean get() = kind == "light" || kind == "switch"
}

/**
 * A device's last reported state: [state] "ON" or "OFF", [brightness]
 * 0–254, [colorTemp] in mired, [battery] in percent, [linkquality] 0–255.
 */
@Serializable
data class LightState(
    val state: String? = null,
    val brightness: Int? = null,
    @SerialName("color_temp") val colorTemp: Int? = null,
    /** Display colour, `#rrggbb`. */
    val rgb: String? = null,
    val battery: Int? = null,
    val linkquality: Int? = null,
) {
    val on: Boolean get() = state == "ON"
}

/** A Zigbee group: a room ([room]) or another group, with its [members] (device names). */
@Serializable
data class LightGroup(
    val id: Long = 0,
    val name: String,
    val members: List<String> = emptyList(),
    val room: Boolean = false,
    val remotes: List<String> = emptyList(),
    val scenes: List<LightScene> = emptyList(),
    /** The scene last recalled, while the lights were not changed otherwise. */
    val scene: Long? = null,
    /** The atmosphere running in this room. */
    val atmosphere: RoomAtmosphere? = null,
    /** Palettes (IDs) this room offers as shortcuts on the rooms overview. */
    val shortcuts: List<String> = emptyList(),
    val state: GroupState = GroupState(),
)

/** On if any member is on; [brightness] the brightest lit member's (0–254). */
@Serializable
data class GroupState(val on: Boolean = false, val brightness: Int? = null)

/** A scene stored in a group. */
@Serializable
data class LightScene(val id: Long, val name: String)

/** An online video (or online playlist) as the player lists it; favourites and history add their fields. */
@Serializable
data class OnlineItem(
    val url: String,
    val title: String = "",
    /** The site's id of the video. */
    val id: String? = null,
    /** Channel or uploader. */
    val channel: String? = null,
    @SerialName("duration_ms") val durationMs: Long? = null,
    /** Picture address on the web. */
    val thumbnail: String? = null,
    /** "video" or "playlist". */
    val kind: String = "video",
    val live: Boolean = false,
    @SerialName("resume_ms") val resumeMs: Long? = null,
    /** A favourite's id. */
    @SerialName("fav_id") val favId: Long? = null,
    /** When it was played (history; Unix seconds). */
    val played: Long? = null,
    /** When it was broadcast (Mediathek programmes; Unix seconds). */
    val aired: Long? = null,
    /** What it is about (Mediathek programmes). */
    val description: String? = null,
    /** The programme's page (Mediathek programmes); the player has its picture. */
    val page: String? = null,
    /** The broadcaster does not send it to where the player is (Mediathek programmes just found). */
    val blocked: Boolean = false,
) {
    val isPlaylist: Boolean get() = kind == "playlist"
}

/** `status.video.online`: what plays and its place in the list. */
@Serializable
data class OnlineNow(
    val url: String = "",
    val channel: String? = null,
    val thumbnail: String? = null,
    val live: Boolean = false,
    val index: Int = 0,
    val count: Int = 1,
    /** The list's name. */
    val list: String? = null,
    /** One of the player's online playlists. */
    val playlist: Long? = null,
    /** A playlist (the player's or an online one), not search results, favourites or recent videos: with autoplay, its videos follow each other. */
    @SerialName("is_playlist") val isPlaylist: Boolean = false,
)

/** Search results of an online video site ([kind] video or playlist). */
@Serializable
data class OnlineSearch(val query: String = "", val kind: String = "video", val results: List<OnlineItem> = emptyList())

/** What an address is: a video ([entries] empty) or a playlist with its videos. */
@Serializable
data class OnlineResolved(val item: OnlineItem, val entries: List<OnlineItem> = emptyList(), val start: Int = 0)

/** Online videos kept as favourites. */
@Serializable
data class OnlineFavorites(val favorites: List<OnlineItem> = emptyList())

/** Online videos played, newest first. */
@Serializable
data class OnlineHistory(val history: List<OnlineItem> = emptyList())

/** One of the player's online playlists without its entries; [version] as for [PlaylistSummary]. */
@Serializable
data class OnlinePlaylistInfo(
    val id: Long,
    val name: String,
    val length: Int = 0,
    @SerialName("duration_ms") val durationMs: Long = 0,
    val thumbnail: String? = null,
    val version: Long = 0,
    /** The online playlist it was taken from (its address): it can be updated from there. */
    val source: String? = null,
)

/** All online playlists. */
@Serializable
data class OnlinePlaylists(val playlists: List<OnlinePlaylistInfo> = emptyList())

/** An online playlist with its entries in order. */
@Serializable
data class OnlinePlaylistDetail(val playlist: OnlinePlaylistInfo, val entries: List<OnlineItem> = emptyList())

/**
 * How fast an atmosphere changes: 0 (very slow) to 1 (very fast), on a
 * logarithmic scale from a change every [SLOWEST_S] to one every
 * [FASTEST_S] seconds per light (as the player's `Speed`).
 */
object AtmosphereSpeed {
    const val SLOWEST_S = 60.0
    const val FASTEST_S = 2.0
    /** A change every 10 s, as the player's default. */
    const val MEDIUM = 0.527f

    /** Seconds between a light's changes at [speed]. */
    fun period(speed: Float): Double = SLOWEST_S * Math.pow(FASTEST_S / SLOWEST_S, speed.coerceIn(0f, 1f).toDouble())
}

/** An atmosphere running in a room; [speed]: see [AtmosphereSpeed]. */
@Serializable
data class RoomAtmosphere(
    val palette: String,
    val speed: Float = AtmosphereSpeed.MEDIUM,
    val brightness: Int = 170,
    val depth: Float = 0.5f,
    val name: String? = null,
    /** The music has (some of) its lights for now. */
    val paused: Boolean = false,
)

/** Colours an atmosphere drifts through, with its defaults. */
@Serializable
data class LightPalette(
    val id: String,
    val name: String,
    /** `#rrggbb`. */
    val colors: List<String> = emptyList(),
    val speed: Float = AtmosphereSpeed.MEDIUM,
    val brightness: Int = 170,
    val depth: Float = 0.5f,
    /** One prmp comes with (it can be changed, deleted and restored). */
    val builtin: Boolean = false,
    /** A built-in one with a name of the user's (else the app names it by its ID). */
    val renamed: Boolean = false,
    /** A built-in one that differs from how prmp comes with it. */
    val changed: Boolean = false,
)

/** An internet radio station: a search result, a favourite or one played lately. */
@Serializable
data class RadioStation(
    val name: String = "",
    /** The stream address. */
    val url: String,
    /** The radio-browser.info id. */
    val uuid: String? = null,
    val homepage: String? = null,
    /** The logo on the web (search results; the player keeps favourites' logos). */
    val favicon: String? = null,
    val country: String? = null,
    val countrycode: String? = null,
    val language: String? = null,
    val tags: List<String> = emptyList(),
    val codec: String? = null,
    /** kbit/s. */
    val bitrate: Int? = null,
    val hls: Boolean = false,
    /** A favourite's id. */
    @SerialName("fav_id") val favId: Long? = null,
    /** The player has the favourite's logo. */
    @SerialName("has_logo") val hasLogo: Boolean = false,
    /** When it was played (recent list; Unix seconds). */
    val played: Long? = null,
) {
    /** Whether [other] is the same station: by its address, or by its id in the directory. */
    fun sameAs(other: RadioStation): Boolean = url == other.url || (uuid != null && uuid == other.uuid)
}

/** `status.radio`. */
@Serializable
data class RadioNow(
    val station: RadioStation,
    /** What plays now, as the station says (ICY title). */
    val title: String? = null,
    val codec: String? = null,
    val bitrate: Int? = null,
    /** loading, playing, buffering, reconnecting, paused or error. */
    val state: String = "loading",
    val error: String? = null,
) {
    /** Sound comes, or is about to (not paused or failed). */
    val running: Boolean get() = state != "paused" && state != "error"
}

/** The radio favourites, in their order. */
@Serializable
data class RadioFavorites(val favorites: List<RadioStation> = emptyList())

/** Stations played lately, newest first. */
@Serializable
data class RadioRecent(val recent: List<RadioStation> = emptyList())

/** Stations found at radio-browser.info for [query]. */
@Serializable
data class RadioSearch(val query: String = "", val stations: List<RadioStation> = emptyList())

/** `status.web`: the page open on the TV. */
@Serializable
data class WebNow(
    /** The bookmark it was opened from (null: an address). */
    val bookmark: Long? = null,
    val name: String = "",
    /** The address opened. */
    val url: String = "",
    /** The page shown now: its title and address (without query and fragment). */
    val title: String = "",
    val page: String = "",
    /** The page's full address. */
    val address: String = "",
    /** Back and forward lead somewhere. */
    val back: Boolean = true,
    val forward: Boolean = false,
    /** A video (or audio) is on the page. */
    val media: Boolean = false,
    val playing: Boolean = false,
    val paused: Boolean = false,
    val fullscreen: Boolean = false,
    /** The player has taken the page over (full screen, or its stream to mpv); until then the user chooses. */
    val watching: Boolean = false,
    /** The page's stream goes to mpv once watched. */
    val handoff: Boolean = false,
)

/** A web page kept on the player. */
@Serializable
data class WebBookmark(
    val id: Long = 0,
    val name: String = "",
    val url: String = "",
    /** auto, video, off, key:KEY or click:CSS-SELECTOR. */
    val fullscreen: String = "auto",
    /** browser, or mpv: the page's stream is handed to mpv. */
    val play: String = "browser",
    /** confirm: the player takes over once the user says so ("Watch on the TV"); auto: as soon as a video plays. */
    val start: String = "confirm",
)

/** The web bookmarks, in their order. */
@Serializable
data class WebBookmarks(val bookmarks: List<WebBookmark> = emptyList())

/** `GET /tv/teletext`: a channel's teletext. */
@Serializable
data class TeletextInfo(
    val channel: Long = 0,
    val name: String = "",
    /** `stream` (read from the channel's stream) or `web` (the broadcaster's web site, [site]). */
    val source: String = "stream",
    /** `starting`, `receiving`, `no_teletext` or `ended` (then [message] says why). */
    val state: String = "starting",
    val message: String? = null,
    @SerialName("initial_page") val initialPage: Int = 100,
    /** The pages received (stream) or fetched (web) so far. */
    val pages: List<Int> = emptyList(),
)

/** A row: 40 characters, and per cell one hex digit each of foreground, background and flags. */
@Serializable
data class TeletextRow(val text: String = "", val fg: String = "", val bg: String = "", val flags: String = "")

/** `GET /tv/teletext/page/{n}`: a page, or (`found` false) its header while it is looked for. */
@Serializable
data class TeletextPage(
    val number: Int = 100,
    val found: Boolean = false,
    /** The subpage shown; 0: the page has none. */
    val sub: Int = 0,
    val subpages: List<Int> = emptyList(),
    val rows: List<TeletextRow> = emptyList(),
    /** Red, green, yellow, blue, index (null: none). */
    val links: List<Int?> = emptyList(),
    val version: Long = 0,
    /** Not on the web: the next page there is. */
    val next: Int? = null,
    val channel: Long = 0,
    val source: String = "stream",
    val state: String = "starting",
    val message: String? = null,
)

@Serializable
data class TeletextStep(val page: Int? = null)

// ---- information pages ----

/** A place chosen for an information page. */
@Serializable
data class InfoPlace(val name: String, val lat: Double, val lon: Double)

/** A football league: the provider's short name ("bl1") and what to call it. */
@Serializable
data class InfoLeague(val key: String, val name: String)

/**
 * Something on an information page. [kind] says what, and which of the
 * others there are (the rest null): `weather` ([place], [days], [hours] of
 * the graph, [radar], [warnings]), `football` ([leagues], [table], the
 * favourite [teams] by name and whether they [highlight] in the table), `fuel` ([place], [km], [fuel]: e5, e10 or diesel), `traffic` ([place], [km],
 * [works]: roadworks too, [reports]: traffic jams too).
 */
@Serializable
data class InfoItem(
    val kind: String,
    val place: InfoPlace? = null,
    val days: Int? = null,
    val hours: Int? = null,
    val radar: Boolean? = null,
    val warnings: Boolean? = null,
    val leagues: List<InfoLeague>? = null,
    val table: Boolean? = null,
    val teams: List<String>? = null,
    val highlight: Boolean? = null,
    val km: Double? = null,
    val fuel: String? = null,
    val works: Boolean? = null,
    val reports: Boolean? = null,
)

/** An information page. */
@Serializable
data class InfoPage(val name: String, val items: List<InfoItem>)

/** `GET /info`: the information pages as they are set up. */
@Serializable
data class InfoSettings(
    val pages: List<InfoPage> = emptyList(),
    /** Minutes after the last key until a page closes by itself; 0: it stays. */
    @SerialName("close_after") val closeAfter: Int = 10,
    /** Whether the player has a key for the fuel prices (it is never given back). */
    @SerialName("has_fuel_key") val hasFuelKey: Boolean = false,
    @SerialName("max_pages") val maxPages: Int = 4,
    @SerialName("max_items") val maxItems: Int = 4,
)

/** `GET /info/views`: what the app needs to move through a page. */
@Serializable
data class InfoViews(
    /** Where the items are in the page's picture: left, top, width, height, from 0 to 1. */
    val tiles: List<List<Float>> = emptyList(),
    val view: Int = 0,
    /** The names of the item's views. */
    val views: List<String> = emptyList(),
    /** How many steps (parts of a list, sizes of a map) each view has. */
    val steps: List<Int> = emptyList(),
)

/** A place found by name or postal code. */
@Serializable
data class InfoFound(val name: String = "", val region: String = "", val lat: Double = 0.0, val lon: Double = 0.0)

@Serializable
data class InfoPlaces(val places: List<InfoFound> = emptyList())

/** The football leagues the provider has. */
@Serializable
data class InfoLeagues(val leagues: List<InfoLeague> = emptyList())

/** The teams of a football league, by name. */
@Serializable
data class InfoTeams(val teams: List<String> = emptyList())

/** `GET /keys`: what the keys of remote controls do and can do; texts in the language asked for. */
@Serializable
data class RemoteKeys(
    /** The keys that are assigned to something. */
    val assigned: List<AssignedKey> = emptyList(),
    /** The keys the player knows by name; others get a name once they are pressed. */
    val keys: List<NamedText> = emptyList(),
    val groups: List<NamedText> = emptyList(),
    val actions: List<KeyAction> = emptyList(),
    /** What an action can be given, by [KeyValue.of]: channels, playlists, scenes and so on. */
    val choices: Map<String, List<KeyChoice>> = emptyMap(),
    /** Seconds the digits of a channel number wait for more. */
    @SerialName("number_wait") val numberWait: Double = 2.0,
    /** Seconds after which a key held down is a long press. */
    @SerialName("long_press") val longPress: Double = 0.6,
    /** Whether the TV's remote is listened to. */
    val tv: Boolean = false,
    /** The remote controls connected to the player itself. */
    val remotes: List<String> = emptyList(),
) {
    /** What [key] (`red`, `red_long`) is assigned to, if to anything. */
    fun of(key: String): AssignedKey? = assigned.firstOrNull { it.key == key }
}

/** A name and what people call it. */
@Serializable
data class NamedText(val name: String, val text: String = "")

/** One key's assignment. */
@Serializable
data class AssignedKey(
    /** The key's name, with `_long` for holding it down. */
    val key: String,
    /** The key's name alone. */
    val of: String = key,
    val long: Boolean = false,
    @SerialName("key_text") val keyText: String = key,
    /** What the key alone is called. */
    @SerialName("of_text") val ofText: String = keyText,
    /** The action with its value: `channel:Arte`. */
    val action: String = "",
    val text: String = action,
    /** `app`, or `config` for the player's configuration file. */
    val by: String = "app",
)

/** Something a key can do. */
@Serializable
data class KeyAction(
    val name: String,
    val group: String = "",
    /** What it is called without a value. */
    val text: String = name,
    /** What the list calls it, where a value can still be chosen. */
    val list: String = text,
    /** The value it takes, if it takes one. */
    val value: KeyValue? = null,
    /** Shown once for each thing it can be given, instead of itself: the action with its value, and what it is called. */
    val each: List<NamedText>? = null,
    /** Whether the part of the player it belongs to is switched on. */
    val available: Boolean = true,
)

/** The value an action takes: `number` from [min] to [max], or a `name` out of [RemoteKeys.choices]. */
@Serializable
data class KeyValue(
    val kind: String,
    val of: String = "",
    /** The action does nothing without one. */
    val needed: Boolean = false,
    /** The number taken without one. */
    val usual: Long? = null,
    val min: Long = 0,
    val max: Long = 0,
    val unit: String = "",
)

@Serializable
data class KeyChoice(val value: String, val text: String = value)

/** `POST /keys/learn`: the key that was pressed; [key] null: none came. */
@Serializable
data class LearntKey(
    val key: String? = null,
    val of: String = "",
    val long: Boolean = false,
    @SerialName("of_text") val ofText: String = "",
    /** The remote control's name; null: the TV's. */
    val remote: String? = null,
)

// ---- photos ----

/**
 * A photo of the player's library: [file] its path in there, [width] and
 * [height] its size upright, [taken] when it was taken by the camera's clock
 * (`2026-07-12T12:39:10`), [version] a text that changes with the file. The
 * rest is for one in an album: its place [index] (from 0), how it is turned
 * ([rotate], clockwise) and cropped ([crop]: left, top, right and bottom of
 * the turned photo, from 0 to 1; null: all of it) there, its [caption], and
 * whether the album's photo is still what it was ([state]).
 */
@Serializable
data class Photo(
    val file: String,
    val width: Int? = null,
    val height: Int? = null,
    val taken: String? = null,
    val version: String? = null,
    val index: Int = 0,
    val rotate: Int = 0,
    val crop: List<Float>? = null,
    val caption: String? = null,
    val state: String = "ok",
) {
    /** It has another size than when it was turned or cropped in the album: that is set aside. */
    val changed: Boolean get() = state == "changed"

    /** It is not in the library (any more). */
    val missing: Boolean get() = state == "missing"

    /** The file's name. */
    val name: String get() = file.substringAfterLast('/')

    /** The folder it is in, within the library ("": the library itself). */
    val folder: String get() = file.substringBeforeLast('/', "")
}

/** How a slideshow goes: [seconds] for each photo, [fade] into the next, [captions] at the start of each, [shuffle], and the [order] of a folder's photos (taken, name or modified). */
@Serializable
data class SlideshowSettings(
    val seconds: Int = 8,
    val fade: Boolean = true,
    val captions: Boolean = true,
    val shuffle: Boolean = false,
    val order: String = "taken",
)

/** A file that is no photo the player can read, or an album ([id]) it cannot, and [why]. */
@Serializable
data class UnreadablePhoto(val file: String = "", val id: String = "", val why: String = "")

/** Whether the player is looking through the photo library; [seen] files so far, [read] of them new or changed. */
@Serializable
data class PhotoScan(val scanning: Boolean = false, val seen: Int = 0, val read: Int = 0)

/** `GET /photos`: the settings of the slideshow, and what the library has: [photos] in all, [loose] of them in no album. */
@Serializable
data class PhotosInfo(
    val settings: SlideshowSettings = SlideshowSettings(),
    val photos: Int = 0,
    val loose: Int = 0,
    val uploads: String? = null,
    val unreadable: List<UnreadablePhoto> = emptyList(),
    @SerialName("unreadable_albums") val unreadableAlbums: List<UnreadablePhoto> = emptyList(),
    val scan: PhotoScan = PhotoScan(),
)

/** A folder in a folder of the photo library: [folder] its path, [photos] counted with those of its own folders. */
@Serializable
data class PhotoFolderEntry(val folder: String, val name: String = "", val photos: Int = 0, val cover: Photo? = null)

/** A folder of the photo library: the [folders] and [photos] right in it. */
@Serializable
data class PhotoFolder(
    val folder: String = "",
    val folders: List<PhotoFolderEntry> = emptyList(),
    val photos: List<Photo> = emptyList(),
)

/** Photos on their own (`GET /photos/loose`). */
@Serializable
data class PhotoList(val photos: List<Photo> = emptyList())

/**
 * An album of photos: [version] changes with every change of it (sent back
 * with edits, as with playlists), [photos] counts all of them, [missing] and
 * [changed] those of them that are ([Photo.state]); [folder] is the folder
 * it was made from, and [new] how many photos there it does not know yet;
 * [cover] is its first photo that is there. One of a [library] belongs to
 * the person whose library that is: only their devices may change it, of
 * which this is one if it is [changeable] (null: the player does not say).
 */
@Serializable
data class PhotoAlbum(
    val id: String,
    val library: String? = null,
    val changeable: Boolean? = null,
    val title: String = "",
    val version: Long = 0,
    val photos: Int = 0,
    val missing: Int = 0,
    val changed: Int = 0,
    val folder: String? = null,
    val new: Int = 0,
    val cover: Photo? = null,
)

/** All albums of photos (`GET /photos/albums`). */
@Serializable
data class PhotoAlbumList(val albums: List<PhotoAlbum> = emptyList())

/** An album with its [photos] in order, and those [new] in the folder it was made from. */
@Serializable
data class PhotoAlbumDetail(val album: PhotoAlbum, val photos: List<Photo> = emptyList(), val new: List<Photo> = emptyList())

/**
 * The player's copy of the photo library somebody has on their computer:
 * [name] is mostly theirs, [device] the computer's; [complete] says when the
 * copy last had all of the library (Unix seconds, 0: not yet). It is the
 * [folder] on the player; [changed] of its [albums] were changed there, and
 * the computer does not know that yet. [yours]: this device may change them.
 */
@Serializable
data class PhotoLibrary(
    val name: String,
    val device: String = "",
    val complete: Long = 0,
    val folder: String = "",
    val photos: Int = 0,
    val albums: Int = 0,
    val changed: Int = 0,
    val yours: Boolean = false,
)

/** All copies of photo libraries (`GET /photos/libraries`). */
@Serializable
data class PhotoLibraryList(val libraries: List<PhotoLibrary> = emptyList())

/** Of the photos asked about, one the library has: at [file] (null: it was there once). */
@Serializable
data class KnownPhoto(val fingerprint: String, val file: String? = null)

@Serializable
data class KnownPhotos(val known: List<KnownPhoto> = emptyList())

/** The folder [name] of a device that uploads: [photos] wait in it for [library] (null: nobody has said whose they are); [you]: this device's. */
@Serializable
data class UploadSender(val name: String, val photos: Int = 0, val library: String? = null, val you: Boolean = false)

@Serializable
data class UploadSenders(val senders: List<UploadSender> = emptyList())

/** Where a photo sent to the player is; not [stored]: it was there already. */
@Serializable
data class UploadedPhoto(val file: String = "", val stored: Boolean = true)
