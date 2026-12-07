package io.github.hofheinz.prmp

import io.github.hofheinz.prmp.api.EpisodeInfo
import io.github.hofheinz.prmp.data.TvMazeParse
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import org.junit.Assert.assertEquals
import org.junit.Test

/** Answers shaped like api.tvmaze.com's (shortened). */
class TvMazeTest {
    @Test
    fun showAndEpisodes() {
        assertEquals(43L, TvMazeParse.showId(Json.parseToJsonElement("""{"id": 43, "name": "Star Trek: Voyager"}""").jsonObject))
        val list = Json.parseToJsonElement(
            """
            [{"id": 1, "name": "The 37's", "season": 2, "number": 1, "type": "regular", "airdate": "1995-08-28", "runtime": 60,
              "summary": "<p>The crew finds a <b>1936</b> truck &amp; Amelia Earhart.</p><p>Second part.</p>", "image": null},
             {"id": 2, "name": "Special", "season": 2, "number": null, "summary": null},
             {"id": 3, "name": "Initiations", "season": 2, "number": 2, "airdate": "", "runtime": null, "summary": ""}]
            """,
        ).jsonArray
        assertEquals(
            listOf(
                EpisodeInfo(2, 1, "The 37's", "The crew finds a 1936 truck & Amelia Earhart.\nSecond part.", "1995-08-28", 60),
                EpisodeInfo(2, 2, "Initiations", null, null, null),
            ),
            TvMazeParse.episodes(list),
        )
        assertEquals("a <b> c", TvMazeParse.plainText("<p>a &lt;b&gt; c</p>"))
    }
}
