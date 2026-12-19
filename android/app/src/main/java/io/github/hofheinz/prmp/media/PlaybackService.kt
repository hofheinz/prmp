
package io.github.hofheinz.prmp.media

import android.app.PendingIntent
import android.content.Intent
import androidx.media3.common.util.UnstableApi
import androidx.media3.session.CacheBitmapLoader
import androidx.media3.session.DefaultMediaNotificationProvider
import androidx.media3.session.MediaSession
import androidx.media3.session.MediaSessionService
import io.github.hofheinz.prmp.MainActivity
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.app
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel

/**
 * Hosts the media session for the remote player (notification, lock screen,
 * volume keys). [MainActivity] connects a controller while it is started
 * and paired, which starts this service; Media3 keeps it in the foreground
 * while the session reports playback, so the notification and the volume
 * keys outlive the activity. While it runs it holds the repository's event
 * socket ([io.github.hofheinz.prmp.data.PlayerRepository.acquire]).
 *
 * The service is exported, as Media3 requires: other apps on the device
 * (Bluetooth, a watch, Android Auto) may connect a controller and use the
 * commands [RemotePlayer] offers. These are playback controls only (as
 * with the media keys, which any app may send); the library, settings,
 * devices and pairing cannot be reached this way, so every controller is
 * accepted.
 */
@androidx.annotation.OptIn(UnstableApi::class)
class PlaybackService : MediaSessionService() {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private var session: MediaSession? = null

    override fun onCreate() {
        super.onCreate()
        val repo = app.repository
        repo.acquire()
        val open = PendingIntent.getActivity(
            this,
            0,
            Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        session = MediaSession.Builder(this, RemotePlayer(repo, app.settings.state, scope))
            .setBitmapLoader(CacheBitmapLoader(AuthBitmapLoader(repo, scope)))
            .setSessionActivity(open)
            .build()
        setMediaNotificationProvider(
            DefaultMediaNotificationProvider.Builder(this).build().apply { setSmallIcon(R.drawable.ic_notification) },
        )
    }

    /** The one session, for every controller. */
    override fun onGetSession(controllerInfo: MediaSession.ControllerInfo): MediaSession? = session

    override fun onDestroy() {
        session?.run {
            player.release()
            release()
        }
        session = null
        scope.cancel()
        app.repository.release()
        super.onDestroy()
    }
}
