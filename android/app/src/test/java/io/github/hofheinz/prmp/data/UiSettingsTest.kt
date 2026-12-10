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
}
