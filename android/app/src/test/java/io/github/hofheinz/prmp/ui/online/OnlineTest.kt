package io.github.hofheinz.prmp.ui.online

import io.github.hofheinz.prmp.api.ApiJson
import io.github.hofheinz.prmp.api.OnlineFavorites
import io.github.hofheinz.prmp.api.OnlinePlaylistDetail
import io.github.hofheinz.prmp.api.OnlineResolved
import io.github.hofheinz.prmp.api.OnlineSearch
import io.github.hofheinz.prmp.api.PlayerStatus
import io.github.hofheinz.prmp.ui.components.isWebAddress
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class OnlineTest {
    @Test
    fun linksInSharedText() {
        assertEquals("https://youtu.be/abc123", linkIn("Look at this https://youtu.be/abc123"))
        assertEquals("https://www.youtube.com/watch?v=x&t=10", linkIn("Title\nhttps://www.youtube.com/watch?v=x&t=10."))
        assertEquals("http://example.org/v", linkIn("(http://example.org/v)"))
        assertNull(linkIn("no link here"))
        assertNull(linkIn("ftp://example.org/file"))
        assertNull(linkIn(null))
    }

    @Test
    fun webAddresses() {
        assertTrue(isWebAddress("https://youtu.be/abc"))
        assertTrue(isWebAddress(" http://example.org/video "))
        assertFalse(isWebAddress("file:///etc/passwd"))
        assertFalse(isWebAddress("https://a b"))
        assertFalse(isWebAddress("-o /tmp/x"))
        assertFalse(isWebAddress("https://x.org/" + "a".repeat(3000)))
    }

    /** Shapes of prmpd's online.rs output. */
    @Test
    fun decodesSearchAndLists() {
        val s = ApiJson.decodeFromString(
            OnlineSearch.serializer(),
            """{"query":"cats","results":[
                {"url":"https://www.youtube.com/watch?v=a1","title":"Cats","id":"a1","channel":"Pets","duration_ms":61000,
                 "thumbnail":"https://i.ytimg.com/vi/a1/mqdefault.jpg","kind":"video","live":false},
                {"url":"https://www.youtube.com/playlist?list=PL1","title":"All cats","kind":"playlist","live":false,"resume_ms":null}]}""",
        )
        assertEquals(2, s.results.size)
        assertEquals(61000L, s.results[0].durationMs)
        assertFalse(s.results[0].isPlaylist)
        assertTrue(s.results[1].isPlaylist)

        val f = ApiJson.decodeFromString(
            OnlineFavorites.serializer(),
            """{"favorites":[{"fav_id":4,"added":1700000000,"url":"https://youtu.be/a1","title":"Cats","kind":"video","live":false}]}""",
        )
        assertEquals(4L, f.favorites[0].favId)

        val r = ApiJson.decodeFromString(
            OnlineResolved.serializer(),
            """{"item":{"url":"https://www.youtube.com/playlist?list=PL1","title":"All cats","kind":"playlist"},
               "entries":[{"url":"https://youtu.be/a1","title":"One"},{"url":"https://youtu.be/a2","title":"Two"}],"start":1}""",
        )
        assertEquals(1, r.start)
        assertEquals(2, r.entries.size)

        val p = ApiJson.decodeFromString(
            OnlinePlaylistDetail.serializer(),
            """{"playlist":{"id":3,"name":"Evening","length":1,"duration_ms":61000,"thumbnail":null,"created":1,"modified":2,"version":5},
               "entries":[{"url":"https://youtu.be/a1","title":"One","duration_ms":61000}]}""",
        )
        assertEquals(5L, p.playlist.version)
        assertEquals("One", p.entries[0].title)
        assertNull(p.playlist.source)
    }

    /** A playlist search, and a playlist kept from an online one. */
    @Test
    fun decodesPlaylistSearchAndSource() {
        val s = ApiJson.decodeFromString(
            OnlineSearch.serializer(),
            """{"query":"blender","kind":"playlist","results":[
                {"url":"https://www.youtube.com/playlist?list=PLa","title":"Tutorials","id":"PLa","channel":"Blender","kind":"playlist"}]}""",
        )
        assertEquals("playlist", s.kind)
        assertTrue(s.results.single().isPlaylist)
        val p = ApiJson.decodeFromString(
            OnlinePlaylistDetail.serializer(),
            """{"playlist":{"id":4,"name":"Tutorials","length":0,"duration_ms":0,"created":1,"modified":1,"version":1,
                "source":"https://www.youtube.com/playlist?list=PLa"},"entries":[]}""",
        )
        assertEquals("https://www.youtube.com/playlist?list=PLa", p.playlist.source)
    }

    @Test
    fun decodesWhatIsNotAvailableHere() {
        val s = ApiJson.decodeFromString(
            OnlineSearch.serializer(),
            """{"query":"berge","kind":"video","source":"mediathek","results":[
                {"url":"https://www.srf.ch/play/tv/-/video/-?urn=urn:srf:video:a","title":"Berge","channel":"SRF 1","blocked":true},
                {"url":"https://cdn.example.org/b.mp4","title":"Täler","channel":"ARD"}]}""",
        )
        assertEquals(listOf(true, false), s.results.map { it.blocked })
    }

    @Test
    fun sourceHosts() {
        assertEquals("youtube.com", sourceHost("https://www.youtube.com/playlist?list=PLa"))
        assertEquals("youtube.com", sourceHost("https://m.youtube.com/playlist?list=PLa"))
        assertEquals("vimeo.com", sourceHost("https://vimeo.com:443/showcase/1"))
        assertEquals("example.org", sourceHost("http://example.org?x=1"))
        assertNull(sourceHost(null))
        assertNull(sourceHost("no address"))
    }

    @Test
    fun decodesOnlineInStatus() {
        val s = ApiJson.decodeFromString(
            PlayerStatus.serializer(),
            """{"type":"status","state":"stopped","mode":"video","position_ms":0,"shuffle":false,"repeat":"off",
               "replaygain":"auto","layout":"stereo","queue_version":0,"queue_length":0,
               "power":{"cec":false,"tv":null,"active_source":false,"switched_on_by_us":false},
               "video":{"id":0,"title":"Cats","kind":"online","state":"playing","duration_ms":61000,
                 "online":{"url":"https://youtu.be/a1","channel":"Pets","thumbnail":null,"live":false,
                   "index":1,"count":3,"list":"Evening","playlist":3}}}""",
        )
        val o = s.video?.online!!
        assertEquals(1, o.index)
        assertEquals(3, o.count)
        assertEquals("Evening", o.list)
        assertEquals(3L, o.playlist)
    }
}
