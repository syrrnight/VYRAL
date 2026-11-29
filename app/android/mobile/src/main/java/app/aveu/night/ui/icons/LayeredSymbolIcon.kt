package app.aveu.night.ui.icons

import androidx.compose.foundation.interaction.InteractionSource
import androidx.compose.foundation.interaction.PressInteraction
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.onVisibilityChanged
import androidx.compose.ui.unit.Dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.aveu.night.data.settings.AppSettings
import com.composables.sfsymbols.SfEffectScope
import com.composables.sfsymbols.SfRenderingMode
import com.composables.sfsymbols.SfSymbol
import com.composables.sfsymbols.SfSymbolEffect
import com.composables.sfsymbols.SfSymbolIcon
import com.composables.sfsymbols.SfWeight

private val layerBounce = SfSymbolEffect.Bounce(scope = SfEffectScope.ByLayer)
private val pressInward = SfSymbolEffect.Scale(up = false, returns = true)

@Composable
internal fun LayeredSymbolIcon(
    symbol: SfSymbol,
    contentDescription: String?,
    size: Dp,
    tint: Color,
    modifier: Modifier = Modifier,
    active: Boolean = false,
    interactionSource: InteractionSource? = null,
    bounceOnPress: Boolean = false,
    monochrome: Boolean = false,
) {
    val reduceAnimation by AppSettings.reduceAnimation.collectAsStateWithLifecycle()
    var visible by remember { mutableStateOf(false) }
    var effect by remember { mutableStateOf<SfSymbolEffect>(layerBounce) }
    var activation by remember { mutableIntStateOf(0) }
    LaunchedEffect(active) {
        if (active && visible) {
            effect = layerBounce
            activation++
        }
    }
    if (interactionSource != null) {
        LaunchedEffect(interactionSource) {
            interactionSource.interactions.collect {
                if (it is PressInteraction.Press) {
                    effect = if (bounceOnPress) layerBounce else pressInward
                    activation++
                }
            }
        }
    }
    SfSymbolIcon(
        symbol = symbol,
        contentDescription = contentDescription,
        size = size,
        tint = tint,
        modifier = modifier.onVisibilityChanged(minFractionVisible = 0.6f) { nowVisible ->
            visible = nowVisible
            if (nowVisible) {
                effect = layerBounce
                activation++
            }
        },
        weight = SfWeight.Bold,
        mode = if (monochrome) SfRenderingMode.Monochrome else SfRenderingMode.Hierarchical,
        effect = if (reduceAnimation || !visible) null else effect,
        trigger = activation,
    )
}

@Composable
internal fun LayeredSymbolIcon(
    icon: ImageVector,
    size: Dp,
    tint: Color,
    modifier: Modifier = Modifier,
    active: Boolean = false,
    interactionSource: InteractionSource? = null,
    bounceOnPress: Boolean = false,
    monochrome: Boolean = false,
) {
    val symbol = remember(icon) {
        icon.name.takeIf { it.startsWith("Monochrome.SF") }
            ?.removePrefix("Monochrome.")?.removeSuffix(".bold")?.let { SfSymbol.named(it) }
    }
    if (symbol == null) {
        Icon(icon, contentDescription = null, tint = tint, modifier = modifier.size(size))
    } else {
        LayeredSymbolIcon(
            symbol = symbol,
            contentDescription = null,
            size = size,
            tint = tint,
            modifier = modifier,
            active = active,
            interactionSource = interactionSource,
            bounceOnPress = bounceOnPress,
            monochrome = monochrome,
        )
    }
}
