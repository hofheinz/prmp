package io.github.hofheinz.prmp

import io.github.hofheinz.prmp.api.AddMode
import io.github.hofheinz.prmp.api.ApiClient
import io.github.hofheinz.prmp.api.ApiException
import io.github.hofheinz.prmp.api.ChannelEdit
import io.github.hofheinz.prmp.api.EpisodeInfo
import io.github.hofheinz.prmp.api.FavKind
import io.github.hofheinz.prmp.api.PlayState
import io.github.hofheinz.prmp.api.RadioStation
import io.github.hofheinz.prmp.api.VideoDetails
import io.github.hofheinz.prmp.data.PairingInfo
import io.github.hofheinz.prmp.data.ServerConfig
import io.github.hofheinz.prmp.data.Token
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
        val api = ApiClient(ServerConfig(info.host, info.port, info.fingerprint!!, Token(res.token), res.device.id, res.device.role))

        val status = api.status()
        assertNotNull(status.server)

        val stats = api.stats()
        assertTrue(stats.albums > 0)
        val albums = api.albums(0)
        assertEquals(stats.albums, albums.total)
        val artists = api.artists(0)
        assertTrue(artists.items.isNotEmpty())
        artistPictures(api, artists.items)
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
        // The volume keys' targets: the player's own volume (the same as the
        // software volume here); the TV's only with CEC.
        api.volume("down", "player")
        assertEquals(((before.level ?: 50) - 5).coerceAtLeast(0), api.status().volumeControl.player?.level)
        assertEquals(api.status().volumeControl.player?.level, api.status().volume?.level)
        api.volume((before.level ?: 50).toString(), "player")
        val noTv = runCatching { api.volume("up", "tv") }.exceptionOrNull() as? ApiException
        assertEquals("bad_request", noTv?.code)

        // Videos, when the test player has mpv (it plays without picture or sound).
        if (status.server?.capabilities?.contains("video") == true) {
            videos(api, events)
            seriesDisc(api)
        }
        if (status.server?.capabilities?.contains("tv") == true) liveTv(api)
        if (status.server?.capabilities?.contains("radio") == true) radio(api)
        if (status.server?.capabilities?.contains("lights") == true) lights(api)
        if (status.server?.capabilities?.contains("keys") == true) remoteKeys(api)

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
        assertEquals(res.device.role, api.me().role)
        // Roles: a control device may not change them; the last admin may not give its role up.
        val roleChange = runCatching { api.setRole(res.device.id, if (res.device.role == "admin") "control" else "admin") }
        if (res.device.role == "control") {
            assertEquals(403, (roleChange.exceptionOrNull() as ApiException).status)
        } else if (api.devices().count { it.role == "admin" } == 1) {
            assertEquals("last_admin", (roleChange.exceptionOrNull() as ApiException).code)
        }
        ws.close(1000, null)
        api.revoke(res.device.id)
        val after = runCatching { api.status() }.exceptionOrNull() as? ApiException
        assertEquals(401, after?.status)
    }

    private suspend fun poll(api: ApiClient, what: String, ok: (io.github.hofheinz.prmp.api.PlayerStatus) -> Boolean): io.github.hofheinz.prmp.api.PlayerStatus {
        repeat(100) {
            val s = api.status()
            if (ok(s)) return s
            Thread.sleep(100)
        }
        throw AssertionError("timed out waiting for $what: ${api.status()}")
    }

    private suspend fun awaitLights(api: ApiClient, what: String, ok: (io.github.hofheinz.prmp.api.LightsInfo) -> Boolean): io.github.hofheinz.prmp.api.LightsInfo {
        var info = api.lights()
        for (i in 0 until 100) {
            if (ok(info)) return info
            kotlinx.coroutines.delay(100)
            info = api.lights()
        }
        throw AssertionError("timed out waiting for $what: $info")
    }

    /** What the keys of a remote control do: every action there is, assigning, the waiting times. */
    private suspend fun remoteKeys(api: ApiClient) {
        val all = api.keys("de")
        assertTrue(all.actions.any { it.name == "channel" && it.value?.of == "channel" } && all.keys.any { it.name == "app1" })
        assertEquals(all.groups.map { it.name }.toSet(), all.actions.map { it.group }.toSet())
        val set = api.setKeys("en", mapOf("red" to "volume:20", "green_long" to "seek_back:30"), numberWait = 3.0)
        assertEquals(listOf("volume:20", "Volume to 20 %", "app"), set.of("red")!!.let { listOf(it.action, it.text, it.by) })
        assertEquals(listOf("green", "Green key", true), set.of("green_long")!!.let { listOf(it.of, it.ofText, it.long) })
        assertEquals(3.0, set.numberWait, 0.0)
        assertEquals("bad_request", (runCatching { api.setKeys("en", mapOf("red" to "volume:200")) }.exceptionOrNull() as ApiException).code)
        val back = api.setKeys("en", mapOf("red" to null, "green_long" to null), numberWait = all.numberWait)
        assertEquals(all.assigned.size, back.assigned.size)
        // No key comes here.
        assertEquals(null, api.learnKey("en", 1).key)
    }

    private suspend fun lights(api: ApiClient) {
        // The test broker has a fake Zigbee2MQTT with two bulbs and a remote; the bulbs form group 1.
        val sofa = "0x0000000000000001"
        val shelf = "0x0000000000000002"
        val remote = "0x0000000000000010"
        var info = awaitLights(api, "devices") { it.status.connected && it.devices.size == 3 && it.groups.isNotEmpty() }
        assertEquals(setOf("Sofa", "Shelf", "Remote"), info.devices.map { it.name }.toSet())
        assertTrue(info.devices.filter { it.isLight }.all { it.color && it.brightness })
        assertTrue(info.device(remote)!!.isRemote)
        val living = info.groups.single { it.name == "Living room" }
        assertEquals(listOf("Sofa", "Shelf"), living.members)
        assertTrue(!living.room)
        assertTrue(!info.enabled)

        // Make the group a room, put the remote into it.
        info = api.updateLightGroup(living.id, room = true)
        assertTrue(info.group(living.id)!!.room)
        assertEquals(living.id, info.device(sofa)!!.room)
        info = api.setLightDeviceRoom(remote, living.id)
        assertEquals(null, info.bindError)
        assertEquals(listOf("Remote"), info.group(living.id)!!.remotes)

        // Switch and colour lights; the room's state follows.
        api.controlLight(living.name, on = true, brightness = 200)
        info = awaitLights(api, "room on") { it.group(living.id)?.state?.on == true && it.device(shelf)?.state?.brightness == 200 }
        api.controlLight("Sofa", hex = "#ff0000")
        info = awaitLights(api, "red sofa") { it.device(sofa)?.state?.rgb?.lowercase()?.startsWith("#ff") == true }

        // A scene remembers it; recalling it after a change restores it.
        info = api.saveScene(living.id, "Red")
        val red = info.group(living.id)!!.scenes.single { it.name == "Red" }
        info = api.updateScene(living.id, red.id, name = "Evening")
        assertEquals(listOf("Evening"), info.group(living.id)!!.scenes.map { it.name })
        api.controlLight(living.name, on = false)
        awaitLights(api, "room off") { it.group(living.id)?.state?.on == false }
        api.recallScene(living.id, red.id)
        awaitLights(api, "scene recalled") { it.device(sofa)?.state?.on == true && it.device(shelf)?.state?.brightness == 200 }
        // The scene recalled last is reported; "next scene" steps like a remote's arrows.
        assertEquals(red.id, api.lights().group(living.id)!!.scene)
        info = api.nextScene(living.id)
        assertEquals(red.id, info.group(living.id)!!.scene)

        // Atmospheres: started with a palette's defaults, changed, stopped by switching the room off.
        assertTrue(info.palettes.any { it.id == "jungle" && it.builtin })
        info = api.startAtmosphere(living.id, "ocean")
        assertEquals("ocean", info.group(living.id)!!.atmosphere?.palette)
        assertEquals(null, info.group(living.id)!!.scene)
        info = api.startAtmosphere(living.id, "ocean", speed = 0.8f, brightness = 120, depth = 0.3f)
        assertEquals(0.8f, info.group(living.id)!!.atmosphere?.speed)
        assertEquals(120, info.group(living.id)!!.atmosphere?.brightness)
        awaitLights(api, "atmosphere colours") { it.device(sofa)?.state?.on == true && it.device(sofa)?.state?.brightness != 200 }
        api.controlLight(living.name, on = false)
        awaitLights(api, "atmosphere stopped") { it.group(living.id)?.atmosphere == null }
        // Palettes of one's own: created, changed, deleted (which stops atmospheres with it).
        info = api.createPalette("Mine", listOf("#ff0000", "#00ff00"), 0.3f, 150, 0.5f)
        val mine = info.palette!!
        assertEquals(listOf("#ff0000", "#00ff00"), info.palette(mine)!!.colors)
        info = api.updatePalette(mine, name = "Ours")
        assertEquals("Ours", info.palette(mine)!!.name)
        info = api.startAtmosphere(living.id, mine)
        assertEquals("Ours", info.group(living.id)!!.atmosphere?.name)
        info = api.deletePalette(mine)
        assertEquals(null, info.group(living.id)!!.atmosphere)
        // The built-in ones too: renamed, offered on the overview, deleted (which drops the
        // shortcut), restored.
        info = api.updatePalette("jungle", name = "Forest")
        assertTrue(info.palette("jungle")!!.let { it.name == "Forest" && it.renamed && it.changed })
        info = api.setAtmosphereShortcuts(living.id, listOf("ocean", "jungle"))
        assertEquals(listOf("ocean", "jungle"), info.group(living.id)!!.shortcuts)
        info = api.deletePalette("ocean")
        assertEquals(null, info.palette("ocean"))
        assertEquals(listOf("jungle"), info.group(living.id)!!.shortcuts)
        info = api.restorePalettes("jungle")
        assertTrue(info.palette("jungle")!!.let { !it.renamed && !it.changed })
        info = api.restorePalettes()
        assertEquals(listOf("jungle", "desert", "ocean"), info.palettes.take(3).map { it.id })
        try {
            api.setAtmosphereShortcuts(living.id, listOf("custom-99"))
            throw AssertionError("unknown palette as a shortcut")
        } catch (e: ApiException) {
            assertEquals(400, e.status)
        }
        info = api.setAtmosphereShortcuts(living.id, emptyList())
        api.recallScene(living.id, red.id)

        // Rename keeps the device in its room; an invalid name is refused.
        info = api.renameLightDevice(shelf, "Bookshelf")
        assertEquals("Bookshelf", info.device(shelf)!!.name)
        assertEquals(listOf("Sofa", "Bookshelf"), info.group(living.id)!!.members)
        try {
            api.renameLightDevice(shelf, "a/b")
            throw AssertionError("invalid name accepted")
        } catch (e: ApiException) {
            assertEquals(400, e.status)
        }

        // Searching lets the fake's new bulb join; it goes into a new room.
        info = api.permitJoin(60)
        assertTrue(info.permitJoin > 0)
        info = awaitLights(api, "new bulb") { it.devices.any { d -> d.ieee == "0x0000000000000003" && d.interviewed } }
        api.permitJoin(0)
        info = api.createLightGroup("Kitchen", room = true)
        val kitchen = info.groups.single { it.name == "Kitchen" }
        info = api.setLightDeviceRoom("0x0000000000000003", kitchen.id)
        assertEquals(listOf("0x0000000000000003"), info.group(kitchen.id)!!.members)
        info = api.deleteLightGroup(kitchen.id)
        assertTrue(info.groups.none { it.name == "Kitchen" })

        // Music lights follow a room.
        val s = LightsSettingsForTest
        val saved = api.putLights(true, living.id, s)
        assertTrue(saved.enabled)
        assertEquals(living.id, saved.room)
        assertEquals(s.effect, saved.settings.effect)
        assertEquals(living.id, api.lights().room)
        api.identifyLights(listOf("Sofa"))
        // Diagnostics and tests (Zigbee statistics only with the own stick).
        var d = api.lightsDiagnostics()
        assertEquals("pulse", d.settings?.effect)
        assertEquals(null, d.zigbee)
        assertTrue(api.lightsDebug(true).debug)
        assertTrue(!api.lightsDebug(false).debug)
        d = api.lightsTest("sync")
        assertEquals("sync", d.test?.kind)
        assertEquals("running", d.test?.state)
        api.lightsTest("stop")
        for (i in 0 until 50) {
            d = api.lightsDiagnostics()
            if (d.test?.state != "running") break
            kotlinx.coroutines.delay(100)
        }
        assertEquals("stopped", d.test?.state)
        assertTrue(api.resetLightsDiagnostics().music != null)
        assertTrue(!api.putLights(false, living.id, s).enabled)
        info = api.deleteScene(living.id, red.id)
        assertTrue(info.group(living.id)!!.scenes.isEmpty())
    }

    private val LightsSettingsForTest = io.github.hofheinz.prmp.api.LightsSettings(effect = "pulse", intensity = 0.5f, leadMs = 80)

    private suspend fun videos(api: ApiClient, events: LinkedBlockingQueue<String>) {
        val all = api.videos().videos
        val v = all.single { !it.series }
        assertEquals("Test Pattern", v.title)
        assertEquals(1981, v.year)
        assertEquals("tt0082096", v.imdb)

        // Details and a poster, as the app stores them after a lookup.
        api.putVideoDetails(v.id, VideoDetails(label = "Das Boot", directors = listOf("Wolfgang Petersen"), durationMin = 149))
        val info = api.video(v.id)
        assertEquals(listOf("Wolfgang Petersen"), info.details?.directors)
        assertNotNull(info.details?.fetched)
        val img = java.awt.image.BufferedImage(40, 60, java.awt.image.BufferedImage.TYPE_INT_RGB)
        val jpeg = java.io.ByteArrayOutputStream().also { javax.imageio.ImageIO.write(img, "jpg", it) }.toByteArray()
        api.putPoster(v.id, jpeg, "image/jpeg")
        assertTrue(api.video(v.id).video.hasPoster)
        api.http.newCall(okhttp3.Request.Builder().url(api.posterUrl(v.id, 256)).build()).execute().use {
            assertEquals(200, it.code)
            assertEquals("image/jpeg", it.header("Content-Type"))
        }
        val notImage = runCatching { api.putPoster(v.id, "GIF89a".toByteArray(), "image/gif") }.exceptionOrNull() as? ApiException
        assertEquals("bad_request", notImage?.code)

        // Details downloaded by the player (0.6.14), only when asked: the
        // endpoints exist and refuse cleanly without going online.
        assertTrue("downloads" in api.status().server!!.capabilities)
        val bogus = runCatching { api.lookupVideo(v.id, "tt12", "en") }.exceptionOrNull() as? ApiException
        assertEquals("bad_request", bogus?.code)
        val noVideo = runCatching { api.lookupVideo(987654, null, "en") }.exceptionOrNull() as? ApiException
        assertEquals("not_found", noVideo?.code)
        assertTrue(api.searchVideoDetails("  ", "de").isEmpty())
        val fill = api.lookupMissingState()
        assertTrue(!fill.running && fill.done == 0)
        assertTrue(!api.cancelLookupMissing().running)
        assertEquals(listOf("Wolfgang Petersen"), api.video(v.id).details?.directors)

        // Play: the player switches to video mode; transport goes to mpv.
        // While it starts, the status says what and how far (Now playing shows it).
        events.clear()
        api.playVideo(v.id)
        var s = poll(api, "video playing") { it.video?.state == "playing" }
        assertEquals("video", s.mode)
        assertEquals(null, s.starting)
        assertTrue(s.video!!.isVideo(v.id))
        val phases = generateSequence { events.poll() }.filter { it.startsWith("{") }
            .map { kotlinx.serialization.json.Json.parseToJsonElement(it) as kotlinx.serialization.json.JsonObject }
            .mapNotNull { it["starting"] as? kotlinx.serialization.json.JsonObject }
            .map { kotlinx.serialization.json.Json.decodeFromJsonElement(io.github.hofheinz.prmp.api.Starting.serializer(), it) }
            .toList()
        assertTrue("starting events: $phases", phases.isNotEmpty() && phases.all { it.isVideo(v.id) && it.name == v.title })
        assertTrue("phases: $phases", phases.any { it.phase == "opening" })
        assertTrue(s.state != PlayState.PLAYING)
        val video = s.video!!
        assertEquals(2, video.tracks.count { it.type == "audio" })
        assertEquals(listOf("Opening", "Finale"), video.chapters.map { it.title })
        val subtitleDefault = "subtitle_default" in api.status().server!!.capabilities
        if (subtitleDefault) {
            // Subtitles at the start: by default only forced ones, here the
            // forced German track for the German sound.
            assertEquals("forced", s.subtitles)
            val forced = poll(api, "forced subtitles") { st -> st.video!!.tracks.any { it.type == "sub" && it.selected } }
            assertTrue(forced.video!!.tracks.single { it.type == "sub" && it.selected }.forced)
            // How the picture is decoded (mpv without a GPU: software).
            val d = poll(api, "decoder") { it.video?.decoder != null }.video!!.decoder!!
            assertEquals("h264" to 320, d.codec to d.width)
            assertTrue(d.software)
            // Statuses count up: the app keeps the newest.
            assertTrue(api.status().seq!! < api.status().seq!!)
        }
        api.seek(40_000)
        poll(api, "seek") { (it.video?.positionMs ?: 0) in 39_000..45_000 && it.video?.chapter == 1 }
        api.videoSelect(audio = "2", sub = "no")
        poll(api, "audio track 2") { st -> st.video!!.tracks.any { it.type == "audio" && it.id == 2L && it.selected } }
        // Picture off: the sound plays on; on again.
        assertTrue("video_picture" in api.status().server!!.capabilities)
        assertTrue(s.video!!.picture)
        api.videoSelect(picture = false)
        val off = poll(api, "picture off") { it.video?.picture == false }
        poll(api, "playing on without picture") { (it.video?.positionMs ?: 0) > (off.video!!.positionMs ?: 0) + 500 && it.video?.picture == false }
        if (subtitleDefault) {
            // No picture: nothing decoded; subtitles chosen meanwhile stay chosen.
            poll(api, "no picture decoded") { it.video?.decoder == null }
            api.videoSelect(sub = "1")
            poll(api, "subtitles while off") { st -> st.video!!.tracks.any { it.type == "sub" && it.id == 1L && it.selected } }
        }
        val before = api.status().video!!.positionMs ?: 0
        api.videoSelect(picture = true)
        val on = poll(api, "picture on") { it.video?.picture == true && it.video?.state == "playing" }
        if (subtitleDefault) {
            // The picture is back at once, where the sound was (no seek needed).
            poll(api, "picture decoded again") { it.video?.decoder?.width == 320 }
            assertTrue("$before -> ${on.video!!.positionMs}", (on.video!!.positionMs ?: 0) in (before - 500)..(before + 3_000))
            assertTrue(on.video!!.tracks.any { it.type == "sub" && it.id == 1L && it.selected })
        }
        // Previous: first to the start of the chapter, then to the one before.
        api.previous()
        poll(api, "chapter start") { (it.video?.positionMs ?: 0) in 29_500..33_000 }
        api.previous()
        poll(api, "previous chapter") { it.video?.chapter == 0 }
        api.seek(41_000)
        // Pause and play answer with the new state; repeating one changes nothing.
        assertEquals("paused", api.pause().video?.state)
        assertEquals("paused", api.pause().video?.state)
        assertTrue(api.play().video!!.running)
        assertTrue(api.play().video!!.running)
        assertEquals("paused", api.toggle().video?.state)
        assertTrue(api.toggle().video!!.running)
        api.pause()
        s = poll(api, "paused") { it.video?.state == "paused" }
        assertTrue((s.video!!.positionMs ?: 0) >= 40_000)
        api.stop()
        poll(api, "music mode") { it.mode == "music" && it.video == null }
        val after = api.video(v.id).video
        assertTrue("resume at ${after.resumeMs}", (after.resumeMs ?: 0) >= 40_000)

        // Resume continues there; from the start ignores it.
        api.playVideo(v.id)
        poll(api, "resumed") { (it.video?.positionMs ?: 0) >= 40_000 }
        api.playVideo(v.id, resume = false)
        poll(api, "from the start") { it.video?.state == "playing" && (it.video?.positionMs ?: 99_999) < 30_000 }
        // Picture off ends with the video: the next one starts with picture.
        api.videoSelect(picture = false)
        poll(api, "picture off again") { it.video?.picture == false }
        // Playing music ends the video.
        api.play(api.queue().items.first().id)
        poll(api, "music again") { it.mode == "music" && it.state == PlayState.PLAYING }
        api.stop()
        api.playVideo(v.id, resume = false)
        assertTrue(poll(api, "picture back") { it.video?.state == "playing" }.video!!.picture)
        api.stop()
        poll(api, "music mode again") { it.mode == "music" }
        if (subtitleDefault) {
            // The setting decides the subtitles of the next video.
            assertEquals("off", api.setOptions(subtitles = "off").subtitles)
            api.playVideo(v.id, resume = false)
            poll(api, "playing without subtitles") { it.video?.state == "playing" }
            Thread.sleep(500)
            assertTrue(api.status().video!!.tracks.none { it.type == "sub" && it.selected })
            api.setOptions(subtitles = "on")
            api.playVideo(v.id, resume = false)
            // Full subtitles (not the forced track mpv itself would prefer).
            poll(api, "playing with subtitles") { s2 -> s2.video?.state == "playing" && s2.video!!.tracks.any { it.type == "sub" && it.selected && !it.forced } }
            assertEquals("forced", api.setOptions(subtitles = "forced").subtitles)
            api.stop()
            poll(api, "music mode once more") { it.mode == "music" }
        }

        api.resetVideo(v.id)
        assertEquals(null, api.video(v.id).video.resumeMs)
        api.deleteVideoDetails(v.id)
        val cleared = api.video(v.id)
        assertEquals(null, cleared.details)
        assertTrue(!cleared.video.hasPoster)
    }

    /** A DVD of a series (made by ci/make-test-videos.sh when dvdauthor is installed). */
    /** Live TV: the test player serves its test video over HTTP as two "channels" (ci/start-test-player.sh). */
    private suspend fun liveTv(api: ApiClient) {
        val m3u = """
            #EXTM3U
            #EXTINF:-1 tvg-id="test.one" tvg-logo="https://logos.example/one.png" group-title="Test",Pattern One
            http://127.0.0.1:17880/Test_Pattern.mkv
            #EXTINF:-1 group-title="Test",Pattern Two
            http://127.0.0.1:17880/Test_Pattern.mkv?two
            #EXTINF:-1,Not a stream
            file:///etc/passwd
        """.trimIndent()
        val r = api.importChannels(m3u, add = false)
        assertEquals(listOf(2, 1), listOf(r.channels, r.skipped))
        var list = api.channels().channels
        assertEquals(listOf("Pattern One", "Pattern Two"), list.map { it.name })
        assertEquals(listOf(1, 2), list.map { it.number })
        assertEquals("https://logos.example/one.png", list[0].logo)
        assertEquals("test.one", list[0].epgId)
        tvGuide(api, list)

        // Watch, switch with next/previous and by number; no seeking.
        api.tvPlay(number = 1)
        var s = poll(api, "channel 1") { it.video?.channel?.number == 1 && it.video?.state == "playing" }
        assertEquals("Pattern One", s.video!!.channel!!.name)
        // Picture off stays off when switching channels.
        api.videoSelect(picture = false)
        poll(api, "picture off") { it.video?.picture == false }
        api.next()
        s = poll(api, "channel 2") { it.video?.channel?.number == 2 && it.video?.state == "playing" }
        assertTrue(!s.video!!.picture)
        api.videoSelect(picture = true)
        poll(api, "picture on") { it.video?.picture == true }
        api.next()
        poll(api, "around to channel 1") { it.video?.channel?.number == 1 && it.video?.state == "playing" }
        assertEquals("bad_request", (runCatching { api.seek(5_000) }.exceptionOrNull() as ApiException).code)
        api.tvPlay(step = -1)
        poll(api, "back to channel 2") { it.video?.channel?.number == 2 && it.video?.state == "playing" }
        assertEquals(list[1].id, api.channels().current)

        // Hide one: the numbers close up, switching skips it.
        api.setChannelHidden(list[0].id, true)
        list = api.channels().channels
        assertEquals(listOf(0, 1), list.map { it.number })
        assertEquals(404, (runCatching { api.tvPlay(number = 2) }.exceptionOrNull() as ApiException).status)
        api.setChannelHidden(list[0].id, false)

        // Importing again keeps known channels.
        assertEquals(2, api.importChannels(m3u, add = false).kept)
        if (api.status().server?.capabilities?.contains("tv_edit") == true) channelList(api)
        api.stop()
        poll(api, "music mode") { it.mode == "music" }
        // The last channel is remembered.
        assertEquals(list[1].id, api.channels().last)
        if (api.status().server?.capabilities?.contains("recordings") == true) recordings(api, list[0])
    }

    /** One channel list from several sources, edited: added to, moved, renamed, cut down again. */
    private suspend fun channelList(api: ApiClient) {
        val base = "http://127.0.0.1:17880/Test_Pattern.mkv"
        val more = "#EXTM3U\n#EXTINF:-1,Pattern Three\n$base?three\n#EXTINF:-1,Pattern One again\n$base\n"
        val added = api.importChannels(more, add = true)
        assertEquals(listOf(2, 1, 1, 0), listOf(added.channels, added.added, added.kept, added.removed))
        val four = api.addChannel(ChannelEdit("Pattern Four", "$base?four", group = "Test"), index = 0)
        assertEquals(1, four.number)
        assertEquals("bad_request", (runCatching { api.addChannel(ChannelEdit("Again", four.url)) }.exceptionOrNull() as ApiException).code)
        api.moveChannel(four.id, 99)
        api.editChannel(four.id, ChannelEdit.of(four).copy(name = "Pattern 4", epgId = "test.four"))
        var list = api.channels().channels
        assertEquals(listOf("Pattern One", "Pattern Two", "Pattern Three", "Pattern 4"), list.map { it.name })
        assertEquals(listOf(null, null, null, "test.four"), list.map { it.epgId?.takeIf { e -> e == "test.four" } })
        api.removeChannel(four.id)
        api.removeChannel(list[2].id)
        assertEquals(404, (runCatching { api.removeChannel(four.id) }.exceptionOrNull() as ApiException).status)
        list = api.channels().channels
        assertEquals(listOf("Pattern One", "Pattern Two"), list.map { it.name })
    }

    /**
     * Internet radio: favourites, and a sound file over HTTP standing in for
     * a station (ci/start-test-player.sh), played by mpv into the engine.
     */
    private suspend fun radio(api: ApiClient) {
        val url = "http://127.0.0.1:17880/radio/test.mp3"
        val before = api.radioFavorites()
        val a = api.addRadioFavorite(RadioStation(name = "E2E Radio", url = url, tags = listOf("test"), countrycode = "ch", favId = 99))
        assertNotNull(a.favId)
        assertEquals("CH", a.countrycode)
        val b = api.addRadioFavorite(RadioStation(name = "Second", url = "$url?two"))
        // The same address again: updated, keeps its place and the user's name.
        val again = api.addRadioFavorite(RadioStation(name = "Other name", url = url, codec = "MP3"))
        assertEquals(a.favId, again.favId)
        assertEquals("E2E Radio", again.name)
        assertEquals("MP3", again.codec)
        val bad = runCatching { api.addRadioFavorite(RadioStation(name = "x", url = "file:///etc/passwd")) }.exceptionOrNull() as? ApiException
        assertEquals("bad_request", bad?.code)
        var list = api.radioFavorites()
        assertEquals(before.size + 2, list.size)
        assertEquals(listOf(a.favId, b.favId), list.takeLast(2).map { it.favId })
        list = api.moveRadioFavorite(b.favId!!, 0)
        assertEquals(b.favId, list.first().favId)
        api.changeRadioFavorite(b.favId!!, name = "Renamed")
        assertEquals("Renamed", api.radioFavorites().first().name)

        // Play: the player switches to radio mode and the engine plays the stream.
        api.radioPlayFavorite(a.favId!!)
        var s = poll(api, "radio playing") { it.radio?.state == "playing" }
        assertEquals("radio", s.mode)
        assertEquals("E2E Radio", s.radio!!.station.name)
        assertEquals("mp3", s.radio!!.codec?.lowercase())
        assertEquals("bad_request", (runCatching { api.seek(5_000) }.exceptionOrNull() as ApiException).code)
        // Next and previous: the neighbouring favourites.
        val order = api.radioFavorites().map { it.favId }
        val next = order[(order.indexOf(a.favId) + 1) % order.size]
        api.next()
        poll(api, "next favourite") { it.radio?.station?.favId == next && it.radio?.state == "playing" }
        api.previous()
        poll(api, "previous favourite") { it.radio?.station?.favId == a.favId && it.radio?.state == "playing" }
        // Pause stops the stream; play tunes in again.
        api.pause()
        poll(api, "radio paused") { it.radio?.state == "paused" }
        api.play()
        poll(api, "radio again") { it.radio?.state == "playing" && it.radio?.station?.favId == a.favId }
        api.radioStop()
        poll(api, "radio stopped") { it.mode == "music" && it.radio == null }

        // An address that is no favourite; stop ends it like any playback.
        api.radioPlayUrl("$url?three", "Once")
        s = poll(api, "address playing") { it.radio?.state == "playing" }
        assertEquals("Once", s.radio!!.station.name)
        assertEquals(null, s.radio!!.station.favId)
        api.stop()
        poll(api, "address stopped") { it.mode == "music" && it.radio == null }

        // The recent list, newest first.
        val recent = api.radioRecent()
        assertEquals("$url?three", recent.first().url)
        assertTrue(recent.any { it.url == url && it.favId == a.favId })
        api.clearRadioRecent("$url?three")
        assertTrue(api.radioRecent().none { it.url == "$url?three" })

        api.removeRadioFavorite(a.favId!!)
        api.removeRadioFavorite(b.favId!!)
        assertEquals(before.map { it.favId }, api.radioFavorites().map { it.favId })
        assertEquals(404, (runCatching { api.removeRadioFavorite(a.favId!!) }.exceptionOrNull() as ApiException).status)
    }

    /** Record a channel for a few seconds, play the recording, delete it. */
    private suspend fun recordings(api: ApiClient, c: io.github.hofheinz.prmp.api.Channel) {
        val now = System.currentTimeMillis() / 1000
        val bad = runCatching { api.record(c.id, now - 100, now - 50, "Over", null) }.exceptionOrNull() as ApiException
        assertEquals("bad_request", bad.code)
        val planned = api.record(c.id, now + 3600, now + 7200, "Later", null)
        assertEquals("scheduled", planned.state)
        // The same programme twice: one recording.
        assertEquals(planned.id, api.record(c.id, now + 3600, now + 7200, "Later", null).id)
        api.stopRecording(planned.id)
        // Cancelled: gone from the list.
        assertTrue(api.recordings().recordings.none { it.id == planned.id })

        val r = api.record(c.id, now, now + 4, "Test recording", "A pattern")
        var rec = r
        for (i in 0 until 150) {
            rec = api.recordings().recordings.first { it.id == r.id }
            if (rec.state == "done" || rec.state == "failed") break
            kotlinx.coroutines.delay(200)
        }
        assertEquals("done: ${rec.error}", "done", rec.state)
        assertTrue(rec.bytes > 0)
        assertTrue(rec.file!!.endsWith("Pattern One - Test recording.ts"))
        val list = api.recordings()
        assertTrue(list.space.used >= rec.bytes)
        assertEquals(2_000_000_000L, list.space.max)

        api.playRecording(rec.id)
        val recPlaying = poll(api, "the recording plays") { it.video?.state == "playing" && it.video?.title?.contains("Test recording") == true }
        assertEquals(rec.id, recPlaying.video!!.recording)
        assertTrue(!recPlaying.video!!.isVideo(recPlaying.video!!.id))
        assertEquals(rec.id, api.recordings().playing)
        api.stop()
        poll(api, "music mode") { it.mode == "music" }

        api.deleteRecording(rec.id)
        assertTrue(api.recordings().recordings.isEmpty())
        assertEquals(404, (runCatching { api.playRecording(rec.id) }.exceptionOrNull() as ApiException).status)
    }

    /** The guide: sent by an app (as until 0.6.13), then fetched by the player itself (0.6.14). */
    private suspend fun tvGuide(api: ApiClient, list: List<io.github.hofheinz.prmp.api.Channel>) {
        val now = System.currentTimeMillis() / 1000
        fun programme(start: Long, stop: Long, title: String, desc: String? = null) = kotlinx.serialization.json.buildJsonObject {
            put("start", kotlinx.serialization.json.JsonPrimitive(start))
            put("stop", kotlinx.serialization.json.JsonPrimitive(stop))
            put("title", kotlinx.serialization.json.JsonPrimitive(title))
            desc?.let { put("desc", kotlinx.serialization.json.JsonPrimitive(it)) }
        }
        val upload = kotlinx.serialization.json.buildJsonObject {
            put("source", kotlinx.serialization.json.JsonPrimitive("test"))
            put("channels", kotlinx.serialization.json.buildJsonObject {
                put(list[0].id.toString(), kotlinx.serialization.json.JsonArray(listOf(
                    programme(now - 600, now + 1200, "Now on one", "About it"),
                    programme(now + 1200, now + 4800, "Next on one"),
                )))
                put(list[1].id.toString(), kotlinx.serialization.json.JsonArray(listOf(programme(now - 60, now + 60, "Two"))))
                put("999999", kotlinx.serialization.json.JsonArray(listOf(programme(now + 60, now + 120, "Lost"))))
            })
        }
        val stats = api.putGuide(upload.toString().toByteArray())
        assertEquals(listOf(2, 3), listOf(stats.channels, stats.programmes))
        val l = api.channels()
        assertEquals("test", l.guide.source)
        assertTrue(l.guide.fetched > 0)
        assertEquals(listOf("Now on one", "Next on one"), l.channels[0].upcoming.map { it.title })
        assertEquals(listOf("Two"), l.channels[1].upcoming.map { it.title })
        val g = api.guide(list[0].id)
        assertEquals("About it", g.programmes.first().desc)
        assertEquals(now + 1200, g.programmes.first().stop)
        if (api.status().server?.capabilities?.contains("tv_guide_source") == true) guideSource(api)
    }

    /**
     * The player fetches the guide from an address: ci/start-test-player.sh
     * serves one made when it started, with "test.one" (matched by tvg-id)
     * and "p2" ("Pattern Two HD", matched by name).
     */
    private suspend fun guideSource(api: ApiClient) {
        assertEquals(false, api.guideSource().running)
        for (bad in listOf<suspend () -> Unit>({ api.setGuideSource(url = "ftp://example.org/guide.xml") }, { api.setGuideSource(everyHours = 1) })) {
            assertEquals("bad_request", (runCatching { bad() }.exceptionOrNull() as ApiException).code)
        }
        val url = "http://127.0.0.1:17880/epg/guide.xml.gz"
        val set = api.setGuideSource(url = url, auto = false, everyHours = 6)
        assertEquals(Triple(url, false, 6), Triple(set.url, set.auto, set.everyHours))
        assertEquals(null, set.next)
        if (!set.downloads) return

        suspend fun update(from: String): io.github.hofheinz.prmp.api.GuideSource {
            assertTrue(api.updateGuide().running)
            repeat(150) {
                val s = api.guideSource()
                if (!s.running && s.last?.url == from) return s
                kotlinx.coroutines.delay(200)
            }
            throw AssertionError("timed out waiting for the guide from $from: ${api.guideSource()}")
        }
        val s = update(url)
        assertEquals("update: ${s.last?.error}", true, s.last?.ok)
        assertEquals(listOf(2, 3, 3), listOf(s.last!!.channels, s.last!!.programmes, s.last!!.guideChannels))
        val l = api.channels()
        assertEquals(url, l.guide.source)
        assertEquals(listOf("Guide now", "Guide next"), l.channels[0].upcoming.map { it.title })
        assertEquals(listOf("Pattern two all day"), l.channels[1].upcoming.map { it.title })
        assertEquals("S1 E2", api.guide(l.channels[0].id).programmes.first().episode)
        if (api.status().server?.capabilities?.contains("tv_edit") == true) {
            // The guide's channels, each with the channels paired with it now.
            val gc = api.guideChannels().channels
            assertEquals(listOf("test.one", "p2", "nobody"), gc.map { it.id })
            assertEquals(listOf(listOf(l.channels[0].id), listOf(l.channels[1].id), emptyList()), gc.map { it.paired })
            assertEquals(listOf("Pattern Two HD"), gc[1].names)
        }

        // A failed update keeps the guide.
        val missing = "http://127.0.0.1:17880/epg/missing.xml"
        api.setGuideSource(url = missing)
        val f = update(missing)
        assertEquals(false, f.last?.ok)
        assertTrue(f.last?.error.orEmpty(), f.last?.error.orEmpty().contains("not found"))
        assertEquals(url, api.channels().guide.source)

        // Without an address nothing is fetched.
        assertEquals(null, api.setGuideSource(url = "").url)
        assertEquals("no_source", (runCatching { api.updateGuide() }.exceptionOrNull() as ApiException).code)
    }

    private suspend fun seriesDisc(api: ApiClient) {
        val disc = api.videos().videos.singleOrNull { it.series } ?: return
        assertEquals(Triple("Test Series", 1, 1), Triple(disc.title, disc.season, disc.disc))
        assertEquals("dvd", disc.kind)
        val t = api.videoTitles(disc.id)
        assertTrue(t.known)
        assertEquals(listOf("play_all", "episode", "episode", "episode", "extra"), t.titles.map { it.role })
        assertEquals(listOf(1, 2, 3), t.episodes.map { it.episode })
        assertEquals(listOf(20_000L, 21_000L, 22_000L), t.episodes.map { it.lengthMs })

        // Play: the first episode; at its end the next one follows.
        api.playVideo(disc.id)
        var s = poll(api, "episode 1") { it.video?.state == "playing" && it.video?.playingTitle == 1L }
        assertEquals(1, s.video!!.episode)
        assertEquals(2, s.video!!.episodesLeft)
        api.seek(18_500)
        s = poll(api, "episode 2") { it.video?.playingTitle == 2L && it.video?.state == "playing" }
        assertEquals(2, s.video!!.episode)
        api.stop()
        poll(api, "music mode") { it.mode == "music" }
        var after = api.videoTitles(disc.id)
        assertEquals(listOf(true, false, false), after.episodes.map { it.watched })

        // Continue: the first episode not watched; a chosen one; from the start.
        api.playVideo(disc.id)
        poll(api, "continue with episode 2") { it.video?.playingTitle == 2L && it.video?.state == "playing" }
        api.playVideo(disc.id, resume = true, title = 3)
        s = poll(api, "episode 3") { it.video?.playingTitle == 3L && it.video?.state == "playing" }
        assertEquals(0, s.video!!.episodesLeft)
        api.playVideo(disc.id, resume = false)
        poll(api, "from episode 1") { it.video?.playingTitle == 1L && it.video?.state == "playing" }
        api.stop()
        poll(api, "music mode") { it.mode == "music" }

        // Numbering, and forgetting one episode.
        after = api.setFirstEpisode(disc.id, 7)
        assertEquals(Pair(listOf(7, 8, 9), "set"), after.episodes.map { it.episode } to after.firstEpisodeFrom)
        after = api.setFirstEpisode(disc.id, null)
        assertEquals("counted", after.firstEpisodeFrom)
        api.resetVideo(disc.id, title = 1)
        assertTrue(api.videoTitles(disc.id).episodes.none { it.watched })

        // Episode guides are stored with the details of the series.
        api.putVideoDetails(disc.id, VideoDetails(source = "tvmaze", episodes = listOf(EpisodeInfo(1, 1, "Pilot", "It begins."))))
        assertEquals("Pilot", api.video(disc.id).details?.episode(1, 1)?.name)
        api.deleteVideoDetails(disc.id)
        api.resetVideo(disc.id)
    }

    /** Pictures of artists: Beta's artist.png next to its album; none of Alpha (ci/make-test-library.sh). */
    private suspend fun artistPictures(api: ApiClient, artists: List<io.github.hofheinz.prmp.api.Artist>) {
        val beta = artists.single { it.name == "Beta" }
        assertTrue(beta.hasImage && beta.imageVersion > 0)
        assertEquals(false, artists.single { it.name == "Alpha" }.hasImage)
        assertEquals(listOf("folder", null), listOf(api.artist("Beta").source, api.artist("Beta").download))
        assertEquals(null, api.artist("Alpha").source)
        fun imageGet(url: String): Pair<Int, String?> =
            api.http.newCall(okhttp3.Request.Builder().url(url).build()).execute().use { it.code to it.header("Content-Type") }
        assertEquals(200 to "image/jpeg", imageGet(api.artistImageUrl("Beta", 128, beta.imageVersion)))
        assertEquals(404, imageGet(api.artistImageUrl("Alpha", 128, 0)).first)
        assertEquals(404, imageGet(api.artistImageUrl("Beta", 128, 0, fanart = true)).first)
        assertEquals(404, (runCatching { api.artist("Nobody") }.exceptionOrNull() as ApiException).status)
        api.removeArtistImage("Beta")
        assertEquals("nothing downloaded: the folder's picture stays", "folder", api.artist("Beta").source)
    }
}
