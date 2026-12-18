package io.github.hofheinz.prmp

import android.app.Application
import coil3.ImageLoader
import coil3.PlatformContext
import coil3.SingletonImageLoader
import coil3.network.okhttp.OkHttpNetworkFetcherFactory
import coil3.request.crossfade
import io.github.hofheinz.prmp.data.LrcLib
import io.github.hofheinz.prmp.data.LyricsRepository
import io.github.hofheinz.prmp.data.MusicBrainz
import io.github.hofheinz.prmp.data.PlayerRepository
import io.github.hofheinz.prmp.data.ServerStore
import io.github.hofheinz.prmp.data.UiSettings
import io.github.hofheinz.prmp.smart.SmartShuffle
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.conflate
import kotlinx.coroutines.launch
import okhttp3.Call
import okhttp3.OkHttpClient
import java.io.IOException

class PrmpApp : Application(), SingletonImageLoader.Factory {
    override fun onCreate() {
        super.onCreate()
        CrashLog.install(this)
        smartShuffle.start()
        // A TV guide switched on in an app before 0.6.14 goes to the player once.
        io.github.hofheinz.prmp.data.GuideHandover(repository, settings, scope).start()
        // Light changes seen by the app (any client): redraw the widgets.
        // At most every two seconds (effects that follow the music change them often).
        scope.launch {
            repository.lightsChanged.conflate().collect {
                io.github.hofheinz.prmp.widget.LightsWidget.refreshAll(this@PrmpApp)
                kotlinx.coroutines.delay(2000)
            }
        }
        // Unlocking the phone: the widget shows what changed meanwhile
        // elsewhere (remotes, other phones), while the app is not connected
        // to the player's events (in the background).
        androidx.core.content.ContextCompat.registerReceiver(
            this,
            object : android.content.BroadcastReceiver() {
                override fun onReceive(context: android.content.Context, intent: android.content.Intent) {
                    io.github.hofheinz.prmp.widget.LightsWidget.refreshIfStale(context)
                }
            },
            android.content.IntentFilter(android.content.Intent.ACTION_USER_PRESENT),
            androidx.core.content.ContextCompat.RECEIVER_NOT_EXPORTED,
        )
        // Joining a network (coming home: the phone moves to the Wi-Fi the
        // player is on): fresh states, after a moment for the network to
        // settle. A refresh that failed before (away) left them unknown.
        runCatching {
            getSystemService(android.net.ConnectivityManager::class.java)?.registerDefaultNetworkCallback(
                object : android.net.ConnectivityManager.NetworkCallback() {
                    override fun onAvailable(network: android.net.Network) {
                        scope.launch {
                            kotlinx.coroutines.delay(3000)
                            io.github.hofheinz.prmp.widget.LightsWidget.refreshAll(this@PrmpApp)
                        }
                    }
                },
            )
        }
    }

    val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)

    val repository: PlayerRepository by lazy {
        PlayerRepository(ServerStore(this), scope).also { r -> r.strings = { getString(it) } }
    }

    val settings: UiSettings by lazy { UiSettings(this) }

    val metadataFill: io.github.hofheinz.prmp.data.MetadataFiller by lazy {
        io.github.hofheinz.prmp.data.MetadataFiller(repository, lyrics, settings, scope)
    }

    val smartShuffle: SmartShuffle by lazy { SmartShuffle(this, repository, settings, scope) }

    val lyrics: LyricsRepository by lazy {
        val ua = "prmp-android/${BuildConfig.VERSION_NAME} ( https://github.com/hofheinz/prmp )"
        LyricsRepository(this, repository, LrcLib(ua)) { settings.state.value.onlineLyrics }
    }

    val musicBrainz: MusicBrainz by lazy {
        MusicBrainz(
            "prmp-android/${BuildConfig.VERSION_NAME} ( https://github.com/hofheinz/prmp )",
            store = object : io.github.hofheinz.prmp.data.MbStore {
                override suspend fun load(kind: String, id: String) = repository.api?.mbPage(kind, id)
                override suspend fun save(kind: String, id: String, json: String) {
                    repository.api?.putMbPage(kind, id, json)
                }
            },
        )
    }

    /** Refuses every request; used for cover URLs while no player is paired. */
    private val offline by lazy {
        OkHttpClient.Builder().addInterceptor { throw IOException("not paired") }.build()
    }

    /** For pictures from the web: no token, the system's certificates. */
    private val web by lazy {
        OkHttpClient.Builder()
            .callTimeout(30, java.util.concurrent.TimeUnit.SECONDS)
            .addInterceptor { chain ->
                chain.proceed(chain.request().newBuilder().header("User-Agent", "prmp-android/${BuildConfig.VERSION_NAME}").build())
            }
            .build()
    }

    override fun newImageLoader(context: PlatformContext): ImageLoader {
        // Covers are fetched through the pinned, authenticated client of the
        // current player (looked up per request, so re-pairing just works);
        // pictures from the web (online video thumbnails, channel logos)
        // through a plain client that never sends the player's token.
        val calls = Call.Factory { request ->
            val api = repository.api
            val player = api != null && request.url.host == api.base.host && request.url.port == api.base.port
            when {
                player -> api.http
                request.url.isHttps -> web
                else -> offline
            }.newCall(request)
        }
        return ImageLoader.Builder(context)
            .components { add(OkHttpNetworkFetcherFactory(callFactory = { calls })) }
            .crossfade(true)
            .build()
    }
}

val android.content.Context.app: PrmpApp get() = applicationContext as PrmpApp
