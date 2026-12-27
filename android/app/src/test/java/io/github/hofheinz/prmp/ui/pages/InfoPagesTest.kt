package io.github.hofheinz.prmp.ui.pages

import io.github.hofheinz.prmp.api.ApiJson
import io.github.hofheinz.prmp.api.InfoItem
import io.github.hofheinz.prmp.api.InfoLeague
import io.github.hofheinz.prmp.api.InfoPage
import io.github.hofheinz.prmp.api.InfoPlace
import io.github.hofheinz.prmp.api.InfoSettings
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class InfoPagesTest {
    private val town = InfoPlace("Beispielstadt", 50.0, 10.0)

    @Test
    fun entriesMove() {
        assertEquals(listOf("b", "a", "c"), listOf("a", "b", "c").moved(1, 0))
        assertEquals(listOf("b", "c", "a"), listOf("a", "b", "c").moved(0, 2))
        // Nothing happens beyond the ends.
        assertEquals(listOf("a", "b"), listOf("a", "b").moved(0, -1))
        assertEquals(listOf("a", "b"), listOf("a", "b").moved(1, 2))
    }

    @Test
    fun entriesKeepTheirKeysWhenTheyMove() {
        val a = newItem("weather", town)
        val b = newItem("fuel", town)
        val keys = listOf(a, b, a).keyed().map { it.key }
        assertEquals(3, keys.toSet().size)
        assertEquals(keys[1], listOf(b, a, a).keyed()[0].key)
        assertEquals(keys.toSet(), listOf(b, a, a).keyed().map { it.key }.toSet())
    }

    @Test
    fun keysFollowTheirPages() {
        val keys = mapOf("red" to "info_page", "blue" to "info_page:2", "up" to "seek_forward")
        // Unchanged.
        assertEquals(emptyMap<String, String>(), keysAfter(keys, listOf(0, 1)))
        // Swapped.
        assertEquals(mapOf("red" to "info_page:2", "blue" to "info_page"), keysAfter(keys, listOf(1, 0)))
        // The first one removed: its key does what it always did, the other page is the first now.
        assertEquals(mapOf("red" to "usual", "blue" to "info_page"), keysAfter(keys, listOf(1)))
        // Written with the number, or by the page's name (which stays right).
        assertEquals(mapOf("app1" to "info_page:2"), keysAfter(mapOf("app1" to "info_page:1", "app2" to "info_page:Home"), listOf(1, 0)))
        assertEquals(listOf(0, 0, 3, null, null), listOf("info_page", "info_page:1", "info_page:4", "info_page:Home", "guide").map(::infoPageOf))
        for (i in 0..3) assertEquals(i, infoPageOf(infoAction(i)))
    }

    @Test
    fun leaguesAreFoundByEveryWord() {
        val all = listOf(InfoLeague("bl1", "1. Fußball-Bundesliga"), InfoLeague("rlsw", "Regionalliga Südwest"), InfoLeague("rln", "Regionalliga Nord"))
        val chosen = listOf(InfoLeague("rln", "Regionalliga Nord"))
        // The chosen ones first, none twice.
        assertEquals(listOf("rln", "bl1", "rlsw"), shownLeagues(all, chosen, "").map { it.key })
        assertEquals(listOf("rlsw"), shownLeagues(all, chosen, "  süd regional").map { it.key })
        // Without the accents, too.
        assertEquals(listOf("rlsw"), shownLeagues(all, chosen, "sudwest").map { it.key })
        assertEquals(emptyList<String>(), shownLeagues(all, chosen, "x").map { it.key })
    }

    @Test
    fun teamsAreListedByLeague() {
        val leagues = listOf(InfoLeague("a", "Liga A"), InfoLeague("b", "Liga B"), InfoLeague("c", "Liga C"))
        val teams = mapOf("a" to listOf("1. FC Probe", "SG Muster"), "b" to listOf("SG Muster II", "TuS Beispiel"))
        fun names(chosen: List<String>, filter: String) = teamRows(leagues, teams, chosen, filter, "Chosen").map { it.team ?: "= ${it.league}" }
        // A league whose teams are not known (yet) has no heading.
        assertEquals(listOf("= Liga A", "1. FC Probe", "SG Muster", "= Liga B", "SG Muster II", "TuS Beispiel"), names(emptyList(), ""))
        // The chosen ones are first and stay in their league as well, even one no league has any more.
        assertEquals(
            listOf("= Chosen", "TuS Beispiel", "SV Früher", "= Liga A", "1. FC Probe", "SG Muster", "= Liga B", "SG Muster II", "TuS Beispiel"),
            names(listOf("TuS Beispiel", "SV Früher"), ""),
        )
        // Every word counts, in any order.
        assertEquals(listOf("= Liga A", "SG Muster", "= Liga B", "SG Muster II"), names(listOf("TuS Beispiel"), " muster SG"))
        assertEquals(listOf("= Liga B", "SG Muster II"), names(emptyList(), "ii muster"))
        assertEquals(emptyList<String>(), names(listOf("TuS Beispiel"), "x"))
    }

    @Test
    fun favouriteTeamsAreSentAndRead() {
        val item = newItem("football", null)
        // Left out until something is chosen.
        assertFalse(ApiJson.encodeToString(InfoItem.serializer(), item).let { "teams" in it || "highlight" in it })
        val chosen = item.copy(teams = listOf("SG Muster"), highlight = false)
        val json = ApiJson.encodeToString(InfoItem.serializer(), chosen)
        assertTrue(json, "\"teams\":[\"SG Muster\"]" in json && "\"highlight\":false" in json)
        assertEquals(chosen, ApiJson.decodeFromString(InfoItem.serializer(), json))
    }

    @Test
    fun whatThePlayerIsSentHasOnlyWhatTheKindKnows() {
        // The player refuses fields a kind does not have.
        val page = InfoPage("Zuhause", INFO_KINDS.map { newItem(it, town) })
        val json = ApiJson.encodeToString(InfoPage.serializer(), page)
        assertFalse(json, "null" in json)
        assertEquals(page, ApiJson.decodeFromString(InfoPage.serializer(), json))
        val football = ApiJson.encodeToString(InfoItem.serializer(), newItem("football", town))
        assertFalse(football, "place" in football || "days" in football)
        assertTrue(football, "\"kind\":\"football\"" in football)
        val weather = ApiJson.encodeToString(InfoItem.serializer(), newItem("weather", town))
        for (f in listOf("place", "days", "hours", "radar", "warnings")) assertTrue(weather, "\"$f\":" in weather)
    }

    @Test
    fun aSingleItemOpensInFull() {
        val fuel = newItem("fuel", town).copy(fuel = "diesel")
        assertEquals(InfoPlace(1, 0, 2), opened(1, listOf(fuel)))
        assertEquals(InfoPlace(1), opened(1, listOf(fuel, newItem("football", null))))
        assertEquals(InfoPlace(1), opened(1, emptyList()))
    }

    @Test
    fun settingsAreRead() {
        val s = ApiJson.decodeFromString(
            InfoSettings.serializer(),
            """{"pages":[{"name":"","items":[{"kind":"fuel","place":{"name":"Beispielstadt","lat":50.0,"lon":10.0},"km":5.0,"fuel":"diesel"}]}],
               "close_after":0,"has_fuel_key":true,"max_pages":4,"max_items":4}""",
        )
        assertEquals(0, s.closeAfter)
        assertTrue(s.hasFuelKey)
        assertEquals(town, s.pages[0].items[0].place)
        // A fuel item opens with its own kind of fuel.
        assertEquals(2, firstView(s.pages[0].items[0]))
    }
}
