package io.github.hofheinz.prmp.widget

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.SharedPreferences
import android.view.View
import android.widget.RemoteViews
import androidx.annotation.StringRes
import androidx.core.content.edit
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.LightsInfo
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.ui.lights.paletteNameRes
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.Json
import androidx.core.net.toUri

/**
 * A button on the widget: switch a group (or room, by ID) or a light (by IEEE
 * address); recall a scene of a group, step to its next scene, start and
 * stop an atmosphere in a room ([group], [scene], [palette]), or start and
 * stop a routine ([routine]).
 */
@Serializable
data class WidgetButton(
    /** [GROUP], [LIGHT], [SCENE], [NEXT_SCENE], [ATMOSPHERE] or [ROUTINE]; stored as is. */
    val kind: String,
    /** Unique per kind: the group or light; "group:scene"; "group:palette"; the routine. */
    val id: String,
    /** The name when chosen; shown while the player cannot be asked (else its current name). */
    val label: String,
    /** The group or room (scenes, next scene, atmospheres; groups since format 2). */
    val group: Long? = null,
    val scene: Long? = null,
    val palette: String? = null,
    /** The routine (routines). */
    val routine: Long? = null,
) {
    /** Switches on and off (rather than acting once). */
    val switches: Boolean get() = kind == GROUP || kind == LIGHT

    companion object {
        const val GROUP = "group"
        const val LIGHT = "light"
        const val SCENE = "scene"
        const val NEXT_SCENE = "next_scene"
        const val ATMOSPHERE = "atmosphere"
        const val ROUTINE = "routine"

        fun scene(group: Long, scene: Long, label: String) = WidgetButton(SCENE, "$group:$scene", label, group = group, scene = scene)
        fun nextScene(group: Long, label: String) = WidgetButton(NEXT_SCENE, "$group", label, group = group)
        fun atmosphere(group: Long, palette: String, label: String) =
            WidgetButton(ATMOSPHERE, "$group:$palette", label, group = group, palette = palette)
        fun routine(id: Long, label: String) = WidgetButton(ROUTINE, "$id", label, routine = id)
    }
}

/** A button's state: on, off, or not known (player out of reach, light gone). */
enum class Lit { ON, OFF, UNKNOWN }

/**
 * The buttons of each widget, kept on this device: private shared
 * preferences "lights_widget", key `w<widget id>`, a JSON list of
 * [WidgetButton]s, and `p<widget id>`, the pairing id of the player the
 * widget was set up for (see `ServerStore`), plus the format `version`.
 * Blocking disk reads; any thread.
 */
object WidgetStore {
    private const val PREFS = "lights_widget"
    /**
     * Format of the stored buttons; older ones are migrated step by step
     * (none stored: 1). 2: scenes and atmospheres, buttons name their group.
     * 3: each widget names its player (several can be paired); earlier
     * widgets belong to the one player paired then, pairing 1.
     */
    const val VERSION = 3
    private val json = Json { ignoreUnknownKeys = true }
    private val ser = ListSerializer(WidgetButton.serializer())

