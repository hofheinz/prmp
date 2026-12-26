package io.github.hofheinz.prmp.media

import android.app.NotificationManager
import android.content.Intent
import android.os.Bundle
import android.os.Looper
import android.view.KeyEvent
import androidx.media3.common.util.UnstableApi
import androidx.media3.session.MediaSession
import androidx.test.core.app.ApplicationProvider
import io.github.hofheinz.prmp.PrmpApp
import io.github.hofheinz.prmp.api.PinnedTrustManager
import io.github.hofheinz.prmp.data.ServerConfig
import io.github.hofheinz.prmp.data.Token
import mockwebserver3.Dispatcher
import mockwebserver3.MockResponse
import mockwebserver3.MockWebServer
import mockwebserver3.RecordedRequest
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener
import okhttp3.tls.HandshakeCertificates
import okhttp3.tls.HeldCertificate
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import java.time.Duration
import java.util.concurrent.CopyOnWriteArrayList

/**
 * What the player is asked when Android winds the media session down:
 * nothing. The TV went black for everyone when the notification was swiped
 * away on a phone (up to 0.8.47).
 */
@androidx.annotation.OptIn(UnstableApi::class)
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class PlaybackServiceTest {
    private val app get() = ApplicationProvider.getApplicationContext<PrmpApp>()
    private val cert = HeldCertificate.Builder().commonName("prmp").build()
    private val server = MockWebServer()
    private val commands = CopyOnWriteArrayList<String>()
    private val service = Robolectric.buildService(PlaybackService::class.java)

    /** The player's status: live TV, [state]. */
    @Volatile private var state = "playing"
    private val status get() = """{"type":"status","seq":1,"state":"stopped","mode":"video",
        "video":{"id":1,"title":"Channel One","kind":"tv","state":"$state","channel":{"id":1,"name":"Channel One","number":1}}}"""

    @Before
    fun start() {
        server.useHttps(HandshakeCertificates.Builder().heldCertificate(cert).build().sslSocketFactory())
        server.dispatcher = object : Dispatcher() {
            override fun dispatch(request: RecordedRequest): MockResponse {
                if (request.method == "POST") commands += request.url.encodedPath
                if (!request.url.encodedPath.endsWith("/events")) return MockResponse.Builder().body(status).build()
                return MockResponse.Builder().webSocketUpgrade(object : WebSocketListener() {
                    override fun onOpen(webSocket: WebSocket, response: Response) {
                        webSocket.send(status)
                    }
                }).build()
            }
        }
        server.start()
        val pin = PinnedTrustManager.fingerprint(cert.certificate.encoded)
        app.repository.activate(ServerConfig("127.0.0.1", server.port, pin, Token("token"), deviceId = 1, role = "admin", id = 1))
    }

    @After
    fun stop() {
        service.destroy()
        app.repository.activate(null)
        server.close()
    }

    private val notifications get() = shadowOf(app.getSystemService(NotificationManager::class.java)).allNotifications

    /** Let the main thread work until [done], [ms] at most. */
    private fun work(ms: Long, done: () -> Boolean = { false }) {
        val until = System.currentTimeMillis() + ms
        while (System.currentTimeMillis() < until && !done()) {
            shadowOf(Looper.getMainLooper()).idleFor(Duration.ofMillis(10))
            Thread.sleep(10)
        }
    }

    /** The service with a session and its notification, the TV in [state]. */
    private fun shown(state: String): PlaybackService {
        this.state = state
        val s = service.create().get()
        val anyone = MediaSession.ControllerInfo.createTestOnlyControllerInfo("test", 1, 1, 1, 1, true, Bundle.EMPTY, false)
        s.addSession(s.onGetSession(anyone)!!)
        work(20_000) { notifications.isNotEmpty() }
        assertEquals(1, notifications.size)
        return s
    }

    private fun key(code: Int) = Intent(Intent.ACTION_MEDIA_BUTTON).setPackage(app.packageName)
        .putExtra(Intent.EXTRA_KEY_EVENT, KeyEvent(KeyEvent.ACTION_DOWN, code))

    @Test
    fun swipingTheNotificationAwayDoesNotStopTheTv() {
        val s = shown("playing")
        s.onStartCommand(shadowOf(notifications.first().deleteIntent).savedIntent, 0, 1)
        work(1_000)
        assertEquals(emptyList<String>(), commands)
        assertTrue(shadowOf(s).isStoppedBySelf)
    }

    @Test
    fun closingTheAppWhileTheTvLoadsDoesNotPauseIt() {
        val s = shown("buffering")
        s.onTaskRemoved(null)
        work(1_000)
        assertEquals(emptyList<String>(), commands)
    }

    @Test
    fun closingTheAppWhilePausedEndsTheService() {
        val s = shown("paused")
        s.onTaskRemoved(null)
        work(1_000)
        assertEquals(emptyList<String>(), commands)
        assertTrue(shadowOf(s).isStoppedBySelf)
    }

    @Test
    fun aMediaKeyPausesButNoneStops() {
        val s = shown("playing")
        s.onStartCommand(key(KeyEvent.KEYCODE_MEDIA_STOP), 0, 1)
        work(1_000)
        assertEquals(emptyList<String>(), commands)
        s.onStartCommand(key(KeyEvent.KEYCODE_MEDIA_PAUSE), 0, 2)
        work(10_000) { commands.isNotEmpty() }
        assertEquals(listOf("/api/v1/player/pause"), commands.toList())
    }
}
