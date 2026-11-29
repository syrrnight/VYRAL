package app.aveu.night

import android.animation.ValueAnimator
import android.content.Intent
import androidx.activity.ComponentActivity
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.ClipOp
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.vector.rememberVectorPainter
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.unit.dp
import app.aveu.night.data.settings.AppSettings
import app.aveu.night.ui.haptics.Haptic
import app.aveu.night.ui.haptics.rememberHaptics
import app.aveu.night.ui.icons.AveuBrand
import kotlin.math.PI
import kotlin.math.hypot
import kotlin.math.sin

internal fun ComponentActivity.shouldPlayAveuIntro(): Boolean {
    val launch = intent ?: return false
    return ValueAnimator.areAnimatorsEnabled() && !AppSettings.reduceAnimation.value &&
        (launch.hasCategory(Intent.CATEGORY_LAUNCHER) ||
            launch.hasCategory(Intent.CATEGORY_LEANBACK_LAUNCHER))
}

private const val INTRO_MS = 1950f
private val beatTimes = floatArrayOf(600f, 870f, 1140f)
private val entrance = CubicBezierEasing(0.2f, 1.45f, 0.4f, 1f)

@Composable
internal fun AveuSplash(hapticFeedback: Boolean, onFinished: () -> Unit) {
    val haptics = if (hapticFeedback) rememberHaptics() else null
    val elapsed = remember { mutableFloatStateOf(0f) }
    val revealPath = remember { Path() }
    val logo = rememberVectorPainter(AveuBrand.Mark)
    val ink = remember { ColorFilter.tint(Color.Black) }

    LaunchedEffect(Unit) {
        var previousFrame = withFrameNanos { it }
        while (elapsed.floatValue < INTRO_MS) {
            val frame = withFrameNanos { it }
            val before = elapsed.floatValue
            // Hold onto the rhythm if a cold start drops frames.
            val after = (before + ((frame - previousFrame) / 1_000_000f).coerceAtMost(40f))
                .coerceAtMost(INTRO_MS)
            previousFrame = frame
            elapsed.floatValue = after
            if (beatTimes.any { it > before && it <= after }) haptics?.play(Haptic.Slam)
        }
        onFinished()
    }

    Canvas(
        Modifier.fillMaxSize().pointerInput(Unit) {
            awaitPointerEventScope {
                while (true) awaitPointerEvent().changes.forEach { it.consume() }
            }
        },
    ) {
        val time = elapsed.floatValue
        val radius = 53.dp.toPx().coerceAtMost(size.minDimension * 0.2f)
        val cover = hypot(size.width, size.height) * 0.51f
        val zoom = progress(time, 1290f, 1740f)
        val discRadius = radius * entrance.transform(progress(time, 0f, 450f)) +
            (cover - radius) * zoom * zoom * zoom
        val pulse = beatTimes.maxOf { beat ->
            val cycle = progress(time, beat - 82f, beat + 122f)
            sin(PI * cycle).toFloat()
        }

        revealPath.reset()
        val reveal = easeOut(progress(time, 1650f, INTRO_MS))
        if (reveal > 0f) revealPath.addOval(Rect(center, cover * reveal))
        clipPath(revealPath, ClipOp.Difference) {
            drawRect(Color.Black)
            for (beat in beatTimes) {
                val ripple = (time - beat) / 545f
                if (ripple !in 0f..1f) continue
                drawCircle(
                    color = Color.White.copy(alpha = 0.56f * (1f - ripple)),
                    radius = radius * (1f + 2.45f * easeOut(ripple)),
                    style = Stroke(width = (2.5f - ripple).dp.toPx()),
                )
            }

            val orbitAlpha = progress(time, 160f, 420f) * (1f - zoom)
            if (orbitAlpha > 0f) {
                val orbitRadius = radius * (1.24f + 0.07f * pulse)
                drawArc(
                    color = Color.White.copy(alpha = 0.62f * orbitAlpha),
                    startAngle = -120f + time * 0.38f,
                    sweepAngle = 102f,
                    useCenter = false,
                    topLeft = center - Offset(orbitRadius, orbitRadius),
                    size = Size(orbitRadius * 2f, orbitRadius * 2f),
                    style = Stroke(width = 1.8.dp.toPx(), cap = StrokeCap.Round),
                )
            }

            val pulsedRadius = discRadius * (1f + 0.12f * pulse)
            if (pulsedRadius > 0f) drawCircle(Color.White, radius = pulsedRadius)
            val entry = progress(time, 85f, 540f)
            val glyphSize = pulsedRadius * 1.65f * easeOut(entry)
            if (glyphSize > 0f) {
                val spin = -150f * (1f - easeOut(entry)) + 30f * zoom
                rotate(spin, center) {
                    translate(center.x - glyphSize / 2f, center.y - glyphSize / 2f) {
                        with(logo) { draw(Size(glyphSize, glyphSize), colorFilter = ink) }
                    }
                }
            }
        }
    }
}

private fun progress(time: Float, start: Float, end: Float) =
    ((time - start) / (end - start)).coerceIn(0f, 1f)

private fun easeOut(progress: Float): Float {
    val remaining = 1f - progress
    return 1f - remaining * remaining * remaining
}
