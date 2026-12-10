package io.github.hofheinz.prmp.ui.components

import android.view.KeyEvent
import io.github.hofheinz.prmp.api.PlayerVolume
import io.github.hofheinz.prmp.api.VolumeInfo
import io.github.hofheinz.prmp.data.UI_SETTINGS_VERSION
import io.github.hofheinz.prmp.data.UiPrefs
import io.github.hofheinz.prmp.data.VolumeKeys
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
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
        // The output device: the player's configured control, as the buttons on "Now playing".
        assertNull(VolumeKeys.OUTPUT.target)
        assertNull(VolumeKeys.DEVICE.target)
    }

    @Test
    fun defaultsToTheOutputDevice() {
        assertEquals(VolumeKeys.OUTPUT, UiPrefs().volumeKeys)
        assertEquals(true, UiPrefs().volumeKeysOutside)
        // Since settings format 4 (0.6.15).
        assertTrue(UI_SETTINGS_VERSION >= 4)
    }

    @Test
    fun whereTheKeysGo() {
        val cec = VolumeInfo("cec", player = PlayerVolume(80))
        val soft = VolumeInfo("software", level = 40, muted = true, player = PlayerVolume(40, true))
        val none = VolumeInfo("none", player = PlayerVolume(100))
        assertTrue(VolumeKeys.OUTPUT.active(cec))
        assertTrue(VolumeKeys.OUTPUT.active(soft))
        assertFalse(VolumeKeys.OUTPUT.active(none))
        assertTrue(VolumeKeys.OUTPUT.active(null))
        assertFalse(VolumeKeys.DEVICE.active(cec))
        assertTrue(VolumeKeys.PLAYER.active(none))
        // The TV's level is not known; a software volume's is.
        assertNull(VolumeKeys.OUTPUT.level(cec))
        assertEquals(PlayerVolume(40, true), VolumeKeys.OUTPUT.level(soft))
        assertEquals(PlayerVolume(80), VolumeKeys.PLAYER.level(cec))
    }
}
