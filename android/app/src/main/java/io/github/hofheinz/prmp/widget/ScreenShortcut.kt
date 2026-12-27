package io.github.hofheinz.prmp.widget

import android.graphics.Bitmap
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Icon
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Canvas
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.graphics.drawscope.CanvasDrawScope
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.painter.Painter
import androidx.compose.ui.graphics.vector.rememberVectorPainter
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.core.content.pm.ShortcutInfoCompat
import androidx.core.content.pm.ShortcutManagerCompat
import androidx.core.graphics.drawable.IconCompat
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.parts
import io.github.hofheinz.prmp.ui.AppScreen
import io.github.hofheinz.prmp.ui.theme.PrmpTheme
import io.github.hofheinz.prmp.ui.theme.SystemBarsLikeTheme

/**
 * The home screen's widget list has an entry of the app for one icon that
 * opens a screen of it: this asks which one, and hands the launcher the
 * shortcut.
 */
class ScreenShortcut : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        // Backing out adds nothing.
        setResult(RESULT_CANCELED)
        val parts = app.repository.status.value.parts
        setContent {
            SystemBarsLikeTheme(this)
            PrmpTheme {
                Surface(color = MaterialTheme.colorScheme.background) {
                    Box(Modifier.fillMaxSize().safeDrawingPadding(), contentAlignment = Alignment.TopCenter) {
                        ScreenChooser(AppScreen.entries.filter { it.offered(parts) }, ::done)
                    }
                }
            }
        }
    }

    private fun done(screen: AppScreen, icon: Bitmap) {
        val shortcut = ShortcutInfoCompat.Builder(this, "screen-${screen.key}")
            .setShortLabel(getString(screen.label))
            .setIcon(IconCompat.createWithAdaptiveBitmap(icon))
            .setIntent(screen.intent(this))
            .build()
        setResult(RESULT_OK, ShortcutManagerCompat.createShortcutResultIntent(this, shortcut))
        finish()
    }
}

/** The [screens] to choose from; [onChosen] with the icon for the home screen. */
@Composable
internal fun ScreenChooser(screens: List<AppScreen>, onChosen: (AppScreen, Bitmap) -> Unit) {
    val density = LocalDensity.current
    Column(Modifier.widthIn(max = 640.dp).fillMaxSize()) {
        Text(stringResource(R.string.screen_shortcut_title), style = MaterialTheme.typography.headlineSmall, modifier = Modifier.padding(16.dp))
        Text(
            stringResource(R.string.screen_shortcut_text),
            style = MaterialTheme.typography.bodyMedium,
            modifier = Modifier.padding(start = 16.dp, end = 16.dp, bottom = 8.dp),
        )
        LazyColumn(Modifier.weight(1f)) {
            items(screens, key = { it.key }) { s ->
                val painter = rememberVectorPainter(s.icon)
                ListItem(
                    leadingContent = { Icon(painter, null, tint = MaterialTheme.colorScheme.primary) },
                    headlineContent = { Text(stringResource(s.label)) },
                    modifier = Modifier.clickable { onChosen(s, launcherIcon(painter, density)) },
                )
            }
        }
    }
}

/** [painter] in the colours of the app's own icon, for the launcher to cut to its shape (108 dp, the inner 66 always seen). */
internal fun launcherIcon(painter: Painter, density: Density): Bitmap {
    val size = with(density) { 108.dp.roundToPx() }
    val inner = with(density) { 44.dp.toPx() }
    val bitmap = ImageBitmap(size, size)
    CanvasDrawScope().draw(density, LayoutDirection.Ltr, Canvas(bitmap), Size(size.toFloat(), size.toFloat())) {
        drawRect(Color(0xFF1B2A3A))
        translate((size - inner) / 2, (size - inner) / 2) {
            with(painter) { draw(Size(inner, inner), colorFilter = ColorFilter.tint(Color.White)) }
        }
    }
    return bitmap.asAndroidBitmap()
}
