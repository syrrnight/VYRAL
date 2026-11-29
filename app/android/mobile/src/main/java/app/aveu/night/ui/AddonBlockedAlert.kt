package app.aveu.night.ui

import androidx.compose.runtime.Composable
import androidx.compose.ui.res.stringResource
import app.aveu.night.R
import app.aveu.night.data.model.Song
import app.aveu.night.data.settings.AppSettings
import app.aveu.night.data.settings.AudioQuality
import app.aveu.night.data.sources.SourceRegistry
import app.aveu.night.ui.components.InfoAlert
import dev.chrisbanes.haze.HazeState

/**
 * Says why an addon row in the search results won't play, in an alert rather
 * than a toast, because the answer names the setting to change and a toast is
 * gone before it can be read.
 *
 * The message names the connection and quality ceiling the listener chose.
 */
@Composable
fun AddonBlockedAlert(hazeState: HazeState, song: Song, onDismiss: () -> Unit) {
    val addon = SourceRegistry.parseTrackKey(song.videoId)
        ?.let { (configId, _) -> SourceRegistry.config(configId)?.displayName }
        ?: stringResource(R.string.search_source_addons)
    val metered = AppSettings.meteredConnection.value == true
    val chosen = if (metered) AppSettings.audioQualityCellular.value else AppSettings.audioQualityWifi.value
    val message = stringResource(
        R.string.addon_blocked_quality,
        stringResource(if (metered) R.string.mobile_data else R.string.wifi),
        stringResource(chosen.labelRes),
        addon,
    )
    InfoAlert(
        hazeState = hazeState,
        title = stringResource(R.string.addon_blocked_title),
        description = message,
        onDismiss = onDismiss,
    )
}

private val AudioQuality.labelRes: Int
    get() = when (this) {
        AudioQuality.LOW -> R.string.low
        AudioQuality.MEDIUM -> R.string.medium
        AudioQuality.HIGH -> R.string.high
        AudioQuality.LOSSLESS -> R.string.lossless
    }
