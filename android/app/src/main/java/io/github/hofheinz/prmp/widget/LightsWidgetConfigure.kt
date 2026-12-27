package io.github.hofheinz.prmp.widget

import android.appwidget.AppWidgetManager
import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material3.Button
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.Saver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.LightsInfo
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.Loaded
import io.github.hofheinz.prmp.ui.components.CheckRow
import io.github.hofheinz.prmp.ui.components.DragHandle
import io.github.hofheinz.prmp.ui.components.EmptyText
import io.github.hofheinz.prmp.ui.components.LoadBox
import io.github.hofheinz.prmp.ui.components.MenuItem
import io.github.hofheinz.prmp.ui.components.MoreMenu
import io.github.hofheinz.prmp.ui.components.MoveItems
import io.github.hofheinz.prmp.ui.components.SectionTitle
import io.github.hofheinz.prmp.ui.components.label
import io.github.hofheinz.prmp.ui.components.rememberMenu
import io.github.hofheinz.prmp.ui.components.rememberReordering
import io.github.hofheinz.prmp.ui.components.reorderableItem
import io.github.hofheinz.prmp.ui.lights.paletteName
import io.github.hofheinz.prmp.ui.lights.routineSummary
import io.github.hofheinz.prmp.ui.theme.PrmpTheme
import io.github.hofheinz.prmp.ui.theme.SystemBarsLikeTheme
import kotlinx.coroutines.CancellationException

