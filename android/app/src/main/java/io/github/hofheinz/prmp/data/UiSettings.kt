package io.github.hofheinz.prmp.data

import android.content.Context
import androidx.core.content.edit
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/**
 * What tapping a track in the library, search results or a playlist does
 * (also the long press, [UiPrefs.longPress]). Stored by name: renaming an
 * entry needs a settings migration.
 */
enum class TapAction {
    /** Replace the queue with the album/playlist/list, starting at this track. */
    PLAY_FROM_HERE,

    /** Insert after the current track and play it; the queue stays. */
    PLAY_NOW,
    /** Insert after the current track. */
    PLAY_NEXT,
    /** Add at the end of the queue. */
    ADD_TO_QUEUE,
    /** Open the track's menu. */
    SHOW_MENU,
    /** Open the track's information. */
    SHOW_INFO,
    /** Choose a playlist to add it to. */
    ADD_TO_PLAYLIST,
    /** Make it a favourite, or no longer one. */
    FAVORITE,
}

/** Long press on an entry in the queue or a playlist (stored by name, as [TapAction]). */
enum class QueueLongPress {
    /** Long press and drag to move the entry (default). */
    REORDER,
    SHOW_MENU,
    PLAY_NOW,
    PLAY_NEXT,
    MOVE_TO_END,
    REMOVE,
    FAVORITE,
    SHOW_INFO,
    ;

    /** The same action as a swipe, if there is one. */
    fun asSwipe(): SwipeAction? = when (this) {
        PLAY_NOW -> SwipeAction.PLAY_NOW
        PLAY_NEXT -> SwipeAction.PLAY_NEXT
        MOVE_TO_END -> SwipeAction.MOVE_TO_END
        REMOVE -> SwipeAction.REMOVE
        FAVORITE -> SwipeAction.FAVORITE
        SHOW_INFO -> SwipeAction.SHOW_INFO
        REORDER, SHOW_MENU -> null
    }
}

/** What swiping a queue or playlist entry does (stored by name; [NONE]: that direction does nothing). */
enum class SwipeAction { NONE, REMOVE, PLAY_NOW, PLAY_NEXT, MOVE_TO_END, FAVORITE, SHOW_INFO }

/** Buttons of the "Now playing" screens (music, videos, live TV, radio); stored by name. */
enum class NowButton {
    SHUFFLE, PREVIOUS, PLAY_PAUSE, NEXT, REPEAT, STOP, FAVORITE, INFO, ADD_TO_PLAYLIST, VOLUME, LYRICS,

    /** Live TV: back to the channel watched before. */
    LAST_CHANNEL,

    /** Switches the TV off and on. */
    TV_OFF,

    /** Shows an information page on the TV, or takes it off. */
    INFO_PAGE,
}

/**
 * Layout of the "Now playing" screen: the shown buttons, row by row. A row
 * may be empty while it is being filled in the editor; the screen leaves it
 * out.
 */
data class NowLayout(val rows: List<List<NowButton>>, val details: Boolean) {
    /** All shown buttons, row after row. */
    val buttons: List<NowButton> get() = rows.flatten()

    /** As stored: rows separated by `|`, buttons by `,`. */
    fun encodeRows(): String = rows.joinToString("|") { r -> r.joinToString(",") { it.name } }

