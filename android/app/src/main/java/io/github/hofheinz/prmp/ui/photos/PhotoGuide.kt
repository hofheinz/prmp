package io.github.hofheinz.prmp.ui.photos

import android.app.Application
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.ArrowDownward
import androidx.compose.material.icons.filled.Computer
import androidx.compose.material.icons.filled.Dns
import androidx.compose.material.icons.filled.PhoneAndroid
import androidx.compose.material.icons.filled.SdCard
import androidx.compose.material.icons.filled.Tv
import androidx.compose.material3.Card
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedCard
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.Part
import io.github.hofheinz.prmp.api.PhotoLibrary
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.Loader
import io.github.hofheinz.prmp.data.has
import io.github.hofheinz.prmp.ui.LocalNavigator
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.components.ContentColumn
import io.github.hofheinz.prmp.ui.components.Hint
import io.github.hofheinz.prmp.ui.components.LoadBox
import io.github.hofheinz.prmp.ui.components.SectionTitle
import io.github.hofheinz.prmp.ui.components.SettingRow
import io.github.hofheinz.prmp.ui.dateTime
import io.github.hofheinz.prmp.ui.plural

/** The copies of photo libraries on the player, loaded again when one changes. */
class PhotoLibrariesViewModel(application: Application) : AndroidViewModel(application) {
    private val repo = application.app.repository
    val libraries = Loader(repo, viewModelScope) { photoLibraries() }

    init {
        libraries.load()
        repo.whenPhotosChange(viewModelScope, { it.what != "settings" }) { libraries.load() }
    }
}

/** The words that lead to [PhotoGuideScreen], at the top of the albums; [onRead]: they need not be shown again. */
@Composable
internal fun GuideCard(onRead: () -> Unit) {
    val nav = LocalNavigator.current
    Card(Modifier.fillMaxWidth().padding(vertical = 8.dp)) {
        Column(Modifier.padding(start = 16.dp, end = 8.dp, top = 12.dp, bottom = 4.dp)) {
            Text(stringResource(R.string.photo_guide), style = MaterialTheme.typography.titleMedium)
            Text(stringResource(R.string.photo_guide_card), Modifier.padding(top = 4.dp, end = 8.dp))
            FlowRow {
                fun open(route: PhotoRoute) {
                    onRead()
                    nav.photos(route)
                }
                TextButton(onClick = { open(PhotoGuideRoute) }) { Text(stringResource(R.string.photo_guide_show)) }
                TextButton(onClick = { open(PhotoTutorialsRoute) }) { Text(stringResource(R.string.tutorials)) }
                TextButton(onClick = onRead) { Text(stringResource(R.string.photo_guide_read)) }
            }
        }
    }
}

/** How photos get here: everyone's computer has their library, the player the copies. */
@Composable
fun PhotoGuideScreen(onBack: () -> Unit) {
    val vm: PhotoLibrariesViewModel = viewModel()
    val repo = LocalContext.current.app.repository
    val nav = LocalNavigator.current
    val snap by repo.status.collectAsStateWithLifecycle()
    Column(Modifier.fillMaxSize()) {
        AppBar(stringResource(R.string.photo_guide), onBack, help = "photo-libraries")
        ContentColumn(Modifier.verticalScroll(rememberScrollState())) {
            Way()
            OutlinedButton(onClick = { nav.photos(PhotoTutorialsRoute) }, modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp)) {
                Text(stringResource(R.string.tutorials))
            }
            SectionTitle(stringResource(R.string.photo_guide_here), line = true)
            Point(stringResource(R.string.photo_guide_theirs))
            Point(stringResource(R.string.photo_guide_everyone))
            SectionTitle(stringResource(R.string.photo_guide_phone), line = true)
            Point(stringResource(R.string.photo_guide_phone_text))
            FlowRow(Modifier.padding(horizontal = 16.dp, vertical = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                if (snap.has(Part.PHOTO_UPLOADS)) OutlinedButton(onClick = { nav.photos(PhotoUploadRoute) }) { Text(stringResource(R.string.upload_title)) }
                OutlinedButton(onClick = nav::sendToComputer) { Text(stringResource(R.string.send_title)) }
            }
            SectionTitle(stringResource(R.string.photo_guide_begin), line = true)
            listOf(R.string.photo_guide_begin_1, R.string.photo_guide_begin_2, R.string.photo_guide_begin_3).forEachIndexed { i, text ->
                Point(stringResource(text), "${i + 1}.")
            }
            SectionTitle(stringResource(R.string.photo_libraries), line = true)
            Libraries(vm)
        }
    }
}

