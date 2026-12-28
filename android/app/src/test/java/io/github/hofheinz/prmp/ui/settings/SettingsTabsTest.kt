package io.github.hofheinz.prmp.ui.settings

import io.github.hofheinz.prmp.api.Part
import org.junit.Assert.assertEquals
import org.junit.Test

/** Which tabs the Settings have. */
class SettingsTabsTest {
    @Test
    fun aPlayerWithoutTvPartsHasNoTabForThem() {
        val all = SettingsTab.entries
        // Not known yet: the tab is there, and says so.
        assertEquals(all, settingsTabs(null))
        assertEquals(all - SettingsTab.TV, settingsTabs(emptySet()))
        assertEquals(all - SettingsTab.TV, settingsTabs(setOf(Part.MUSIC, Part.RADIO, Part.LIGHTS)))
        for (p in listOf(Part.VIDEO_OUTPUT, Part.KEYS, Part.INFO_PAGES, Part.PHOTOS)) assertEquals(p.name, all, settingsTabs(setOf(Part.MUSIC, p)))
    }
}