    companion object {
        /** Three rows: transport, favourite/last channel/stop/info/lyrics/information page/TV off, volume; details shown. */
        val DEFAULT = NowLayout(
            listOf(
                listOf(NowButton.SHUFFLE, NowButton.PREVIOUS, NowButton.PLAY_PAUSE, NowButton.NEXT, NowButton.REPEAT),
                listOf(NowButton.FAVORITE, NowButton.LAST_CHANNEL, NowButton.STOP, NowButton.INFO, NowButton.LYRICS, NowButton.INFO_PAGE, NowButton.TV_OFF),
                listOf(NowButton.VOLUME),
            ),
            details = true,
        )

        /** [DEFAULT]'s rows until 0.8.32. */
        private val DEFAULT_6 = DEFAULT.rows.map { r -> r - NowButton.LAST_CHANNEL - NowButton.TV_OFF - NowButton.INFO_PAGE }

        /**
         * Rows arranged before 0.8.33 with the two buttons new then: the
         * last channel before stop and TV off at the end of stop's row, or
         * both at the end of the last row if stop is hidden.
         */
        fun withTvButtons(rows: List<List<NowButton>>): List<List<NowButton>> {
            var out = rows
            val row = NowRows.rowOf(out, NowButton.STOP)
            if (NowRows.rowOf(out, NowButton.LAST_CHANNEL) < 0) {
                out = if (row < 0) NowRows.show(out, NowButton.LAST_CHANNEL) else out.mapIndexed { i, r ->
                    if (i == row) r.flatMap { if (it == NowButton.STOP) listOf(NowButton.LAST_CHANNEL, it) else listOf(it) } else r
                }
            }
            if (NowRows.rowOf(out, NowButton.TV_OFF) < 0) {
                out = if (row < 0) NowRows.show(out, NowButton.TV_OFF) else NowRows.moveTo(out, NowButton.TV_OFF, row)
            }
            return out
        }

        /**
         * Rows arranged before 0.8.40 with the button for the information
         * pages: before TV off, or at the end of the last row.
         */
        fun withInfoButton(rows: List<List<NowButton>>): List<List<NowButton>> = when {
            NowRows.rowOf(rows, NowButton.INFO_PAGE) >= 0 -> rows
            NowRows.rowOf(rows, NowButton.TV_OFF) < 0 -> NowRows.show(rows, NowButton.INFO_PAGE)
            else -> rows.map { r -> r.flatMap { if (it == NowButton.TV_OFF) listOf(NowButton.INFO_PAGE, it) else listOf(it) } }
        }

        /** Rows stored by [encodeRows]; unknown or repeated buttons are left out. Null if there are none. */
        fun decodeRows(stored: String?): List<List<NowButton>>? {
            if (stored == null) return null
            val seen = mutableSetOf<NowButton>()
            val rows = stored.split('|').map { r ->
                r.split(',').mapNotNull { v -> NowButton.entries.firstOrNull { it.name == v }?.takeIf { seen.add(it) } }
            }
            return rows.takeIf { seen.isNotEmpty() }
        }

        /**
         * Rows for a list of buttons from before 0.6.15, about as they
         * wrapped on a phone (the default gets the default's rows).
         */
        fun rowsOf(buttons: List<NowButton>): List<List<NowButton>> {
            if (buttons == DEFAULT_6.flatten()) return DEFAULT_6
            // Widths in dp at the roomy sizes, on a screen 360 dp wide.
            fun width(b: NowButton) = when (b) {
                NowButton.PLAY_PAUSE -> 72
                NowButton.STOP -> 64
                NowButton.PREVIOUS, NowButton.NEXT -> 56
                NowButton.VOLUME -> 3 * 52 + 40
                else -> 52
            }
            val rows = mutableListOf<MutableList<NowButton>>()
            var used = 0
            for (b in buttons) {
                if (rows.isEmpty() || used + 2 + width(b) > 360) {
                    rows += mutableListOf<NowButton>()
                    used = -2
                }
                rows.last() += b
                used += 2 + width(b)
            }
            return rows
        }
    }
}

/**
 * Editing the rows of [NowLayout] (its settings screen). For dragging
 * buttons from one row into another, the rows are one list: button names,
 * and before every row after the first a break, "|1", "|2", ...
 */
object NowRows {
    /** Whether [entry] is a row break rather than a button. */
    fun isBreak(entry: String) = entry.startsWith("|")

    /** [rows] as one list of entries, breaks between them. */
    fun entries(rows: List<List<NowButton>>): List<String> = buildList {
        rows.forEachIndexed { i, r ->
            if (i > 0) add("|$i")
            r.forEach { add(it.name) }
        }
    }

    /** The rows of [entries] (unknown names left out); always at least one row. */
    fun rows(entries: List<String>): List<List<NowButton>> {
        val rows = mutableListOf(mutableListOf<NowButton>())
        for (e in entries) {
            if (isBreak(e)) rows += mutableListOf<NowButton>()
            else NowButton.entries.firstOrNull { it.name == e }?.let { rows.last() += it }
        }
        return rows
    }