/** Choose (and order) the lights, rooms, groups, scenes, atmospheres and routines of a lights widget. */
class LightsWidgetConfigure : ComponentActivity() {
    private var widget = AppWidgetManager.INVALID_APPWIDGET_ID

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        widget = intent?.extras?.getInt(AppWidgetManager.EXTRA_APPWIDGET_ID, AppWidgetManager.INVALID_APPWIDGET_ID)
            ?: AppWidgetManager.INVALID_APPWIDGET_ID
        // Backing out of a new widget does not add it.
        setResult(RESULT_CANCELED, Intent().putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, widget))
        if (widget == AppWidgetManager.INVALID_APPWIDGET_ID) {
            finish()
            return
        }
        val chosen = WidgetStore.load(this, widget)
        setContent {
            SystemBarsLikeTheme(this)
            PrmpTheme {
                Surface(color = MaterialTheme.colorScheme.background) {
                    Box(Modifier.fillMaxSize().safeDrawingPadding(), contentAlignment = Alignment.TopCenter) {
                        Chooser(chosen, onDone = ::done, onCancel = ::finish)
                    }
                }
            }
        }
    }

    /** The player the widget is set up for: its own, else the one the app operates. */
    private val player: Long? by lazy { WidgetStore.player(this, widget) ?: app.repository.server.value?.id }

    /** The widget is added at once; it draws the lights' states when the player answers. */
    private fun done(buttons: List<WidgetButton>) {
        WidgetStore.save(this, widget, buttons, player ?: return)
        LightsWidget.refreshSoon(applicationContext, intArrayOf(widget))
        setResult(RESULT_OK, Intent().putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, widget))
        finish()
    }

    @Composable
    private fun Chooser(initial: List<WidgetButton>, onDone: (List<WidgetButton>) -> Unit, onCancel: () -> Unit) {
        val repo = app.repository
        val api = remember { player?.let(repo::apiFor) }
        var chosen by rememberSaveable(stateSaver = Saver(save = { WidgetStore.write(it) }, restore = WidgetStore::read)) { mutableStateOf(initial) }
        var lights by remember { mutableStateOf(Loaded<LightsInfo>()) }
        var tries by remember { mutableIntStateOf(0) }
        LaunchedEffect(tries) {
            if (api == null) return@LaunchedEffect
            lights = Loaded()
            lights = try {
                val now = api.lights()
                // The names follow the player's; what is gone there (a light
                // removed, a room set up anew) leaves the widget.
                chosen = chosen.mapNotNull { b -> now.label(this@LightsWidgetConfigure, b)?.let { b.copy(label = it) } }
                Loaded(now)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                Loaded(error = repo.why(e))
            }
        }
        Column(Modifier.widthIn(max = 640.dp).fillMaxSize().padding(vertical = 16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Column(Modifier.padding(horizontal = 16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(stringResource(R.string.widget_lights_title), style = MaterialTheme.typography.headlineSmall)
                Text(stringResource(R.string.widget_lights_text), style = MaterialTheme.typography.bodyMedium)
                // With several players: which one the buttons are for.
                val servers by repo.servers.collectAsStateWithLifecycle()
                servers.firstOrNull { it.id == player }?.takeIf { servers.size > 1 }?.let {
                    Text(stringResource(R.string.widget_lights_player, it.title), style = MaterialTheme.typography.labelLarge)
                }
            }
            Box(Modifier.weight(1f)) {
                if (api == null) {
                    EmptyText(stringResource(R.string.widget_lights_unpaired))
                } else {
                    LoadBox(lights, { tries++ }) { l -> Options(l, chosen) { chosen = it } }
                }
            }
            Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp), horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End)) {
                OutlinedButton(onClick = onCancel) { Text(stringResource(R.string.action_cancel)) }
                Button(onClick = { onDone(chosen) }, enabled = api != null) { Text(stringResource(R.string.action_done)) }
            }
        }
    }

    /** The buttons [chosen], to be put in order, and below them all there are to choose from. */
    @Composable
    private fun Options(l: LightsInfo, chosen: List<WidgetButton>, onChoose: (List<WidgetButton>) -> Unit) {
        val list = rememberLazyListState()
        val order = rememberReordering(chosen, { "c:${it.kind}:${it.id}" }, list) { b, to ->
            onChoose((chosen - b).toMutableList().apply { add(to, b) })
            true
        }
        val sections = sections(l).filter { it.second.isNotEmpty() }
        LazyColumn(state = list) {
            if (sections.isEmpty()) item { EmptyText(stringResource(R.string.widget_lights_none)) }
            if (chosen.isNotEmpty()) item { SectionTitle(stringResource(R.string.widget_lights_order)) }
            items(order.items, key = { order.key(it) }, contentType = { "chosen" }) { b ->
                val menu = rememberMenu()
                ListItem(
                    headlineContent = { Text(b.text(this@LightsWidgetConfigure)) },
                    trailingContent = {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            MoreMenu(menu) {
                                MoveItems(order, b)
                                MenuItem(R.string.action_remove, Icons.Filled.Delete) { onChoose(chosen - b) }
                            }
                            DragHandle(order, b)
                        }
                    },
                    modifier = reorderableItem(order.state, order.key(b), longPress = false).combinedClickable(onLongClick = menu::show, onClick = menu::show),
                )
            }
            for ((title, options) in sections) {
                item { SectionTitle(title) }
                items(options, key = { "o:${it.first.kind}:${it.first.id}" }) { (b, what) ->
                    val same = chosen.firstOrNull { it.kind == b.kind && it.id == b.id }
                    CheckRow(
                        if (b.kind == WidgetButton.NEXT_SCENE) stringResource(R.string.widget_lights_next_scene) else b.label,
                        same != null,
                        Modifier.padding(horizontal = 16.dp),
                        detail = what,
                    ) { onChoose(if (same != null) chosen - same else chosen + b) }
                }
            }
        }
    }

    /** What there is to choose from, each with what it is: switches, each group's scenes, each room's atmospheres, routines. */
    @Composable
    private fun sections(l: LightsInfo): List<Pair<String, List<Pair<WidgetButton, String>>>> {
        val groups = l.groups.sortedWith(compareBy({ !it.room }, { it.name.lowercase() }))
        return buildList {
            val switches = groups.map {
                WidgetButton(WidgetButton.GROUP, it.id.toString(), it.name, group = it.id) to stringResource(if (it.room) R.string.light_room else R.string.widget_lights_group)
            } + l.devices.filter { it.switchable }.sortedBy { it.name.lowercase() }.map {
                WidgetButton(WidgetButton.LIGHT, it.ieee, it.name) to stringResource(R.string.light_kind_light)
            }
            add(stringResource(R.string.widget_lights_switches) to switches)
            for (g in groups.filter { it.scenes.isNotEmpty() }) {
                val next = WidgetButton.nextScene(g.id, g.name) to stringResource(R.string.widget_lights_next_hint)
                val scenes = g.scenes.map { WidgetButton.scene(g.id, it.id, it.name) to stringResource(R.string.widget_lights_scene) }
                add(stringResource(R.string.widget_lights_scenes_of, g.name) to listOf(next) + scenes)
            }
            for (r in groups.filter { it.room }) {
                val all = l.palettes.map { WidgetButton.atmosphere(r.id, it.id, paletteName(it)) to stringResource(R.string.widget_lights_atmosphere) }
                add(stringResource(R.string.widget_lights_atmospheres_of, r.name) to all)
            }
            add(stringResource(R.string.widget_lights_routines) to l.routines.map { WidgetButton.routine(it.id, it.name) to routineSummary(l, it) })
        }
    }
}
