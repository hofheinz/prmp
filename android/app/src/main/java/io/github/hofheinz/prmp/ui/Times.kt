package io.github.hofheinz.prmp.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.platform.LocalLocale
import androidx.compose.ui.res.stringResource
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import io.github.hofheinz.prmp.R
import java.text.DateFormat
import java.text.SimpleDateFormat
import java.util.Calendar
import java.util.Date
import java.util.Locale
import java.util.TimeZone
import kotlinx.coroutines.delay

/** Unix seconds, renewed every [everyMs]. */
@Composable
fun rememberNow(everyMs: Long = 30_000): Long {
    val now by produceState(System.currentTimeMillis() / 1000) {
        while (true) {
            delay(everyMs)
            value = System.currentTimeMillis() / 1000
        }
    }
    return now
}

/** Runs [block] now and [everyMs] after it ended, over and over, while the app is on screen. */
@Composable
fun WhileShown(everyMs: Long, block: suspend () -> Unit) {
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    val latest by rememberUpdatedState(block)
    LaunchedEffect(lifecycle, everyMs) {
        lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
            while (true) {
                latest()
                delay(everyMs)
            }
        }
    }
}

/**
 * Whether times are shown with 24 hours, as set in Android (Settings →
 * Date & time), which the language's own format does not follow; set by
 * the app when it starts or comes back to the front.
 */
@Volatile
var clock24: Boolean? = null

/** Time of day of [t] (Unix seconds), short, in this device's format (12 or 24 hours) and time zone. */
fun clock(t: Long): String {
    val key = Triple(Locale.getDefault(), TimeZone.getDefault(), clock24)
    val (_, fmt) = clockFormat?.takeIf { it.first == key } ?: (key to newClockFormat(key.first, key.third)).also { clockFormat = it }
    return synchronized(fmt) { fmt.format(Date(t * 1000)) }
}

/** The format of [clock] for its settings: making one takes long, and lists show many times. */
@Volatile
private var clockFormat: Pair<Triple<Locale, TimeZone, Boolean?>, DateFormat>? = null

private fun newClockFormat(locale: Locale, hours24: Boolean?): DateFormat = when (hours24) {
    null -> DateFormat.getTimeInstance(DateFormat.SHORT, locale)
    else -> SimpleDateFormat(
        android.text.format.DateFormat.getBestDateTimePattern(locale, if (hours24) "Hm" else "hm"),
        locale,
    )
}

internal fun dayStart(t: Long): Long = Calendar.getInstance().run {
    timeInMillis = t * 1000
    set(Calendar.HOUR_OF_DAY, 0); set(Calendar.MINUTE, 0); set(Calendar.SECOND, 0); set(Calendar.MILLISECOND, 0)
    timeInMillis / 1000
}

/** Days from [today] to [day], both midnights; a change to or from summer time in between does not matter. */
internal fun daysBetween(today: Long, day: Long): Long = Math.floorDiv(day - today + 7200, 86400L)

/** "Today", "Tomorrow", else [weekday]; both are midnights. */
@Composable
internal fun dayLabel(day: Long, today: Long): String = when (daysBetween(today, day)) {
    0L -> stringResource(R.string.tv_guide_today)
    1L -> stringResource(R.string.tv_guide_tomorrow)
    else -> weekday(day)
}

/** "Mon 12 Jan", "Mo., 12. Jan.": the day of [t] (Unix seconds), as the language writes it. */
@Composable
fun weekday(t: Long): String {
    val locale = LocalLocale.current.platformLocale
    return SimpleDateFormat(android.text.format.DateFormat.getBestDateTimePattern(locale, "EEEdMMM"), locale).format(Date(t * 1000))
}

/** "12 Jan 2026": the date of [t] (Unix seconds), as this device writes it. */
fun date(t: Long): String = DateFormat.getDateInstance(DateFormat.MEDIUM).format(Date(t * 1000))

/** [date] and [clock] of [t] (Unix seconds). */
fun dateTime(t: Long): String = "${date(t)}, ${clock(t)}"
