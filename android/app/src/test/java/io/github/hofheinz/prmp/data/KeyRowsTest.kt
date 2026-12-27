package io.github.hofheinz.prmp.data

import io.github.hofheinz.prmp.api.PlaylistEntry
import org.junit.Assert.assertEquals
import org.junit.Test

/** Rows keep their keys when the player renumbers the entries (see [Row]). */
class KeyRowsTest {
    private fun entry(index: Int, path: String) = PlaylistEntry(index = index, path = path, title = path)

    private fun keyed(entries: List<PlaylistEntry>, old: List<Row<PlaylistEntry>>, newKey: () -> Long) =
        keyRows(entries, old, { it.path.orEmpty() }, newKey)

    private fun rows(vararg paths: String): List<Row<PlaylistEntry>> {
        var next = 0L
        return keyed(paths.mapIndexed { i, p -> entry(i, p) }, emptyList()) { next++ }
    }

    @Test
    fun movedEntriesKeepTheirKeys() {
        val old = rows("a", "b", "c", "d")
        // "a" moved to the end: the player numbers the entries 0..3 again.
        val moved = listOf("b", "c", "d", "a").mapIndexed { i, p -> entry(i, p) }
        val keyed = keyed(moved, old) { error("no new key expected") }
        assertEquals(listOf(1L, 2L, 3L, 0L), keyed.map { it.key })
        assertEquals(listOf(0, 1, 2, 3), keyed.map { it.entry.index })
    }

    @Test
    fun repeatedEntriesAreMatchedInOrder() {
        val old = rows("a", "x", "a")
        val reloaded = listOf("a", "a", "x").mapIndexed { i, p -> entry(i, p) }
        assertEquals(listOf(0L, 2L, 1L), keyed(reloaded, old) { error("no new key expected") }.map { it.key })
    }

    @Test
    fun newEntriesGetNewKeys() {
        val old = rows("a")
        var next = 10L
        val keyed = keyed(listOf(entry(0, "a"), entry(1, "b"), entry(2, "a")), old) { next++ }
        assertEquals(listOf(0L, 10L, 11L), keyed.map { it.key })
    }
}
