package io.github.hofheinz.prmp.ui.settings

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.ApiClient
import io.github.hofheinz.prmp.api.ApiException
import io.github.hofheinz.prmp.api.GuideSource
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.DEFAULT_GUIDE_URL
import io.github.hofheinz.prmp.ui.tv.clock
import kotlinx.coroutines.flow.merge
import kotlinx.coroutines.launch
import java.io.IOException
import java.text.DateFormat
import java.util.Date
import io.github.hofheinz.prmp.ui.plural

/** Intervals offered for automatic updates (hours). */
private val INTERVALS = listOf(3, 6, 12, 24, 48, 168)

/** Of how many channels the pictures are made ready ahead of time (0: of all). */
private val IMAGE_CHANNELS = listOf(10, 20, 30, 50, 75, 100, 0)

private fun dateTime(unixSeconds: Long): String =
    DateFormat.getDateInstance(DateFormat.SHORT).format(Date(unixSeconds * 1000)) + " " + clock(unixSeconds)

/**
 * The section "TV guide": where the player fetches its TV guide (0.6.14), when,
 * and how the last update went. Stored on the player; admin devices change
 * it, the others see it.
 */
@Composable
internal fun TvGuideSettings() {
    val repo = LocalContext.current.app.repository
    val snap by repo.status.collectAsStateWithLifecycle()
    val server by repo.server.collectAsStateWithLifecycle()
    val caps = snap?.status?.server?.capabilities.orEmpty()
    if ("tv" !in caps) return
    val supported = "tv_guide_source" in caps
    val admin = server?.role == "admin"
    var src by remember { mutableStateOf<GuideSource?>(null) }
    var dialog by remember { mutableStateOf<String?>(null) }
    val scope = rememberCoroutineScope()
    if (supported) {
        LaunchedEffect(Unit) {
            suspend fun load() {
                try {
                    repo.api?.guideSource()?.let { src = it }
                } catch (e: IOException) {
                    // Shown again with the next event or visit.
                }
            }
            load()
            merge(repo.tvGuideChanged, repo.tvChanged).collect { load() }
        }
    }
    fun change(block: suspend ApiClient.() -> GuideSource) {
        scope.launch {
            try {
                repo.api?.block()?.let { src = it }
            } catch (e: ApiException) {
                repo.report(e)
            } catch (e: IOException) {
                repo.report(e.message ?: e.toString())
            }
        }
    }

    Section(
        stringResource(R.string.settings_tv_guide),
        stringResource(if (supported) R.string.settings_tv_guide_text else R.string.settings_tv_guide_old_player),
    )
    val s = src ?: return
    if (!s.downloads) {
        ListItem(
            headlineContent = {
                Text(stringResource(R.string.settings_tv_guide_downloads_off), color = MaterialTheme.colorScheme.error)
            },
        )
    }
    ListItem(
        headlineContent = { Text(stringResource(R.string.settings_tv_guide_url)) },
        supportingContent = { Text(s.url ?: stringResource(R.string.settings_tv_guide_url_none)) },
        modifier = Modifier.clickable(enabled = admin) { dialog = "url" },
    )
    if (s.url != null) {
        ListItem(
            headlineContent = { Text(stringResource(R.string.settings_tv_guide_auto)) },
            supportingContent = { Text(stringResource(R.string.settings_tv_guide_auto_text)) },
            trailingContent = {
                Switch(checked = s.auto, enabled = admin, onCheckedChange = { v -> change { setGuideSource(auto = v) } })
            },
            modifier = Modifier.clickable(enabled = admin) { change { setGuideSource(auto = !s.auto) } },
        )
        if (s.auto) {
            ListItem(
                headlineContent = { Text(stringResource(R.string.settings_tv_guide_interval)) },
                supportingContent = { Text(plural(R.plurals.settings_tv_guide_every, s.everyHours)) },
                modifier = Modifier.clickable(enabled = admin) { dialog = "every" },
            )
        }
        ListItem(
            headlineContent = { Text(stringResource(R.string.settings_tv_guide_ard)) },
            supportingContent = { Text(stringResource(R.string.settings_tv_guide_ard_text)) },
            trailingContent = {
                Switch(checked = s.ard, enabled = admin, onCheckedChange = { v -> change { setGuideSource(ard = v) } })
            },
            modifier = Modifier.clickable(enabled = admin) { change { setGuideSource(ard = !s.ard) } },
        )
        ListItem(
            headlineContent = { Text(stringResource(R.string.settings_tv_guide_dvb)) },
            supportingContent = { Text(stringResource(R.string.settings_tv_guide_dvb_text)) },
            trailingContent = {
                Switch(checked = s.dvb, enabled = admin, onCheckedChange = { v -> change { setGuideSource(dvb = v) } })
            },
            modifier = Modifier.clickable(enabled = admin) { change { setGuideSource(dvb = !s.dvb) } },
        )
        ListItem(
            headlineContent = { Text(stringResource(R.string.settings_tv_guide_small_images)) },
            supportingContent = {
                Column {
                    Text(stringResource(R.string.settings_tv_guide_small_images_text))
                    if (s.smallImages && s.imagesLeft > 0) Text(plural(R.plurals.settings_tv_guide_images_left, s.imagesLeft))
                }
            },
            trailingContent = {
                Switch(checked = s.smallImages, enabled = admin, onCheckedChange = { v -> change { setGuideSource(smallImages = v) } })
            },
            modifier = Modifier.clickable(enabled = admin) { change { setGuideSource(smallImages = !s.smallImages) } },
        )
        val of = s.smallImagesChannels
        if (s.smallImages && of != null) {
            ListItem(
                headlineContent = { Text(stringResource(R.string.settings_tv_guide_image_channels)) },
                supportingContent = {
                    Column {
                        Text(imageChannels(of))
                        if (of > 0) Text(stringResource(R.string.settings_tv_guide_image_channels_text))
                    }
                },
                modifier = Modifier.clickable(enabled = admin) { dialog = "images" },
            )
        }
        val last = s.last
        ListItem(
            headlineContent = {
                Text(stringResource(if (s.running) R.string.settings_tv_guide_updating else R.string.settings_tv_guide_update))
            },
            supportingContent = {
                Column {
                    if (s.stage == "signal") Text(stringResource(R.string.settings_tv_guide_signal))
                    when {
                        last != null && !last.ok -> Text(
                            stringResource(R.string.settings_tv_guide_failed, dateTime(last.at), last.error.orEmpty()),
                            color = MaterialTheme.colorScheme.error,
                        )
                        last != null -> Text(
                            stringResource(
                                R.string.settings_tv_guide_last_ok,
                                dateTime(last.at),
                                plural(R.plurals.guide_programmes, last.programmes),
                                plural(R.plurals.count_channels, last.channels),
                            ),
                        )
                        s.fetched > 0 -> Text(stringResource(R.string.settings_tv_guide_fetched, dateTime(s.fetched)))
                    }
                    if (last != null && (last.ok || last.ardChannels > 0) && s.ard) {
                        val e = last.ardError
                        when {
                            e != null -> Text(stringResource(R.string.settings_tv_guide_ard_failed, e), color = MaterialTheme.colorScheme.error)
                            last.ardChannels > 0 -> Text(
                                stringResource(R.string.settings_tv_guide_ard_ok, plural(R.plurals.count_channels, last.ardChannels)),
                            )
                        }
                    }
                    if (last != null && last.ok && s.dvb) {
                        if (last.dvbChannels > 0) {
                            Text(stringResource(R.string.settings_tv_guide_dvb_ok, plural(R.plurals.count_channels, last.dvbChannels)))
                        }
                        last.dvbError?.let {
                            Text(stringResource(R.string.settings_tv_guide_dvb_failed, it), color = MaterialTheme.colorScheme.error)
                        }
                        if (s.dvbWaiting > 0 && s.stage != "signal") {
                            Text(stringResource(R.string.settings_tv_guide_dvb_waiting, plural(R.plurals.count_channels, s.dvbWaiting)))
                        }
                    }
                    val next = s.next
                    if (s.auto && !s.running && next != null) {
                        Text(stringResource(R.string.settings_tv_guide_next, dateTime(next)))
                    }
                }
            },
            modifier = Modifier.clickable(enabled = admin && !s.running && s.downloads) { change { updateGuide() } },
        )
    }
    if (admin && s.fetched > 0) {
        ListItem(
            headlineContent = { Text(stringResource(R.string.settings_tv_guide_clear)) },
            modifier = Modifier.clickable { repo.command { deleteGuide() } },
        )
    }
    if (!admin) {
        ListItem(
            headlineContent = {
                Text(
                    stringResource(R.string.settings_tv_guide_admin_only),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            },
        )
    }

    when (dialog) {
        "url" -> GuideUrlDialog(s.url.orEmpty(), { dialog = null }) { v -> change { setGuideSource(url = v) } }
        "every" -> Choice(
            R.string.settings_tv_guide_interval,
            (INTERVALS + s.everyHours).distinct().sorted(),
            s.everyHours,
            { plural(R.plurals.settings_tv_guide_every, it) },
            { dialog = null },
        ) { v -> change { setGuideSource(everyHours = v) } }
        "images" -> {
            val of = s.smallImagesChannels ?: 0
            Choice(
                R.string.settings_tv_guide_image_channels,
                (IMAGE_CHANNELS + of).distinct().sortedBy { if (it == 0) Int.MAX_VALUE else it },
                of,
                { imageChannels(it) },
                { dialog = null },
            ) { v -> change { setGuideSource(smallImagesChannels = v) } }
        }
    }
}

@Composable
private fun imageChannels(n: Int): String =
    if (n == 0) stringResource(R.string.settings_tv_guide_image_channels_all) else plural(R.plurals.settings_tv_guide_image_channels_first, n)

/** The guide's address; empty removes it. */
@Composable
private fun GuideUrlDialog(url: String, onDismiss: () -> Unit, onSave: (String) -> Unit) {
    var text by remember { mutableStateOf(url) }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.settings_tv_guide_url)) },
        text = {
            Column {
                OutlinedTextField(
                    value = text,
                    onValueChange = { text = it },
                    singleLine = true,
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri),
                    modifier = Modifier.fillMaxWidth(),
                )
                Text(
                    stringResource(R.string.settings_tv_guide_url_default),
                    style = MaterialTheme.typography.bodySmall,
                    modifier = Modifier.padding(top = 8.dp),
                )
            }
        },
        confirmButton = {
            TextButton(onClick = { onSave(text.trim()); onDismiss() }) { Text(stringResource(R.string.action_ok)) }
        },
        dismissButton = {
            Row {
                TextButton(onClick = { text = DEFAULT_GUIDE_URL }) { Text(stringResource(R.string.settings_tv_guide_suggested)) }
                TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) }
            }
        },
    )
}
