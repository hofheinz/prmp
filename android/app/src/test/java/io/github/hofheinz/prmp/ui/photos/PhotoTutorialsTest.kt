package io.github.hofheinz.prmp.ui.photos

import io.github.hofheinz.prmp.data.UiPrefs
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class PhotoTutorialsTest {
    /** They are stored: with another key, the app would forget where somebody was. */
    @Test
    fun tutorialsKeepTheirKeys() {
        assertEquals(listOf("library", "home", "trip", "camera", "album", "show"), PhotoTutorial.entries.map { it.key })
    }

    @Test
    fun goesOnWhereItWasLeft() {
        assertNull(PhotoTutorial.running(UiPrefs()))
        assertNull(PhotoTutorial.running(UiPrefs(tutorial = "of a later version")))
        assertEquals(PhotoTutorial.TRIP to 2, PhotoTutorial.running(UiPrefs(tutorial = "trip", tutorialStep = 2)))
        // Another version may have had more steps.
        assertEquals(
            PhotoTutorial.SHOW to PhotoTutorial.SHOW.steps.lastIndex,
            PhotoTutorial.running(UiPrefs(tutorial = "show", tutorialStep = 99)),
        )
    }
}
