package io.github.hofheinz.prmp.ui

import android.content.Context
import android.content.Intent
import androidx.annotation.StringRes
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.PlaylistPlay
import androidx.compose.material.icons.automirrored.filled.QueueMusic
import androidx.compose.material.icons.filled.AutoAwesome
import androidx.compose.material.icons.filled.DateRange
import androidx.compose.material.icons.filled.Favorite
import androidx.compose.material.icons.filled.Info
import androidx.compose.material.icons.filled.Language
import androidx.compose.material.icons.filled.LibraryMusic
import androidx.compose.material.icons.filled.Lightbulb
import androidx.compose.material.icons.filled.LiveTv
import androidx.compose.material.icons.filled.Movie
import androidx.compose.material.icons.filled.OndemandVideo
import androidx.compose.material.icons.filled.PlayCircle
import androidx.compose.material.icons.filled.Radio
import androidx.compose.material.icons.filled.Schedule
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material.icons.filled.VideoLibrary
import androidx.compose.ui.graphics.vector.ImageVector
import io.github.hofheinz.prmp.MainActivity
import io.github.hofheinz.prmp.R

/**
 * The screens a shortcut on the home screen can open (0.8.51). [key] is
 * stored in the shortcuts people have placed: never change one. [needs]: the
 * capability the player must have for it.
 */
enum class AppScreen(val key: String, val icon: ImageVector, @param:StringRes val label: Int, val needs: String? = null) {
    NOW("now", Icons.Filled.PlayCircle, R.string.nav_now_playing),
    TV_GUIDE("tv_guide", Icons.Filled.DateRange, R.string.tv_guide, "tv_guide_day"),
    TV_CHANNELS("tv_channels", Icons.Filled.LiveTv, R.string.screen_tv_channels, "tv"),
    RECORDINGS("recordings", Icons.Filled.VideoLibrary, R.string.rec_title, "recordings"),
    MUSIC("music", Icons.Filled.LibraryMusic, R.string.nav_music, "library"),
    PLAYLISTS("playlists", Icons.AutoMirrored.Filled.PlaylistPlay, R.string.tab_playlists, "library"),
    FAVORITES("favorites", Icons.Filled.Favorite, R.string.tab_favorites, "library"),
    QUEUE("queue", Icons.AutoMirrored.Filled.QueueMusic, R.string.nav_queue, "library"),
    SMART("smart", Icons.Filled.AutoAwesome, R.string.smart_title, "library"),
    RADIO("radio", Icons.Filled.Radio, R.string.nav_radio, "radio"),
    FILMS("films", Icons.Filled.Movie, R.string.nav_video, "video"),
    ONLINE("online", Icons.Filled.OndemandVideo, R.string.nav_online, "online_video"),
    WEB("web", Icons.Filled.Language, R.string.nav_web, "web"),
    LIGHTS("lights", Icons.Filled.Lightbulb, R.string.lights_tab, "lights"),
    ROUTINES("routines", Icons.Filled.Schedule, R.string.routines, "lights"),
    INFO_PAGES("info_pages", Icons.Filled.Info, R.string.pages_title, "info_pages"),
    SETTINGS("settings", Icons.Filled.Settings, R.string.nav_settings),
    ;

    /** Whether a player with [capabilities] has it (null: not known yet). */
    fun offered(capabilities: Collection<String>?): Boolean = needs == null || capabilities == null || needs in capabilities

    /** Opens the app at this screen, whether it runs already or not. */
    fun intent(context: Context): Intent =
        Intent(context, MainActivity::class.java).setAction(ACTION).putExtra(EXTRA, key).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)

    companion object {
        private const val ACTION = "io.github.hofheinz.prmp.OPEN_SCREEN"
        private const val EXTRA = "screen"

        /** The screen [intent] asks for, if it does; not when the app comes back from the list of recent ones. */
        fun of(intent: Intent?): AppScreen? {
            if (intent?.action != ACTION || intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0) return null
            return byKey(intent.getStringExtra(EXTRA))
        }

        fun byKey(key: String?): AppScreen? = entries.firstOrNull { it.key == key }
    }
}
