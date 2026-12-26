package io.github.hofheinz.prmp

import io.github.hofheinz.prmp.api.ApiException
import io.github.hofheinz.prmp.api.text
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeoutOrNull
import mockwebserver3.Dispatcher
import mockwebserver3.MockResponse
import mockwebserver3.MockWebServer
import mockwebserver3.RecordedRequest
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Before
import org.junit.Test
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

/** A time limit holds also against a player that does not answer. */
class CallTextTest {
    private val server = MockWebServer()
    private val http = OkHttpClient()
    /** Until then the player does not answer `/slow`. */
    private val answer = CountDownLatch(1)

    @Before
    fun start() {
        server.dispatcher = object : Dispatcher() {
            override fun dispatch(request: RecordedRequest): MockResponse = when (request.url.encodedPath) {
                "/slow" -> {
                    answer.await(20, TimeUnit.SECONDS)
                    MockResponse.Builder().body("late").build()
                }
                "/no" -> MockResponse.Builder().code(404).body("""{"error":"not_found","message":"gone"}""").build()
                else -> MockResponse.Builder().body("here").build()
            }
        }
        server.start()
    }

    @After
    fun stop() {
        answer.countDown()
        server.close()
    }

    private fun get(path: String) = http.newCall(Request.Builder().url(server.url(path)).build())
    private fun post(path: String) = http.newCall(Request.Builder().url(server.url(path)).post("{}".toRequestBody()).build())

    @Test
    fun answersTheTextOrThePlayersError() = runBlocking {
        assertEquals("here", get("/x").text(giveUp = true))
        try {
            get("/no").text(giveUp = true)
            fail("an error must not pass for an answer")
        } catch (e: ApiException) {
            assertEquals(404, e.status)
            assertEquals("not_found", e.code)
        }
    }

    @Test
    fun theLimitHoldsAndTheQuestionIsDropped() = runBlocking {
        val call = get("/slow")
        val t = System.nanoTime()
        assertNull(withTimeoutOrNull(300) { call.text(giveUp = true) })
        val ms = (System.nanoTime() - t) / 1_000_000
        assertTrue("$ms ms", ms < 3_000)
        assertTrue(call.isCanceled())
    }

    @Test
    fun theLimitHoldsAndTheCommandGoesThrough() = runBlocking {
        val call = post("/slow")
        assertNull(withTimeoutOrNull(300) { call.text(giveUp = false) })
        assertTrue(!call.isCanceled())
        assertEquals("POST", server.takeRequest(5, TimeUnit.SECONDS)?.method)
    }
}