/** The way of the photos as boxes with arrows between them. */
@Composable
private fun Way() {
    Column(Modifier.fillMaxWidth().padding(16.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Column(Modifier.weight(1f), horizontalAlignment = Alignment.CenterHorizontally) {
                Place(Icons.Filled.SdCard, R.string.photo_way_card, R.string.photo_way_card_text)
                Arrow(R.string.photo_way_copy)
            }
            Column(Modifier.weight(1f), horizontalAlignment = Alignment.CenterHorizontally) {
                Place(Icons.Filled.PhoneAndroid, R.string.photo_way_phone, R.string.photo_way_phone_text)
                Arrow(R.string.photo_way_send)
            }
        }
        Place(Icons.Filled.Computer, R.string.photo_way_computer, R.string.photo_way_computer_text, main = true)
        Arrow(R.string.photo_way_by_itself)
        Place(Icons.Filled.Dns, R.string.photo_way_player, R.string.photo_way_player_text)
        Arrow(R.string.photo_way_always)
        // Side by side, one as high as the other.
        Row(Modifier.height(IntrinsicSize.Min), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Place(Icons.Filled.Tv, R.string.photo_way_tv, R.string.photo_way_tv_text, modifier = Modifier.weight(1f).fillMaxHeight())
            Place(Icons.Filled.PhoneAndroid, R.string.photo_way_app, R.string.photo_way_app_text, modifier = Modifier.weight(1f).fillMaxHeight())
        }
    }
}

/** A place where photos are; [main]: the one they are kept and arranged at. */
@Composable
private fun Place(icon: ImageVector, name: Int, text: Int, modifier: Modifier = Modifier, main: Boolean = false) {
    val inside: @Composable () -> Unit = {
        Row(Modifier.padding(12.dp), horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
            Icon(icon, null, Modifier.size(32.dp), tint = MaterialTheme.colorScheme.primary)
            Column {
                Text(stringResource(name), style = MaterialTheme.typography.titleSmall)
                Text(stringResource(text), style = MaterialTheme.typography.bodyMedium)
            }
        }
    }
    if (main) {
        Card(modifier.fillMaxWidth(), border = BorderStroke(2.dp, MaterialTheme.colorScheme.primary)) { inside() }
    } else {
        OutlinedCard(modifier.fillMaxWidth()) { inside() }
    }
}

@Composable
private fun Arrow(text: Int) {
    Row(Modifier.padding(vertical = 6.dp), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
        Icon(Icons.Filled.ArrowDownward, null, tint = MaterialTheme.colorScheme.primary)
        Text(stringResource(text), style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

/** One point of the explanation, after a [mark]. */
@Composable
internal fun Point(text: String, mark: String = "•") {
    Row(Modifier.padding(horizontal = 16.dp, vertical = 4.dp)) {
        Text(mark, Modifier.size(width = 20.dp, height = 24.dp), textAlign = TextAlign.Start)
        Text(text)
    }
}

/** Whose libraries the player has copies of, and how complete they are. */
@Composable
private fun Libraries(vm: PhotoLibrariesViewModel) {
    val state by vm.libraries.state.collectAsStateWithLifecycle()
    LoadBox(state, vm.libraries::retry) { all ->
        Column {
            if (all.isEmpty()) Hint(stringResource(R.string.photo_libraries_none))
            for (l in all) SettingRow(l.name, l.about())
        }
    }
}

/** "1234 photos, 5 albums", and from which computer and when. */
@Composable
private fun PhotoLibrary.about(): String = listOf(
    listOf(plural(R.plurals.count_photos, photos), plural(R.plurals.count_albums, albums)).joinToString(", "),
    if (complete > 0) stringResource(R.string.photo_library_complete, device, dateTime(complete)) else stringResource(R.string.photo_library_begun, device),
).joinToString("\n")
