package io.github.hofheinz.prmp.ui

import android.Manifest
import android.content.pm.PackageManager
import android.os.Build
import androidx.activity.compose.LocalActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBars
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Language
import androidx.compose.material.icons.filled.LibraryMusic
import androidx.compose.material.icons.filled.Lightbulb
import androidx.compose.material.icons.filled.LiveTv
import androidx.compose.material.icons.filled.Movie
import androidx.compose.material.icons.filled.OndemandVideo
import androidx.compose.material.icons.filled.PhotoLibrary
import androidx.compose.material.icons.filled.PlayCircle
import androidx.compose.material.icons.filled.Radio
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.NavigationBarItemDefaults
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarDuration
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.SnackbarResult
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.VerticalDivider
import androidx.compose.material3.adaptive.currentWindowAdaptiveInfo
import androidx.compose.material3.adaptive.currentWindowSize
import androidx.compose.material3.adaptive.navigationsuite.NavigationSuiteDefaults
import androidx.compose.material3.adaptive.navigationsuite.NavigationSuiteScaffold
import androidx.compose.material3.adaptive.navigationsuite.NavigationSuiteScaffoldDefaults
import androidx.compose.material3.adaptive.navigationsuite.NavigationSuiteType
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.core.app.ActivityCompat
import androidx.core.content.ContextCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.navigation.NavDestination.Companion.hasRoute
import androidx.navigation.NavGraph.Companion.findStartDestination
import androidx.navigation.NavHostController
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.currentBackStackEntryAsState
import androidx.navigation.compose.rememberNavController
import androidx.navigation.toRoute
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.Part
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.Connection
import io.github.hofheinz.prmp.data.LocalNetwork
import io.github.hofheinz.prmp.data.MbKind
import io.github.hofheinz.prmp.data.Outdated
import io.github.hofheinz.prmp.data.TvView
import io.github.hofheinz.prmp.data.UiEvent
import io.github.hofheinz.prmp.data.parts
import io.github.hofheinz.prmp.ui.components.ConfirmDialog
import io.github.hofheinz.prmp.ui.components.LocalTopPlayer
import io.github.hofheinz.prmp.ui.components.MiniPlayer
import io.github.hofheinz.prmp.ui.components.TopPlayer
import io.github.hofheinz.prmp.ui.components.hasCurrent
import io.github.hofheinz.prmp.ui.info.MusicBrainzScreen
import io.github.hofheinz.prmp.ui.info.TrackInfoScreen
import io.github.hofheinz.prmp.ui.library.AlbumScreen
import io.github.hofheinz.prmp.ui.library.ArtistScreen
import io.github.hofheinz.prmp.ui.library.LibraryScreen
import io.github.hofheinz.prmp.ui.library.MusicTab
import io.github.hofheinz.prmp.ui.library.SearchScreen
import io.github.hofheinz.prmp.ui.lyrics.LyricsScreen
import io.github.hofheinz.prmp.ui.nowplaying.NowPlayingScreen
import io.github.hofheinz.prmp.ui.playlists.AddToPlaylistDialog
import io.github.hofheinz.prmp.ui.playlists.PlaylistScreen
import io.github.hofheinz.prmp.ui.queue.QueueScreen
import io.github.hofheinz.prmp.ui.settings.NowLayoutScreen
import io.github.hofheinz.prmp.ui.photos.PhotoAlbumRoute
import io.github.hofheinz.prmp.ui.photos.PhotoEditRoute
import io.github.hofheinz.prmp.ui.photos.PhotoFolderRoute
import io.github.hofheinz.prmp.ui.photos.PhotoGuideRoute
import io.github.hofheinz.prmp.ui.photos.PhotoRoute
import io.github.hofheinz.prmp.ui.photos.PhotoTutorialsRoute
import io.github.hofheinz.prmp.ui.photos.PhotoUploadRoute
import io.github.hofheinz.prmp.ui.photos.PhotoViewRoute
import io.github.hofheinz.prmp.ui.photos.PhotosOut
import io.github.hofheinz.prmp.ui.photos.PhotosTab
import io.github.hofheinz.prmp.ui.photos.SlideshowSettingsRoute
import io.github.hofheinz.prmp.ui.photos.TutorialBar
import io.github.hofheinz.prmp.ui.settings.SettingsLinks
import io.github.hofheinz.prmp.ui.settings.SettingsScreen
import io.github.hofheinz.prmp.ui.settings.SettingsTab
import io.github.hofheinz.prmp.ui.settings.SurroundScreen
import io.github.hofheinz.prmp.ui.smart.SmartShuffleScreen
import io.github.hofheinz.prmp.ui.theme.LocalAnimations
import io.github.hofheinz.prmp.ui.theme.ScreenTransitions
import kotlin.reflect.KClass
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.serialization.Serializable

