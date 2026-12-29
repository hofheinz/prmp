package io.github.hofheinz.prmp.data

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** Settings stored by older app versions are brought up to date. */
class UiSettingsTest {
    @Test
    fun guideSwitchedOnIsHandedOver() {
        val p = MemoryPrefs("settings_version" to 2, "tv_guide" to true, "tv_guide_url" to "https://example.org/epg.xml.gz", "tap" to "PLAY_NOW")
        migrate(p)
        assertEquals(
            mapOf("settings_version" to UI_SETTINGS_VERSION, "tv_guide_handover" to "https://example.org/epg.xml.gz", "tap" to "PLAY_NOW"),
            p.map,
        )
        // Once only.
        p.map -= "tv_guide_handover"
        migrate(p)
        assertFalse("tv_guide_handover" in p.map)
    }

    @Test
    fun guideSwitchedOffIsDropped() {
        val p = MemoryPrefs("tv_guide" to false, "tv_guide_url" to "https://example.org/epg.xml.gz")
        migrate(p)
        assertEquals(mapOf("settings_version" to UI_SETTINGS_VERSION), p.map)
        // Switched on without an address of its own: the default one.
        val q = MemoryPrefs("settings_version" to 2, "tv_guide" to true)
        migrate(q)
        assertEquals(DEFAULT_GUIDE_URL, q.map["tv_guide_handover"])
    }

    @Test
    fun volumeKeysGoToTheOutputDevice() {
        for (old in listOf("PLAYER", "TV")) {
            val p = MemoryPrefs("settings_version" to 3, "volume_keys" to old)
            migrate(p)
            assertEquals(mapOf("settings_version" to UI_SETTINGS_VERSION), p.map)
        }
        // Keys left to this device stay so.
        val q = MemoryPrefs("settings_version" to 3, "volume_keys" to "DEVICE")
        migrate(q)
        assertEquals("DEVICE", q.map["volume_keys"])
    }

    @Test
    fun nowButtonsBecomeRows() {
        // The old default: the new default's rows.
        val old = MemoryPrefs("settings_version" to 3, "now_buttons" to "SHUFFLE,PREVIOUS,PLAY_PAUSE,NEXT,REPEAT,FAVORITE,STOP,INFO,LYRICS,VOLUME")
        migrate(old)
        assertEquals(NowLayout.DEFAULT.encodeRows(), old.map["now_rows"])
        assertFalse("now_buttons" in old.map)
        // Others wrap about as on a phone; unknown names are dropped.
        val own = MemoryPrefs("settings_version" to 3, "now_buttons" to "PREVIOUS,PLAY_PAUSE,NEXT,GONE,VOLUME,STOP")
        migrate(own)
        assertEquals("PREVIOUS,PLAY_PAUSE,NEXT|VOLUME,LAST_CHANNEL,STOP,INFO_PAGE,TV_OFF", own.map["now_rows"])
    }

    @Test
    fun arrangedRowsGetTheTvButtons() {
        fun migrated(rows: String) = MemoryPrefs("settings_version" to 6, "now_rows" to rows).also { migrate(it) }.map["now_rows"]
        // 6 -> 7: the last channel before stop, TV off at the end of its row.
        assertEquals(
            NowLayout.DEFAULT.encodeRows(),
            migrated("SHUFFLE,PREVIOUS,PLAY_PAUSE,NEXT,REPEAT|FAVORITE,STOP,INFO,LYRICS|VOLUME"),
        )
        assertEquals("PLAY_PAUSE,LAST_CHANNEL,STOP,NEXT,INFO_PAGE,TV_OFF||VOLUME", migrated("PLAY_PAUSE,STOP,NEXT||VOLUME"))
        // Stop hidden: at the end of the last row.
        assertEquals("PLAY_PAUSE|VOLUME,LAST_CHANNEL,INFO_PAGE,TV_OFF", migrated("PLAY_PAUSE|VOLUME"))
        // Never arranged: the default, not stored.
        val p = MemoryPrefs("settings_version" to 6)
        migrate(p)
        assertFalse("now_rows" in p.map)
    }

    @Test
    fun arrangedRowsGetTheInformationPageButton() {
        // 7 -> 8: before TV off, or at the end of the last row if that is hidden.
        fun migrated(rows: String) = MemoryPrefs("settings_version" to 7, "now_rows" to rows).also { migrate(it) }.map["now_rows"]
        assertEquals("PLAY_PAUSE,INFO_PAGE,TV_OFF,STOP|VOLUME", migrated("PLAY_PAUSE,TV_OFF,STOP|VOLUME"))
        assertEquals("PLAY_PAUSE|VOLUME,INFO_PAGE", migrated("PLAY_PAUSE|VOLUME"))
        assertEquals(
            NowLayout.DEFAULT.encodeRows(),
            migrated("SHUFFLE,PREVIOUS,PLAY_PAUSE,NEXT,REPEAT|FAVORITE,LAST_CHANNEL,STOP,INFO,LYRICS,TV_OFF|VOLUME"),
        )
    }

