package io.github.hofheinz.prmp

import io.github.hofheinz.prmp.data.MovieLookup
import io.github.hofheinz.prmp.data.WikidataParse
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class MovieLookupTest {
    private fun obj(s: String) = Json.parseToJsonElement(s).jsonObject

    private fun item(prop: String, vararg ids: String) =
        "\"$prop\": [" + ids.joinToString(",") { """{"mainsnak": {"datavalue": {"value": {"entity-type": "item", "id": "$it"}}}}""" } + "]"

    private val entity = obj(
        """
        {"id": "Q152531",
         "labels": {"de": {"language": "de", "value": "Das Boot"}, "en": {"language": "en", "value": "Das Boot"}},
         "descriptions": {"en": {"language": "en", "value": "1981 film by Wolfgang Petersen"}},
         "claims": {
           ${item("P57", "Q57397")},
           ${item("P161", "Q78736", "Q90142", "Q78736")},
           ${item("P136", "Q369747")},
           ${item("P495", "Q183")},
           "P2047": [{"mainsnak": {"datavalue": {"value": {"amount": "+149", "unit": "http://www.wikidata.org/entity/Q7727"}}}},
                     {"mainsnak": {"datavalue": {"value": {"amount": "+12480", "unit": "http://www.wikidata.org/entity/Q11574"}}}}],
           "P577": [{"mainsnak": {"datavalue": {"value": {"time": "+1982-02-10T00:00:00Z", "precision": 11}}}},
                    {"mainsnak": {"datavalue": {"value": {"time": "+1981-09-17T00:00:00Z", "precision": 11}}}},
                    {"mainsnak": {"datavalue": {"value": {"time": "+1981-00-00T00:00:00Z", "precision": 9}}}}]
         },
         "sitelinks": {"dewiki": {"site": "dewiki", "title": "Das Boot (Film)"}, "enwiki": {"site": "enwiki", "title": "Das Boot"}}}
        """,
    )

    @Test
    fun wikidata() {
        assertEquals("Q152531", WikidataParse.searchHit(obj("""{"query": {"search": [{"ns": 0, "title": "Q152531"}]}}""")))
        assertNull(WikidataParse.searchHit(obj("""{"query": {"search": []}}""")))
        assertEquals(listOf("Q57397", "Q78736", "Q90142", "Q369747", "Q183"), WikidataParse.references(entity))
        val labels = WikidataParse.labels(
            obj(
                """{"entities": {
                  "Q57397": {"labels": {"en": {"value": "Wolfgang Petersen"}}},
                  "Q78736": {"labels": {"en": {"value": "Jürgen Prochnow"}}},
                  "Q90142": {"labels": {"de": {"value": "Herbert Grönemeyer"}, "en": {"value": "Herbert Groenemeyer"}}},
                  "Q369747": {"labels": {"de": {"value": "Kriegsfilm"}, "en": {"value": "war film"}}},
                  "Q183": {"labels": {"de": {"value": "Deutschland"}}}}}""",
            ),
            listOf("de", "en"),
        )
        assertEquals("Herbert Grönemeyer", labels["Q90142"])
        val d = WikidataParse.details("Q152531", entity, labels, listOf("de", "en"))
        assertEquals("Das Boot", d.label)
        assertEquals("1981 film by Wolfgang Petersen", d.description)
        assertEquals(listOf("Wolfgang Petersen"), d.directors)
        assertEquals(listOf("Jürgen Prochnow", "Herbert Grönemeyer"), d.cast)
        assertEquals(listOf("Kriegsfilm"), d.genres)
        assertEquals(listOf("Deutschland"), d.countries)
        assertEquals(149, d.durationMin)
        assertEquals("1981", d.releaseDate)
        assertEquals("Das Boot (Film)", WikidataParse.sitelink(entity["sitelinks"]!!.jsonObject, "de"))
        assertNull(WikidataParse.sitelink(entity["sitelinks"]!!.jsonObject, "fr"))
    }

    @Test
    fun poster() {
        val big = obj(
            """{"originalimage": {"source": "https://upload.wikimedia.org/a/Big.jpg", "width": 4000, "height": 6000},
                "thumbnail": {"source": "https://upload.wikimedia.org/a/320px-Big.jpg", "width": 320, "height": 480}}""",
        )
        assertEquals("https://upload.wikimedia.org/a/320px-Big.jpg", WikidataParse.posterUrl(big))
        val ok = obj("""{"originalimage": {"source": "https://upload.wikimedia.org/a/Poster.jpg", "width": 260, "height": 400}}""")
        assertEquals("https://upload.wikimedia.org/a/Poster.jpg", WikidataParse.posterUrl(ok))
        assertNull(WikidataParse.posterUrl(obj("""{"originalimage": {"source": "https://x/Logo.svg", "width": 200}}""")))
        assertNull(WikidataParse.posterUrl(obj("""{"title": "No image"}""")))
    }

    @Test
    fun titleSearchHits() {
        val search = obj("""{"query": {"search": [{"title": "Q2"}, {"title": "Property:P1"}, {"title": "Q1"}, {"title": "Q3"}]}}""")
        assertEquals(listOf("Q2", "Q1", "Q3"), WikidataParse.searchHits(search))
        fun imdb(id: String) = """{"mainsnak": {"datavalue": {"value": "$id"}}}"""
        val entities = obj(
            """{"entities": {
              "Q1": {"labels": {"en": {"value": "Das Boot"}}, "descriptions": {"de": {"value": "Film von 1981"}},
                     "claims": {"P345": [${imdb("tt0082096")}], "P577": [{"mainsnak": {"datavalue": {"value": {"time": "+1982-02-10T00:00:00Z"}}}},
                                                                    {"mainsnak": {"datavalue": {"value": {"time": "+1981-09-17T00:00:00Z"}}}}]}},
              "Q2": {"labels": {"de": {"value": "Das Boot (Serie)"}}, "claims": {"P345": [${imdb("tt5830254")}]}},
              "Q3": {"labels": {"en": {"value": "A person"}}, "claims": {"P345": [${imdb("nm0000001")}]}}
            }}""",
        )
        val hits = WikidataParse.hits(entities, listOf("Q2", "Q1", "Q3"), listOf("de", "en"))
        assertEquals("search order kept; names (nm…) left out", listOf("Q2", "Q1"), hits.map { it.qid })
        assertEquals(MovieLookup.Hit("Q1", "tt0082096", "Das Boot", "Film von 1981", 1981), hits[1])
        assertNull(hits[0].year)
    }
}