// Navigation destinations (type-safe Navigation Compose routes): an object
// for a screen without arguments, a data class for one with them. The
// arguments end up in the saved state, so they are IDs and keys, never
// whole objects.
@Serializable object NowRoute
@Serializable object MusicRoute
@Serializable object SettingsRoute
@Serializable object SearchRoute
@Serializable data class AlbumRoute(val id: String)
@Serializable data class ArtistRoute(val name: String)
@Serializable data class PlaylistRoute(val id: Long)
@Serializable data class TrackInfoRoute(val id: Long)
@Serializable object NowLayoutRoute
@Serializable data class MusicBrainzRoute(val kind: String, val id: String)
@Serializable data class LyricsRoute(val id: Long)
@Serializable object SmartRoute
@Serializable object SurroundRoute
@Serializable object RemoteKeysRoute
@Serializable object LightsRoute
@Serializable object MusicLightsRoute
@Serializable object LightsDiagnosticsRoute
@Serializable object LightAtmospheresRoute
@Serializable object LightRoutinesRoute
@Serializable data class LightRoutineRoute(val id: Long, val kind: String)
@Serializable object LightAddRoute
@Serializable object LightGroupsRoute
@Serializable data class LightRoomRoute(val id: Long)
@Serializable data class LightDeviceRoute(val ieee: String)
@Serializable data class HelpRoute(val topic: String)
@Serializable object VideoTabRoute
@Serializable object LiveTvRoute
@Serializable data class VideoRoute(val id: Long)
@Serializable data class SeriesRoute(val key: String)
@Serializable object TvChannelsRoute
@Serializable object RecordingsRoute
@Serializable data class TeletextRoute(val channel: Long)
@Serializable data class InfoPagesRoute(val page: Int)
@Serializable object InfoPagesEditorRoute
@Serializable object OnlineRoute
@Serializable object RadioRoute
@Serializable object WebRoute
@Serializable object PhotosRoute
@Serializable data class OnlinePlaylistRoute(val id: Long)

/** The tabs, in the order the navigation shows them; one that [needs] a part of the player is there while that is switched on. */
private enum class Top(val route: Any, val cls: KClass<*>, val icon: ImageVector, val label: Int, val needs: Part? = null) {
    NOW(NowRoute, NowRoute::class, Icons.Filled.PlayCircle, R.string.nav_now_playing),
    MUSIC(MusicRoute, MusicRoute::class, Icons.Filled.LibraryMusic, R.string.nav_music, Part.MUSIC),
    RADIO(RadioRoute, RadioRoute::class, Icons.Filled.Radio, R.string.nav_radio, Part.RADIO),
    VIDEO(VideoTabRoute, VideoTabRoute::class, Icons.Filled.Movie, R.string.nav_video, Part.VIDEOS),
    TV(LiveTvRoute, LiveTvRoute::class, Icons.Filled.LiveTv, R.string.nav_tv, Part.TV),
    ONLINE(OnlineRoute, OnlineRoute::class, Icons.Filled.OndemandVideo, R.string.nav_online, Part.ONLINE_VIDEO),
    WEB(WebRoute, WebRoute::class, Icons.Filled.Language, R.string.nav_web, Part.WEB),
    PHOTOS(PhotosRoute, PhotosRoute::class, Icons.Filled.PhotoLibrary, R.string.nav_photos, Part.PHOTOS),
    LIGHTS(LightsRoute, LightsRoute::class, Icons.Filled.Lightbulb, R.string.lights_tab, Part.LIGHTS),
    SETTINGS(SettingsRoute, SettingsRoute::class, Icons.Filled.Settings, R.string.nav_settings),
}

/**
 * The app once paired: the navigation (a bottom bar, or a rail in wider
 * windows) with a tab per part of the player that is switched on,
 * the navigation host of all screens, the mini player, the snackbar for
 * [UiEvent.Message], the dialogs for the other events, and banners
 * for a revoked pairing, a player and an app of different versions, missing local network access or a lost
 * connection. [onPairAgain] opens the pairing screen. [open]: the screen to
 * go to, for a shortcut on the home screen; [onOpened] once that is done.
 * [onSendToComputer] opens the screen for sending photos to a computer, which
 * stands beside this one.
 */
