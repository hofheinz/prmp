package io.github.hofheinz.prmp.ui.components

import android.view.KeyEvent
import io.github.hofheinz.prmp.data.UI_SETTINGS_VERSION
import io.github.hofheinz.prmp.data.UiPrefs
import io.github.hofheinz.prmp.data.VolumeKeys
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class VolumeKeysTest {
    @Test
    fun keysAndTargets() {
        assertEquals("up", volumeCommand(KeyEvent.KEYCODE_VOLUME_UP))
        assertEquals("down", volumeCommand(KeyEvent.KEYCODE_VOLUME_DOWN))
        assertEquals("mute", volumeCommand(KeyEvent.KEYCODE_VOLUME_MUTE))
        assertNull(volumeCommand(KeyEvent.KEYCODE_ENTER))
        assertEquals("player", VolumeKeys.PLAYER.target)
        assertEquals("tv", VolumeKeys.TV.target)
        assertNull(VolumeKeys.DEVICE.target)
    }

    @Test
    fun defaultsToThePlayersVolume() {
        assertEquals(VolumeKeys.PLAYER, UiPrefs().volumeKeys)
        assertEquals(true, UiPrefs().volumeKeysOutside)
        // Since settings format 2 (0.6.13).
        assertTrue(UI_SETTINGS_VERSION >= 2)
    }
}
