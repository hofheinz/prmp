package io.github.hofheinz.prmp.widget

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.view.View
import android.widget.RemoteViews
import androidx.core.content.edit
import androidx.core.net.toUri
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.LightsInfo
import io.github.hofheinz.prmp.app
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.Json

/** A button on the widget: a group (or room) by ID, or a light by IEEE address. */
@Serializable
data class WidgetButton(val kind: String, val id: String, val label: String) {
    companion object {
        const val GROUP = "group"
        const val LIGHT = "light"
    }
}

/** On, off, or not known (player out of reach, light gone). */
enum class Lit { ON, OFF, UNKNOWN }

/** The buttons of each widget, kept on this device. */
object WidgetStore {
    private const val PREFS = "lights_widget"
    private val json = Json { ignoreUnknownKeys = true }
    private val ser = ListSerializer(WidgetButton.serializer())

    fun load(context: Context, widget: Int): List<WidgetButton> =
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString("w$widget", null)
            ?.let { runCatching { json.decodeFromString(ser, it) }.getOrNull() }
            .orEmpty()

    fun save(context: Context, widget: Int, buttons: List<WidgetButton>) {
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit { putString("w$widget", json.encodeToString(ser, buttons)) }
    }

    fun delete(context: Context, widget: Int) {
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit { remove("w$widget") }
    }
}

/** Whether [b] is on, by the player's lights state. */
fun LightsInfo.lit(b: WidgetButton): Lit = when (b.kind) {
    WidgetButton.GROUP -> groups.firstOrNull { it.id.toString() == b.id }?.let { if (it.state.on) Lit.ON else Lit.OFF }
    else -> devices.firstOrNull { it.ieee == b.id }?.state?.let { if (it.on) Lit.ON else Lit.OFF }
} ?: Lit.UNKNOWN

/** The name the player's control endpoint knows [b] by; null: gone. */
fun LightsInfo.target(b: WidgetButton): String? = when (b.kind) {
    WidgetButton.GROUP -> groups.firstOrNull { it.id.toString() == b.id }?.name
    else -> devices.firstOrNull { it.ieee == b.id }?.name
}

/**
 * The home-screen widget: one button per chosen light, room or group; a tap
 * switches it on or off on the player. The buttons show the state as the
 * player last reported it.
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
            val button = WidgetStore.load(context, widget).getOrNull(index) ?: return
            background { toggle(context, widget, button) }
        } else {
            super.onReceive(context, intent)
        }
    }

    /** Work off the main thread, the process kept alive until done (at most ~10 s). */
    private fun background(block: suspend () -> Unit) {
        val pending = goAsync()
        scope.launch {
            try {
                withTimeoutOrNull(9_000) { block() }
            } finally {
                pending.finish()
            }
        }
    }

    companion object {
        const val ACTION_TOGGLE = "io.github.hofheinz.prmp.widget.TOGGLE"
        private const val EXTRA_INDEX = "index"
        private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)

        /** Buttons per row. */
        private const val COLUMNS = 3

        fun ids(context: Context): IntArray =
            AppWidgetManager.getInstance(context).getAppWidgetIds(ComponentName(context, LightsWidget::class.java))

        /** Draw all widgets again with fresh states (after a change in the app). */
        fun refreshAll(context: Context) {
            val ids = ids(context)
            if (ids.isNotEmpty()) scope.launch { withTimeoutOrNull(9_000) { refresh(context, ids) } }
        }

        private suspend fun lights(context: Context): LightsInfo? = try {
            context.app.repository.api?.lights()
        } catch (e: Exception) {
            if (e is kotlinx.coroutines.CancellationException) throw e
            null
        }

        suspend fun refresh(context: Context, ids: IntArray) {
            // Drawn at once from what is known, then with the player's states.
            ids.forEach { draw(context, it, null) }
            val info = lights(context) ?: return
            ids.forEach { draw(context, it, info) }
        }

        private suspend fun toggle(context: Context, widget: Int, b: WidgetButton) {
            val api = context.app.repository.api
            val info = lights(context)
            val target = info?.target(b)
            if (api == null || info == null || target == null) {
                draw(context, widget, info)
                return
            }
            val on = info.lit(b) != Lit.ON
            // Show the new state at once; the player's answer follows.
            draw(context, widget, info, b to (if (on) Lit.ON else Lit.OFF))
            try {
                api.controlLight(target, on = on)
            } catch (e: Exception) {
                if (e is kotlinx.coroutines.CancellationException) throw e
            }
            delay(600)
            draw(context, widget, lights(context))
        }

        private fun draw(context: Context, widget: Int, info: LightsInfo?, override: Pair<WidgetButton, Lit>? = null) {
            val buttons = WidgetStore.load(context, widget)
            val views = RemoteViews(context.packageName, R.layout.widget_lights)
            views.removeAllViews(R.id.widget_rows)
            val paired = context.app.repository.api != null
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
                    bv.setTextViewText(R.id.widget_button, b.label)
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
                    bv.setContentDescription(
                        R.id.widget_button,
                        context.getString(if (lit == Lit.ON) R.string.widget_lights_on else R.string.widget_lights_off, b.label),
                    )
                    bv.setOnClickPendingIntent(R.id.widget_button, toggleIntent(context, widget, index))
                    rowViews.addView(R.id.widget_row, bv)
                }
                views.addView(R.id.widget_rows, rowViews)
            }
            AppWidgetManager.getInstance(context).updateAppWidget(widget, views)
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
