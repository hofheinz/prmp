package io.github.hofheinz.prmp

import io.github.hofheinz.prmp.api.AddMode
import io.github.hofheinz.prmp.api.ApiClient
import io.github.hofheinz.prmp.api.ApiException
import io.github.hofheinz.prmp.api.FavKind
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
        // MusicBrainz IDs map back to the library (release, album artist, recording).
        val byRelease = api.byMbid("11111111-1111-4111-8111-111111111111")
        assertEquals(listOf("First Album"), byRelease.albums.map { it.title })
        assertEquals("Alpha", api.byMbid("22222222-2222-4222-8222-222222222222").artist)
        assertEquals(listOf("One"), api.byMbid("33333333-3333-4333-8333-333333333333").tracks.map { it.title })

        // Lyrics: from the .lrc next to "One"; for "Two" from the shared cache.
        val one = api.byMbid("33333333-3333-4333-8333-333333333333").tracks.single()
        val fromFile = api.lyrics(one.id)
        assertEquals(listOf(true, false, true, "file"), listOf(fromFile.found, fromFile.cached, fromFile.synced, fromFile.source))
        assertTrue(fromFile.text!!.contains("[00:00.50]First line"))
        val two = detail.tracks.first { it.title == "Two" }
        assertEquals(false, api.lyrics(two.id).cached)
        api.putLyrics(two.id, io.github.hofheinz.prmp.data.LyricsData("plain words", synced = false, instrumental = false, source = "lrclib"))
        val cached = api.lyrics(two.id)
        assertEquals(listOf(true, true, "plain words", "lrclib"), listOf(cached.found, cached.cached, cached.text, cached.source))
        api.putLyrics(two.id, io.github.hofheinz.prmp.data.LyricsData(null, synced = false, instrumental = false, source = "lrclib"))
        assertEquals(listOf(false, true), api.lyrics(two.id).let { listOf(it.found, it.cached) })
        api.deleteLyrics(two.id)
        assertEquals(false, api.lyrics(two.id).cached)
        api.clearLyrics()
        assertTrue(detail.tracks.isNotEmpty())

        // Upmix: presets and fields, custom values, speaker test.
        val upmix = api.upmixInfo()
        assertTrue(upmix.presets.map { it.name }.containsAll(listOf("natural", "direct", "hall", "cathedral")))
        assertEquals(upmix.fields.map { it.name }.toSet(), upmix.params.keys)
        val custom = api.setOptions(layout = "5.1", upmixParams = mapOf("room_db" to -12f, "surround_db" to 99f))
        assertEquals("custom", custom.upmix)
        assertEquals(-12f, custom.upmixParams["room_db"])
        assertEquals("clamped to the range", 6f, custom.upmixParams["surround_db"])
        assertEquals(-12f, api.upmixInfo().custom?.get("room_db"))
        assertEquals("hall", api.setOptions(upmix = "hall").upmix)
        assertEquals("custom values kept", "custom", api.setOptions(upmix = "custom").upmix)
        val badField = runCatching { api.setOptions(upmixParams = mapOf("nonsense" to 1f)) }.exceptionOrNull()
        assertTrue("unknown field refused: $badField", badField is io.github.hofheinz.prmp.api.ApiException)
        api.speakerTest("c")
        assertTrue(runCatching { api.speakerTest("rear-middle") }.isFailure)
        api.setOptions(layout = "stereo", upmix = "natural")
        assertTrue("no centre in stereo", runCatching { api.speakerTest("c") }.isFailure)
        api.speakerTest("all")
        api.stop()

        // Catalogue for smart shuffle: all tracks, cached by version.
        val catText = api.catalog()
        val cat = io.github.hofheinz.prmp.smart.Catalog.parse(catText)!!
        assertEquals(stats.tracks, cat.tracks.size)
        val catOne = cat.byId.getValue(one.id)
        assertEquals(listOf("33333333-3333-4333-8333-333333333333", "One", "Alpha", 2001), listOf(catOne.key, catOne.title, cat.artistOf(catOne), catOne.year))
        assertEquals(null, io.github.hofheinz.prmp.smart.Catalog.parse(api.catalog(cat.version)))
        val picks = io.github.hofheinz.prmp.smart.Scoring.pick(
            cat, io.github.hofheinz.prmp.smart.Profile.EMPTY, io.github.hofheinz.prmp.smart.FavoriteSet(),
            io.github.hofheinz.prmp.smart.SmartParams(), 2, System.currentTimeMillis(),
        )
        assertEquals(2, picks.size)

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

        // Sound options: 5.1 upmix with a preset, changed while playing.
        val surround = api.setOptions(layout = "5.1", upmix = "wide", tvStandby = "rewake")
        assertEquals("5.1", surround.layout)
        assertEquals("wide", surround.upmix)
        assertEquals("rewake", surround.tvStandby)
        api.play()
        assertEquals("vocal", api.setOptions(upmix = "vocal").upmix)
        val bad = runCatching { api.setOptions(upmix = "loud") }.exceptionOrNull() as? ApiException
        assertEquals("bad_request", bad?.code)
        api.setOptions(layout = "stereo", upmix = "natural", tvStandby = "pause")
        api.queueRemove(queue.items.last().id)
        assertEquals(queue.items.size - 1, api.queue().items.size)
        api.stop()

        // Without CEC the player uses its own (software) volume.
        val before = api.status().volumeControl
        assertEquals("software", before.kind)
        api.volume("up")
        assertEquals(((before.level ?: 50) + 5).coerceAtMost(100), api.status().volume?.level)
        api.volume("mute")
        assertTrue(api.status().volume!!.muted)
        api.volume("unmute")
        api.volume((before.level ?: 50).toString())
        assertEquals(before.level, api.status().volume?.level)
        val badVolume = runCatching { api.volume("loud") }.exceptionOrNull() as? ApiException
        assertEquals("bad_request", badVolume?.code)

        // Playlists: create from an album, edit with versions, queue, export, import.
        val first = detail.tracks.first()
        val trackInfo = api.track(first.id)
        assertEquals(first.id, trackInfo.track.id)
        assertTrue(trackInfo.tags.isNotEmpty())
        val pl = api.createPlaylist("E2E ${System.nanoTime()}", album = detail.album.id)
        assertEquals(detail.tracks.size, pl.length)
        val pl2 = api.playlistAdd(pl.id, tracks = listOf(first.id), position = 0, version = pl.version)
        assertEquals(pl.length + 1, pl2.length)
        val conflict = runCatching { api.playlistRemove(pl.id, 0, version = pl.version) }.exceptionOrNull() as? ApiException
        assertEquals("version_conflict", conflict?.code)
        api.playlistMove(pl.id, 0, pl2.length - 1, version = pl2.version)
        val got = api.playlist(pl.id)
        assertEquals(first.id, got.entries.last().track?.id)
        val pq = api.playlistQueue(pl.id, AddMode.REPLACE)
        assertEquals(got.entries.size, pq.itemIds.size)
        assertEquals(0, pq.missing)
        assertEquals(pq.itemIds.filterNotNull(), api.queue().items.map { it.id })
        val m3u = api.exportPlaylist(pl.id)
        assertTrue(m3u.startsWith("#EXTM3U"))
        val imported = api.importPlaylist(m3u + "#EXTINF:1,Gone\nnowhere/x.opus\n", "Imported")
        assertEquals(got.entries.size + 1, imported.playlist.length)
        assertEquals(1, imported.missing)
        assertTrue(api.playlists().any { it.id == imported.playlist.id })
        api.deletePlaylist(imported.playlist.id)
        api.renamePlaylist(pl.id, "Renamed")
        assertEquals("Renamed", api.playlist(pl.id).playlist.name)
        api.playlistReplace(pl.id, fromQueue = true)
        api.deletePlaylist(pl.id)

        // Favourites, keyed as the app computes them.
        api.setFavorite(FavKind.TRACK, first.id.toString())
        api.setFavorite(FavKind.ALBUM, detail.album.id)
        api.setFavorite(FavKind.ARTIST, detail.album.albumartist)
        val favs = api.favorites()
        assertTrue("track:${first.favoriteKey}" in favs.keys)
        assertTrue("album:${detail.album.favoriteKey}" in favs.keys)
        assertEquals(first.id, favs.tracks.first { it.key == first.favoriteKey }.track?.id)
        assertEquals(1, favs.artists.size)
        api.removeFavorite(FavKind.TRACK, first.favoriteKey)
        api.removeFavorite(FavKind.ALBUM, detail.album.id)
        api.removeFavorite(FavKind.ARTIST, favs.artists.first().key)
        val none = api.favorites()
        assertTrue(none.tracks.isEmpty() && none.albums.isEmpty() && none.artists.isEmpty())

        assertTrue(api.devices().any { it.id == res.device.id })
        ws.close(1000, null)
        api.revoke(res.device.id)
        val after = runCatching { api.status() }.exceptionOrNull() as? ApiException
        assertEquals(401, after?.status)
    }
}