@Composable
fun MainScaffold(onPairAgain: () -> Unit, onSendToComputer: () -> Unit, open: AppScreen? = null, onOpened: () -> Unit = {}) {
    val repo = LocalContext.current.app.repository
    val nav = rememberNavController()
    val entry by nav.currentBackStackEntryAsState()
    // A detail screen (album, lyrics, …) belongs to the tab it was opened
    // from: the tab changes only on a top-level screen or a rail tap.
    var tab by rememberSaveable { mutableStateOf(Top.NOW) }
    LaunchedEffect(entry) {
        Top.entries.firstOrNull { t -> entry?.destination?.hasRoute(t.cls) == true }?.let { tab = it }
    }
    val selected = tab
    // The tab of Music, kept while other screens are shown.
    var musicTab by rememberSaveable { mutableStateOf(MusicTab.ALBUMS) }
    var settingsTab by rememberSaveable { mutableStateOf(SettingsTab.APP) }
    var photosTab by rememberSaveable { mutableStateOf(PhotosTab.ALBUMS) }
    val snackbar = remember { SnackbarHostState() }
    val scope = rememberCoroutineScope()
    var takeOver by remember { mutableStateOf<UiEvent.ConfirmTakeOver?>(null) }
    var instead by remember { mutableStateOf<UiEvent.ConfirmInstead?>(null) }
    val snap by repo.status.collectAsStateWithLifecycle()
    val connection by repo.connection.collectAsStateWithLifecycle()
    val unauthorized by repo.unauthorized.collectAsStateWithLifecycle()
    val outdated by repo.outdated.collectAsStateWithLifecycle()
    val server by repo.server.collectAsStateWithLifecycle()
    val prefs by LocalContext.current.app.settings.state.collectAsStateWithLifecycle()
    var addTo by remember { mutableStateOf<PlaylistSource?>(null) }
    val sendToComputer by rememberUpdatedState(onSendToComputer)
    // The first screen of a tab, whatever was open in it.
    fun goTo(t: Top) {
        if (tab != t) nav.goTop(t.route)
        nav.backToTop(t)
        tab = t
    }
    val navigator = remember(nav) {
        object : Navigator {
            override fun album(id: String) = nav.navigate(AlbumRoute(id))
            override fun artist(name: String) = nav.navigate(ArtistRoute(name))
            override fun trackInfo(id: Long) = nav.navigate(TrackInfoRoute(id))
            override fun playlist(id: Long) = nav.navigate(PlaylistRoute(id))
            override fun addToPlaylist(source: PlaylistSource) {
                addTo = source
            }
            override fun musicBrainz(kind: MbKind, id: String) = nav.navigate(MusicBrainzRoute(kind.path, id))
            override fun lyrics(trackId: Long) = nav.navigate(LyricsRoute(trackId))
            override fun smartShuffle() = nav.navigate(SmartRoute)
            // The queue itself, not a screen Music was left on: switching
            // to Music brings back its album, artist or playlist screen,
            // which is closed again here (it stays open for a tap on Music).
            override fun queue() {
                musicTab = MusicTab.QUEUE
                goTo(Top.MUSIC)
            }
            override fun help(topic: String) = nav.navigate(HelpRoute(topic))
            override fun teletext(channel: Long) = nav.navigate(TeletextRoute(channel))
            override fun infoPages(page: Int) = nav.navigate(InfoPagesRoute(page))
            override fun photos(route: PhotoRoute) = nav.navigate(route)
            override fun photosTab(tab: PhotosTab) {
                photosTab = tab
                goTo(Top.PHOTOS)
            }
            override fun sendToComputer() = sendToComputer()
            override fun tvSettings() {
                settingsTab = SettingsTab.TV
                goTo(Top.SETTINGS)
            }
        }
    }

    // Back from a screen: not twice while it is still fading out.
    val back: () -> Unit = remember(nav) {
        {
            if (nav.currentBackStackEntry?.lifecycle?.currentState == Lifecycle.State.RESUMED && nav.previousBackStackEntry != null) {
                nav.popBackStack()
            }
        }
    }

    // Android 17+: without local network access the player cannot be reached.
    val ctx = LocalContext.current
    val activity = LocalActivity.current
    var networkMissing by remember { mutableStateOf(LocalNetwork.missing(ctx)) }
    // Refused for good: Android no longer asks; the banner opens the app's settings.
    var networkBlocked by remember { mutableStateOf(false) }
    // Answered (or never needed): then, and only then, notifications are
    // asked for (Android drops a second request made at the same time).
    var networkAnswered by rememberSaveable { mutableStateOf(!networkMissing) }
    val askNetwork = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { ok ->
        networkMissing = !ok
        networkAnswered = true
        networkBlocked = !ok && activity != null &&
            !ActivityCompat.shouldShowRequestPermissionRationale(activity, LocalNetwork.PERMISSION)
        if (ok) repo.reconnect()
    }
    LaunchedEffect(Unit) { if (networkMissing) askNetwork.launch(LocalNetwork.PERMISSION) }
    // Back from the app's settings: allowed there meanwhile?
    LifecycleEventEffect(Lifecycle.Event.ON_RESUME) {
        if (networkMissing && !LocalNetwork.missing(ctx)) {
            networkMissing = false
            repo.reconnect()
        }
    }
    NotificationPermission(ready = networkAnswered)

    // A link shared to the app: the Online videos tab looks it up.
    val shared by repo.sharedLink.collectAsStateWithLifecycle()
    val notEnabled = stringResource(R.string.online_not_enabled)
    // There is nowhere to go before the navigation is set up.
    val ready = entry != null
    LaunchedEffect(shared, ready, snap.parts) {
        if (shared == null || !ready) return@LaunchedEffect
        val parts = snap.parts ?: return@LaunchedEffect
        if (Part.ONLINE_VIDEO in parts) {
            if (selected != Top.ONLINE) nav.goTop(OnlineRoute)
            tab = Top.ONLINE
        } else {
            repo.shareLink(null)
            snackbar.showSnackbar(notEnabled)
        }
    }

    // A shortcut on the home screen: to its screen, as soon as the player
    // has said what it offers. Not much later, or after a tap elsewhere.
    val settings = ctx.app.settings
    val notOffered = stringResource(R.string.screen_not_offered)
    LaunchedEffect(open) {
        if (open == null) return@LaunchedEffect
        delay(15_000)
        onOpened()
    }
    LaunchedEffect(open, ready, snap.parts) {
        if (open == null || !ready) return@LaunchedEffect
        val known = snap.parts
        if (open.needs != null && known == null) return@LaunchedEffect
        onOpened()
        if (!open.offered(known)) {
            scope.launch { snackbar.showSnackbar(notOffered) }
            return@LaunchedEffect
        }
        fun music(t: MusicTab) {
            musicTab = t
            goTo(Top.MUSIC)
        }
        when (open) {
            AppScreen.NOW -> goTo(Top.NOW)
            AppScreen.TV_GUIDE, AppScreen.TV_CHANNELS -> {
                settings.update { it.copy(tvView = if (open == AppScreen.TV_GUIDE) TvView.GUIDE else TvView.CHANNELS) }
                goTo(Top.TV)
            }
            AppScreen.RECORDINGS -> {
                goTo(Top.TV)
                nav.navigate(RecordingsRoute)
            }
            AppScreen.MUSIC -> music(MusicTab.ALBUMS)
            AppScreen.PLAYLISTS -> music(MusicTab.PLAYLISTS)
            AppScreen.FAVORITES -> music(MusicTab.FAVORITES)
            AppScreen.QUEUE -> music(MusicTab.QUEUE)
            AppScreen.SMART -> {
                goTo(Top.MUSIC)
                nav.navigate(SmartRoute)
            }
            AppScreen.RADIO -> goTo(Top.RADIO)
            AppScreen.FILMS -> goTo(Top.VIDEO)
            AppScreen.ONLINE -> goTo(Top.ONLINE)
            AppScreen.WEB -> goTo(Top.WEB)
            AppScreen.PHOTOS -> goTo(Top.PHOTOS)
            AppScreen.LIGHTS -> goTo(Top.LIGHTS)
            AppScreen.ROUTINES -> {
                goTo(Top.LIGHTS)
                nav.navigate(LightRoutinesRoute)
            }
            AppScreen.INFO_PAGES -> {
                goTo(Top.NOW)
                nav.navigate(InfoPagesRoute(0))
            }
            AppScreen.SETTINGS -> goTo(Top.SETTINGS)
        }
    }

    // Paired with another player (nothing known of it yet), or the music
    // library switched off: back to Now playing, as the tab is gone.
    val noMusic = snap.parts?.let { Part.MUSIC !in it } == true
    LaunchedEffect(snap == null, noMusic) {
        if ((snap == null && selected != Top.NOW && selected != Top.SETTINGS) || (noMusic && selected == Top.MUSIC)) {
            nav.goTop(NowRoute)
            tab = Top.NOW
        }
    }

    val undoLabel = stringResource(R.string.action_undo)
    LaunchedEffect(Unit) {
        repo.events.collect { ev ->
            when (ev) {
                is UiEvent.Message -> scope.launch {
                    val undo = ev.undo
                    if (undo == null) {
                        snackbar.showSnackbar(ev.text)
                    } else if (snackbar.showSnackbar(ev.text, undoLabel, duration = SnackbarDuration.Long) == SnackbarResult.ActionPerformed) {
                        repo.command(undo)
                    }
                }
                is UiEvent.ConfirmTakeOver -> takeOver = ev
                is UiEvent.ConfirmInstead -> instead = ev
            }
        }
    }

    // Every part only when the player offers it (each can be switched off in
    // its config); nothing but Now playing and Settings until the player has
    // answered (Now playing says so, Settings can pair another).
    val parts = snap.parts.orEmpty()
    val tabs = Top.entries.filter { it.needs == null || it.needs in parts }
    val layout = navigationLayout(tabs.size)
    val names = tabs.associateWith { stringResource(it.label) }
    val labels = allLabelsFit(layout, names.values)
    // Without labels, the mark of the chosen tab is drawn here: the bar's own
    // is wider than a tab where there are many.
    val mark = with(LocalDensity.current) { currentWindowSize().width.toDp() } / names.size.coerceAtLeast(1) - BAR_GAP
    val colors = NavigationSuiteDefaults.itemColors(
        navigationBarItemColors = if (labels) NavigationBarItemDefaults.colors() else NavigationBarItemDefaults.colors(indicatorColor = Color.Transparent),
    )

    CompositionLocalProvider(LocalNavigator provides navigator) {
    NavigationSuiteScaffold(
        navigationSuiteItems = {
            tabs.forEach { t ->
                val name = names.getValue(t)
                item(
                    selected = t == selected,
                    onClick = {
                        onOpened()
                        if (t == selected) nav.backToTop(t) else nav.goTop(t.route)
                        tab = t
                    },
                    // Without its label, the icon names the tab for TalkBack.
                    icon = {
                        if (labels) Icon(t.icon, null) else BarIcon(t.icon, name, t == selected, minOf(mark, BAR_MARK))
                    },
                    colors = colors,
                    label = if (labels) ({ Text(name, maxLines = 1) }) else null,
                )
            }
        },
        layoutType = layout,
    ) {
        BoxWithConstraints {
        // Tablets in landscape: the queue stays visible beside the other screens.
        val queueBeside = prefs.sideQueue && maxWidth >= SIDE_QUEUE_FROM && Part.MUSIC in parts
        // Wide windows show what plays in the top bar of the screens instead of
        // a bar below them: height is what they lack.
        val atTop = maxWidth - (if (queueBeside) SIDE_QUEUE else 0.dp) >= TOP_PLAYER_FROM
        val openNow by rememberUpdatedState {
            if (selected == Top.NOW) nav.backToTop(Top.NOW) else nav.goTop(NowRoute)
            tab = Top.NOW
        }
        val topPlayer = remember<@Composable () -> Unit> { { TopPlayer(onOpen = { openNow() }) } }
        Scaffold(
            snackbarHost = { SnackbarHost(snackbar) },
            bottomBar = {
                Column {
                    if (entry?.destination?.hasRoute(PhotoTutorialsRoute::class) != true) {
                        TutorialBar(onOpen = { if (!nav.popBackStack(PhotoTutorialsRoute, inclusive = false)) nav.navigate(PhotoTutorialsRoute) })
                    }
                    if (!atTop && entry?.destination?.hasRoute(NowRoute::class) != true) MiniPlayer(onOpen = { openNow() })
                }
            },
        ) { padding ->
            // The padding is taken (a screen's own top bar adds no second
            // status bar gap); the keyboard pushes the screen up.
            Column(Modifier.fillMaxSize().padding(padding).consumeWindowInsets(padding).imePadding()) {
                when {
                    unauthorized -> Banner(stringResource(R.string.banner_unauthorized), stringResource(R.string.action_pair_again), onPairAgain)
                    networkMissing && connection != Connection.CONNECTED -> Banner(
                        stringResource(R.string.banner_local_network),
                        stringResource(if (networkBlocked) R.string.action_open_app_settings else R.string.action_allow),
                    ) { if (networkBlocked) openAppSettings(ctx) else askNetwork.launch(LocalNetwork.PERMISSION) }
                    outdated != null -> Banner(
                        stringResource(if (outdated == Outdated.APP) R.string.banner_old_app else R.string.banner_old_player),
                        stringResource(R.string.action_retry),
                        repo::reconnect,
                    )
                    connection != Connection.CONNECTED -> Banner(
                        stringResource(R.string.banner_disconnected, server?.title.orEmpty()),
                        stringResource(R.string.action_retry),
                        repo::reconnect,
                    )
                }
                Row(Modifier.weight(1f).fillMaxWidth()) {
                // Changing screens and going back as set in Settings → App.
                val animations = LocalAnimations.current
                CompositionLocalProvider(LocalTopPlayer provides topPlayer.takeIf { atTop && snap?.status?.hasCurrent == true }) {
                NavHost(
                    nav,
                    startDestination = NowRoute,
                    modifier = Modifier.weight(1f).fillMaxHeight(),
                    enterTransition = ScreenTransitions.enter(animations),
                    exitTransition = ScreenTransitions.exit(animations),
                ) {
                    composable<NowRoute> {
                        NowPlayingScreen(onOpenAlbum = { nav.navigate(AlbumRoute(it)) }, onCustomize = { nav.navigate(NowLayoutRoute) }, onQueue = navigator::queue)
                    }
                    composable<MusicRoute> {
                        LibraryScreen(musicTab, onTab = { musicTab = it }, onSearch = { nav.navigate(SearchRoute) })
                    }
                    composable<RadioRoute> { io.github.hofheinz.prmp.ui.radio.RadioScreen() }
                    composable<WebRoute> { io.github.hofheinz.prmp.ui.web.WebScreen() }
                    composable<PhotosRoute> { io.github.hofheinz.prmp.ui.photos.PhotosScreen(photosTab, onTab = { photosTab = it }) }
                    composable<PhotoAlbumRoute> { io.github.hofheinz.prmp.ui.photos.PhotoAlbumScreen(onBack = back) }
                    composable<PhotoFolderRoute> {
                        io.github.hofheinz.prmp.ui.photos.PhotoFolderScreen(onBack = back, onAdded = { nav.popBackStack<PhotoAlbumRoute>(inclusive = false) })
                    }
                    composable<PhotoViewRoute> { io.github.hofheinz.prmp.ui.photos.PhotoViewScreen(onBack = back) }
                    composable<PhotoEditRoute> { io.github.hofheinz.prmp.ui.photos.PhotoEditScreen(onBack = back) }
                    composable<SlideshowSettingsRoute> { io.github.hofheinz.prmp.ui.photos.SlideshowSettingsScreen(onBack = back) }
                    composable<PhotoGuideRoute> { io.github.hofheinz.prmp.ui.photos.PhotoGuideScreen(onBack = back) }
                    composable<PhotoUploadRoute> { io.github.hofheinz.prmp.ui.photos.PhotoUploadScreen(onBack = back) }
                    composable<PhotoTutorialsRoute> { io.github.hofheinz.prmp.ui.photos.PhotoTutorialsScreen(onBack = back) }
                    composable<VideoTabRoute> {
                        io.github.hofheinz.prmp.ui.videos.VideosScreen(
                            onVideo = { nav.navigate(VideoRoute(it)) },
                            onSeries = { nav.navigate(SeriesRoute(it)) },
                        )
                    }
                    composable<LiveTvRoute> {
                        io.github.hofheinz.prmp.ui.tv.TvScreen(
                            onManage = { nav.navigate(TvChannelsRoute) },
                            onRecordings = { nav.navigate(RecordingsRoute) },
                            onTeletext = { nav.navigate(TeletextRoute(it)) },
                        )
                    }
                    composable<TeletextRoute> {
                        val r = it.toRoute<TeletextRoute>()
                        io.github.hofheinz.prmp.ui.tv.TeletextScreen(r.channel, onBack = back)
                    }
                    composable<InfoPagesRoute> {
                        io.github.hofheinz.prmp.ui.pages.InfoPagesScreen(
                            it.toRoute<InfoPagesRoute>().page,
                            onBack = back,
                            onEdit = { nav.navigate(InfoPagesEditorRoute) },
                        )
                    }
                    composable<InfoPagesEditorRoute> {
                        io.github.hofheinz.prmp.ui.pages.InfoPagesEditor(
                            onBack = back,
                            onView = {
                                // Back to the pages if they led here.
                                if (nav.previousBackStackEntry?.destination?.hasRoute(InfoPagesRoute::class) == true) back() else navigator.infoPages(0)
                            },
                        )
                    }
                    composable<OnlineRoute> {
                        io.github.hofheinz.prmp.ui.online.OnlineScreen(onPlaylist = { nav.navigate(OnlinePlaylistRoute(it)) })
                    }
                    composable<OnlinePlaylistRoute> {
                        io.github.hofheinz.prmp.ui.online.OnlinePlaylistScreen(onBack = back)
                    }
                    composable<RecordingsRoute> {
                        io.github.hofheinz.prmp.ui.tv.RecordingsScreen(onBack = back)
                    }
                    composable<TvChannelsRoute> {
                        io.github.hofheinz.prmp.ui.tv.TvChannelsScreen(onBack = back)
                    }
                    composable<SeriesRoute> {
                        io.github.hofheinz.prmp.ui.videos.SeriesScreen(onBack = back, onDisc = { nav.navigate(VideoRoute(it)) })
                    }
                    composable<VideoRoute> {
                        io.github.hofheinz.prmp.ui.videos.VideoScreen(onBack = back, onPlaying = {
                            nav.goTop(NowRoute)
                            tab = Top.NOW
                        })
                    }
                    composable<SettingsRoute> {
                        SettingsScreen(
                            settingsTab,
                            onTab = { settingsTab = it },
                            SettingsLinks(
                                pairAnother = onPairAgain,
                                nowPlayingLayout = { nav.navigate(NowLayoutRoute) },
                                smartShuffle = navigator::smartShuffle,
                                surround = { nav.navigate(SurroundRoute) },
                                musicLights = { nav.navigate(MusicLightsRoute) },
                                remoteKeys = { nav.navigate(RemoteKeysRoute) },
                                infoPagesSetup = { nav.navigate(InfoPagesEditorRoute) },
                                channels = { nav.navigate(TvChannelsRoute) },
                                slideshow = { nav.navigate(SlideshowSettingsRoute) },
                                photoUpload = { nav.navigate(PhotoUploadRoute) },
                                sendToComputer = onSendToComputer,
                            ),
                        )
                    }
                    composable<RemoteKeysRoute> { io.github.hofheinz.prmp.ui.settings.RemoteKeysScreen(onBack = back) }
                    composable<PlaylistRoute> { PlaylistScreen(onBack = back) }
                    composable<TrackInfoRoute> { TrackInfoScreen(onBack = back) }
                    composable<NowLayoutRoute> { NowLayoutScreen(onBack = back) }
                    composable<MusicBrainzRoute> { MusicBrainzScreen(onBack = back) }
                    composable<LyricsRoute> { LyricsScreen(onBack = back) }
                    composable<SmartRoute> { SmartShuffleScreen(onBack = back) }
                    composable<SurroundRoute> { SurroundScreen(onBack = back) }
                    composable<LightsRoute> {
                        io.github.hofheinz.prmp.ui.lights.LightsHome(
                            onRoom = { nav.navigate(LightRoomRoute(it)) },
                            onDevice = { nav.navigate(LightDeviceRoute(it)) },
                            onAdd = { nav.navigate(LightAddRoute) },
                            onGroups = { nav.navigate(LightGroupsRoute) },
                            onMusic = { nav.navigate(MusicLightsRoute) },
                            onAtmospheres = { nav.navigate(LightAtmospheresRoute) },
                            onRoutines = { nav.navigate(LightRoutinesRoute) },
                        )
                    }
                    composable<LightRoutinesRoute> {
                        io.github.hofheinz.prmp.ui.lights.RoutinesScreen(onBack = back, onEdit = { id, kind -> nav.navigate(LightRoutineRoute(id, kind)) })
                    }
                    composable<LightRoutineRoute> {
                        val r = it.toRoute<LightRoutineRoute>()
                        io.github.hofheinz.prmp.ui.lights.RoutineEditor(r.id, r.kind, onBack = back)
                    }
                    composable<MusicLightsRoute> {
                        io.github.hofheinz.prmp.ui.lights.MusicLightsScreen(onBack = back, onDiagnostics = { nav.navigate(LightsDiagnosticsRoute) })
                    }
                    composable<LightAtmospheresRoute> { io.github.hofheinz.prmp.ui.lights.AtmospheresScreen(onBack = back) }
                    composable<LightsDiagnosticsRoute> { io.github.hofheinz.prmp.ui.lights.LightsDiagnosticsScreen(onBack = back) }
                    composable<LightAddRoute> { io.github.hofheinz.prmp.ui.lights.AddDeviceScreen(onBack = back) }
                    composable<LightGroupsRoute> {
                        io.github.hofheinz.prmp.ui.lights.GroupsScreen(onBack = back, onGroup = { nav.navigate(LightRoomRoute(it)) })
                    }
                    composable<LightRoomRoute> {
                        val r = it.toRoute<LightRoomRoute>()
                        io.github.hofheinz.prmp.ui.lights.RoomScreen(r.id, onBack = back, onDevice = { d -> nav.navigate(LightDeviceRoute(d)) }, onPalettes = { nav.navigate(LightAtmospheresRoute) })
                    }
                    composable<LightDeviceRoute> {
                        io.github.hofheinz.prmp.ui.lights.DeviceScreen(it.toRoute<LightDeviceRoute>().ieee, onBack = back)
                    }
                    composable<HelpRoute> {
                        io.github.hofheinz.prmp.ui.help.HelpScreen(it.toRoute<HelpRoute>().topic, onBack = back)
                    }
                    composable<SearchRoute> { SearchScreen(onBack = back) }
                    composable<AlbumRoute> { AlbumScreen(onBack = back) }
                    composable<ArtistRoute> { ArtistScreen(onBack = back) }
                }
                }
                // Not twice, beside the Queue tab of Music.
                val queueTabShown = entry?.destination?.hasRoute(MusicRoute::class) == true && musicTab == MusicTab.QUEUE
                if (queueBeside && !queueTabShown) {
                    VerticalDivider()
                    Box(Modifier.width(SIDE_QUEUE).fillMaxHeight()) { QueueScreen() }
                }
                }
            }
        }
        }
    }

    }

    addTo?.let { src -> AddToPlaylistDialog(src) { addTo = null } }
    PhotosOut()

    takeOver?.let { ev ->
        ConfirmDialog(
            stringResource(R.string.takeover_title),
            stringResource(R.string.takeover_text),
            stringResource(R.string.takeover_confirm),
            onDismiss = { takeOver = null },
        ) { scope.launch { ev.retry() } }
    }
    instead?.let { ev ->
        // Once it plays, or has failed, there is nothing left to decide.
        val begins = snap?.status?.begins
        LaunchedEffect(begins == null) { if (begins == null) instead = null }
        ConfirmDialog(
            stringResource(R.string.instead_title),
            stringResource(R.string.instead_text, begins?.name ?: ev.name),
            stringResource(R.string.instead_confirm),
            onDismiss = { instead = null },
            cancel = stringResource(R.string.instead_wait),
        ) { ev.start() }
    }
}