    /** [b] moved to the end of row [row]; past the last row, into a new one. */
    fun moveTo(rows: List<List<NowButton>>, b: NowButton, row: Int): List<List<NowButton>> {
        val out = rows.map { r -> r - b }.toMutableList()
        if (row < out.size) out[row] = out[row] + b else out += listOf(b)
        return out
    }

    /** Without row [row] (not the first); its buttons go to the end of the row before. */
    fun removeRow(rows: List<List<NowButton>>, row: Int): List<List<NowButton>> {
        if (row <= 0 || row >= rows.size) return rows
        val out = rows.toMutableList()
        out[row - 1] = out[row - 1] + out.removeAt(row)
        return out
    }

    /** [rows] without [b]. */
    fun hide(rows: List<List<NowButton>>, b: NowButton) = rows.map { r -> r - b }

    /** [b] shown at the end of the last row. */
    fun show(rows: List<List<NowButton>>, b: NowButton) = moveTo(rows, b, (rows.size - 1).coerceAtLeast(0))

    /** The row [b] is in, or −1 if hidden. */
    fun rowOf(rows: List<List<NowButton>>, b: NowButton) = rows.indexOfFirst { b in it }
}

/**
 * Size of the whole interface, as a [factor] on the screen's density (null:
 * [auto]); [AUTO] grows it on tablets. Applied by `ScaledUi`.
 */
enum class UiScale(val factor: Float?) {
    AUTO(null), SMALLER(0.9f), NORMAL(1.0f), LARGER(1.15f), LARGEST(1.3f);

    companion object {
        /** The automatic factor for a screen whose shorter side is [smallestWidthDp]. */
        fun auto(smallestWidthDp: Int): Float = when {
            smallestWidthDp >= 840 -> 1.25f
            smallestWidthDp >= 600 -> 1.15f
            else -> 1.0f
        }
    }
}

/**
 * What the volume keys of this phone or tablet change;
 * [target] is the `target` of [io.github.hofheinz.prmp.api.ApiClient.volume].
 */
enum class VolumeKeys(val target: String?) {
    /**
     * The output device, like the volume buttons on "Now playing": the
     * player's configured volume control (with CEC the TV or soundbar,
     * otherwise its software volume).
     */
    OUTPUT(null),

    /** The player's own volume (with CEC: on top of the TV's). */
    PLAYER("player"),

    /** This device's own volume: the keys are left alone. */
    DEVICE(null),
}

/** How a library view shows its entries. */
enum class LibraryLayout {
    /** Large covers or posters side by side (default). */
    TILES,

    /** One entry per row with a small cover, like the artists. */
    LIST,
}

/** The two views of the live TV tab. */
enum class TvView {
    /** The channel list (default). */
    CHANNELS,

    /** The illustrated TV guide, all channels side by side. */
    GUIDE,
}

/** Light or dark. */
enum class ThemeMode {
    /** As Android is set (default). */
    SYSTEM,
    LIGHT,
    DARK,
}

/** Colours of the app. */
enum class Palette {
    /** From the wallpaper (Android 12 and later; before, [BLUE]). Default. */
    DYNAMIC,

    /** The fixed colours of earlier versions (without dynamic colour). */
    BLUE,
    GREEN,
    ORANGE,
    RASPBERRY,
    VIOLET,
}

/**
 * How much moves on screen: changing screens, going back,
 * list entries moving into place. [NORMAL] follows Android's animation
 * speed (with animations removed there, nothing moves here either).
 */
enum class Animations {
    NORMAL,

    /** Short fades instead of slides and crossfades. */
    REDUCED,

    /** Screens and lists change at once. */
    OFF,
}

/**
 * The app's own settings, as [UiSettings.state] holds them; the defaults
 * here are those of a new installation. Each field is stored under its
 * own key (see [UiSettings.update]).
 */
