package io.github.hofheinz.prmp.ui.settings

import org.junit.Assert.assertEquals
import org.junit.Test

/** Which tabs the Settings have. */
class SettingsTabsTest {
    @Test
    fun aPlayerWithoutTvPartsHasNoTabForThem() {
        val all = SettingsTab.entries
        // Not known yet: the tab is there, and says so.
        assertEquals(all, settingsTabs(null))
        assertEquals(all - SettingsTab.TV, settingsTabs(emptyList()))
        assertEquals(all - SettingsTab.TV, settingsTabs(listOf("music", "upmix")))
        for (c in listOf("tv", "remote_keys", "info_pages", "subtitle_default")) assertEquals(c, all, settingsTabs(listOf("music", c)))
    }
}
