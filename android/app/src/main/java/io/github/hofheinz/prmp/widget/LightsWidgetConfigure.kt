package io.github.hofheinz.prmp.widget

import android.app.Activity
import android.appwidget.AppWidgetManager
import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.ArrowDownward
import androidx.compose.material.icons.filled.ArrowUpward
import androidx.compose.material.icons.filled.Close
import androidx.compose.material3.Button
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.lifecycleScope
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.LightsInfo
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.ui.lights.paletteName
import io.github.hofheinz.prmp.ui.lights.routineSummary
import io.github.hofheinz.prmp.ui.theme.PrmpTheme
import io.github.hofheinz.prmp.ui.theme.SystemBarsLikeTheme
import kotlinx.coroutines.launch

/** Choose (and order) the lights, rooms, groups, scenes, atmospheres and routines of a lights widget. */
class LightsWidgetConfigure : ComponentActivity() {
    private var widget = AppWidgetManager.INVALID_APPWIDGET_ID

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        widget = intent?.extras?.getInt(AppWidgetManager.EXTRA_APPWIDGET_ID, AppWidgetManager.INVALID_APPWIDGET_ID)
            ?: AppWidgetManager.INVALID_APPWIDGET_ID
        // Backing out of a new widget does not add it.
        setResult(Activity.RESULT_CANCELED, Intent().putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, widget))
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

    private fun done(buttons: List<WidgetButton>) {
        WidgetStore.save(this, widget, buttons, player ?: return)
        lifecycleScope.launch {
            LightsWidget.refresh(applicationContext, intArrayOf(widget))
            setResult(Activity.RESULT_OK, Intent().putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, widget))
            finish()
        }
    }

    @Composable
    private fun Chooser(initial: List<WidgetButton>, onDone: (List<WidgetButton>) -> Unit, onCancel: () -> Unit) {
        val api = player?.let { app.repository.apiFor(it) }
        val info by produceState<Result<LightsInfo>?>(null) {
            value = if (api == null) null else runCatching { api.lights() }
        }
        val chosen = remember { mutableStateListOf<WidgetButton>().apply { addAll(initial) } }
        var loaded by remember { mutableStateOf(false) }
        Column(Modifier.widthIn(max = 640.dp).fillMaxSize().padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(stringResource(R.string.widget_lights_title), style = MaterialTheme.typography.headlineSmall)
            Text(stringResource(R.string.widget_lights_text), style = MaterialTheme.typography.bodyMedium)
            // With several players: which one the buttons are for.
            val servers by app.repository.servers.collectAsStateWithLifecycle()
            servers.firstOrNull { it.id == player }?.takeIf { servers.size > 1 }?.let {
                Text(stringResource(R.string.widget_lights_player, it.title), style = MaterialTheme.typography.labelLarge)
            }
            val result = info
            when {
                api == null -> Text(stringResource(R.string.widget_lights_unpaired), color = MaterialTheme.colorScheme.error)
                result == null -> Box(Modifier.fillMaxWidth().padding(32.dp), contentAlignment = Alignment.Center) { CircularProgressIndicator() }
                result.isFailure -> Text(
                    stringResource(R.string.widget_lights_unreachable, result.exceptionOrNull()?.message.orEmpty()),
                    color = MaterialTheme.colorScheme.error,
                )
                else -> {
                    val l = result.getOrThrow()
                    if (!loaded) {
                        // Labels follow renames on the player; what is gone there
                        // (a removed light, a room set up anew) leaves the widget.
                        val now = chosen.mapNotNull { b -> l.label(this@LightsWidgetConfigure, b)?.let { b.copy(label = it) } }
                        chosen.clear()
                        chosen.addAll(now)
                        loaded = true
                    }
                    val groups = l.groups.sortedWith(compareBy({ !it.room }, { it.name.lowercase() }))
                    val switches = groups.map {
                        WidgetButton(WidgetButton.GROUP, it.id.toString(), it.name, group = it.id) to
                            stringResource(if (it.room) R.string.widget_lights_room else R.string.widget_lights_group)
                    } + l.devices.filter { it.switchable }.sortedBy { it.name.lowercase() }.map {
                        WidgetButton(WidgetButton.LIGHT, it.ieee, it.name) to stringResource(R.string.widget_lights_light)
                    }
                    // Sections: switches, then each group's scenes, each room's atmospheres, then routines.
                    val sceneKind = stringResource(R.string.widget_lights_scene)
                    val atmosphereKind = stringResource(R.string.widget_lights_atmosphere)
                    val sections = buildList {
                        add(stringResource(R.string.widget_lights_switches) to switches)
                        groups.filter { it.scenes.isNotEmpty() }.forEach { g ->
                            add(
                                stringResource(R.string.widget_lights_scenes_of, g.name) to
                                    listOf(WidgetButton.nextScene(g.id, g.name) to stringResource(R.string.widget_lights_next_hint)) +
                                    g.scenes.map { WidgetButton.scene(g.id, it.id, it.name) to sceneKind },
                            )
                        }
                        if (l.palettes.isNotEmpty()) {
                            groups.filter { it.room }.forEach { r ->
                                add(
                                    stringResource(R.string.widget_lights_atmospheres_of, r.name) to l.palettes.map { p ->
                                        WidgetButton.atmosphere(r.id, p.id, paletteName(p)) to atmosphereKind
                                    },
                                )
                            }
                        }
                        if (l.routines.isNotEmpty()) {
                            add(
                                stringResource(R.string.widget_lights_routines) to l.routines.map { r ->
                                    WidgetButton.routine(r.id, r.name) to routineSummary(l, r)
                                },
                            )
                        }
                    }
                    val options = sections.flatMap { it.second }
                    LazyColumn(Modifier.weight(1f), contentPadding = PaddingValues(vertical = 8.dp)) {
                        if (chosen.isNotEmpty()) {
                            item { Text(stringResource(R.string.widget_lights_order), style = MaterialTheme.typography.titleSmall) }
                            items(chosen.toList(), key = { "c:${it.kind}:${it.id}" }) { b ->
                                val i = chosen.indexOf(b)
                                ListItem(
                                    headlineContent = { Text(b.text(this@LightsWidgetConfigure).replace('\n', ' ')) },
                                    trailingContent = {
                                        Row {
                                            IconButton(onClick = { chosen.removeAt(i) }) {
                                                Icon(Icons.Filled.Close, stringResource(R.string.widget_lights_remove))
                                            }
                                            IconButton(onClick = { chosen.add(i - 1, chosen.removeAt(i)) }, enabled = i > 0) {
                                                Icon(Icons.Filled.ArrowUpward, stringResource(R.string.widget_lights_up))
                                            }
                                            IconButton(onClick = { chosen.add(i + 1, chosen.removeAt(i)) }, enabled = i < chosen.size - 1) {
                                                Icon(Icons.Filled.ArrowDownward, stringResource(R.string.widget_lights_down))
                                            }
                                        }
                                    },
                                )
                            }
                            item { Text(stringResource(R.string.widget_lights_choose), style = MaterialTheme.typography.titleSmall, modifier = Modifier.padding(top = 8.dp)) }
                        }
                        if (options.isEmpty()) item { Text(stringResource(R.string.widget_lights_none)) }
                        sections.filter { it.second.isNotEmpty() }.forEachIndexed { n, (title, list) ->
                            item(key = "h:$n") { Text(title, style = MaterialTheme.typography.titleSmall, modifier = Modifier.padding(top = 12.dp)) }
                            items(list, key = { "o:${it.first.kind}:${it.first.id}" }) { (b, kind) ->
                                val on = chosen.any { it.kind == b.kind && it.id == b.id }
                                val flip = { if (on) chosen.removeAll { it.kind == b.kind && it.id == b.id } else chosen.add(b) }
                                ListItem(
                                    leadingContent = { Checkbox(checked = on, onCheckedChange = { flip() }) },
                                    headlineContent = { Text(if (b.kind == WidgetButton.NEXT_SCENE) stringResource(R.string.widget_lights_next_scene) else b.label) },
                                    supportingContent = { Text(kind) },
                                    modifier = Modifier.clickable { flip() },
                                )
                            }
                        }
                    }
                }
            }
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End)) {
                OutlinedButton(onClick = onCancel) { Text(stringResource(R.string.action_cancel)) }
                Button(onClick = { onDone(chosen.toList()) }, enabled = api != null) { Text(stringResource(R.string.widget_lights_done)) }
            }
        }
    }
}