data class UiPrefs(
    /** Tap on a track in the library, search, favourites. */
    val tap: TapAction = TapAction.PLAY_FROM_HERE,
    /** Long press on a track or album in the library, search, favourites. */
    val longPress: TapAction = TapAction.SHOW_MENU,
    /** Long press on a queue or playlist entry. */
    val queueLongPress: QueueLongPress = QueueLongPress.REORDER,
    /** Swipe towards the end (right in left-to-right languages). */
    val swipeStartToEnd: SwipeAction = SwipeAction.PLAY_NEXT,
    /** Swipe towards the start (left in left-to-right languages). */
    val swipeEndToStart: SwipeAction = SwipeAction.REMOVE,
    /** Buttons of the "Now playing" screens and whether details show. */
    val now: NowLayout = NowLayout.DEFAULT,
    /** Show MusicBrainz pages inside the app (the tablet contacts musicbrainz.org). */
    val onlineMetadata: Boolean = false,
    /** Look up missing lyrics on lrclib.net (this device contacts it). */
    val onlineLyrics: Boolean = false,
    /** On wide screens, show the queue beside the other screens. */
    val sideQueue: Boolean = true,
    /** Keep a listening history on this device, for smart shuffle. */
    val recordHistory: Boolean = true,
    /** Smart shuffle: 0 = familiar, 1 = adventurous. */
    val smartAdventure: Float = 0.4f,
    /** Smart shuffle: tracks per batch. */
    val smartCount: Int = 25,
    /** Smart shuffle: add more tracks when the queue runs low. */
    val smartTopUp: Boolean = false,
    /** Size of the interface. */
    val uiScale: UiScale = UiScale.AUTO,
    /** What the volume keys change while the app is in front. */
    val volumeKeys: VolumeKeys = VolumeKeys.OUTPUT,
    /** The volume keys also change the player's volume with the screen locked or another app in front, while it plays. */
    val volumeKeysOutside: Boolean = true,
    /** Albums (library tab and an artist's albums): tiles or a list. */
    val albumLayout: LibraryLayout = LibraryLayout.TILES,
    /** Films & series: tiles or a list. */
    val videoLayout: LibraryLayout = LibraryLayout.TILES,
    /** The live TV tab's view last used, shown again next time. */
    val tvView: TvView = TvView.CHANNELS,
    /** The illustrated TV guide with narrow columns: more channels at once. */
    val guideNarrow: Boolean = false,

    /** The Mediathek search leaves out what the broadcasters do not send to where the player is. */
    val onlyAvailable: Boolean = true,
    /** The Photos tab has explained once where the photos come from. */
    val photosExplained: Boolean = false,
    /** Albums of people's libraries ask whose this device is, until one was answered. */
    val askWhose: Boolean = true,
    /** The tutorial being done, by its key, and its step (from 0). */
    val tutorial: String? = null,
    val tutorialStep: Int = 0,
    /** The tutorials gone through to the end. */
    val tutorialsDone: Set<String> = emptySet(),
    /** Light, dark or as Android is set. */
    val themeMode: ThemeMode = ThemeMode.SYSTEM,
    /** The app's colours. */
    val palette: Palette = Palette.DYNAMIC,
    /** Dark mode with a black background (OLED screens). */
    val pureBlack: Boolean = false,
    /** How much moves on screen. */
    val animations: Animations = Animations.NORMAL,
)

/**
 * Format of the stored settings ("settings_version"); older ones are
 * migrated step by step. Raise it, and add a step to [migrate], whenever a
 * key is renamed or the meaning of a stored value changes; new keys with a
 * default that keeps the old behaviour need only the version (an empty step).
 */
const val UI_SETTINGS_VERSION = 10

/**
 * Bring settings stored by an older app version up to [UI_SETTINGS_VERSION]
 * (renamed keys, changed values). Settings without a version are version 1.
 */
