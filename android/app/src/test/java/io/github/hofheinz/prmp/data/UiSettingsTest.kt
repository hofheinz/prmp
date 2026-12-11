package io.github.hofheinz.prmp.data

import android.content.SharedPreferences
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Test

/** Settings stored by older app versions are brought up to date. */
class UiSettingsTest {
    /** SharedPreferences in memory. */
    private class Prefs(vararg init: Pair<String, Any>) : SharedPreferences {
        val map = mutableMapOf(*init)

        override fun getAll(): Map<String, *> = map
        override fun getString(key: String, defValue: String?) = map[key] as String? ?: defValue
        override fun getStringSet(key: String, defValues: Set<String>?) = defValues
        override fun getInt(key: String, defValue: Int) = map[key] as Int? ?: defValue
        override fun getLong(key: String, defValue: Long) = map[key] as Long? ?: defValue
        override fun getFloat(key: String, defValue: Float) = map[key] as Float? ?: defValue
        override fun getBoolean(key: String, defValue: Boolean) = map[key] as Boolean? ?: defValue
        override fun contains(key: String) = key in map
        override fun registerOnSharedPreferenceChangeListener(l: SharedPreferences.OnSharedPreferenceChangeListener?) {}
        override fun unregisterOnSharedPreferenceChangeListener(l: SharedPreferences.OnSharedPreferenceChangeListener?) {}

        override fun edit(): SharedPreferences.Editor = object : SharedPreferences.Editor {
            private val put = mutableMapOf<String, Any>()
            private val gone = mutableSetOf<String>()
            override fun putString(key: String, value: String?) = apply { if (value == null) gone += key else put[key] = value }
            override fun putStringSet(key: String, values: Set<String>?) = this
            override fun putInt(key: String, value: Int) = apply { put[key] = value }
            override fun putLong(key: String, value: Long) = apply { put[key] = value }
            override fun putFloat(key: String, value: Float) = apply { put[key] = value }
            override fun putBoolean(key: String, value: Boolean) = apply { put[key] = value }
            override fun remove(key: String) = apply { gone += key }
            override fun clear() = this
            override fun commit(): Boolean {
                map -= gone
                map += put
                return true
            }
            override fun apply() {
                commit()
            }
        }
    }

    @Test
    fun guideSwitchedOnIsHandedOver() {
        val p = Prefs("settings_version" to 2, "tv_guide" to true, "tv_guide_url" to "https://example.org/epg.xml.gz", "tap" to "PLAY_NOW")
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
        val p = Prefs("tv_guide" to false, "tv_guide_url" to "https://example.org/epg.xml.gz")
        migrate(p)
        assertEquals(mapOf("settings_version" to UI_SETTINGS_VERSION), p.map)
        // Switched on without an address of its own: the default one.
        val q = Prefs("settings_version" to 2, "tv_guide" to true)
        migrate(q)
        assertEquals(DEFAULT_GUIDE_URL, q.map["tv_guide_handover"])
    }

    @Test
    fun volumeKeysGoToTheOutputDevice() {
        for (old in listOf("PLAYER", "TV")) {
            val p = Prefs("settings_version" to 3, "volume_keys" to old)
            migrate(p)
            assertEquals(mapOf("settings_version" to UI_SETTINGS_VERSION), p.map)
        }
        // Keys left to this device stay so.
        val q = Prefs("settings_version" to 3, "volume_keys" to "DEVICE")
        migrate(q)
        assertEquals("DEVICE", q.map["volume_keys"])
    }

    @Test
    fun nowButtonsBecomeRows() {
        // The old default: the new default's rows.
        val old = Prefs("settings_version" to 3, "now_buttons" to "SHUFFLE,PREVIOUS,PLAY_PAUSE,NEXT,REPEAT,FAVORITE,STOP,INFO,LYRICS,VOLUME")
        migrate(old)
        assertEquals(NowLayout.DEFAULT.encodeRows(), old.map["now_rows"])
        assertFalse("now_buttons" in old.map)
        // Others wrap about as on a phone; unknown names are dropped.
        val own = Prefs("settings_version" to 3, "now_buttons" to "PREVIOUS,PLAY_PAUSE,NEXT,GONE,VOLUME,STOP")
        migrate(own)
        assertEquals("PREVIOUS,PLAY_PAUSE,NEXT|VOLUME,STOP", own.map["now_rows"])
    }

    @Test
    fun layoutsStartAsTiles() {
        // 4 -> 5: nothing to change; the new keys are absent, so the views stay tiles.
        val p = Prefs("settings_version" to 4, "tap" to "PLAY_NOW", "now_rows" to "PLAY_PAUSE")
        migrate(p)
        assertEquals(mapOf("settings_version" to UI_SETTINGS_VERSION, "tap" to "PLAY_NOW", "now_rows" to "PLAY_PAUSE"), p.map)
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
        val p = Prefs("settings_version" to 5, "tap" to "PLAY_NOW", "album_layout" to "LIST")
        migrate(p)
        assertEquals(mapOf("settings_version" to UI_SETTINGS_VERSION, "tap" to "PLAY_NOW", "album_layout" to "LIST"), p.map)
        assertEquals(6, UI_SETTINGS_VERSION)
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
