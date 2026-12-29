package io.github.hofheinz.prmp

import android.content.ComponentName
import android.content.Intent
import android.os.Bundle
import android.view.KeyEvent
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.lifecycle.HasDefaultViewModelProviderFactory
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.ViewModel
import androidx.lifecycle.ViewModelStore
import androidx.lifecycle.ViewModelStoreOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.lifecycleScope
import androidx.lifecycle.repeatOnLifecycle
import androidx.lifecycle.viewmodel.compose.LocalViewModelStoreOwner
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import com.google.common.util.concurrent.ListenableFuture
import io.github.hofheinz.prmp.data.ComputerLink
import io.github.hofheinz.prmp.data.PairingInfo
import io.github.hofheinz.prmp.media.PlaybackService
import io.github.hofheinz.prmp.ui.AppScreen
import io.github.hofheinz.prmp.ui.MainScaffold
import io.github.hofheinz.prmp.ui.components.CrashReport
import io.github.hofheinz.prmp.ui.components.VolumeFlash
import io.github.hofheinz.prmp.ui.components.VolumePress
import io.github.hofheinz.prmp.ui.components.handleVolumeKey
import io.github.hofheinz.prmp.ui.online.linkIn
import io.github.hofheinz.prmp.ui.pairing.PairingScreen
import io.github.hofheinz.prmp.ui.photos.ComputerOffer
import io.github.hofheinz.prmp.ui.photos.PhotoSendScreen
import io.github.hofheinz.prmp.ui.theme.PrmpTheme
import io.github.hofheinz.prmp.ui.theme.ScaledUi
import io.github.hofheinz.prmp.ui.theme.SystemBarsLikeTheme
import kotlinx.coroutines.launch

/**
 * The app's only activity. Shows the pairing screen while not paired (or
 * when asked to pair again), else [MainScaffold], and on top of either the
 * screen that sends photos to a computer. Takes `prmp://pair` and
 * `prmp://photos` links (QR codes, see [PairingInfo] and [ComputerLink]) and
 * web addresses shared to the app (for Online videos), opens the screen a home screen shortcut names
 * ([AppScreen]), routes the volume keys to the player, and keeps the
 * events connection and the media session open while visible.
 */
class MainActivity : ComponentActivity() {
    private val repo get() = app.repository

    /** A prmp://pair link that opened the app. */
    private var link by mutableStateOf<PairingInfo?>(null)

    /** A computer that takes photos, from a prmp://photos link that opened the app, or a code read when pairing. */
    private var computer by mutableStateOf<ComputerOffer?>(null)

