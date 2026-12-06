package io.github.hofheinz.prmp

import io.github.hofheinz.prmp.api.AddMode
import io.github.hofheinz.prmp.api.ApiClient
import io.github.hofheinz.prmp.api.ApiException
import io.github.hofheinz.prmp.api.PlayState
import io.github.hofheinz.prmp.data.PairingInfo
import io.github.hofheinz.prmp.data.ServerConfig
import kotlinx.coroutines.runBlocking
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test
import java.net.URI
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit

/**
 * End-to-end against a running prmpd. Skipped unless PRMP_E2E_URI holds a
 * pairing link from `prmpctl pair` (the player must have a library with at
 * least one album; run it with --null-output --no-cec --no-display).
 */
class LiveServerTest {
    @Test
    fun pairBrowsePlay() = runBlocking {
        val link = System.getenv("PRMP_E2E_URI")
        assumeTrue("PRMP_E2E_URI not set", !link.isNullOrBlank())
        val q = URI(link).rawQuery.split("&").associate { it.substringBefore("=") to it.substringAfter("=") }
        val info = PairingInfo.fromParts(q["h"], q["p"], q["fp"], q["c"])!!

        // Wrong code first: must be refused without consuming the pairing.
        val wrong = runCatching { ApiClient.pair(info.host, info.port, info.fingerprint!!, "0000000000", "test") }
        assertEquals("wrong_code", (wrong.exceptionOrNull() as ApiException).code)

        val res = ApiClient.pair(info.host, info.port, info.fingerprint!!, info.code, "JVM test")
        val api = ApiClient(ServerConfig(info.host, info.port, info.fingerprint!!, res.token, res.device.id, res.device.role))

        val status = api.status()
        assertNotNull(status.server)

        val stats = api.stats()
        assertTrue(stats.albums > 0)
        val albums = api.albums(0)
        assertEquals(stats.albums, albums.total)
        val artists = api.artists(0)
        assertTrue(artists.items.isNotEmpty())
        val detail = api.album(albums.items.first().id)
        assertTrue(detail.tracks.isNotEmpty())
        val search = api.search(detail.album.title.take(4))
        assertTrue(search.albums.isNotEmpty() || search.tracks.isNotEmpty())

        // Events: the hello message is a status.
        val events = LinkedBlockingQueue<String>()
        val ws = api.http.newWebSocket(api.eventsRequest(), object : WebSocketListener() {
            override fun onMessage(webSocket: WebSocket, text: String) { events.add(text) }
            override fun onFailure(webSocket: WebSocket, t: Throwable, response: Response?) { events.add("FAIL $t") }
        })
        assertTrue(events.poll(5, TimeUnit.SECONDS)!!.contains("\"type\":\"status\""))

        // Replace the queue with the album and play its second track (consecutive item IDs).
        val added = api.queueAdd(album = detail.album.id, mode = AddMode.REPLACE)
        val queue = api.queue()
        assertEquals(detail.tracks.size, queue.items.size)
        assertEquals(added.firstItem, queue.items.first().id)
        val idx = if (detail.tracks.size > 1) 1 else 0
        val playing = api.play(itemId = added.firstItem + idx)
        assertEquals(PlayState.PLAYING, playing.state)
        assertEquals(detail.tracks[idx].id, playing.current?.track?.id)

        assertEquals(PlayState.PAUSED, api.pause().state)
        val seeked = api.seek(500)
        assertEquals(500L, seeked.positionMs)
        val shuffled = api.setOptions(shuffle = true)
        assertTrue(shuffled.shuffle)
        assertNotNull(api.queue().playOrder)
        api.setOptions(shuffle = false)
        api.queueRemove(queue.items.last().id)
        assertEquals(queue.items.size - 1, api.queue().items.size)
        api.stop()

        // Volume without CEC reports a CEC error, not a crash.
        val vol = runCatching { api.volume("up") }.exceptionOrNull() as? ApiException
        assertEquals("cec_error", vol?.code)

        assertTrue(api.devices().any { it.id == res.device.id })
        ws.close(1000, null)
        api.revoke(res.device.id)
        val after = runCatching { api.status() }.exceptionOrNull() as? ApiException
        assertEquals(401, after?.status)
    }
}
