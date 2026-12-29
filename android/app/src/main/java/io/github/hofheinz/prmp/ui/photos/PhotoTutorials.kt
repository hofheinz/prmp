package io.github.hofheinz.prmp.ui.photos

import androidx.activity.compose.BackHandler
import androidx.annotation.StringRes
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.CheckCircle
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Computer
import androidx.compose.material.icons.filled.PhoneAndroid
import androidx.compose.material.icons.filled.PhotoAlbum
import androidx.compose.material.icons.filled.QrCode2
import androidx.compose.material.icons.filled.School
import androidx.compose.material.icons.filled.SdCard
import androidx.compose.material.icons.filled.Tv
import androidx.compose.material3.Button
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.Part
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.UiPrefs
import io.github.hofheinz.prmp.data.has
import io.github.hofheinz.prmp.ui.LocalNavigator
import io.github.hofheinz.prmp.ui.Navigator
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.components.ContentColumn
import io.github.hofheinz.prmp.ui.components.Hint

/** The screens a step of a tutorial leads to, by their [title]. */
internal enum class TutorialPlace(@param:StringRes val title: Int, val open: Navigator.() -> Unit) {
    ALBUMS(R.string.photos_albums, { photosTab(PhotosTab.ALBUMS) }),
    FOLDERS(R.string.photos_folders, { photosTab(PhotosTab.FOLDERS) }),
    GUIDE(R.string.photo_guide, { photos(PhotoGuideRoute) }),
    UPLOAD(R.string.upload_title, { photos(PhotoUploadRoute) }),
    SEND(R.string.send_title, { sendToComputer() }),
    SLIDESHOW(R.string.photos_settings, { photos(SlideshowSettingsRoute) }),
}

/** One step: what to do, and the screen for that ([place]). */
internal class TutorialStep(@param:StringRes val title: Int, @param:StringRes val text: Int, val place: TutorialPlace? = null)

/**
 * The tutorials: one thing each, step by step. [key] is stored: never change
 * one. [needs]: the part of the player it is about.
 */
internal enum class PhotoTutorial(
    val key: String,
    val icon: ImageVector,
    @param:StringRes val title: Int,
    @param:StringRes val about: Int,
    val needs: Part?,
    vararg val steps: TutorialStep,
) {
    LIBRARY(
        "library", Icons.Filled.Computer, R.string.tut_library, R.string.tut_library_about, Part.PHOTO_LIBRARIES,
        TutorialStep(R.string.tut_library_1, R.string.tut_library_1_text),
        TutorialStep(R.string.tut_library_2, R.string.tut_library_2_text),
        TutorialStep(R.string.tut_library_3, R.string.tut_library_3_text),
        TutorialStep(R.string.tut_library_4, R.string.tut_library_4_text, TutorialPlace.GUIDE),
        TutorialStep(R.string.tut_library_5, R.string.tut_library_5_text, TutorialPlace.FOLDERS),
    ),
    HOME(
        "home", Icons.Filled.PhoneAndroid, R.string.tut_home, R.string.tut_home_about, Part.PHOTO_UPLOADS,
        TutorialStep(R.string.tut_home_1, R.string.tut_home_1_text),
        TutorialStep(R.string.tut_home_2, R.string.tut_home_2_text, TutorialPlace.UPLOAD),
        TutorialStep(R.string.tut_home_3, R.string.tut_home_3_text, TutorialPlace.UPLOAD),
        TutorialStep(R.string.tut_home_4, R.string.tut_home_4_text, TutorialPlace.UPLOAD),
        TutorialStep(R.string.tut_home_5, R.string.tut_home_5_text),
    ),
    TRIP(
        "trip", Icons.Filled.QrCode2, R.string.tut_trip, R.string.tut_trip_about, null,
        TutorialStep(R.string.tut_trip_1, R.string.tut_trip_1_text),
        TutorialStep(R.string.tut_trip_2, R.string.tut_trip_2_text),
        TutorialStep(R.string.tut_trip_3, R.string.tut_trip_3_text, TutorialPlace.SEND),
        TutorialStep(R.string.tut_trip_4, R.string.tut_trip_4_text),
        TutorialStep(R.string.tut_trip_5, R.string.tut_trip_5_text),
    ),
    CAMERA(
        "camera", Icons.Filled.SdCard, R.string.tut_camera, R.string.tut_camera_about, Part.PHOTO_LIBRARIES,
        TutorialStep(R.string.tut_camera_1, R.string.tut_camera_1_text),
        TutorialStep(R.string.tut_camera_2, R.string.tut_camera_2_text),
        TutorialStep(R.string.tut_camera_3, R.string.tut_camera_3_text),
        TutorialStep(R.string.tut_camera_4, R.string.tut_camera_4_text, TutorialPlace.FOLDERS),
    ),
    ALBUM(
        "album", Icons.Filled.PhotoAlbum, R.string.tut_album, R.string.tut_album_about, null,
        TutorialStep(R.string.tut_album_1, R.string.tut_album_1_text),
        TutorialStep(R.string.tut_album_2, R.string.tut_album_2_text, TutorialPlace.ALBUMS),
        TutorialStep(R.string.tut_album_3, R.string.tut_album_3_text),
        TutorialStep(R.string.tut_album_4, R.string.tut_album_4_text),
        TutorialStep(R.string.tut_album_5, R.string.tut_album_5_text),
    ),
    SHOW(
        "show", Icons.Filled.Tv, R.string.tut_show, R.string.tut_show_about, null,
        TutorialStep(R.string.tut_show_1, R.string.tut_show_1_text, TutorialPlace.ALBUMS),
        TutorialStep(R.string.tut_show_2, R.string.tut_show_2_text),
        TutorialStep(R.string.tut_show_3, R.string.tut_show_3_text),
        TutorialStep(R.string.tut_show_4, R.string.tut_show_4_text, TutorialPlace.SLIDESHOW),
    ),
    ;

    companion object {
        /** The one being done, and its step (from 0); null: none. */
        fun running(p: UiPrefs): Pair<PhotoTutorial, Int>? =
            entries.firstOrNull { it.key == p.tutorial }?.let { it to p.tutorialStep.coerceIn(it.steps.indices) }
    }
}