    /** The screen a shortcut on the home screen asks for. */
    private var screen by mutableStateOf<AppScreen?>(null)
    private var controller: ListenableFuture<MediaController>? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        if (savedInstanceState == null) {
            opened(intent)
            screen = AppScreen.of(intent)
            shared(intent)
        }
        setContent {
            val prefs by app.settings.state.collectAsStateWithLifecycle()
            SystemBarsLikeTheme(this)
            PrmpTheme {
                ScaledUi(prefs.uiScale) {
                    Surface(color = MaterialTheme.colorScheme.background) { App() }
                }
            }
        }
        // While visible and paired, keep the media session service connected
        // (notification, lock screen and volume keys come from it).
        lifecycleScope.launch {
            repeatOnLifecycle(Lifecycle.State.STARTED) {
                repo.acquire()
                try {
                    repo.server.collect { s -> if (s != null) connectSession() else releaseSession() }
                } finally {
                    releaseSession()
                    repo.release()
                }
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        opened(intent)
        AppScreen.of(intent)?.let { screen = it }
        shared(intent)
    }

    /** A link that opened the app: any app or web page may have made it, so each is asked about before it is followed. */
    private fun opened(intent: Intent?) {
        val uri = intent?.data ?: return
        PairingInfo.parse(uri)?.let { link = it }
        ComputerLink.parse(uri)?.let { computer = ComputerOffer(it, scanned = false) }
    }

    /** A web address shared to the app ("Share" in a browser or the YouTube app): play it online. */
    private fun shared(intent: Intent?) {
        if (intent?.action != Intent.ACTION_SEND) return
        linkIn(intent.getStringExtra(Intent.EXTRA_TEXT))?.let(repo::shareLink)
    }

    /** Connect a media controller to [PlaybackService], which starts the media session. */
    private fun connectSession() {
        if (controller != null) return
        controller = MediaController.Builder(this, SessionToken(this, ComponentName(this, PlaybackService::class.java))).buildAsync()
    }

    private fun releaseSession() {
        controller?.let(MediaController::releaseFuture)
        controller = null
    }

    /** The last volume key press, for the note on screen. */
    private var volumePress by mutableStateOf<VolumePress?>(null)

    override fun onResume() {
        super.onResume()
        // 12 or 24 hours, as set in Android (it may have changed meanwhile).
        io.github.hofheinz.prmp.ui.clock24 = android.text.format.DateFormat.is24HourFormat(this)
    }

    /**
     * Volume keys in the app go to the player as set in Settings (by
     * default to its output device), or are left to this device. The screen's
     * views do not take them, so they arrive here on every screen; the
     * key-up is taken too, so Android shows no volume slider of its own.
     */
    override fun onKeyDown(keyCode: Int, event: KeyEvent): Boolean =
        handleVolumeKey(event, app.settings.state.value.volumeKeys, repo) { volumePress = it } || super.onKeyDown(keyCode, event)

    override fun onKeyUp(keyCode: Int, event: KeyEvent): Boolean =
        handleVolumeKey(event, app.settings.state.value.volumeKeys, repo) { volumePress = it } || super.onKeyUp(keyCode, event)

    @Composable
    private fun App() {
        val server by repo.server.collectAsStateWithLifecycle()
        // Pairing screen open "on top of" the pairing identified by this key
        // (the player's number and a hash of the stored token, "" if none). A
        // successful pairing (with this player again or another one) changes
        // it and so closes the screen; rotation keeps it open.
        val key = server?.let { "${it.id}:${it.token.hashCode()}" } ?: ""
        var pairingOver by rememberSaveable { mutableStateOf<String?>(null) }
        val pairing = pairingOver != null && pairingOver == key
        val pending = link
        LaunchedEffect(pending) { if (pending != null) pairingOver = key }
        CrashReport()

        // Sending photos to a computer goes without a player. Afterwards the
        // screen below is as it was left.
        var sending by rememberSaveable { mutableStateOf(false) }
        val offer = computer
        LaunchedEffect(offer) { if (offer != null) sending = true }
        val below = rememberSaveableStateHolder()
        if (sending) {
            PhotoSendScreen(offer, onOffer = { computer = null }, onBack = { sending = false })
            return
        }
        below.SaveableStateProvider("app") {
            if (server == null || pairing) {
                PairingScreen(
                    link = pending,
                    onLinkConsumed = { link = null },
                    onComputer = {
                        computer = it?.let { link -> ComputerOffer(link, scanned = true) }
                        sending = true
                    },
                    onCancel = if (server != null) ({ pairingOver = null }) else null,
                )
            } else {
                Player(server?.id ?: 0, onPairAgain = { pairingOver = key }, onSendToComputer = { sending = true })
            }
        }
    }

    /** The screens of the player operated, number [id]. */
    @Composable
    private fun Player(id: Long, onPairAgain: () -> Unit, onSendToComputer: () -> Unit) {
        // Each player's screens start afresh, with view models of their
        // own that are dropped when another player is operated.
        val scopes: PlayerViewModels = viewModel()
        key(id) {
            val owner = remember(id) {
                object : ViewModelStoreOwner, HasDefaultViewModelProviderFactory {
                    override val viewModelStore: ViewModelStore = scopes.storeFor(id)
                    override val defaultViewModelProviderFactory get() = this@MainActivity.defaultViewModelProviderFactory
                    override val defaultViewModelCreationExtras get() = this@MainActivity.defaultViewModelCreationExtras
                }
            }
            CompositionLocalProvider(LocalViewModelStoreOwner provides owner) {
                MainScaffold(onPairAgain, onSendToComputer, open = screen, onOpened = { screen = null })
            }
        }
        VolumeFlash(volumePress, repo)
    }
}

/**
 * The view models of one player's screens (kept across rotation, as the
 * activity's): when another player is operated, they are cleared, so
 * nothing loaded from the old player lingers or keeps listening.
 */
class PlayerViewModels : ViewModel() {
    private var id: Long? = null
    private var store = ViewModelStore()

    /** The store for player [id]; a fresh one (the old cleared) when [id] changed. */
    fun storeFor(id: Long): ViewModelStore {
        if (id != this.id) {
            store.clear()
            store = ViewModelStore()
            this.id = id
        }
        return store
    }

    override fun onCleared() = store.clear()
}