    @Test
    fun theChannelListStaysTheFirstView() {
        // 8 -> 9: nothing to change; without the new keys live TV opens with the channel list.
        val p = MemoryPrefs("settings_version" to 8, "tap" to "PLAY_NOW")
        migrate(p)
        assertEquals(mapOf("settings_version" to UI_SETTINGS_VERSION, "tap" to "PLAY_NOW"), p.map)
        assertEquals(TvView.CHANNELS, UiPrefs().tvView)
        assertFalse(UiPrefs().guideNarrow)
    }

    @Test
    fun thePhotosAreExplainedOnce() {
        // 9 -> 10: nothing to change; without the new key the Photos tab explains itself.
        val p = MemoryPrefs("settings_version" to 9, "tap" to "PLAY_NOW")
        migrate(p)
        assertEquals(mapOf("settings_version" to UI_SETTINGS_VERSION, "tap" to "PLAY_NOW"), p.map)
        assertFalse(UiPrefs().photosExplained)
        assertTrue(UiPrefs().askWhose)
    }

    @Test
    fun layoutsStartAsTiles() {
        // 4 -> 5: nothing to change; the new keys are absent, so the views stay tiles.
        val p = MemoryPrefs("settings_version" to 4, "tap" to "PLAY_NOW")
        migrate(p)
        assertEquals(mapOf("settings_version" to UI_SETTINGS_VERSION, "tap" to "PLAY_NOW"), p.map)
        assertEquals(LibraryLayout.TILES, UiPrefs().albumLayout)
        assertEquals(LibraryLayout.TILES, UiPrefs().videoLayout)
        // A list chosen later is kept by a migration that runs again.
        p.map["album_layout"] = "LIST"
        migrate(p)
        assertEquals("LIST", p.map["album_layout"])
    }

    @Test
    fun appearanceStartsAsBefore() {
        // 5 -> 6: nothing to change; without the new keys the app looks as until then.
        val p = MemoryPrefs("settings_version" to 5, "tap" to "PLAY_NOW", "album_layout" to "LIST")
        migrate(p)
        assertEquals(mapOf("settings_version" to UI_SETTINGS_VERSION, "tap" to "PLAY_NOW", "album_layout" to "LIST"), p.map)
        assertEquals(10, UI_SETTINGS_VERSION)
        val d = UiPrefs()
        assertEquals(ThemeMode.SYSTEM, d.themeMode)
        assertEquals(Palette.DYNAMIC, d.palette)
        assertFalse(d.pureBlack)
        assertEquals(Animations.NORMAL, d.animations)
        // Chosen later, kept by a migration that runs again.
        p.map["animations"] = "OFF"
        p.map["palette"] = "GREEN"
        migrate(p)
        assertEquals("OFF", p.map["animations"])
        assertEquals("GREEN", p.map["palette"])
    }

    @Test
    fun rowsAreStoredAndRead() {
        val rows = listOf(listOf(NowButton.PLAY_PAUSE, NowButton.STOP), emptyList(), listOf(NowButton.VOLUME))
        val stored = NowLayout(rows, true).encodeRows()
        assertEquals("PLAY_PAUSE,STOP||VOLUME", stored)
        assertEquals(rows, NowLayout.decodeRows(stored))
        // Repeated and unknown buttons are left out; nothing at all: the default.
        assertEquals(listOf(listOf(NowButton.STOP), listOf(NowButton.NEXT)), NowLayout.decodeRows("STOP,X|NEXT,STOP"))
        assertEquals(null, NowLayout.decodeRows(""))
    }

    @Test
    fun rowsAreEdited() {
        val rows = NowLayout.DEFAULT.rows
        // One list for dragging, and back.
        val entries = NowRows.entries(rows)
        assertEquals("|1", entries[5])
        assertEquals(rows, NowRows.rows(entries))
        // Dragging STOP above the first break: into the first row.
        val dragged = entries.toMutableList().apply { add(5, removeAt(entries.indexOf("STOP"))) }
        assertEquals(NowButton.STOP, NowRows.rows(dragged)[0].last())
        // Move to a row, to a new row; remove a row; hide and show.
        assertEquals(listOf(NowButton.VOLUME, NowButton.SHUFFLE), NowRows.moveTo(rows, NowButton.SHUFFLE, 2)[2])
        assertEquals(listOf(NowButton.INFO), NowRows.moveTo(rows, NowButton.INFO, 3)[3])
        val merged = NowRows.removeRow(rows, 2)
        assertEquals(2, merged.size)
        assertEquals(NowButton.VOLUME, merged[1].last())
        assertEquals(rows, NowRows.removeRow(rows, 0))
        val hidden = NowRows.hide(rows, NowButton.LYRICS)
        assertEquals(-1, NowRows.rowOf(hidden, NowButton.LYRICS))
        assertEquals(2, NowRows.rowOf(NowRows.show(hidden, NowButton.LYRICS), NowButton.LYRICS))
    }
}