/** All tutorials, or the step of the one being done. */
@Composable
fun PhotoTutorialsScreen(onBack: () -> Unit) {
    val ui = LocalContext.current.app.settings
    val prefs by ui.state.collectAsStateWithLifecycle()
    val running = PhotoTutorial.running(prefs)
    if (running == null) {
        TutorialList(prefs.tutorialsDone, onBack) { t -> ui.update { it.copy(tutorial = t.key, tutorialStep = 0) } }
    } else {
        val (t, step) = running
        TutorialPage(
            t,
            step,
            onStep = { n -> ui.update { it.copy(tutorialStep = n) } },
            onEnd = { done ->
                ui.update { it.copy(tutorial = null, tutorialStep = 0, tutorialsDone = if (done) it.tutorialsDone + t.key else it.tutorialsDone) }
            },
        )
    }
}

@Composable
private fun TutorialList(done: Set<String>, onBack: () -> Unit, onOpen: (PhotoTutorial) -> Unit) {
    val snap by LocalContext.current.app.repository.status.collectAsStateWithLifecycle()
    Column(Modifier.fillMaxSize()) {
        AppBar(stringResource(R.string.tutorials), onBack, help = "photo-libraries")
        ContentColumn(Modifier.verticalScroll(rememberScrollState())) {
            Hint(stringResource(R.string.tutorials_text), Modifier.padding(vertical = 8.dp))
            for (t in PhotoTutorial.entries) {
                if (t.needs != null && !snap.has(t.needs)) continue
                ListItem(
                    headlineContent = { Text(stringResource(t.title)) },
                    supportingContent = { Text(stringResource(t.about)) },
                    leadingContent = { Icon(t.icon, null, tint = MaterialTheme.colorScheme.primary) },
                    trailingContent = if (t.key in done) {
                        { Icon(Icons.Filled.CheckCircle, stringResource(R.string.tutorial_done), tint = MaterialTheme.colorScheme.primary) }
                    } else {
                        null
                    },
                    modifier = Modifier.clickable { onOpen(t) },
                )
            }
        }
    }
}

/** One step of [t], with the way on and back; [onEnd]: with it finished or not. */
@Composable
private fun TutorialPage(t: PhotoTutorial, step: Int, onStep: (Int) -> Unit, onEnd: (done: Boolean) -> Unit) {
    val nav = LocalNavigator.current
    val s = t.steps[step]
    val back = { onEnd(false) }
    BackHandler(onBack = back)
    Column(Modifier.fillMaxSize()) {
        AppBar(stringResource(t.title), back)
        ContentColumn {
            Column(
                Modifier.weight(1f).fillMaxWidth().verticalScroll(rememberScrollState()).padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                LinearProgressIndicator({ (step + 1f) / t.steps.size }, Modifier.fillMaxWidth())
                Text(stepText(t, step), style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.onSurfaceVariant)
                Text(stringResource(s.title), Modifier.semantics { heading() }, style = MaterialTheme.typography.headlineSmall)
                Text(stringResource(s.text), style = MaterialTheme.typography.bodyLarge)
                s.place?.let { place ->
                    FilledTonalButton(onClick = { place.open(nav) }) { Text(stringResource(R.string.tutorial_open, stringResource(place.title))) }
                }
            }
            Row(Modifier.fillMaxWidth().padding(16.dp)) {
                if (step > 0) OutlinedButton(onClick = { onStep(step - 1) }) { Text(stringResource(R.string.action_back)) }
                Spacer(Modifier.weight(1f))
                if (step + 1 < t.steps.size) {
                    Button(onClick = { onStep(step + 1) }) { Text(stringResource(R.string.action_next)) }
                } else {
                    Button(onClick = { onEnd(true) }) { Text(stringResource(R.string.action_done)) }
                }
            }
        }
    }
}

@Composable
private fun stepText(t: PhotoTutorial, step: Int): String = stringResource(R.string.tutorial_step, step + 1, t.steps.size)

/**
 * Below the other screens while a tutorial is being done: which step it is
 * at, and the way back to it ([onOpen]).
 */
@Composable
fun TutorialBar(onOpen: () -> Unit) {
    val ui = LocalContext.current.app.settings
    val prefs by ui.state.collectAsStateWithLifecycle()
    val (t, step) = PhotoTutorial.running(prefs) ?: return
    Surface(color = MaterialTheme.colorScheme.secondaryContainer) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Row(
                Modifier.weight(1f).clickable(onClickLabel = stringResource(R.string.tutorial_back_to), onClick = onOpen).padding(start = 16.dp, top = 8.dp, bottom = 8.dp),
                horizontalArrangement = Arrangement.spacedBy(12.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(Icons.Filled.School, null)
                Column {
                    Text(stringResource(t.steps[step].title), style = MaterialTheme.typography.titleSmall)
                    Text("${stringResource(t.title)} · ${stepText(t, step)}", style = MaterialTheme.typography.bodySmall)
                }
            }
            IconButton(onClick = { ui.update { it.copy(tutorial = null, tutorialStep = 0) } }) {
                Icon(Icons.Filled.Close, stringResource(R.string.tutorial_close))
            }
        }
    }
}
