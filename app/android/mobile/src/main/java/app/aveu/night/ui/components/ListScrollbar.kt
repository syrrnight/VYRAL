package app.aveu.night.ui.components

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import app.aveu.night.R
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.receiveAsFlow
import kotlin.math.roundToInt

internal data class ScrollbarGeometry(val thumbTop: Float, val thumbHeight: Float) {
    fun fractionAt(pointerY: Float, grabOffset: Float, trackHeight: Float): Float {
        val travel = trackHeight - thumbHeight
        return if (travel > 0f && pointerY.isFinite()) {
            ((pointerY - grabOffset) / travel).coerceIn(0f, 1f)
        } else 0f
    }
}

internal fun scrollbarGeometry(
    firstItem: Float,
    visibleItems: Float,
    totalItems: Int,
    trackHeight: Float,
    minThumb: Float,
): ScrollbarGeometry? {
    if (totalItems <= 0 || visibleItems <= 0f || visibleItems >= totalItems ||
        !firstItem.isFinite() || !visibleItems.isFinite() || trackHeight <= 0f
    ) return null
    val thumbHeight = (trackHeight * visibleItems / totalItems).coerceAtLeast(minThumb).coerceAtMost(trackHeight)
    val fraction = (firstItem / (totalItems - visibleItems)).coerceIn(0f, 1f)
    return ScrollbarGeometry(fraction * (trackHeight - thumbHeight), thumbHeight)
}

internal fun scrollbarTarget(fraction: Float, visibleItems: Float, totalItems: Int): Float =
    if (fraction.isFinite()) fraction.coerceIn(0f, 1f) * (totalItems - visibleItems).coerceAtLeast(0f) else 0f

private data class ScrollbarPosition(val firstItem: Float, val visibleItems: Float, val totalItems: Int)

@Composable
internal fun ListScrollbar(
    state: LazyListState,
    modifier: Modifier = Modifier,
    color: Color = MaterialTheme.colorScheme.onSurface,
) {
    var trackHeight by remember { mutableFloatStateOf(0f) }
    val minThumb = with(LocalDensity.current) { 48.dp.toPx() }
    val rtl = LocalLayoutDirection.current == LayoutDirection.Rtl
    val label = stringResource(R.string.list_scrollbar)
    val targets = remember(state) { Channel<Float>(Channel.CONFLATED) }
    val position by remember(state) {
        derivedStateOf {
            val layout = state.layoutInfo
            val visible = layout.visibleItemsInfo.filter {
                it.size > 0 && it.offset + it.size > layout.viewportStartOffset && it.offset < layout.viewportEndOffset
            }
            val first = visible.firstOrNull()
            val last = visible.lastOrNull()
            if (first == null || last == null || (!state.canScrollBackward && !state.canScrollForward)) null
            else {
                val start = first.index + ((layout.viewportStartOffset - first.offset).toFloat() / first.size).coerceIn(0f, 1f)
                val end = last.index + ((layout.viewportEndOffset - last.offset).toFloat() / last.size).coerceIn(0f, 1f)
                val span = end - start
                val offset = when {
                    !state.canScrollBackward -> 0f
                    !state.canScrollForward -> layout.totalItemsCount - span
                    else -> start
                }
                ScrollbarPosition(offset, span, layout.totalItemsCount)
            }
        }
    }
    val geometry = position?.let {
        scrollbarGeometry(it.firstItem, it.visibleItems, it.totalItems, trackHeight, minThumb)
    }
    val currentGeometry by rememberUpdatedState(geometry)
    val currentPosition by rememberUpdatedState(position)
    LaunchedEffect(state, targets) {
        targets.receiveAsFlow().collectLatest { fraction ->
            val metrics = currentPosition ?: return@collectLatest
            val layout = state.layoutInfo
            val count = layout.totalItemsCount
            if (count == 0) return@collectLatest
            val target = scrollbarTarget(fraction, metrics.visibleItems, count)
            val index = if (fraction >= 1f) count - 1 else target.toInt().coerceIn(0, count - 1)
            val itemSize = (layout.visibleItemsInfo.firstOrNull { it.index == index }
                ?: layout.visibleItemsInfo.lastOrNull { it.size > 0 })?.size ?: 0
            val offset = if (fraction <= 0f || fraction >= 1f) 0 else ((target - index) * itemSize).roundToInt()
            state.scrollToItem(index, offset)
        }
    }
    Canvas(
        modifier
            .fillMaxHeight()
            .width(24.dp)
            .onSizeChanged { trackHeight = it.height.toFloat() }
            .semantics {
                if (geometry != null) {
                    contentDescription = label
                    progressBarRangeInfo = ProgressBarRangeInfo(
                        geometry.fractionAt(geometry.thumbTop, 0f, trackHeight), 0f..1f,
                    )
                    setProgress { value ->
                        if (value.isFinite()) targets.trySend(value.coerceIn(0f, 1f)).isSuccess else false
                    }
                }
            }
            .pointerInput(state) {
                awaitEachGesture {
                    val down = awaitFirstDown(requireUnconsumed = false)
                    val thumb = currentGeometry ?: return@awaitEachGesture
                    val grab = if (down.position.y in thumb.thumbTop..(thumb.thumbTop + thumb.thumbHeight)) {
                        (down.position.y - thumb.thumbTop) / thumb.thumbHeight
                    } else 0.5f
                    down.consume()
                    targets.trySend(thumb.fractionAt(down.position.y, grab * thumb.thumbHeight, size.height.toFloat()))
                    do {
                        val change = awaitPointerEvent().changes.firstOrNull { it.id == down.id } ?: break
                        if (change.pressed) {
                            change.consume()
                            val current = currentGeometry ?: break
                            targets.trySend(current.fractionAt(change.position.y, grab * current.thumbHeight, size.height.toFloat()))
                        }
                    } while (change.pressed)
                }
            },
    ) {
        val thumb = geometry ?: return@Canvas
        val width = 4.dp.toPx()
        val x = if (rtl) 3.dp.toPx() else size.width - 3.dp.toPx() - width
        drawRoundRect(color.copy(alpha = 0.10f), Offset(x, 0f), Size(width, size.height), CornerRadius(width))
        drawRoundRect(color.copy(alpha = 0.65f), Offset(x, thumb.thumbTop), Size(width, thumb.thumbHeight), CornerRadius(width))
    }
}