/** The current tab again: back to its first screen (every tap changes the view). */
private fun NavHostController.backToTop(t: Top) {
    if (!popBackStack(t.route, inclusive = false)) goTop(t.route)
}

/**
 * Switches to a top-level screen. Library, queue and settings come back as
 * they were left; "Now playing" always shows the player itself (not lyrics
 * or info opened from it earlier).
 */
private fun NavHostController.goTop(route: Any) = navigate(route) {
    popUpTo(graph.findStartDestination().id) { saveState = true }
    launchSingleTop = true
    restoreState = route != NowRoute
}

@Composable
private fun Banner(text: String, action: String, onAction: () -> Unit) {
    Surface(color = MaterialTheme.colorScheme.errorContainer, modifier = Modifier.fillMaxWidth()) {
        Row(Modifier.padding(horizontal = 16.dp, vertical = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(text, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onErrorContainer, modifier = Modifier.weight(1f))
            Spacer(Modifier.padding(4.dp))
            TextButton(onClick = onAction) { Text(action) }
        }
    }
}

/** The width of the queue beside the other screens, and the least width of both. */
private val SIDE_QUEUE = 380.dp
private val SIDE_QUEUE_FROM = 960.dp

/** From this width on, a screen's top bar has room for what plays. */
private val TOP_PLAYER_FROM = SIDE_QUEUE_FROM - SIDE_QUEUE

/** Height of a navigation rail item with its label, and the gap to the next. */
private val RAIL_ITEM = 64.dp

/** The navigation rail's own padding, above and below its items. */
private val RAIL_PADDING = 8.dp

/**
 * How the [tabs] tabs are shown: as Material chooses for the window (a bar at
 * the bottom on phones, a rail at the side of wider windows), but a bar where
 * a rail would not fit them all in the window's height (a phone or a tablet
 * in landscape, a short window in DeX or split screen): its last tabs would
 * be cut off, out of reach.
 */
@Composable
private fun navigationLayout(tabs: Int): NavigationSuiteType {
    val preferred = NavigationSuiteScaffoldDefaults.calculateFromAdaptiveInfo(currentWindowAdaptiveInfo())
    if (preferred != NavigationSuiteType.NavigationRail) return preferred
    val density = LocalDensity.current
    val bars = WindowInsets.systemBars
    val height = with(density) { (currentWindowSize().height - bars.getTop(density) - bars.getBottom(density)).toDp() }
    return if (RAIL_ITEM * tabs + RAIL_PADDING * 2 <= height) preferred else NavigationSuiteType.NavigationBar
}

/** Between the items of a navigation bar. */
private val BAR_GAP = 8.dp

/** The usual width of the mark behind the chosen tab's icon. */
private val BAR_MARK = 56.dp

/** A tab without its label: the icon, on a [mark] of this width when it is [chosen]. */
@Composable
private fun BarIcon(icon: ImageVector, name: String, chosen: Boolean, mark: Dp) {
    val fill = if (chosen) MaterialTheme.colorScheme.secondaryContainer else Color.Transparent
    Box(Modifier.size(mark, 32.dp).background(fill, CircleShape), contentAlignment = Alignment.Center) { Icon(icon, name) }
}

/**
 * Whether a navigation bar shows the [names] of its tabs: not where the
 * window is too narrow for one of them (a phone with many tabs, large text),
 * which would cut it short. The screen's own title says where one is.
 */
@Composable
private fun allLabelsFit(layout: NavigationSuiteType, names: Collection<String>): Boolean {
    if (layout != NavigationSuiteType.NavigationBar || names.isEmpty()) return true
    val measurer = rememberTextMeasurer()
    val style = MaterialTheme.typography.labelMedium
    val each = currentWindowSize().width / names.size - with(LocalDensity.current) { BAR_GAP.roundToPx() }
    return names.all { measurer.measure(it, style, maxLines = 1).size.width <= each }
}

/**
 * Android 13+: asks once for permission to show notifications (the playback
 * controls outside the app), when [ready]: after the local network request,
 * as Android drops a second request made while one is open.
 */
@Composable
private fun NotificationPermission(ready: Boolean) {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return
    val ctx = LocalContext.current
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { }
    LaunchedEffect(ready) {
        val granted = ContextCompat.checkSelfPermission(ctx, Manifest.permission.POST_NOTIFICATIONS) ==
            PackageManager.PERMISSION_GRANTED
        if (ready && !granted) launcher.launch(Manifest.permission.POST_NOTIFICATIONS)
    }
}
