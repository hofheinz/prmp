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
import androidx.compose.material.icons.filled.PhotoLibrary
import androidx.compose.material.icons.filled.PlayCircle
import androidx.compose.material.icons.filled.Radio
import androidx.compose.material.icons.filled.Schedule
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material.icons.filled.VideoLibrary
import androidx.compose.ui.graphics.vector.ImageVector
import io.github.hofheinz.prmp.MainActivity
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.Part

/**
 * The screens a shortcut on the home screen can open. [key] is
 * stored in the shortcuts people have placed: never change one. [needs]: the
 * part of the player that must be switched on for it.
 */
enum class AppScreen(val key: String, val icon: ImageVector, @param:StringRes val label: Int, val needs: Part? = null) {
    NOW("now", Icons.Filled.PlayCircle, R.string.nav_now_playing),
    TV_GUIDE("tv_guide", Icons.Filled.DateRange, R.string.tv_guide, Part.TV),
    TV_CHANNELS("tv_channels", Icons.Filled.LiveTv, R.string.screen_tv_channels, Part.TV),
    RECORDINGS("recordings", Icons.Filled.VideoLibrary, R.string.rec_title, Part.RECORDINGS),
    MUSIC("music", Icons.Filled.LibraryMusic, R.string.nav_music, Part.MUSIC),
    PLAYLISTS("playlists", Icons.AutoMirrored.Filled.PlaylistPlay, R.string.tab_playlists, Part.MUSIC),
    FAVORITES("favorites", Icons.Filled.Favorite, R.string.tab_favorites, Part.MUSIC),
    QUEUE("queue", Icons.AutoMirrored.Filled.QueueMusic, R.string.nav_queue, Part.MUSIC),
    SMART("smart", Icons.Filled.AutoAwesome, R.string.smart_title, Part.MUSIC),
    RADIO("radio", Icons.Filled.Radio, R.string.nav_radio, Part.RADIO),
    FILMS("films", Icons.Filled.Movie, R.string.nav_video, Part.VIDEOS),
    ONLINE("online", Icons.Filled.OndemandVideo, R.string.nav_online, Part.ONLINE_VIDEO),
    WEB("web", Icons.Filled.Language, R.string.nav_web, Part.WEB),
    PHOTOS("photos", Icons.Filled.PhotoLibrary, R.string.nav_photos, Part.PHOTOS),
    LIGHTS("lights", Icons.Filled.Lightbulb, R.string.lights_tab, Part.LIGHTS),
    ROUTINES("routines", Icons.Filled.Schedule, R.string.routines, Part.LIGHTS),
    INFO_PAGES("info_pages", Icons.Filled.Info, R.string.pages_title, Part.INFO_PAGES),
    SETTINGS("settings", Icons.Filled.Settings, R.string.nav_settings),
    ;

    /** Whether a player with [parts] has it (null: not known yet). */
    fun offered(parts: Set<Part>?): Boolean = needs == null || parts == null || needs in parts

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