internal fun migrate(prefs: android.content.SharedPreferences) {
    val from = prefs.getInt("settings_version", 1)
    if (from >= UI_SETTINGS_VERSION) return
    // As an earlier step leaves them (the edits show only once committed).
    var nowRows = prefs.getString("now_rows", null)
    prefs.edit(commit = true) {
        for (v in from until UI_SETTINGS_VERSION) {
            when (v) {
                // 1 -> 2 (0.6.13): "volume_keys" and "volume_keys_outside"
                // added. Until then the keys went to the player's configured
                // volume control (with CEC: the TV); now by default to the
                // player's own volume, as the new default says.
                1 -> {}
                // 2 -> 3 (0.6.14): the player fetches the TV guide itself,
                // from an address set on the player. A guide switched on
                // here ("tv_guide", "tv_guide_url") is remembered for
                // handing over to the player once ([UiSettings.guideHandover]);
                // the old keys go either way.
                2 -> {
                    if (prefs.getBoolean("tv_guide", false)) {
                        val url = prefs.getString("tv_guide_url", null)?.trim()?.ifEmpty { null } ?: DEFAULT_GUIDE_URL
                        putString("tv_guide_handover", url)
                    }
                    remove("tv_guide")
                    remove("tv_guide_url")
                }
                // 3 -> 4 (0.6.15): the volume keys go by default to the
                // output device (as the volume buttons on "Now playing"),
                // not to the player's own volume; "TV" is part of that now.
                // The buttons of "Now playing" are arranged in rows:
                // "now_buttons" (one list) becomes "now_rows".
                3 -> {
                    if (prefs.getString("volume_keys", null) in listOf("PLAYER", "TV")) remove("volume_keys")
                    prefs.getString("now_buttons", null)?.let { stored ->
                        val buttons = stored.split(',').mapNotNull { v -> NowButton.entries.firstOrNull { it.name == v } }.distinct()
                        if (buttons.isNotEmpty()) {
                            nowRows = NowLayout(NowLayout.rowsOf(buttons), true).encodeRows()
                            putString("now_rows", nowRows)
                        }
                        remove("now_buttons")
                    }
                }
                // 4 -> 5 (0.6.16): "album_layout" and "video_layout" added
                // (tiles or a list); without them the views stay tiles, as
                // until then, so nothing to change.
                4 -> {}
                // 5 -> 6 (0.7.1): appearance: "theme", "palette",
                // "pure_black" and "animations" added; without them the app
                // looks and moves as until then (Android's light or dark
                // mode, dynamic colour, the usual animations).
                5 -> {}
                // 6 -> 7 (0.8.33): "Now playing" has two more buttons, back
                // to the last channel and TV off; rows arranged before get
                // them too.
                6 -> NowLayout.decodeRows(nowRows)?.let { rows ->
                    nowRows = NowLayout(NowLayout.withTvButtons(rows), true).encodeRows()
                    putString("now_rows", nowRows)
                }
                // 7 -> 8 (0.8.40): and one for the information pages.
                7 -> NowLayout.decodeRows(nowRows)?.let { rows ->
                    putString("now_rows", NowLayout(NowLayout.withInfoButton(rows), true).encodeRows())
                }
                // 8 -> 9 (0.8.51): "tv_view" and "guide_narrow" added; without
                // them live TV shows the channel list, as until then.
                8 -> {}
                // 9 -> 10 (1.3.0): "photos_explained" added; without it the
                // Photos tab explains once where its photos come from.
                9 -> {}
                else -> {}
            }
        }
        putInt("settings_version", UI_SETTINGS_VERSION)
    }
}

/**
 * App settings stored on this device (not on the player): the private
 * shared preferences "ui", migrated to [UI_SETTINGS_VERSION] when opened.
 * Values are stored as enum names, booleans and numbers; an unknown or
 * missing value reads as the default of [UiPrefs], so a downgrade loses
 * nothing but the newer choices. Not backed up (see the manifest).
 *
 * [state] is read on any thread; [update] is meant for the main thread.
 */
class UiSettings(context: Context) {
    private val prefs = context.getSharedPreferences("ui", Context.MODE_PRIVATE).also(::migrate)
    private val _state = MutableStateFlow(load())
    /** The settings now; changes with every [update]. */
    val state: StateFlow<UiPrefs> = _state.asStateFlow()

    private inline fun <reified E : Enum<E>> enumOf(key: String, default: E): E =
        prefs.getString(key, null)?.let { v -> enumValues<E>().firstOrNull { it.name == v } } ?: default

