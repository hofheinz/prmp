package io.github.hofheinz.prmp.data

import io.github.hofheinz.prmp.R
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** ws/2 JSON shapes as documented by MusicBrainz (trimmed). */
class MbParseTest {
    private fun obj(s: String) = Json.parseToJsonElement(s).jsonObject

    @Test
    fun release() {
        val p = MbParse.page(
            MbKind.RELEASE, "r1",
            obj(
                """{"id":"r1","title":"Kind of Blue","date":"1959-08-17","country":"US","status":"Official",
                "barcode":"","packaging":null,"disambiguation":"",
                "artist-credit":[{"name":"Miles Davis","joinphrase":"","artist":{"id":"a1","name":"Miles Davis","disambiguation":""}}],
                "label-info":[{"catalog-number":"CL 1355","label":{"id":"l1","name":"Columbia"}}],
                "release-group":{"id":"g1","title":"Kind of Blue","first-release-date":"1959-08-17"},
                "media":[{"format":"12\" Vinyl","position":1,"tracks":[
                  {"number":"A1","position":1,"title":"So What","length":562000,
                   "recording":{"id":"rec1","title":"So What","length":562000}},
                  {"number":"A2","position":2,"title":"Freddie Freeloader","length":586000,
                   "artist-credit":[{"name":"Miles Davis","joinphrase":" & "},{"name":"Wynton Kelly","joinphrase":""}],
                   "recording":{"id":"rec2","title":"Freddie Freeloader"}}]},
                 {"format":"12\" Vinyl","position":2,"tracks":[]}],
                "relations":[{"type":"discogs","target-type":"url","url":{"resource":"https://www.discogs.com/master/5460"}},
                             {"type":"wikidata","target-type":"url","url":{"resource":"https://www.wikidata.org/wiki/Q46014"}}],
                "tags":[{"name":"jazz","count":5},{"name":"modal","count":2}],"genres":[{"name":"modal jazz","count":3}]}""",
            ),
        )
        assertEquals("Kind of Blue", p.title)
        assertEquals("Miles Davis", p.subtitle)
        assertEquals(listOf("1959-08-17", "US", "2×12\" Vinyl", "Columbia CL 1355", "Official"), p.facts.map { it.value })
        assertEquals(listOf("jazz", "modal jazz", "modal"), p.tags)
        assertEquals(listOf("wikidata", "discogs"), p.links.map { it.type })
        assertEquals(R.string.mb_artists, p.sections[0].title)
        assertEquals(MbEntry(MbKind.RELEASE_GROUP, "g1", "Kind of Blue", "1959"), p.sections[1].entries.single())
        val tracks = p.sections[2]
        assertEquals(R.string.mb_medium_n, tracks.title)
        assertEquals("1 – 12\" Vinyl", tracks.arg)
        assertEquals(MbEntry(MbKind.RECORDING, "rec1", "A1. So What", "9:22"), tracks.entries[0])
        assertEquals("9:46 · Miles Davis & Wynton Kelly", tracks.entries[1].subtitle)
        assertEquals("empty media are left out", 3, p.sections.size)
    }

    @Test
    fun artistGroupsReleaseGroups() {
        val p = MbParse.page(
            MbKind.ARTIST, "a1",
            obj(
                """{"id":"a1","name":"Miles Davis","sort-name":"Davis, Miles","type":"Person","gender":"Male",
                "life-span":{"begin":"1926-05-26","end":"1991-09-28","ended":true},
                "area":{"name":"United States"},"begin-area":{"name":"Alton"}}""",
            ),
            obj(
                """{"release-groups":[
                  {"id":"g2","title":"Bitches Brew","primary-type":"Album","secondary-types":[],"first-release-date":"1970-03-30"},
                  {"id":"g1","title":"Kind of Blue","primary-type":"Album","secondary-types":[],"first-release-date":"1959-08-17"},
                  {"id":"g3","title":"Live at the Plugged Nickel","primary-type":"Album","secondary-types":["Live"],"first-release-date":"1976"},
                  {"id":"g4","title":"So What","primary-type":"Single","secondary-types":[],"first-release-date":"1959"}]}""",
            ),
        )
        assertEquals("Davis, Miles", p.subtitle)
        assertEquals("1926-05-26 – 1991-09-28", p.facts.first { it.label == R.string.mb_active }.value)
        assertEquals(listOf(R.string.mb_albums, R.string.mb_singles, R.string.mb_other_releases), p.sections.map { it.title })
        assertEquals(listOf("Kind of Blue", "Bitches Brew"), p.sections[0].entries.map { it.title })
        assertEquals("1976 · Live", p.sections[2].entries.single().subtitle)
    }

    @Test
    fun recordingAndWork() {
        val r = MbParse.page(
            MbKind.RECORDING, "rec1",
            obj(
                """{"id":"rec1","title":"So What","length":562000,"isrcs":["USSM15900113"],
                "artist-credit":[{"name":"Miles Davis","joinphrase":"","artist":{"id":"a1","name":"Miles Davis"}}],
                "relations":[{"type":"performance","target-type":"work","work":{"id":"w1","title":"So What"}}],
                "releases":[{"id":"r2","title":"Kind of Blue","date":"1997","country":"XE"},{"id":"r1","title":"Kind of Blue","date":"1959-08-17"}]}""",
            ),
        )
        assertEquals(listOf("9:22", "USSM15900113"), r.facts.map { it.value })
        assertEquals(MbEntry(MbKind.WORK, "w1", "So What", "performance"), r.sections[1].entries.single())
        assertEquals(listOf("r1", "r2"), r.sections[2].entries.map { it.id })
        val w = MbParse.page(
            MbKind.WORK, "w1",
            obj("""{"id":"w1","title":"So What","type":"Song","languages":["zxx"],
                "relations":[{"type":"composer","target-type":"artist","artist":{"id":"a1","name":"Miles Davis"}}]}"""),
        )
        assertEquals(MbEntry(MbKind.ARTIST, "a1", "Miles Davis", "composer"), w.sections.single().entries.single())
        assertTrue(w.facts.any { it.value == "zxx" })
    }

    @Test
    fun durations() {
        assertEquals("0:05", MbParse.duration(5_400))
        assertEquals("1:02:03", MbParse.duration(3_723_000))
    }
}