    private fun prefs(context: Context): SharedPreferences =
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).also(::migrate)

    /** Bring every widget's buttons up to [VERSION]. */
    internal fun migrate(prefs: SharedPreferences) {
        val from = prefs.getInt("version", 1)
        if (from >= VERSION) return
        prefs.edit(commit = true) {
            prefs.all.forEach { (key, value) ->
                if (key.startsWith("w") && value is String) {
                    putString(key, migrateButtons(value, from))
                    if (from < 3) putLong("p" + key.removePrefix("w"), 1)
                }
            }
            putInt("version", VERSION)
        }
    }

    /** One widget's buttons (JSON) from format [from] to [VERSION]. */
    fun migrateButtons(stored: String, from: Int): String {
        var buttons = read(stored) ?: return stored
        for (v in from until VERSION) {
            buttons = when (v) {
                // 1 -> 2: group buttons also say their group as a number.
                1 -> buttons.map { if (it.kind == WidgetButton.GROUP) it.copy(group = it.id.toLongOrNull()) else it }
                else -> buttons
            }
        }
        return write(buttons)
    }

    /** [buttons] as they are stored. */
    fun write(buttons: List<WidgetButton>): String = json.encodeToString(ser, buttons)

    /** The buttons [stored]; null if unreadable. */
    fun read(stored: String): List<WidgetButton>? = runCatching { json.decodeFromString(ser, stored) }.getOrNull()

    /** The buttons of [widget] in order; none if not set up or unreadable. */
    fun load(context: Context, widget: Int): List<WidgetButton> =
        prefs(context).getString("w$widget", null)?.let(::read).orEmpty()

    /** The pairing id of [widget]'s player; null if not set up yet. */
    fun player(context: Context, widget: Int): Long? = prefs(context).getLong("p$widget", 0).takeIf { it > 0 }

    /** Replace the buttons of [widget], for the player of pairing [player]. */
    fun save(context: Context, widget: Int, buttons: List<WidgetButton>, player: Long) {
        prefs(context).edit {
            putString("w$widget", write(buttons))
            putLong("p$widget", player)
        }
    }

    /** Forget [widget] (it was removed from the home screen). */
    fun delete(context: Context, widget: Int) {
        prefs(context).edit {
            remove("w$widget")
            remove("p$widget")
        }
    }
}

/** [b]'s group in this state (from [WidgetButton.group], else the id's first part). */
private fun LightsInfo.groupOf(b: WidgetButton) = (b.group ?: b.id.substringBefore(':').toLongOrNull())?.let { group(it) }

/** Whether [b] is on (a scene: the one last recalled; an atmosphere: running), by the player's lights state. */
fun LightsInfo.lit(b: WidgetButton): Lit = when (b.kind) {
    WidgetButton.GROUP -> groupOf(b)?.let { if (it.state.on) Lit.ON else Lit.OFF }
    WidgetButton.LIGHT -> devices.firstOrNull { it.ieee == b.id }?.state?.let { if (it.on) Lit.ON else Lit.OFF }
    WidgetButton.SCENE -> groupOf(b)?.takeIf { g -> g.scenes.any { it.id == b.scene } }?.let { if (it.scene == b.scene) Lit.ON else Lit.OFF }
    WidgetButton.NEXT_SCENE -> groupOf(b)?.takeIf { it.scenes.isNotEmpty() }?.let { Lit.OFF }
    WidgetButton.ATMOSPHERE -> groupOf(b)?.takeIf { b.palette != null && palette(b.palette) != null }
        ?.let { if (it.atmosphere?.palette == b.palette) Lit.ON else Lit.OFF }
    WidgetButton.ROUTINE -> b.routine?.let(::routineById)?.let { if (it.running != null) Lit.ON else Lit.OFF }
    else -> null
} ?: Lit.UNKNOWN

/** The name the player's control endpoint knows [b] by; null: gone. */
fun LightsInfo.target(b: WidgetButton): String? = when (b.kind) {
    WidgetButton.LIGHT -> devices.firstOrNull { it.ieee == b.id }?.name
    WidgetButton.ROUTINE -> b.routine?.let(::routineById)?.name
    else -> groupOf(b)?.name
}

/** [b]'s label as the player names things now (null: gone); built-in palettes in the app's language. */
fun LightsInfo.label(context: Context, b: WidgetButton): String? = when (b.kind) {
    WidgetButton.SCENE -> groupOf(b)?.scenes?.firstOrNull { it.id == b.scene }?.name
    WidgetButton.ATMOSPHERE -> b.palette?.let(::palette)?.let { p -> paletteNameRes(p)?.let(context::getString) ?: p.name }
    else -> target(b)
}

/**
 * The text on [b]'s button: as the player names things now (renamed rooms,
 * lights, scenes, palettes); the stored label if it is gone or [info] unknown.
 */
