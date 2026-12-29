package io.github.hofheinz.prmp.ui.photos

import android.content.Intent
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Share
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.DialogProperties
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.repeatOnLifecycle
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.Photo
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.PhotoTarget
import kotlinx.coroutines.delay

/** What the main scaffold has for photos on their way out of the app: Android's share sheet, and how far they are if it takes a while. */
@Composable
fun PhotosOut() {
    val ctx = LocalContext.current
    val export = ctx.app.photoExport
    val life = LocalLifecycleOwner.current.lifecycle
    LaunchedEffect(export, life) {
        life.repeatOnLifecycle(Lifecycle.State.STARTED) {
            export.ready.collect { ctx.startActivity(Intent.createChooser(it, null)) }
        }
    }
    val state by export.state.collectAsStateWithLifecycle()
    val s = state ?: return
    // One photo is mostly there before a dialog could be read.
    var slow by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) {
        delay(500)
        slow = true
    }
    if (!slow) return
    AlertDialog(
        onDismissRequest = export::cancel,
        properties = DialogProperties(dismissOnClickOutside = false),
        title = { Text(stringResource(R.string.photos_fetching)) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                LinearProgressIndicator({ s.done.toFloat() / s.all }, Modifier.fillMaxWidth())
                if (s.all > 1) Text(stringResource(R.string.settings_fill_progress, s.done, s.all))
            }
        },
        confirmButton = { TextButton(onClick = export::cancel) { Text(stringResource(R.string.action_cancel)) } },
    )
}

/** A top bar's button that shares [photos], as they are shown here, with another app. */
@Composable
internal fun ShareButton(photos: List<Photo>) {
    val export = LocalContext.current.app.photoExport
    IconButton(onClick = { export.start(photos, PhotoTarget.APP) }, enabled = photos.any { !it.missing }) {
        Icon(Icons.Filled.Share, stringResource(R.string.photos_share))
    }
}
