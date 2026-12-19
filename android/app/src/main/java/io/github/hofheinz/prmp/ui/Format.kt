package io.github.hofheinz.prmp.ui

import androidx.annotation.PluralsRes
import androidx.compose.runtime.Composable
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.ui.res.pluralStringResource

/**
 * A count in its words: [id]'s form for [n] ("1 track", "3 tracks"), with
 * [n] as the text's first argument. Texts with several counts put
 * together one such piece per count.
 */
@Composable
@ReadOnlyComposable
fun plural(@PluralsRes id: Int, n: Int): String = pluralStringResource(id, n, n)

/** [plural] for a count kept as a [Long] (the player's statistics). */
@Composable
@ReadOnlyComposable
fun plural(@PluralsRes id: Int, n: Long): String = pluralStringResource(id, quantity(n), n)

/** [plural] outside composition. */
fun android.content.res.Resources.plural(@PluralsRes id: Int, n: Int): String = getQuantityString(id, n, n)

/** [plural] outside composition, from a context (a view model's application). */
fun android.content.Context.plural(@PluralsRes id: Int, n: Int): String = resources.plural(id, n)

/** A count as a plural quantity; past [Int.MAX_VALUE] it stays "many". */
private fun quantity(n: Long): Int = n.coerceIn(0L, Int.MAX_VALUE.toLong()).toInt()

/** "3:07", or "1:02:03" for an hour or more. */
fun formatDuration(ms: Long?): String {
    if (ms == null || ms < 0) return "–:––"
    val total = ms / 1000
    val h = total / 3600
    val m = (total % 3600) / 60
    val s = total % 60
    return if (h > 0) "%d:%02d:%02d".format(h, m, s) else "%d:%02d".format(m, s)
}

/** Open a web page in the browser (falls back to a message with the URL). */
fun openUrl(ctx: android.content.Context, url: String) {
    try {
        ctx.startActivity(android.content.Intent(android.content.Intent.ACTION_VIEW, android.net.Uri.parse(url)))
    } catch (_: android.content.ActivityNotFoundException) {
        android.widget.Toast.makeText(ctx, url, android.widget.Toast.LENGTH_LONG).show()
    }
}

/** Open this app's page in Android's settings, where a permission refused for good can be turned on. */
fun openAppSettings(ctx: android.content.Context) {
    val intent = android.content.Intent(
        android.provider.Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
        android.net.Uri.fromParts("package", ctx.packageName, null),
    )
    try {
        ctx.startActivity(intent)
    } catch (_: android.content.ActivityNotFoundException) {
        // No such page (some TV boxes and custom ROMs): nothing to open.
    }
}

/**
 * Open a system picker (choose or save a file). Some devices have none
 * (TV boxes, stripped-down builds): that is said instead of the app
 * crashing.
 */
fun <I> androidx.activity.result.ActivityResultLauncher<I>.launchPicker(ctx: android.content.Context, input: I) {
    try {
        launch(input)
    } catch (_: android.content.ActivityNotFoundException) {
        android.widget.Toast.makeText(ctx, ctx.getString(io.github.hofheinz.prmp.R.string.no_file_picker), android.widget.Toast.LENGTH_LONG).show()
    }
}