    private fun load(): UiPrefs {
        val d = UiPrefs()
        val rows = NowLayout.decodeRows(prefs.getString("now_rows", null))
        return UiPrefs(
            tap = enumOf("tap", d.tap),
            longPress = enumOf("long_press", d.longPress),
            queueLongPress = enumOf("queue_long_press", d.queueLongPress),
            swipeStartToEnd = enumOf("swipe_start_to_end", d.swipeStartToEnd),
            swipeEndToStart = enumOf("swipe_end_to_start", d.swipeEndToStart),
            now = NowLayout(rows ?: d.now.rows, prefs.getBoolean("now_details", d.now.details)),
            onlineMetadata = prefs.getBoolean("online_metadata", d.onlineMetadata),
            onlineLyrics = prefs.getBoolean("online_lyrics", d.onlineLyrics),
            sideQueue = prefs.getBoolean("side_queue", d.sideQueue),
            recordHistory = prefs.getBoolean("record_history", d.recordHistory),
            smartAdventure = prefs.getFloat("smart_adventure", d.smartAdventure),
            smartCount = prefs.getInt("smart_count", d.smartCount),
            smartTopUp = prefs.getBoolean("smart_top_up", d.smartTopUp),
            uiScale = enumOf("ui_scale", d.uiScale),
            volumeKeys = enumOf("volume_keys", d.volumeKeys),
            volumeKeysOutside = prefs.getBoolean("volume_keys_outside", d.volumeKeysOutside),
            albumLayout = enumOf("album_layout", d.albumLayout),
            videoLayout = enumOf("video_layout", d.videoLayout),
            tvView = enumOf("tv_view", d.tvView),
            guideNarrow = prefs.getBoolean("guide_narrow", d.guideNarrow),
            onlyAvailable = prefs.getBoolean("only_available", d.onlyAvailable),
            photosExplained = prefs.getBoolean("photos_explained", d.photosExplained),
            askWhose = prefs.getBoolean("ask_whose", d.askWhose),
            tutorial = prefs.getString("tutorial", null),
            tutorialStep = prefs.getInt("tutorial_step", 0),
            tutorialsDone = prefs.getStringSet("tutorials_done", null)?.toSet().orEmpty(),
            themeMode = enumOf("theme", d.themeMode),
            palette = enumOf("palette", d.palette),
            pureBlack = prefs.getBoolean("pure_black", d.pureBlack),
            animations = enumOf("animations", d.animations),
        )
    }

    /**
     * The guide address of an app before 0.6.14 that had the TV guide
     * switched on, still to be handed to the player (see [GuideHandover]).
     */
    val guideHandover: String? get() = prefs.getString("tv_guide_handover", null)

    /** The old guide address was given to the player: forget it. */
    fun guideHandedOver() = prefs.edit { remove("tv_guide_handover") }

    /**
     * Change the settings to [f] of the current ones: [state] at once, then
     * every key written in the background (`apply`). Not atomic across
     * threads: call from the main thread.
     */
    fun update(f: (UiPrefs) -> UiPrefs) {
        val p = f(_state.value)
        _state.value = p
        prefs.edit {
            putString("tap", p.tap.name)
            putString("long_press", p.longPress.name)
            putString("queue_long_press", p.queueLongPress.name)
            putString("swipe_start_to_end", p.swipeStartToEnd.name)
            putString("swipe_end_to_start", p.swipeEndToStart.name)
            putString("now_rows", p.now.encodeRows())
            putBoolean("now_details", p.now.details)
            putBoolean("online_metadata", p.onlineMetadata)
            putBoolean("online_lyrics", p.onlineLyrics)
            putBoolean("side_queue", p.sideQueue)
            putBoolean("record_history", p.recordHistory)
            putFloat("smart_adventure", p.smartAdventure)
            putInt("smart_count", p.smartCount)
            putBoolean("smart_top_up", p.smartTopUp)
            putString("ui_scale", p.uiScale.name)
            putString("volume_keys", p.volumeKeys.name)
            putBoolean("volume_keys_outside", p.volumeKeysOutside)
            putString("album_layout", p.albumLayout.name)
            putString("video_layout", p.videoLayout.name)
            putString("tv_view", p.tvView.name)
            putBoolean("guide_narrow", p.guideNarrow)
            putBoolean("only_available", p.onlyAvailable)
            putBoolean("photos_explained", p.photosExplained)
            putBoolean("ask_whose", p.askWhose)
            putString("tutorial", p.tutorial)
            putInt("tutorial_step", p.tutorialStep)
            putStringSet("tutorials_done", p.tutorialsDone)
            putString("theme", p.themeMode.name)
            putString("palette", p.palette.name)
            putBoolean("pure_black", p.pureBlack)
            putString("animations", p.animations.name)
        }
    }
}
