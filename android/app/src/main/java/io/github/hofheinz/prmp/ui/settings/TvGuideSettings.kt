package io.github.hofheinz.prmp.ui.settings

import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.ApiClient
import io.github.hofheinz.prmp.api.GuideSource
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.DEFAULT_GUIDE_URL
import io.github.hofheinz.prmp.data.Loader
import io.github.hofheinz.prmp.ui.components.AddressDialog
import io.github.hofheinz.prmp.ui.components.ChoiceSetting
import io.github.hofheinz.prmp.ui.components.ConfirmDialog
import io.github.hofheinz.prmp.ui.components.Hint
import io.github.hofheinz.prmp.ui.components.LoadBox
import io.github.hofheinz.prmp.ui.components.SectionTitle
import io.github.hofheinz.prmp.ui.components.SettingRow
import io.github.hofheinz.prmp.ui.components.SwitchSetting
import io.github.hofheinz.prmp.ui.components.isWebAddress
import io.github.hofheinz.prmp.ui.dateTime
import io.github.hofheinz.prmp.ui.plural
import kotlinx.coroutines.flow.merge
import kotlinx.coroutines.launch

/** Intervals offered for automatic updates (hours). */
private val INTERVALS = listOf(3, 6, 12, 24, 48, 168)

/** Of how many channels the pictures are made ready ahead of time (0: of all). */
private val IMAGE_CHANNELS = listOf(10, 20, 30, 50, 75, 100, 0)

/**
 * The section "TV guide": where the player fetches its TV guide, when,
 * and how the last update went. Stored on the player; [admin] devices
 * change it, the others see it.
 */
@Composable
internal fun TvGuideSettings(admin: Boolean) {
    val repo = LocalContext.current.app.repository
    val scope = rememberCoroutineScope()
    val source = remember { Loader(repo, scope) { guideSource() } }
    val state by source.state.collectAsStateWithLifecycle()
    LaunchedEffect(Unit) {
        source.load()
        merge(repo.tvGuideChanged, repo.tvChanged).collect { source.load() }
    }
    SectionTitle(stringResource(R.string.settings_tv_guide), line = true)
    Hint(stringResource(R.string.settings_tv_guide_text))
    if (!admin) Hint(stringResource(R.string.settings_tv_guide_admin_only))
    LoadBox(state, source::retry) { GuideRows(it, admin, source::show) }
}

