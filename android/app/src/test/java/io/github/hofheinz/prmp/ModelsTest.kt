package io.github.hofheinz.prmp

import io.github.hofheinz.prmp.api.ApiJson
import io.github.hofheinz.prmp.api.DiscEpisodes
import io.github.hofheinz.prmp.api.DiscTitles
import io.github.hofheinz.prmp.api.GuideDay
import io.github.hofheinz.prmp.api.GuideHits
import io.github.hofheinz.prmp.api.GuideSource
import io.github.hofheinz.prmp.api.Part
import io.github.hofheinz.prmp.api.PlayState
import io.github.hofheinz.prmp.api.PlayerStatus
import io.github.hofheinz.prmp.api.Queue
import io.github.hofheinz.prmp.api.RepeatMode
import io.github.hofheinz.prmp.api.VideoDetails
import io.github.hofheinz.prmp.api.combinedEpisodeName
import io.github.hofheinz.prmp.data.StatusSnapshot
import io.github.hofheinz.prmp.ui.AppScreen
import io.github.hofheinz.prmp.ui.components.hasCurrent
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ModelsTest {
    /** Shape of prmpd's status event (player.rs `status()` plus `server`). */
    private val statusJson = """
        {"type":"status","state":"playing",
         "current":{"item_id":7,"index":2,"track":{"id":42,"path":"A/01.opus","title":"Song","artist":"Artist",
           "album":"Album","album_id":"h0123","albumartist":"Artist","track_no":1,"disc_no":1,"duration_ms":200000,
           "date":"1999","genre":null,"recording_mbid":null,"release_track_mbid":null,"release_mbid":null,
           "release_group_mbid":null,"artist_mbid":null}},
         "position_ms":1500,"duration_ms":200000,"shuffle":false,"repeat":"all","replaygain":"auto","layout":"stereo",
         "queue_version":3,"queue_length":10,
         "power":{"cec":true,"tv":"on","active_source":true,"switched_on_by_us":false},
         "server":{"name":"prmp","version":"0.1.0","api_version":2,"capabilities":["music","tv","something_new"]},
         "something_new":123}
    """.trimIndent()

    @Test
    fun decodesSeasonsOfTheNumberingBasis() {
        // A disc without a season counts over a season's end.
        val b = ApiJson.decodeFromString(
            DiscEpisodes.serializer(),
            """{"disc":2,"video":5,"episodes":2,"first":4,"last":1,"first_season":1,"last_season":2,"from":"counted"}""",
        )
        assertEquals(1, b.firstSeason)
        assertEquals(2, b.lastSeason)
        val old = ApiJson.decodeFromString(DiscEpisodes.serializer(), """{"disc":1,"first":1,"last":3}""")
        assertNull(old.firstSeason)
    }

    @Test
    fun decodesStatus() {
        val s = ApiJson.decodeFromString(PlayerStatus.serializer(), statusJson)
        assertEquals(PlayState.PLAYING, s.state)
        assertEquals(7L, s.current?.itemId)
        assertEquals("Song", s.current?.track?.title)
        assertEquals("h0123", s.current?.track?.albumId)
        assertEquals(RepeatMode.ALL, s.repeat)
        assertEquals(3L, s.queueVersion)
        assertEquals("on", s.power.tv)
        assertEquals("0.1.0", s.server?.version)
    }

    @Test
    fun decodesStoppedStatusWithoutCurrent() {
        val s = ApiJson.decodeFromString(
            PlayerStatus.serializer(),
            """{"type":"status","state":"stopped","current":null,"position_ms":0,"duration_ms":null,"shuffle":true,
               "repeat":"off","replaygain":"auto","layout":"stereo","queue_version":0,"queue_length":0,
               "power":{"cec":false,"tv":null,"active_source":false,"switched_on_by_us":false}}""",
        )
        assertEquals(PlayState.STOPPED, s.state)
        assertNull(s.current)
        assertNull(s.durationMs)
    }

    @Test
    fun stoppedMusicIsNotShown() {
        fun status(state: String) = ApiJson.decodeFromString(
            PlayerStatus.serializer(),
            """{"type":"status","state":"$state","mode":"music","position_ms":0,
               "current":{"item_id":4,"track":{"id":1,"title":"One","artist":"Someone"}}}""",
        )
        assertEquals("One", status("playing").track?.title)
        assertEquals("One", status("paused").track?.title)
        assertTrue(status("paused").hasCurrent)
        // The queue keeps its place all the same.
        val stopped = status("stopped")
        assertNull(stopped.track)
        assertFalse(stopped.hasCurrent)
        assertEquals("One", stopped.current?.track?.title)
    }

    @Test
    fun decodesVideoPicture() {
        fun video(extra: String) = ApiJson.decodeFromString(
            PlayerStatus.serializer(),
            """{"type":"status","state":"paused","mode":"video",
               "video":{"id":-1,"title":"Pattern One","state":"playing","tracks":[],"chapters":[]$extra}}""",
        ).video!!
        // Older players do not report it: the picture is on.
        assertTrue(video("").picture)
        assertFalse(video(",\"picture\":false").picture)
        assertTrue(video(",\"picture\":true").picture)
    }

    @Test
    fun queuePlayOrder() {
        val q = ApiJson.decodeFromString(
            Queue.serializer(),
            """{"version":5,"current_item":2,"items":[{"id":1,"track":null},{"id":2,"track":null},{"id":3,"track":null}],
               "play_order":[3,1,2]}""",
        )
        assertEquals(listOf(3L, 1L, 2L), q.inPlayOrder().map { it.id })
        assertEquals(listOf(1L, 2L, 3L), q.copy(playOrder = null).inPlayOrder().map { it.id })
        // Asked for with every status: put in order once.
        assertTrue(q.inPlayOrder() === q.inPlayOrder())
    }

    @Test
    fun extrapolatesPositionOnlyWhilePlaying() {
        val playing = PlayerStatus(state = PlayState.PLAYING, positionMs = 1000, durationMs = 5000)
        assertEquals(3000, StatusSnapshot.extrapolate(playing, receivedAt = 10_000, now = 12_000))
        assertEquals(5000, StatusSnapshot.extrapolate(playing, receivedAt = 10_000, now = 99_000))
        val paused = playing.copy(state = PlayState.PAUSED)
        assertEquals(1000, StatusSnapshot.extrapolate(paused, receivedAt = 10_000, now = 12_000))
    }

    @Test
    fun startingAndPlayingVideo() {
        fun status(extra: String) = ApiJson.decodeFromString(PlayerStatus.serializer(), """{"state":"paused",$extra}""")
        val film = status(""""starting":{"kind":"video","id":7,"name":"Film","phase":"tv"}""").starting!!
        assertTrue(film.isVideo(7))
        assertTrue(!film.isVideo(8) && !film.isRecording(7))
        assertEquals("tv", film.phase)
        val online = status(""""starting":{"kind":"online","id":"https://example.org/v","name":"V","phase":"opening"}""").starting!!
        assertTrue(online.isOnline("https://example.org/v"))
        assertEquals(null, online.number)
        // Older players: no starting; streams play as video 0.
        assertEquals(null, status(""""mode":"music"""").starting)
        val rec = status(""""mode":"video","video":{"id":0,"title":"R","recording":3}""").video!!
        assertEquals(3L, rec.recording)
        assertTrue(!rec.isVideo(0))
        assertTrue(status(""""mode":"video","video":{"id":7,"title":"Film"}""").video!!.isVideo(7))
    }

    /** Something else is only started after asking while a video begins, which takes a while. */
    @Test
    fun whatBeginsToPlay() {
        fun status(extra: String) = ApiJson.decodeFromString(PlayerStatus.serializer(), """{"state":"paused",$extra}""")
        fun video(extra: String) = status(""""mode":"video","video":{"id":0,"title":"V",$extra}""")
        val lookedUp = status(""""starting":{"kind":"online","id":"https://example.org/v","name":"V","phase":"opening"}""")
        assertTrue(lookedUp.begins!!.takesLong)
        // The same once mpv has it, until it plays.
        val loading = video(""""state":"loading","wait_ms":5200,"online":{"url":"https://example.org/v","title":"V"}""")
        assertEquals(lookedUp.begins, loading.begins)
        assertTrue(loading.begins!!.isOnline("https://example.org/v"))
        assertEquals(null, video(""""state":"playing","online":{"url":"https://example.org/v","title":"V"}""").begins)
        assertEquals(null, video(""""state":"buffering","recording":3""").begins)
        assertTrue(video(""""state":"loading","recording":3""").begins!!.isRecording(3))
        assertTrue(status(""""video":{"id":7,"title":"Film","state":"loading"}""").begins!!.isVideo(7))
        // Channels are switched through, and sound starts at once.
        assertTrue(!video(""""state":"loading","channel":{"id":4,"number":1,"name":"One"}""").begins!!.takesLong)
        assertTrue(!status(""""starting":{"kind":"radio","id":1,"name":"R","phase":"tv"}""").begins!!.takesLong)
        // What the site makes it wait, counted down; then nothing.
        val snap = StatusSnapshot(loading, receivedAt = 1000)
        assertEquals(6, snap.waitNow(1000))
        assertEquals(5, snap.waitNow(1200))
        assertEquals(1, snap.waitNow(6100))
        assertEquals(null, snap.waitNow(6200))
        assertEquals(null, StatusSnapshot(lookedUp, receivedAt = 1000).waitNow(1000))
    }

    /** prmpd's radio status (player_radio.rs `radio_status()`) and a search answer. */
    @Test
    fun decodesRadio() {
        val s = ApiJson.decodeFromString(
            PlayerStatus.serializer(),
            """
            {"type":"status","state":"paused","mode":"radio","video":null,
             "radio":{"station":{"fav_id":3,"has_logo":true,"name":"SWR3","url":"https://liveradio.swr.de/sw282p3/swr3/",
               "uuid":"960e57c5-0601-11e8-ae97-52543be04c81","countrycode":"DE","tags":["pop","rock"],"codec":"MP3","bitrate":128},
              "title":"Artist - Song","stream_name":"SWR3","codec":"mp3","bitrate":128,"state":"reconnecting","error":"loading failed"}}
            """.trimIndent(),
        )
        assertEquals("radio", s.mode)
        val r = s.radio!!
        assertEquals(3L, r.station.favId)
        assertTrue(r.station.hasLogo)
        assertEquals(listOf("pop", "rock"), r.station.tags)
        assertEquals("Artist - Song", r.title)
        assertEquals("reconnecting", r.state)
        assertTrue(r.running)
        assertFalse(r.copy(state = "paused").running)
        assertFalse(r.copy(state = "error").running)
        // Music status without radio: none.
        assertNull(ApiJson.decodeFromString(PlayerStatus.serializer(), statusJson).radio)

        val found = ApiJson.decodeFromString(
            io.github.hofheinz.prmp.api.RadioSearch.serializer(),
            """{"query":"jazz","stations":[{"name":"Jazz FM","url":"http://jazz.example/stream","hls":true,"bitrate":0}]}""",
        )
        assertEquals("Jazz FM", found.stations.single().name)
        assertTrue(found.stations.single().hls)
        assertNull(found.stations.single().favId)
    }

    /** prmpd's web status (player_web.rs `web_status()`) and its bookmarks. */
    @Test
    fun decodesWeb() {
        val s = ApiJson.decodeFromString(
            PlayerStatus.serializer(),
            """
            {"type":"status","state":"stopped","mode":"web","video":null,"radio":null,
             "web":{"bookmark":1,"fullscreen":true,"media":true,"name":"Football","page":"https://www.example.org/live/1",
               "paused":false,"playing":true,"title":"Match","url":"https://www.example.org/",
               "watching":true,"handoff":false}}
            """.trimIndent(),
        )
        assertEquals("web", s.mode)
        val w = s.web!!
        assertEquals(1L, w.bookmark)
        assertTrue(w.playing && w.media && w.fullscreen)
        assertEquals("Match", w.title)
        assertTrue(w.watching && !w.handoff)
        assertNull(ApiJson.decodeFromString(PlayerStatus.serializer(), statusJson).web)
        val list = ApiJson.decodeFromString(
            io.github.hofheinz.prmp.api.WebBookmarks.serializer(),
            """{"bookmarks":[{"fullscreen":"key:f","id":2,"name":"Test","play":"mpv","url":"https://example.org/"}]}""",
        ).bookmarks
        assertEquals("key:f", list.single().fullscreen)
        assertEquals("mpv", list.single().play)
        assertEquals("confirm", list.single().start)
        val auto = ApiJson.decodeFromString(
            io.github.hofheinz.prmp.api.WebBookmarks.serializer(),
            """{"bookmarks":[{"fullscreen":"auto","id":3,"name":"A","play":"page","start":"auto","url":"https://a.org/"}]}""",
        ).bookmarks.single()
        assertEquals("auto", auto.start)
    }

    @Test
    fun episodesHeldByOneTitle() {
        assertEquals("Pilot", combinedEpisodeName(listOf("Pilot (1)", "Pilot (2)")))
        assertEquals("The Cage", combinedEpisodeName(listOf("The Cage: Part One", "The Cage: Part Two")))
        assertEquals("Encounter at Farpoint", combinedEpisodeName(listOf("Encounter at Farpoint, Part 1", "Encounter at Farpoint, Part 2")))
        assertEquals("Der Anfang", combinedEpisodeName(listOf("Der Anfang - Teil 1", "Der Anfang - Teil 2")))
        // Names that only start alike: both.
        assertEquals("The Cage / The Menagerie", combinedEpisodeName(listOf("The Cage", "The Menagerie")))
        assertEquals("Part 1 / Part 2", combinedEpisodeName(listOf("Part 1", "Part 2")))
        assertEquals("Pilot", combinedEpisodeName(listOf("Pilot", "Pilot")))
        assertNull(combinedEpisodeName(emptyList()))

        val t = ApiJson.decodeFromString(
            io.github.hofheinz.prmp.api.TitleInfo.serializer(),
            """{"id":0,"role":"episode","episode":1,"last_episode":2,"name":"Pilot","watched":false,"chapters":3}""",
        )
        assertEquals(2, t.episodeCount)
        assertEquals("Pilot", t.name)
        val st = ApiJson.decodeFromString(
            PlayerStatus.serializer(),
            statusJson.replaceFirst("{", """{"black_bars":"always","""),
        )
        assertEquals("always", st.blackBars)
        val view = ApiJson.decodeFromString(
            io.github.hofheinz.prmp.api.VideoView.serializer(),
            """{"deinterlace":"auto","aspect":"16:9","zoom":"bars","quality":"normal","audio_delay_ms":-40,"crop":"720x432+0+72","info":false}""",
        )
        assertEquals("bars", view.zoom)
        assertEquals(-40L, view.audioDelayMs)
    }

    @Test
    fun powerButtonSwitchesOnUnlessTheTvIsOnOrSomethingIs() {
        fun on(json: String) = ApiJson.decodeFromString(PlayerStatus.serializer(), json).tvPowerOn
        assertTrue(on("""{"power": {"cec": true, "tv": "standby"}}"""))
        assertTrue(on("""{"state": "playing", "power": {"cec": true, "tv": "to_standby"}}"""))
        assertFalse(on("""{"power": {"cec": true, "tv": "on"}}"""))
        // The player started while the TV was off, and has not heard of it.
        assertTrue(on("""{"power": {"cec": true, "tv": null}}"""))
        assertTrue(on("""{"state": "paused", "power": {"cec": true, "tv": "unknown"}}"""))
        // A TV that never says anything, with something on: to switch off.
        assertFalse(on("""{"state": "playing", "power": {"cec": true, "tv": null}}"""))
        assertFalse(on("""{"power": {"cec": true}, "video": {"id": 1, "title": "Film", "state": "paused"}}"""))
    }

    @Test
    fun guideBySeasonYearsIsLaidOverTheDiscSeasons() {
        // TVmaze numbers seasons by year; the discs have season 0 (pilots), 1 and 2.
        val json = """{"episodes": [
            {"season": 1971, "number": 2, "name": "B"}, {"season": 1968, "number": 1, "name": "Pilot"},
            {"season": 1971, "number": 1, "name": "A"}, {"season": 1972, "number": 1, "name": "C"}]}"""
        val d = ApiJson.decodeFromString(VideoDetails.serializer(), json)
        val t = ApiJson.decodeFromString(
            DiscTitles.serializer(),
            """{"series_order": {"seasons": [[0, 1, 2], [1, 3, 4]], "exact": true, "guide": 4, "guide_seasons": [1968, 1972]}}""",
        )
        val laid = d.inSeriesOrder(t.seriesOrder)
        assertEquals("Pilot", laid.episode(0, 1)?.name)
        assertEquals("A", laid.episode(0, 2)?.name)
        assertEquals("B", laid.episode(1, 1)?.name)
        assertEquals("C", laid.episode(1, 2)?.name)
        assertNull(laid.episode(1971, 1))
        // Without an order the guide stays as it is.
        assertEquals("A", d.inSeriesOrder(null).episode(1971, 1)?.name)
    }

    @Test
    fun theGuideOfADayAndSearchResults() {
        val day = ApiJson.decodeFromString(
            GuideDay.serializer(),
            """{"fetched": 5, "from": 100, "to": 200, "until": 900, "channels": [{"channel": 3, "programmes": [
                {"start": 100, "stop": 160, "title": "Beispiel", "kind": "film", "image": "https://example.org/a.jpg", "small_image": "0a1b"},
                {"start": 160, "stop": 200, "title": "Noch eins", "kind": "something new"}]}]}""",
        )
        assertEquals(900, day.until)
        assertEquals(listOf("film", "something new"), day.channels.single().programmes.map { it.kind })
        assertNull(day.channels.single().programmes[0].channel)
        assertEquals(listOf("0a1b", null), day.channels.single().programmes.map { it.smallImage })
        val hits = ApiJson.decodeFromString(GuideHits.serializer(), """{"fetched": 5, "programmes": [{"channel": 3, "start": 1, "stop": 2, "title": "X"}]}""")
        assertEquals(3L, hits.programmes.single().channel)
        val source = ApiJson.decodeFromString(GuideSource.serializer(), """{"url": null, "small_images": true, "images_left": 12}""")
        assertEquals(Triple(true, 12, 0), Triple(source.smallImages, source.imagesLeft, source.smallImagesChannels))
    }

    @Test
    fun shortcutsKeepTheirScreens() {
        // Shortcuts on home screens hold these keys: none may change or go.
        assertEquals(
            listOf(
                "now", "tv_guide", "tv_channels", "recordings", "music", "playlists", "favorites", "queue", "smart", "radio",
                "films", "online", "web", "photos", "lights", "routines", "info_pages", "settings",
            ),
            AppScreen.entries.map { it.key },
        )
        assertEquals(AppScreen.TV_GUIDE, AppScreen.byKey("tv_guide"))
        assertNull(AppScreen.byKey(null))
        // Unknown yet what the player offers: all of them.
        assertTrue(AppScreen.WEB.offered(null))
        assertFalse(AppScreen.WEB.offered(setOf(Part.TV)))
        assertTrue(AppScreen.SETTINGS.offered(emptySet()))
    }
}