fun WidgetButton.text(context: Context, info: LightsInfo? = null): String {
    val now = info?.label(context, this) ?: label
    return if (kind == WidgetButton.NEXT_SCENE) context.getString(R.string.widget_lights_next_label, now) else now
}

/**
 * The home-screen widget: one button per chosen light, room or group (a tap
 * switches it on or off on the player), scene (recalls it), "next scene" of
 * a group, atmosphere of a room or routine (starts or stops it). The buttons show
 * the state as the player last reported it.
 *
 * The widget talks to the player it was set up for (also while the app
 * operates another one) through that pairing's client, without
 * the event socket: each refresh and tap asks `GET /lights` ([LIMIT_MS] at
 * most; the receiver's process is kept alive meanwhile). It is drawn again by
 * Android every half hour (see `lights_widget_info.xml`), after a change
 * the app sees, when the screen is unlocked and when the phone joins a
 * network (see `PrmpApp`). Taps arrive as [ACTION_TOGGLE] broadcasts to
 * this receiver, which is not exported.
 */
class LightsWidget : AppWidgetProvider() {
    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) {
        background { refresh(context, ids) }
    }

    override fun onAppWidgetOptionsChanged(context: Context, manager: AppWidgetManager, id: Int, options: android.os.Bundle) {
        background { refresh(context, intArrayOf(id)) }
    }

    override fun onDeleted(context: Context, ids: IntArray) {
        ids.forEach { WidgetStore.delete(context, it) }
    }

    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action == ACTION_TOGGLE) {
            val widget = intent.getIntExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, AppWidgetManager.INVALID_APPWIDGET_ID)
            val index = intent.getIntExtra(EXTRA_INDEX, -1)
            background { WidgetStore.load(context, widget).getOrNull(index)?.let { act(context, widget, it) } }
        } else {
            super.onReceive(context, intent)
        }
    }

    /**
     * Work off the main thread, the process kept alive until done. A
     * broadcast not finished within 10 s counts as the app not responding,
     * and the next one (another tap) waits for it: hence the limit, which
     * holds even while the player does not answer.
     */
    private fun background(block: suspend () -> Unit) {
        val pending = goAsync()
        scope.launch {
            try {
                withTimeoutOrNull(LIMIT_MS) { block() }
            } finally {
                pending.finish()
            }
        }
    }

    companion object {
        /** A tap on a button: extras the widget id and the button's index. */
        const val ACTION_TOGGLE = "io.github.hofheinz.prmp.widget.TOGGLE"
        private const val EXTRA_INDEX = "index"
        private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)

        /** For an update or a tap, all requests together. */
        private const val LIMIT_MS = 7_000L

        /** Buttons per row. */
        private const val COLUMNS = 3

        /** The ids of all lights widgets on the home screens. */
        fun ids(context: Context): IntArray =
            AppWidgetManager.getInstance(context).getAppWidgetIds(ComponentName(context, LightsWidget::class.java))

        /** When the widgets were last drawn with the player's states (elapsed realtime). */
        @Volatile private var refreshed = 0L

        /** Draw all widgets again with fresh states (after a change in the app). Returns at once. */
        fun refreshAll(context: Context) {
            scope.launch {
                val ids = ids(context)
                if (ids.isNotEmpty()) withTimeoutOrNull(LIMIT_MS) { refresh(context, ids) }
            }
        }

        /** Draw the widgets [ids] with fresh states. Returns at once; goes on when the screen that asked is closed. */
        fun refreshSoon(context: Context, ids: IntArray) {
            scope.launch { withTimeoutOrNull(LIMIT_MS) { refresh(context, ids) } }
        }

        /**
         * The screen was unlocked (the home screen with the widget is likely
         * next): fresh states, unless drawn in the last few seconds (a remote
         * may have changed them a moment ago). Only while the app's process
         * lives; else Android's half-hourly update.
         */
        fun refreshIfStale(context: Context) {
            if (android.os.SystemClock.elapsedRealtime() - refreshed > 3_000) refreshAll(context)
        }

        /** The client of [widget]'s player; null when it is not paired (any more). */
        private fun api(context: Context, widget: Int) =
            WidgetStore.player(context, widget)?.let { context.app.repository.apiFor(it) }

        /** The lights of [widget]'s player now, or null when not paired or out of reach. */
        private suspend fun lights(context: Context, widget: Int): LightsInfo? = try {
            api(context, widget)?.lights()
        } catch (e: Exception) {
            if (e is kotlinx.coroutines.CancellationException) throw e
            null
        }

        /**
         * Draw the widgets [ids]: at once with what is stored, then with the
         * player's states if it answers. Suspends for the request; any thread.
         */
        suspend fun refresh(context: Context, ids: IntArray) {
            // Drawn at once from what is known, then with the player's states.
            ids.forEach { draw(context, it, null) }
            // One request per player, for all its widgets; one out of reach
            // does not hold up the others.
            coroutineScope {
                ids.groupBy { WidgetStore.player(context, it) }.values.forEach { widgets ->
                    launch {
                        val info = lights(context, widgets.first()) ?: return@launch
                        refreshed = android.os.SystemClock.elapsedRealtime()
                        widgets.forEach { draw(context, it, info) }
                    }
                }
            }
        }

        /** Per widget: what looks at the lights again after a tap. */
        private val following = java.util.concurrent.ConcurrentHashMap<Int, Job>()

        /**
         * Look at the lights again after a tap: bulbs report their new state
         * a moment later, some only after seconds. Without the broadcast (the
         * next tap need not wait); should Android stop the process before,
         * the next refresh makes up for it.
         */
        private fun follow(context: Context, widget: Int) {
            following.put(
                widget,
                scope.launch {
                    for (wait in listOf(600L, 2500L)) {
                        delay(wait)
                        draw(context, widget, withTimeoutOrNull(LIMIT_MS) { lights(context, widget) })
                    }
                },
            )?.cancel()
        }

        /** A tap: switch, recall a scene (or the next one), start or stop an atmosphere or routine. */
        private suspend fun act(context: Context, widget: Int, b: WidgetButton) {
            // What follows an earlier tap would draw over this one.
            following.remove(widget)?.cancel()
            val api = api(context, widget)
            val info = lights(context, widget)
            val target = info?.target(b)
            val lit = info?.lit(b) ?: Lit.UNKNOWN
            val group = b.group ?: b.id.substringBefore(':').toLongOrNull()
            if (api == null || info == null || target == null || lit == Lit.UNKNOWN) {
                draw(context, widget, info)
                return
            }
            // Scenes act once (shown as the one recalled); the others switch.
            val toggles = b.kind == WidgetButton.ATMOSPHERE || b.kind == WidgetButton.ROUTINE
            val on = (!b.switches && !toggles) || lit != Lit.ON
            // Show the new state at once; the player's answer follows.
            draw(context, widget, info, b to (if (on) Lit.ON else Lit.OFF))
            try {
                when (b.kind) {
                    WidgetButton.SCENE -> if (group != null && b.scene != null) api.recallScene(group, b.scene)
                    WidgetButton.NEXT_SCENE -> if (group != null) api.nextScene(group)
                    WidgetButton.ATMOSPHERE -> if (group != null && b.palette != null) {
                        if (lit == Lit.ON) api.stopAtmosphere(group) else api.startAtmosphere(group, b.palette)
                    }
                    WidgetButton.ROUTINE -> if (b.routine != null) {
                        if (lit == Lit.ON) api.stopRoutine(b.routine) else api.startRoutine(b.routine)
                    }
                    else -> api.controlLight(target, on = on)
                }
            } catch (e: Exception) {
                if (e is kotlinx.coroutines.CancellationException) throw e
            } finally {
                follow(context, widget)
            }
        }

        /**
         * Draw [widget] with the states of [info] (null: unknown), [override]
         * showing one button's expected state before the player confirms it.
         */
        private fun draw(context: Context, widget: Int, info: LightsInfo?, override: Pair<WidgetButton, Lit>? = null) {
            val buttons = WidgetStore.load(context, widget)
            val views = RemoteViews(context.packageName, R.layout.widget_lights)
            views.removeAllViews(R.id.widget_rows)
            val paired = api(context, widget) != null
            when {
                !paired -> message(views, context.getString(R.string.widget_lights_unpaired))
                buttons.isEmpty() -> message(views, context.getString(R.string.widget_lights_empty))
                else -> views.setViewVisibility(R.id.widget_message, View.GONE)
            }
            // Tapping the message (or an empty widget) chooses the buttons.
            views.setOnClickPendingIntent(R.id.widget_root, configureIntent(context, widget))
            buttons.chunked(COLUMNS).forEachIndexed { r, row ->
                val rowViews = RemoteViews(context.packageName, R.layout.widget_lights_row)
                row.forEachIndexed { c, b ->
                    val index = r * COLUMNS + c
                    val lit = if (override?.first == b) override.second else info?.lit(b) ?: Lit.UNKNOWN
                    val bv = RemoteViews(context.packageName, R.layout.widget_lights_button)
                    val text = b.text(context, info)
                    bv.setTextViewText(R.id.widget_button, if (lit == Lit.ON) "✓ $text" else text)
                    bv.setInt(
                        R.id.widget_button,
                        "setBackgroundResource",
                        when (lit) {
                            Lit.ON -> R.drawable.widget_button_on
                            Lit.OFF -> R.drawable.widget_button_off
                            Lit.UNKNOWN -> R.drawable.widget_button_unknown
                        },
                    )
                    bv.setTextColor(R.id.widget_button, if (lit == Lit.ON) 0xFF202124.toInt() else 0xFFE8EAED.toInt())
                    bv.setContentDescription(R.id.widget_button, spokenState(b, lit)?.let { context.getString(it, text) } ?: text)
                    bv.setOnClickPendingIntent(R.id.widget_button, toggleIntent(context, widget, index))
                    rowViews.addView(R.id.widget_row, bv)
                }
                views.addView(R.id.widget_rows, rowViews)
            }
            AppWidgetManager.getInstance(context).updateAppWidget(widget, views)
        }

        /** What TalkBack says of [b], with its text; null: the text alone. */
        @StringRes
        private fun spokenState(b: WidgetButton, lit: Lit): Int? = when {
            lit == Lit.UNKNOWN -> R.string.widget_lights_unknown
            b.switches -> if (lit == Lit.ON) R.string.widget_lights_on else R.string.widget_lights_off
            b.kind == WidgetButton.ATMOSPHERE || b.kind == WidgetButton.ROUTINE ->
                if (lit == Lit.ON) R.string.widget_lights_running else R.string.widget_lights_not_running
            lit == Lit.ON -> R.string.widget_lights_recalled
            else -> null
        }

        private fun message(views: RemoteViews, text: String) {
            views.setViewVisibility(R.id.widget_message, View.VISIBLE)
            views.setTextViewText(R.id.widget_message, text)
        }

        private fun toggleIntent(context: Context, widget: Int, index: Int): PendingIntent {
            val i = Intent(context, LightsWidget::class.java)
                .setAction(ACTION_TOGGLE)
                .putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, widget)
                .putExtra(EXTRA_INDEX, index)
                // Distinct per button, so the extras are not shared.
                .setData("prmp-widget://$widget/$index".toUri())
            return PendingIntent.getBroadcast(context, 0, i, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
        }

        private fun configureIntent(context: Context, widget: Int): PendingIntent {
            val i = Intent(context, LightsWidgetConfigure::class.java)
                .putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, widget)
                .setData("prmp-widget://$widget/configure".toUri())
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            return PendingIntent.getActivity(context, 0, i, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
        }
    }
}