/** The settings [s], which an [admin] device can change; [show] takes what the player makes of a change. */
@Composable
private fun GuideRows(s: GuideSource, admin: Boolean, show: (GuideSource) -> Unit) {
    val repo = LocalContext.current.app.repository
    val scope = rememberCoroutineScope()
    // The address being typed; one that was refused can be corrected.
    var address by rememberSaveable { mutableStateOf<String?>(null) }
    var deleting by rememberSaveable { mutableStateOf(false) }
    fun change(block: suspend ApiClient.() -> GuideSource) = repo.command { show(block()) }

    if (!s.downloads) Problem(stringResource(R.string.settings_tv_guide_downloads_off), Modifier.padding(horizontal = 16.dp, vertical = 8.dp))
    SettingRow(stringResource(R.string.settings_tv_guide_url), s.url ?: stringResource(R.string.settings_tv_guide_url_none), enabled = admin) {
        address = s.url.orEmpty()
    }
    if (s.url != null) {
        SwitchSetting(R.string.settings_tv_guide_auto, s.auto, R.string.settings_tv_guide_auto_text, admin) { v -> change { setGuideSource(auto = v) } }
        if (s.auto) {
            ChoiceSetting(
                stringResource(R.string.settings_tv_guide_interval),
                (INTERVALS + s.everyHours).distinct().sorted(),
                s.everyHours,
                { plural(R.plurals.settings_tv_guide_every, it) },
                enabled = admin,
            ) { v -> change { setGuideSource(everyHours = v) } }
        }
        SwitchSetting(R.string.settings_tv_guide_ard, s.ard, R.string.settings_tv_guide_ard_text, admin) { v -> change { setGuideSource(ard = v) } }
        SwitchSetting(R.string.settings_tv_guide_dvb, s.dvb, R.string.settings_tv_guide_dvb_text, admin) { v -> change { setGuideSource(dvb = v) } }
        SwitchSetting(
            stringResource(R.string.settings_tv_guide_small_images),
            s.smallImages,
            stringResource(R.string.settings_tv_guide_small_images_text),
            admin,
            more = { if (s.smallImages && s.imagesLeft > 0) Text(plural(R.plurals.settings_tv_guide_images_left, s.imagesLeft)) },
        ) { v -> change { setGuideSource(smallImages = v) } }
        val of = s.smallImagesChannels
        if (s.smallImages) {
            ChoiceSetting(
                stringResource(R.string.settings_tv_guide_image_channels),
                (IMAGE_CHANNELS + of).distinct().sortedBy { if (it == 0) Int.MAX_VALUE else it },
                of,
                { imageChannels(it) },
                stringResource(R.string.settings_tv_guide_image_channels_text).takeIf { of > 0 },
                admin,
            ) { v -> change { setGuideSource(smallImagesChannels = v) } }
        }
        SettingRow(
            stringResource(if (s.running) R.string.settings_tv_guide_updating else R.string.settings_tv_guide_update),
            enabled = admin && !s.running && s.downloads,
            more = { LastUpdate(s) },
        ) { change { updateGuide() } }
    }
    if (admin && s.fetched > 0) SettingRow(stringResource(R.string.settings_tv_guide_clear)) { deleting = true }

    address?.let { start ->
        // Another start (the suggestion) begins the dialog afresh.
        key(start) {
            AddressDialog(
                stringResource(R.string.settings_tv_guide_url),
                start,
                // Empty: no guide is fetched.
                valid = { it.isEmpty() || isWebAddress(it) },
                onDismiss = { address = null },
                extra = {
                    Text(stringResource(R.string.settings_tv_guide_url_default), style = MaterialTheme.typography.bodySmall)
                    TextButton(onClick = { address = DEFAULT_GUIDE_URL }) { Text(stringResource(R.string.settings_tv_guide_suggested)) }
                },
            ) { v ->
                scope.launch {
                    val new = repo.ask { setGuideSource(url = v) }
                    if (new != null) show(new) else address = v
                }
            }
        }
    }
    if (deleting) {
        ConfirmDialog(
            stringResource(R.string.settings_tv_guide_clear_title),
            stringResource(R.string.settings_tv_guide_clear_text),
            stringResource(R.string.action_delete),
            onDismiss = { deleting = false },
        ) { repo.command { deleteGuide() } }
    }
}

/** How the last update of the guide went, and when the next one is due. */
@Composable
private fun LastUpdate(s: GuideSource) {
    val last = s.last
    if (s.stage == "signal") Text(stringResource(R.string.settings_tv_guide_signal))
    when {
        last != null && !last.ok -> Problem(stringResource(R.string.settings_tv_guide_failed, dateTime(last.at), last.error.orEmpty()))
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
            e != null -> Problem(stringResource(R.string.settings_tv_guide_ard_failed, e))
            last.ardChannels > 0 -> Text(stringResource(R.string.settings_tv_guide_ard_ok, plural(R.plurals.count_channels, last.ardChannels)))
        }
    }
    if (last != null && last.ok && s.dvb) {
        if (last.dvbChannels > 0) Text(stringResource(R.string.settings_tv_guide_dvb_ok, plural(R.plurals.count_channels, last.dvbChannels)))
        last.dvbError?.let { Problem(stringResource(R.string.settings_tv_guide_dvb_failed, it)) }
        if (s.dvbWaiting > 0 && s.stage != "signal") {
            Text(stringResource(R.string.settings_tv_guide_dvb_waiting, plural(R.plurals.count_channels, s.dvbWaiting)))
        }
    }
    val next = s.next
    if (s.auto && !s.running && next != null) Text(stringResource(R.string.settings_tv_guide_next, dateTime(next)))
}

@Composable
private fun Problem(text: String, modifier: Modifier = Modifier) = Text(text, modifier, color = MaterialTheme.colorScheme.error)

@Composable
private fun imageChannels(n: Int): String =
    if (n == 0) stringResource(R.string.settings_tv_guide_image_channels_all) else plural(R.plurals.settings_tv_guide_image_channels_first, n)
