package io.github.hofheinz.prmp.ui.photos

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Pause
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Shuffle
import androidx.compose.material.icons.filled.SkipNext
import androidx.compose.material.icons.filled.SkipPrevious
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconToggleButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.Overlay
import io.github.hofheinz.prmp.api.SlideshowSettings
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.components.ChoiceSetting
import io.github.hofheinz.prmp.ui.components.LoadBox
import io.github.hofheinz.prmp.ui.components.SectionTitle
import io.github.hofheinz.prmp.ui.components.SettingRow
import io.github.hofheinz.prmp.ui.components.SwitchSetting
import io.github.hofheinz.prmp.ui.components.TransportButton
import io.github.hofheinz.prmp.ui.components.TransportSizes
import io.github.hofheinz.prmp.ui.plural

/** The slideshow on the TV: the photo there now, and what can be done with it. */
@Composable
fun SlideshowBar(show: Overlay, modifier: Modifier = Modifier) {
    val repo = LocalContext.current.app.repository
    Surface(modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 4.dp), shape = MaterialTheme.shapes.medium, tonalElevation = 3.dp) {
        Column(Modifier.padding(start = 12.dp, end = 4.dp, top = 8.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                PhotoImage(show.photo, 240, Modifier.size(56.dp).clip(RoundedCornerShape(6.dp)))
                Column(Modifier.weight(1f)) {
                    Text(slideshowTitle(show), style = MaterialTheme.typography.titleSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(
                        listOfNotNull(position(show), show.photo?.title).joinToString(" · "),
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                IconButton(onClick = { repo.command { closeOverlay() } }) { Icon(Icons.Filled.Close, stringResource(R.string.slideshow_close)) }
            }
            SlideshowButtons(show, TransportSizes.Compact.scaled(0.75f), Modifier.align(Alignment.CenterHorizontally))
        }
    }
}

/** What the slideshow shows: its album or folder; all photos have no name. */
@Composable
private fun slideshowTitle(show: Overlay): String = show.title.ifEmpty { stringResource(R.string.photos_library) }

/** "12 / 48". */
@Composable
private fun position(show: Overlay): String = stringResource(R.string.photos_position, show.index + 1, show.count)

@Composable
private fun SlideshowButtons(show: Overlay, z: TransportSizes, modifier: Modifier = Modifier) {
    val repo = LocalContext.current.app.repository
    Row(modifier, horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
        IconToggleButton(show.shuffle, onCheckedChange = { on -> repo.command { changeSlideshow(shuffle = on) } }) {
            Icon(Icons.Filled.Shuffle, stringResource(R.string.action_shuffle), Modifier.size(z.otherIcon))
        }
        TransportButton(Icons.Filled.SkipPrevious, stringResource(R.string.action_previous), z.skip, z.skipIcon, { repo.command { changeSlideshow(step = -1) } })
        TransportButton(
            if (show.paused) Icons.Filled.PlayArrow else Icons.Filled.Pause,
            stringResource(if (show.paused) R.string.slideshow_continue else R.string.action_pause),
            z.play,
            z.playIcon,
            { repo.command { changeSlideshow(paused = !show.paused) } },
        )
        TransportButton(Icons.Filled.SkipNext, stringResource(R.string.action_next), z.skip, z.skipIcon, { repo.command { changeSlideshow(step = 1) } })
    }
}

/** The slideshow in place of what plays, while nothing else does. */
@Composable
fun SlideshowNow(show: Overlay) {
    val repo = LocalContext.current.app.repository
    Column(
        Modifier.fillMaxSize().padding(start = 24.dp, end = 24.dp, bottom = 24.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(12.dp, Alignment.CenterVertically),
    ) {
        PhotoImage(show.photo, 1080, Modifier.weight(1f, fill = false).widthIn(max = 720.dp).fillMaxSize().clip(RoundedCornerShape(12.dp)), fill = false)
        Text(slideshowTitle(show), style = MaterialTheme.typography.titleLarge, textAlign = TextAlign.Center, maxLines = 2, overflow = TextOverflow.Ellipsis)
        Text(
            listOfNotNull(position(show), show.photo?.title).joinToString(" · "),
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            textAlign = TextAlign.Center,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
        )
        Row(verticalAlignment = Alignment.CenterVertically) {
            SlideshowButtons(show, TransportSizes.Compact)
            IconButton(onClick = { repo.command { closeOverlay() } }) { Icon(Icons.Filled.Close, stringResource(R.string.slideshow_close)) }
        }
    }
}

/** How the slideshow goes; the same for every device. */
@Composable
fun SlideshowSettingsScreen(onBack: () -> Unit) {
    val repo = LocalContext.current.app.repository
    val state by repo.photos.state.collectAsStateWithLifecycle()
    LaunchedEffect(Unit) { repo.photos.load() }
    Column(Modifier.fillMaxSize()) {
        AppBar(stringResource(R.string.photos_settings), onBack, help = "photos")
        LoadBox(state, repo.photos::retry) { i ->
            Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState())) {
                SlideshowOptions(i.settings)
                SectionTitle(stringResource(R.string.photos_library), line = true)
                SettingRow(plural(R.plurals.count_photos, i.photos), plural(R.plurals.photos_loose_count, i.loose))
                if (i.unreadable.isNotEmpty()) {
                    SettingRow(stringResource(R.string.photos_unreadable), i.unreadable.take(LISTED).joinToString("\n") { "${it.file}: ${it.why}" } + more(i.unreadable.size))
                }
                if (i.unreadableAlbums.isNotEmpty()) {
                    SettingRow(stringResource(R.string.photos_unreadable_albums), i.unreadableAlbums.take(LISTED).joinToString("\n") { "${it.id}: ${it.why}" } + more(i.unreadableAlbums.size))
                }
            }
        }
    }
}

/** How many files that cannot be read are named. */
private const val LISTED = 10

private fun more(n: Int) = if (n > LISTED) "\n… (${n - LISTED})" else ""

private val SECONDS = listOf(3, 5, 8, 10, 15, 20, 30, 60, 120, 300)

@Composable
private fun SlideshowOptions(s: SlideshowSettings) {
    val repo = LocalContext.current.app.repository
    fun set(seconds: Int? = null, fade: Boolean? = null, captions: Boolean? = null, shuffle: Boolean? = null, order: String? = null) =
        repo.command { setPhotos(seconds, fade, captions, shuffle, order).also { repo.photos.show(it) } }
    ChoiceSetting(
        stringResource(R.string.slideshow_seconds),
        (SECONDS + s.seconds).distinct().sorted(),
        s.seconds,
        { if (it % 60 == 0) plural(R.plurals.duration_minutes, it / 60) else plural(R.plurals.duration_seconds, it) },
    ) { set(seconds = it) }
    SwitchSetting(R.string.slideshow_fade, s.fade) { set(fade = it) }
    SwitchSetting(R.string.slideshow_captions, s.captions, R.string.slideshow_captions_text) { set(captions = it) }
    SwitchSetting(R.string.slideshow_shuffle, s.shuffle, R.string.slideshow_shuffle_text) { set(shuffle = it) }
    ChoiceSetting(
        R.string.slideshow_order,
        listOf("taken", "name", "modified"),
        s.order,
        {
            when (it) {
                "name" -> R.string.slideshow_order_name
                "modified" -> R.string.slideshow_order_modified
                else -> R.string.slideshow_order_taken
            }
        },
        R.string.slideshow_order_text,
    ) { set(order = it) }
}
