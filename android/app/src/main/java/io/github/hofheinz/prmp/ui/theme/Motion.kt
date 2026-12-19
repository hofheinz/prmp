package io.github.hofheinz.prmp.ui.theme

import androidx.compose.animation.AnimatedContentTransitionScope
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.ExitTransition
import androidx.compose.animation.core.FiniteAnimationSpec
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.expandVertically
import androidx.compose.animation.shrinkVertically
import androidx.compose.runtime.Composable
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.navigation.NavBackStackEntry
import io.github.hofheinz.prmp.data.Animations

/** How much moves on screen, as set in Settings → Appearance. */
val LocalAnimations = staticCompositionLocalOf { Animations.NORMAL }

/** Duration of the fades with [Animations.REDUCED]. */
private const val SHORT_MS = 120

/** Changing screens (and going back, also with the back gesture). */
object ScreenTransitions {
    // Normal: as Navigation does by default, a crossfade of 700 ms.
    private const val NORMAL_MS = 700

    fun enter(a: Animations): AnimatedContentTransitionScope<NavBackStackEntry>.() -> EnterTransition = when (a) {
        Animations.NORMAL -> ({ fadeIn(tween(NORMAL_MS)) })
        Animations.REDUCED -> ({ fadeIn(tween(SHORT_MS)) })
        Animations.OFF -> ({ EnterTransition.None })
    }

    fun exit(a: Animations): AnimatedContentTransitionScope<NavBackStackEntry>.() -> ExitTransition = when (a) {
        Animations.NORMAL -> ({ fadeOut(tween(NORMAL_MS)) })
        Animations.REDUCED -> ({ fadeOut(tween(SHORT_MS)) })
        Animations.OFF -> ({ ExitTransition.None })
    }
}

/**
 * A decorative animation's spec: [normal] as it is, with
 * [Animations.REDUCED] at most a short tween ([slide]s not at all), and
 * with [Animations.OFF] none.
 */
@Composable
@ReadOnlyComposable
fun <T> motion(normal: FiniteAnimationSpec<T>, slide: Boolean = false): FiniteAnimationSpec<T> = when (LocalAnimations.current) {
    Animations.NORMAL -> normal
    Animations.REDUCED -> if (slide) snap() else tween(SHORT_MS)
    Animations.OFF -> snap()
}

/** Whether entries may move into place (slide) in lists. */
@Composable
@ReadOnlyComposable
fun listsMove(): Boolean = LocalAnimations.current == Animations.NORMAL

/** Fades in and out for things that appear and go ([Animations.OFF]: none). */
@Composable
@ReadOnlyComposable
fun appear(): EnterTransition = if (LocalAnimations.current == Animations.OFF) EnterTransition.None else fadeIn(motion(tween(300)))

/** The counterpart of [appear]. */
@Composable
@ReadOnlyComposable
fun disappear(): ExitTransition = if (LocalAnimations.current == Animations.OFF) ExitTransition.None else fadeOut(motion(tween(300)))

/** Details opening below an entry: as usual, or with fewer animations just fading in, or at once. */
@Composable
@ReadOnlyComposable
fun unfold(): EnterTransition = when (LocalAnimations.current) {
    Animations.NORMAL -> fadeIn() + expandVertically()
    Animations.REDUCED -> fadeIn(tween(SHORT_MS))
    Animations.OFF -> EnterTransition.None
}

/** The counterpart of [unfold]. */
@Composable
@ReadOnlyComposable
fun fold(): ExitTransition = when (LocalAnimations.current) {
    Animations.NORMAL -> fadeOut() + shrinkVertically()
    Animations.REDUCED -> fadeOut(tween(SHORT_MS))
    Animations.OFF -> ExitTransition.None
}
