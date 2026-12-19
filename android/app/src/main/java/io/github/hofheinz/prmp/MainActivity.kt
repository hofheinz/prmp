package io.github.hofheinz.prmp

import android.Manifest
import android.content.ComponentName
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import android.view.KeyEvent
import androidx.activity.ComponentActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.core.content.ContextCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.lifecycleScope
import androidx.lifecycle.repeatOnLifecycle
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import com.google.common.util.concurrent.ListenableFuture
import io.github.hofheinz.prmp.data.PairingInfo
import io.github.hofheinz.prmp.media.PlaybackService
import io.github.hofheinz.prmp.ui.MainScaffold
import io.github.hofheinz.prmp.ui.components.CrashReport
import io.github.hofheinz.prmp.ui.components.VolumeFlash
import io.github.hofheinz.prmp.ui.components.VolumePress
import io.github.hofheinz.prmp.ui.components.handleVolumeKey
import io.github.hofheinz.prmp.ui.online.linkIn
import io.github.hofheinz.prmp.ui.pairing.PairingScreen
import io.github.hofheinz.prmp.ui.theme.PrmpTheme
import io.github.hofheinz.prmp.ui.theme.ScaledUi
import io.github.hofheinz.prmp.ui.theme.SystemBarsLikeTheme
import kotlinx.coroutines.launch

/**
 * The app's only activity. Shows the pairing screen while not paired (or
 * when asked to pair again), else [MainScaffold]. Takes `prmp://pair` links
 * (QR code, see [PairingInfo]) and web addresses shared to the app (for
 * Online videos), routes the volume keys to the player, and keeps the
 * events connection and the media session open while visible.
 */
class MainActivity : ComponentActivity() {
    private val repo get() = app.repository

    /** A prmp://pair link that opened the app. */
    private var link by mutableStateOf<PairingInfo?>(null)
    private var controller: ListenableFuture<MediaController>? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        if (savedInstanceState == null) {
            link = intent?.data?.let(PairingInfo::parse)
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
        intent.data?.let(PairingInfo::parse)?.let { link = it }
        shared(intent)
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

    /**
     * Volume keys in the app go to the player as set in Settings (by
     * default its own volume), or are left to this device. The screen's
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
        // (a hash of the token, "" if none). A successful pairing changes the
        // token and so closes the screen; rotation keeps it open.
        val key = server?.token?.hashCode()?.toString() ?: ""
        var pairingOver by rememberSaveable { mutableStateOf<String?>(null) }
        val pairing = pairingOver != null && pairingOver == key
        val pending = link
        LaunchedEffect(pending) { if (pending != null) pairingOver = key }
        CrashReport()

        if (server == null || pairing) {
            PairingScreen(
                link = pending,
                onLinkConsumed = { link = null },
                onCancel = if (server != null) ({ pairingOver = null }) else null,
            )
        } else {
            NotificationPermission()
            MainScaffold(onPairAgain = { pairingOver = key })
            VolumeFlash(volumePress, repo)
        }
    }

    @Composable
    private fun NotificationPermission() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return
        val launcher = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { }
        LaunchedEffect(Unit) {
            val granted = ContextCompat.checkSelfPermission(this@MainActivity, Manifest.permission.POST_NOTIFICATIONS) ==
                PackageManager.PERMISSION_GRANTED
            if (!granted) launcher.launch(Manifest.permission.POST_NOTIFICATIONS)
        }
    }
}
