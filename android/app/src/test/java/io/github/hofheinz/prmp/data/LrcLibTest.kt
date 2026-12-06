package io.github.hofheinz.prmp.data

import kotlinx.coroutines.runBlocking
import mockwebserver3.MockResponse
import mockwebserver3.MockWebServer
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

class LrcLibTest {
    private val server = MockWebServer()

    @Before
    fun start() = server.start()

    @After
    fun stop() = server.close()

    private fun client() = LrcLib("prmp-test/1", server.url("/api/").toString())

    @Test
    fun exactMatchPrefersSynced() = runBlocking {
        server.enqueue(
            MockResponse.Builder().body(
                """{"id":1,"trackName":"So What","artistName":"Miles Davis","duration":562,
                "instrumental":false,"plainLyrics":"plain","syncedLyrics":"[00:01.00]synced"}""",
            ).build(),
        )
        val r = client().lookup("Miles Davis", "So What", "Kind of Blue", 562_400)
        assertEquals(LyricsData("[00:01.00]synced", synced = true, instrumental = false, source = "lrclib"), r)
        val req = server.takeRequest()
        assertEquals("/api/get", req.url.encodedPath)
        assertEquals("Miles Davis", req.url.queryParameter("artist_name"))
        assertEquals("562", req.url.queryParameter("duration"))
        assertEquals("prmp-test/1", req.headers["User-Agent"])
    }

    @Test
    fun searchFallbackChecksLength() = runBlocking {
        server.enqueue(MockResponse.Builder().code(404).body("""{"code":404}""").build())
        server.enqueue(
            MockResponse.Builder().body(
                """[{"duration":100,"plainLyrics":"wrong length"},
                    {"duration":201.5,"plainLyrics":"right","syncedLyrics":null},
                    {"duration":200,"instrumental":true}]""",
            ).build(),
        )
        val r = client().lookup("A", "B", "", 200_000)
        assertEquals("right", r.text)
        assertEquals(false, r.synced)
        server.takeRequest()
        assertEquals("/api/search", server.takeRequest().url.encodedPath)
    }

    @Test
    fun nothingFound() = runBlocking {
        server.enqueue(MockResponse.Builder().code(404).build())
        server.enqueue(MockResponse.Builder().body("[]").build())
        val r = client().lookup("A", "B", "", null)
        assertNull(r.text)
        assertTrue(!r.instrumental)
    }
}
