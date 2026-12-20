package io.github.hofheinz.prmp.data

import android.content.SharedPreferences

/** SharedPreferences in memory, for tests of migrations. */
internal class MemoryPrefs(vararg init: Pair<String, Any>) : SharedPreferences {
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
        override fun clear() = apply { gone += map.keys }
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
