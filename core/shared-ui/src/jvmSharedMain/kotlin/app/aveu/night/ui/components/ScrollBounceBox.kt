package app.aveu.night.ui.components

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.interaction.InteractionSource
import androidx.compose.foundation.interaction.PressInteraction
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.onVisibilityChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.aveu.night.ui.player.PlayerSettings
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.launch

/** A spring on entry, with a press-in response for interactive cards. */
@Composable
internal fun ScrollBounceBox(
    modifier: Modifier = Modifier,
    interactionSource: InteractionSource? = null,
    content: @Composable BoxScope.() -> Unit,
) {
    val reduceMotion by PlayerSettings.reduceAnimation.collectAsStateWithLifecycle()
    val entryScale = remember { Animatable(1f) }
    val entryAlpha = remember { Animatable(1f) }
    val entryOffsetY = remember { Animatable(0f) }
    val entryOffset = with(LocalDensity.current) { 14.dp.toPx() }
    val entryOvershootOffset = with(LocalDensity.current) { (-2).dp.toPx() }
    var visible by remember { mutableStateOf(false) }
    var entry by remember { mutableIntStateOf(0) }
    var pressed by remember { mutableStateOf(false) }

    LaunchedEffect(entry, reduceMotion) {
        if (reduceMotion || entry == 0) {
            entryScale.snapTo(1f)
            entryAlpha.snapTo(1f)
            entryOffsetY.snapTo(0f)
            return@LaunchedEffect
        }
        entryScale.snapTo(0.88f)
        entryAlpha.snapTo(0.58f)
        entryOffsetY.snapTo(entryOffset)
        coroutineScope {
            launch {
                entryScale.animateTo(1.075f, spring(dampingRatio = 0.46f, stiffness = 360f))
                entryScale.animateTo(1f, spring(dampingRatio = 0.62f, stiffness = 430f))
            }
            launch {
                entryOffsetY.animateTo(entryOvershootOffset, spring(dampingRatio = 0.48f, stiffness = 360f))
                entryOffsetY.animateTo(0f, spring(dampingRatio = 0.62f, stiffness = 430f))
            }
            launch { entryAlpha.animateTo(1f, tween(durationMillis = 160)) }
        }
    }

    LaunchedEffect(interactionSource) {
        interactionSource?.interactions?.collect { interaction ->
            when (interaction) {
                is PressInteraction.Press -> pressed = true
                is PressInteraction.Release, is PressInteraction.Cancel -> pressed = false
            }
        }
    }
    val pressScale by animateFloatAsState(
        targetValue = if (pressed && !reduceMotion) 0.94f else 1f,
        animationSpec = spring(stiffness = Spring.StiffnessMediumLow),
        label = "moodCardPressScale",
    )

    Box(
        modifier = modifier
            .onVisibilityChanged(minFractionVisible = 0.24f) { nowVisible ->
                if (nowVisible && !visible) entry++
                visible = nowVisible
            }
            .graphicsLayer {
                scaleX = entryScale.value * pressScale
                scaleY = entryScale.value * pressScale
                alpha = entryAlpha.value
                translationY = entryOffsetY.value
            },
        content = content,
    )
}
