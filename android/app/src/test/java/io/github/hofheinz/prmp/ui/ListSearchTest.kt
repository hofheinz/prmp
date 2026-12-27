package io.github.hofheinz.prmp.ui

import io.github.hofheinz.prmp.api.Video
import io.github.hofheinz.prmp.ui.components.ListSearch
import io.github.hofheinz.prmp.ui.components.matchesWords
import io.github.hofheinz.prmp.ui.components.matching
import io.github.hofheinz.prmp.ui.components.searchFold
import io.github.hofheinz.prmp.ui.components.searchWords
import io.github.hofheinz.prmp.ui.tv.passage
import io.github.hofheinz.prmp.ui.videos.videoSearchFields
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The filter of the list views. */
class ListSearchTest {
    @Test
    fun foldsCaseAndAccents() {
        assertEquals("cafe creme", searchFold("Café Crème"))
        assertEquals("strasse", searchFold("Straße"))
        assertEquals("amelie", searchFold("AMÉLIE"))
        assertEquals(listOf("die", "fabelhafte", "welt"), searchWords("  Die  fabelhafte\tWelt "))
        assertEquals(emptyList<String>(), searchWords("   "))
    }

    @Test
    fun everyWordInAnyField() {
        assertTrue(matchesWords(emptyList(), "anything"))
        assertTrue(matchesWords(searchWords("welt amelie"), "Die fabelhafte Welt der Amélie"))
        assertTrue(matchesWords(searchWords("amelie 2001"), "Die fabelhafte Welt der Amélie", null, "2001"))
        assertFalse(matchesWords(searchWords("amelie 2002"), "Die fabelhafte Welt der Amélie", "2001"))
        // A word does not span two fields.
        assertFalse(matchesWords(searchWords("amelie2001"), "Amélie", "2001"))
    }

    @Test
    fun filmsByTitleOriginalTitleYearOrFile() {
        val films = listOf(
            Video(1, path = "Filme/Amelie (2001).iso", title = "Die fabelhafte Welt der Amélie", originalTitle = "Le Fabuleux Destin d'Amélie Poulain", year = 2001),
            Video(2, path = "Filme/Heat.mkv", title = "Heat", year = 1995),
            Video(3, path = "Serien/Filme/Twin Peaks S1 D1.iso", title = "Twin Peaks", series = true, season = 1, disc = 1),
        )
        fun ids(q: String) = films.matching(searchWords(q), ::videoSearchFields).map { it.id }
        assertEquals(listOf(1L, 2L, 3L), ids(""))
        assertEquals(listOf(1L), ids("destin"))
        assertEquals(listOf(2L), ids("1995"))
        assertEquals(listOf(2L), ids("heat.mkv"))
        assertEquals(listOf(3L), ids("peaks"))
        // The folders above the file are not searched.
        assertEquals(emptyList<Long>(), ids("serien"))
    }

    @Test
    fun closingShowsAllAgain() {
        val s = ListSearch()
        assertTrue(s.words.isEmpty())
        s.toggle()
        s.query = "Heat"
        assertEquals(listOf("heat"), s.words)
        assertTrue(s.active)
        s.toggle()
        assertEquals("", s.query)
        assertFalse(s.active)
    }

    @Test
    fun thePassageOfADescription() {
        val text = "Eine Reise durch das Land. Zu Gast ist heute die Köchin Zoë Muster aus Beispielstadt."
        assertEquals("… Zu Gast ist heute die Köchin Zoë Muster aus Beispielstadt.", passage(text, searchWords("kochin")))
        assertEquals(text, passage(text, searchWords("reise zoe")))
        assertEquals("… die Köchin Zoë Muster aus Beispielstadt.", passage(text, listOf("muster"), before = 3))
        assertNull(passage(text, listOf("wetter")))
    }
}
