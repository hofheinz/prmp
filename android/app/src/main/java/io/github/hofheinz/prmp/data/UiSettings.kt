package io.github.hofheinz.prmp.data

import android.content.Context
import androidx.core.content.edit
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/** What tapping a track in the library, search results or a playlist does. */
enum class TapAction {
    /** Replace the queue with the album/playlist/list, starting at this track. */
    PLAY_FROM_HERE,

    /** Insert after the current track and play it; the queue stays. */
    PLAY_NOW,
    PLAY_NEXT,
    ADD_TO_QUEUE,
    SHOW_MENU,
    SHOW_INFO,
    ADD_TO_PLAYLIST,
    FAVORITE,
}

/** Long press on an entry in the queue or a playlist. */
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

/** What swiping a queue or playlist entry does. */
enum class SwipeAction { NONE, REMOVE, PLAY_NOW, PLAY_NEXT, MOVE_TO_END, FAVORITE, SHOW_INFO }

/** Buttons of the "Now playing" screen. */
enum class NowButton { SHUFFLE, PREVIOUS, PLAY_PAUSE, NEXT, REPEAT, STOP, FAVORITE, INFO, ADD_TO_PLAYLIST, VOLUME, LYRICS }

/** Layout of the "Now playing" screen: the shown buttons, in this order. */
data class NowLayout(val buttons: List<NowButton>, val details: Boolean) {
    companion object {
        val DEFAULT = NowLayout(
            listOf(NowButton.SHUFFLE, NowButton.PREVIOUS, NowButton.PLAY_PAUSE, NowButton.NEXT, NowButton.REPEAT,
                NowButton.FAVORITE, NowButton.STOP, NowButton.INFO, NowButton.LYRICS, NowButton.VOLUME),
            details = true,
        )
    }
}

/** Size of the whole interface; [AUTO] grows it on tablets. */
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

/** What the volume keys of this phone or tablet change (since 0.6.13). */
enum class VolumeKeys(val target: String?) {
    /** The player's own volume (with CEC: on top of the TV's). */
    PLAYER("player"),

    /** The TV or soundbar, by HDMI-CEC. */
    TV("tv"),

    /** This device's own volume: the keys are left alone. */
    DEVICE(null),
}

data class UiPrefs(
    val tap: TapAction = TapAction.PLAY_FROM_HERE,
    /** Long press on a track or album in the library, search, favourites. */
    val longPress: TapAction = TapAction.SHOW_MENU,
    val queueLongPress: QueueLongPress = QueueLongPress.REORDER,
    /** Swipe towards the end (right in left-to-right languages). */
    val swipeStartToEnd: SwipeAction = SwipeAction.PLAY_NEXT,
    /** Swipe towards the start (left in left-to-right languages). */
    val swipeEndToStart: SwipeAction = SwipeAction.REMOVE,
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
    val uiScale: UiScale = UiScale.AUTO,
    val volumeKeys: VolumeKeys = VolumeKeys.PLAYER,
    /** The volume keys also change the player's volume with the screen locked or another app in front, while it plays. */
    val volumeKeysOutside: Boolean = true,
)

/** Format of the stored settings; older ones are migrated step by step. */
const val UI_SETTINGS_VERSION = 3

/**
 * Bring settings stored by an older app version up to [UI_SETTINGS_VERSION]
 * (renamed keys, changed values). Settings without a version are version 1.
 */
internal fun migrate(prefs: android.content.SharedPreferences) {
    val from = prefs.getInt("settings_version", 1)
    if (from >= UI_SETTINGS_VERSION) return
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
                else -> {}
            }
        }
        putInt("settings_version", UI_SETTINGS_VERSION)
    }
}

/** App settings stored on this device (not on the player). */
class UiSettings(context: Context) {
    private val prefs = context.getSharedPreferences("ui", Context.MODE_PRIVATE).also(::migrate)
    private val _state = MutableStateFlow(load())
    val state: StateFlow<UiPrefs> = _state.asStateFlow()

    private inline fun <reified E : Enum<E>> enumOf(key: String, default: E): E =
        prefs.getString(key, null)?.let { v -> enumValues<E>().firstOrNull { it.name == v } } ?: default

    private fun load(): UiPrefs {
        val d = UiPrefs()
        val buttons = prefs.getString("now_buttons", null)?.split(',')
            ?.mapNotNull { v -> NowButton.entries.firstOrNull { it.name == v } }?.distinct()
        return UiPrefs(
            tap = enumOf("tap", d.tap),
            longPress = enumOf("long_press", d.longPress),
            queueLongPress = enumOf("queue_long_press", d.queueLongPress),
            swipeStartToEnd = enumOf("swipe_start_to_end", d.swipeStartToEnd),
            swipeEndToStart = enumOf("swipe_end_to_start", d.swipeEndToStart),
            now = NowLayout(buttons ?: d.now.buttons, prefs.getBoolean("now_details", d.now.details)),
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
        )
    }

    /**
     * The guide address of an app before 0.6.14 that had the TV guide
     * switched on, still to be handed to the player (see [GuideHandover]).
     */
    val guideHandover: String? get() = prefs.getString("tv_guide_handover", null)

    fun guideHandedOver() = prefs.edit { remove("tv_guide_handover") }

    fun update(f: (UiPrefs) -> UiPrefs) {
        val p = f(_state.value)
        _state.value = p
        prefs.edit {
            putString("tap", p.tap.name)
            putString("long_press", p.longPress.name)
            putString("queue_long_press", p.queueLongPress.name)
            putString("swipe_start_to_end", p.swipeStartToEnd.name)
            putString("swipe_end_to_start", p.swipeEndToStart.name)
            putString("now_buttons", p.now.buttons.joinToString(",") { it.name })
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
        }
    }
}
