package app.aveu.night.ui.tv.screens

import app.aveu.night.ui.icons.SfIcons

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import app.aveu.night.BuildConfig
import app.aveu.night.R
import app.aveu.night.data.AppUpdateChecker
import app.aveu.night.data.settings.AppSettings
import app.aveu.night.data.stats.LiveListening
import app.aveu.night.data.sources.SourceKind
import app.aveu.night.data.sources.SourceConfig
import app.aveu.night.data.sources.SourceRegistry
import app.aveu.night.data.settings.TvSettings
import app.aveu.night.ui.MainViewModel
import app.aveu.night.ui.tv.TvAppMark
import app.aveu.night.ui.tv.audio.TvSpatialAudioEngine
import app.aveu.night.ui.tv.components.TvChromePinned
import app.aveu.night.ui.tv.components.TvListHeader
import app.aveu.night.ui.tv.components.TvListRow
import app.aveu.night.ui.tv.dialogs.TvAboutDialog
import app.aveu.night.ui.tv.dialogs.TvEqualizerDialog
import app.aveu.night.ui.tv.dialogs.TvLyricsSourcesDialog
import app.aveu.night.ui.tv.dialogs.TvRefreshRateDialog
import app.aveu.night.ui.tv.dialogs.TvScrobbleDialog
import app.aveu.night.data.settings.TvPlayerStyle
import app.aveu.night.ui.tv.dialogs.TvThemeDialog
import app.aveu.night.ui.tv.dialogs.TvUpdateDialog
import app.aveu.night.ui.tv.display.TvRefreshRateController
import app.aveu.night.ui.tv.personalization.AppThemeOption
import app.aveu.night.ui.tv.theme.TvDimensions
import app.aveu.night.ui.tv.theme.TvGlass
import app.aveu.night.ui.tv.theme.TvType
import kotlinx.coroutines.launch

// Discord Rich Presence is hidden on TV for now; TvDiscordDialog is kept for when it returns.
private enum class SettingsSheet { Theme, RefreshRate, Equalizer, Scrobbling, LyricsSources, Update, About }

private const val DefaultBlurb = "Playback, sound and display preferences for aveu on this TV."

/**
 * Settings, as tvOS lays it out: the app on the left with a plain description of
 * whatever row has focus, the grouped rows on the right. Values are written out
 * ("On", "6 s") and change in place on select; rows that need a choice open one.
 */
@Composable
fun TvSettingsScreen(
    viewModel: MainViewModel,
    onOpenAccount: () -> Unit,
    onRunSetupAgain: () -> Unit,
    modifier: Modifier = Modifier,
) {
    TvChromePinned()
    val signedIn by viewModel.signedIn.collectAsState()
    val account by viewModel.account.collectAsState()
    val offlineOnlyMode by AppSettings.offlineOnlyMode.collectAsState()
    val nightlyUpdates by AppSettings.nightlyUpdatesEnabled.collectAsState()
    val shareListening by LiveListening.enabled.collectAsState()
    val sources by SourceRegistry.configs.collectAsState()
    val signatureEnabled by AppSettings.signatureApiEnabled.collectAsState()
    val hideAiMusic by AppSettings.hideAiMusic.collectAsState()
    val downloadListenedSongs by AppSettings.downloadListenedSongs.collectAsState()

    val automix by AppSettings.smartFadeEnabled.collectAsState()
    val automixModelStates by app.aveu.night.playback.smart.AutomixModels.states.collectAsState()
    val automixModelSources by app.aveu.night.playback.smart.AutomixModels.sourceUrls.collectAsState()
    val crossfade by AppSettings.crossfadeSeconds.collectAsState()
    val autoplay by AppSettings.autoplay.collectAsState()
    val skipSilence by AppSettings.skipSilence.collectAsState()
    val eqEnabled by AppSettings.equalizerEnabled.collectAsState()
    val spatial by TvSettings.spatialAudioEnabled.collectAsState()
    val loudness by AppSettings.loudnessNormalization.collectAsState()
    val usbDac by AppSettings.preferUsbDac.collectAsState()
    val syncedLyrics by AppSettings.syncedLyrics.collectAsState()
    val lyricsSources by AppSettings.lyricsSources.collectAsState()
    val canvas by AppSettings.animatedCanvas.collectAsState()
    val canvasOverCellular by AppSettings.canvasOverCellular.collectAsState()
    val lyricsCanvas by TvSettings.tvLyricsCanvasEnabled.collectAsState()
    val nerdStats by AppSettings.showNerdStats.collectAsState()
    val themeId by TvSettings.tvTheme.collectAsState()
    val playerStyle by TvSettings.tvPlayerStyle.collectAsState()
    val uiScale by TvSettings.tvUiScale.collectAsState()
    val refreshRate by TvRefreshRateController.preference.collectAsState()
    val reduceMotion by AppSettings.reduceAnimation.collectAsState()
    val reduceTransparency by AppSettings.reduceDynamicBlur.collectAsState()

    var blurb by remember { mutableStateOf(DefaultBlurb) }
    var sheet by remember { mutableStateOf<SettingsSheet?>(null) }
    var sourceModel by remember { mutableStateOf<app.aveu.night.playback.smart.AutomixModels.Model?>(null) }
    var sourceDraft by remember { mutableStateOf("") }
    var addonToConfigure by remember { mutableStateOf<SourceConfig?>(null) }
    var addonUrl by remember { mutableStateOf("") }
    var addonError by remember { mutableStateOf<String?>(null) }
    var addonChecking by remember { mutableStateOf(false) }
    var invalidSource by remember { mutableStateOf(false) }
    var deleteModel by remember { mutableStateOf<app.aveu.night.playback.smart.AutomixModels.Model?>(null) }
    val update by AppUpdateChecker.available.collectAsState()
    val updateScope = rememberCoroutineScope()

    Row(
        modifier = modifier
            .fillMaxSize()
            .padding(top = TvDimensions.ContentTop),
    ) {
        Column(
            modifier = Modifier
                .weight(0.42f)
                .fillMaxHeight()
                .padding(horizontal = 32.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.Center,
        ) {
            TvAppMark(size = 120.dp)
            Spacer(modifier = Modifier.height(22.dp))
            AnimatedContent(
                targetState = blurb,
                transitionSpec = { fadeIn().togetherWith(fadeOut()) },
                label = "settingsBlurb",
            ) { text ->
                Text(
                    text = text,
                    style = TvType.Callout,
                    color = TvGlass.TextSecondary,
                    textAlign = TextAlign.Center,
                    modifier = Modifier.widthIn(max = 272.dp),
                )
            }
        }

        LazyColumn(
            modifier = Modifier
                .weight(0.58f)
                .fillMaxHeight(),
            contentPadding = PaddingValues(end = TvDimensions.SafeMarginHorizontal, bottom = 38.dp),
            verticalArrangement = Arrangement.spacedBy(5.dp),
        ) {
            item { TvListHeader("Account") }
            item {
                TvListRow(
                    title = "YouTube Music",
                    leadingIcon = SfIcons.Person,
                    value = if (signedIn) account?.name ?: "Signed In" else "Sign In",
                    onFocused = { blurb = "Your library, playlists and recommendations come from this account." },
                    onClick = onOpenAccount,
                )
            }
            item { TvListHeader("Playback") }
            item {
                TvListRow(
                    title = "Automix",
                    leadingIcon = SfIcons.Shuffle,
                    value = onOff(automix),
                    onFocused = { blurb = "Blends one song into the next, matched to their tempo." },
                    onClick = { AppSettings.setSmartFadeEnabled(!automix) },
                )
            }
            app.aveu.night.playback.smart.AutomixModels.all.forEach { model ->
                val state = automixModelStates[model.fileName]
                    ?: app.aveu.night.playback.smart.AutomixModels.ModelState.Missing
                item {
                    val title = stringResource(
                        if (model == app.aveu.night.playback.smart.AutomixModels.BEAT) {
                            R.string.automix_model_beat
                        } else {
                            R.string.automix_model_vocals
                        },
                    )
                    val status = when (state) {
                        app.aveu.night.playback.smart.AutomixModels.ModelState.Missing ->
                            stringResource(R.string.automix_model_install, (model.bytes / 1_000_000).toInt())
                        app.aveu.night.playback.smart.AutomixModels.ModelState.Ready ->
                            stringResource(R.string.automix_model_installed, (model.bytes / 1_000_000).toInt())
                        app.aveu.night.playback.smart.AutomixModels.ModelState.Failed ->
                            stringResource(R.string.automix_model_failed_single)
                        is app.aveu.night.playback.smart.AutomixModels.ModelState.Downloading ->
                            stringResource(R.string.automix_model_installing, (state.fraction * 100).toInt())
                    }
                    TvListRow(
                        title = title,
                        value = status,
                        onFocused = { blurb = "Install or remove this AI model separately. Downloads are verified before use." },
                        enabled = state !is app.aveu.night.playback.smart.AutomixModels.ModelState.Downloading,
                        onClick = when (state) {
                            app.aveu.night.playback.smart.AutomixModels.ModelState.Missing,
                            app.aveu.night.playback.smart.AutomixModels.ModelState.Failed -> ({
                                app.aveu.night.playback.smart.AutomixModels.download(model)
                            })
                            app.aveu.night.playback.smart.AutomixModels.ModelState.Ready -> ({ deleteModel = model })
                            is app.aveu.night.playback.smart.AutomixModels.ModelState.Downloading -> ({})
                        },
                    )
                }
                item {
                    val source = automixModelSources[model.fileName]
                        ?: app.aveu.night.playback.smart.AutomixModels.sourceUrl(model)
                    val title = stringResource(
                        if (model == app.aveu.night.playback.smart.AutomixModels.BEAT) {
                            R.string.automix_model_beat
                        } else {
                            R.string.automix_model_vocals
                        },
                    )
                    TvListRow(
                        title = "$title source",
                        value = source.toHttpHostLabel(),
                        onFocused = { blurb = "Use a direct model provider URL or a GitHub release asset." },
                        onClick = {
                            sourceModel = model
                            sourceDraft = source
                            invalidSource = false
                        },
                    )
                }
            }
            item {
                TvListRow(
                    title = "Crossfade",
                    value = if (crossfade > 0) "$crossfade s" else "Off",
                    onFocused = { blurb = "Fades each song out as the next one fades in. Select to change the length." },
                    onClick = {
                        AppSettings.setCrossfadeSeconds(
                            when (crossfade) {
                                0 -> 3
                                3 -> 6
                                6 -> 10
                                else -> 0
                            },
                        )
                    },
                )
            }
            item {
                TvListRow(
                    title = "Autoplay",
                    value = onOff(autoplay),
                    onFocused = { blurb = "When the queue ends, keeps playing music similar to what you were listening to." },
                    onClick = { AppSettings.setAutoplay(!autoplay) },
                )
            }
            item {
                TvListRow(
                    title = "Skip Silence",
                    value = onOff(skipSilence),
                    onFocused = { blurb = "Skips over silent stretches at the start and end of songs." },
                    onClick = { AppSettings.setSkipSilence(!skipSilence) },
                )
            }

            item { TvListHeader("Sound") }
            item {
                TvListRow(
                    title = "Equalizer",
                    leadingIcon = SfIcons.GraphicEq,
                    value = onOff(eqEnabled),
                    onFocused = { blurb = "Shape the sound with presets or seven bands of your own." },
                    onClick = { sheet = SettingsSheet.Equalizer },
                )
            }
            item {
                TvListRow(
                    title = "Spatial Audio",
                    value = onOff(spatial),
                    onFocused = { blurb = "Widens stereo music using the TV's audio virtualizer, where it has one." },
                    onClick = {
                        TvSettings.setSpatialAudioEnabled(!spatial)
                        TvSpatialAudioEngine.setEnabled(!spatial)
                    },
                )
            }
            item {
                TvListRow(
                    title = "Sound Check",
                    value = onOff(loudness),
                    onFocused = { blurb = "Plays every song at the same perceived loudness." },
                    onClick = { AppSettings.setLoudnessNormalization(!loudness) },
                )
            }
            item {
                TvListRow(
                    title = "USB DAC",
                    value = onOff(usbDac),
                    onFocused = { blurb = "Sends audio straight to a connected USB DAC, unchanged, when one is attached." },
                    onClick = { AppSettings.setPreferUsbDac(!usbDac) },
                )
            }

            item { TvListHeader("Now Playing") }
            item {
                TvListRow(
                    title = "Synced Lyrics",
                    value = onOff(syncedLyrics),
                    onFocused = { blurb = "Lyrics that follow along with the song, line by line." },
                    onClick = { AppSettings.setSyncedLyrics(!syncedLyrics) },
                )
            }
            item {
                TvListRow(
                    title = "Lyrics Sources",
                    value = "${lyricsSources.size} On",
                    onFocused = { blurb = "Choose which lyric databases to ask, and in what order." },
                    onClick = { sheet = SettingsSheet.LyricsSources },
                )
            }
            item {
                TvListRow(
                    title = "Motion Artwork",
                    leadingIcon = SfIcons.Video,
                    value = onOff(canvas),
                    onFocused = { blurb = "Plays a song's looping video artwork behind the player, when it has one." },
                    onClick = { AppSettings.setAnimatedCanvas(!canvas) },
                )
            }
            if (canvas) item {
                TvListRow(
                    title = stringResource(R.string.animated_cover_cellular),
                    leadingIcon = SfIcons.SignalCellularAlt,
                    value = onOff(canvasOverCellular),
                    onClick = { AppSettings.setCanvasOverCellular(!canvasOverCellular) },
                )
            }
            item {
                TvListRow(
                    title = "Motion Artwork in Lyrics",
                    value = onOff(lyricsCanvas),
                    onFocused = { blurb = "Keeps the video artwork playing behind full-screen lyrics." },
                    onClick = { TvSettings.setTvLyricsCanvasEnabled(!lyricsCanvas) },
                )
            }
            item {
                TvListRow(
                    title = "Stats for Nerds",
                    value = onOff(nerdStats),
                    onFocused = { blurb = "Shows the codec, bitrate and sample rate of what's playing." },
                    onClick = { AppSettings.setShowNerdStats(!nerdStats) },
                )
            }

            item { TvListHeader("Display") }
            item {
                TvListRow(
                    title = "Appearance",
                    leadingIcon = SfIcons.Appearance,
                    value = AppThemeOption.fromId(themeId).title,
                    onFocused = { blurb = "The background behind aveu's pages." },
                    onClick = { sheet = SettingsSheet.Theme },
                )
            }
            item {
                TvListRow(
                    title = "Player Background",
                    value = playerStyle.label,
                    onFocused = { blurb = "What Now Playing shows behind the song: the artwork's colours, or AMOLED's pure black." },
                    onClick = {
                        val styles = TvPlayerStyle.entries
                        TvSettings.setTvPlayerStyle(styles[(playerStyle.ordinal + 1) % styles.size])
                    },
                )
            }
            item {
                TvListRow(
                    title = "Interface Size",
                    value = "${(uiScale * 100).toInt()}%",
                    onFocused = { blurb = "Makes everything larger or smaller. Select to step through sizes." },
                    onClick = {
                        val steps = listOf(0.8f, 0.9f, 1f, 1.1f, 1.2f, 1.3f)
                        val next = steps.firstOrNull { it > uiScale + 0.01f } ?: steps.first()
                        TvSettings.setTvUiScale(next)
                    },
                )
            }
            item {
                TvListRow(
                    title = "Refresh Rate",
                    value = refreshRate.label.substringBefore(" ("),
                    onFocused = { blurb = "How often the screen redraws while you browse." },
                    onClick = { sheet = SettingsSheet.RefreshRate },
                )
            }
            item {
                TvListRow(
                    title = "Reduce Motion",
                    value = onOff(reduceMotion),
                    onFocused = { blurb = "Calms the moving background and other decorative animation." },
                    onClick = { AppSettings.setReduceAnimation(!reduceMotion) },
                )
            }
            item {
                TvListRow(
                    title = "Reduce Transparency",
                    value = onOff(reduceTransparency),
                    onFocused = { blurb = "Replaces blurred backgrounds with solid ones. Helps on slower TVs." },
                    onClick = { AppSettings.setReduceDynamicBlur(!reduceTransparency) },
                )
            }

            item { TvListHeader("Sources") }
            sources.filter { it.kind == SourceKind.YOUTUBE || it.kind == SourceKind.ADDON }.forEach { source ->
                item(key = source.id) {
                    val youtubeDetail = stringResource(R.string.youtube_music_source_detail)
                    TvListRow(
                        title = source.displayName,
                        leadingIcon = if (source.kind == SourceKind.YOUTUBE) SfIcons.PlayCircle else SfIcons.Extension,
                        value = if (source.isComplete) onOff(source.enabled) else "Off · setup required",
                        onFocused = {
                            blurb = when {
                                source.kind == SourceKind.YOUTUBE -> youtubeDetail
                                source.isComplete -> source.baseUrl.toHttpHostLabel()
                                else -> "Enter an add-on URL to use this source."
                            }
                        },
                        onClick = {
                            if (source.isComplete) {
                                SourceRegistry.setEnabled(source.id, !source.enabled)
                            } else {
                                addonToConfigure = source
                                addonUrl = source.baseUrl
                                addonError = null
                            }
                        },
                    )
                }
            }

            item { TvListHeader("Connections") }
            item {
                TvListRow(
                    title = "Scrobbling",
                    onFocused = { blurb = "Last.fm and ListenBrainz." },
                    onClick = { sheet = SettingsSheet.Scrobbling },
                )
            }

            item { TvListHeader("Miscellaneous") }
            item {
                val detail = stringResource(R.string.artist_signatures_subtitle)
                TvListRow(
                    title = stringResource(R.string.artist_signatures),
                    value = onOff(signatureEnabled),
                    onFocused = { blurb = detail },
                    onClick = { AppSettings.setSignatureApiEnabled(!signatureEnabled) },
                )
            }
            item {
                val detail = stringResource(R.string.offline_only_mode_subtitle)
                TvListRow(
                    title = stringResource(R.string.offline_only_mode),
                    leadingIcon = SfIcons.CloudOff,
                    value = onOff(offlineOnlyMode),
                    onFocused = { blurb = detail },
                    onClick = { AppSettings.setOfflineOnlyMode(!offlineOnlyMode) },
                )
            }
            item {
                val title = stringResource(R.string.download_listened_songs)
                val subtitle = stringResource(R.string.download_listened_songs_subtitle)
                TvListRow(
                    title = title,
                    leadingIcon = SfIcons.Download,
                    value = onOff(downloadListenedSongs),
                    onFocused = { blurb = subtitle },
                    onClick = { AppSettings.setDownloadListenedSongs(!downloadListenedSongs) },
                )
            }
            item {
                val title = stringResource(R.string.hide_ai_music)
                val subtitle = stringResource(R.string.hide_ai_music_subtitle)
                TvListRow(
                    title = title,
                    leadingIcon = SfIcons.MusicOff,
                    value = onOff(hideAiMusic),
                    onFocused = { blurb = subtitle },
                    onClick = { AppSettings.setHideAiMusic(!hideAiMusic) },
                )
            }

            item {
                val detail = stringResource(R.string.share_listening_status_detail)
                TvListRow(
                    title = stringResource(R.string.share_listening_status),
                    value = onOff(shareListening),
                    onFocused = { blurb = detail },
                    onClick = { LiveListening.setEnabled(!shareListening) },
                )
            }
            item { TvListHeader("Software updates") }
            item {
                val nightlyTitle = stringResource(R.string.nightly_updates)
                val nightlySubtitle = stringResource(R.string.nightly_updates_subtitle)
                TvListRow(
                    title = nightlyTitle,
                    leadingIcon = SfIcons.Download,
                    value = onOff(nightlyUpdates),
                    onFocused = { blurb = nightlySubtitle },
                    onClick = {
                        val enabled = !nightlyUpdates
                        AppSettings.setNightlyUpdatesEnabled(enabled)
                        updateScope.launch { AppUpdateChecker.check() }
                    },
                )
            }
            if (update != null) {
                item {
                    TvListRow(
                        title = "Software Update",
                        value = "${update?.version.orEmpty()} Available",
                        onFocused = { blurb = "Download and install the new version of aveu for TV." },
                        onClick = { sheet = SettingsSheet.Update },
                    )
                }
            }
            item { TvListHeader("General") }
            item {
                TvListRow(
                    title = "Set Up Again",
                    onFocused = { blurb = "Go through the first-time setup again." },
                    onClick = onRunSetupAgain,
                )
            }
            item {
                TvListRow(
                    title = "About",
                    leadingIcon = SfIcons.Info,
                    value = BuildConfig.VERSION_NAME,
                    onFocused = { blurb = DefaultBlurb },
                    onClick = { sheet = SettingsSheet.About },
                )
            }
        }
    }

    when (sheet) {
        SettingsSheet.Theme -> TvThemeDialog(onDismiss = { sheet = null })
        SettingsSheet.RefreshRate -> TvRefreshRateDialog(onDismiss = { sheet = null })
        SettingsSheet.Equalizer -> TvEqualizerDialog(onDismiss = { sheet = null })
        SettingsSheet.Scrobbling -> TvScrobbleDialog(onDismiss = { sheet = null })
        SettingsSheet.LyricsSources -> TvLyricsSourcesDialog(onDismiss = { sheet = null })
        SettingsSheet.Update -> update?.let { TvUpdateDialog(update = it, onDismiss = { sheet = null }) }
        SettingsSheet.About -> TvAboutDialog(onDismiss = { sheet = null })
        null -> Unit
    }

    deleteModel?.let { model ->
        AlertDialog(
            onDismissRequest = { deleteModel = null },
            title = { Text(stringResource(R.string.automix_model_delete_title)) },
            text = {
                Text(
                    stringResource(
                        R.string.automix_model_delete_warning,
                        (model.bytes / 1_000_000).toInt(),
                    ),
                )
            },
            confirmButton = {
                TextButton(onClick = {
                    deleteModel = null
                    AppSettings.setSmartFadeEnabled(false)
                    app.aveu.night.playback.smart.AutomixModels.delete(model)
                }) { Text(stringResource(R.string.delete)) }
            },
            dismissButton = {
                TextButton(onClick = { deleteModel = null }) { Text(stringResource(R.string.cancel)) }
            },
        )
    }

    addonToConfigure?.let { addon ->
        AlertDialog(
            onDismissRequest = { if (!addonChecking) addonToConfigure = null },
            title = { Text(addon.displayName) },
            text = {
                OutlinedTextField(
                    value = addonUrl,
                    onValueChange = { addonUrl = it; addonError = null },
                    label = { Text("Add-on URL") },
                    singleLine = true,
                    enabled = !addonChecking,
                    isError = addonError != null,
                    supportingText = if (addonError != null) { { Text(addonError.orEmpty()) } } else null,
                )
            },
            confirmButton = {
                TextButton(
                    enabled = addonUrl.isNotBlank() && !addonChecking,
                    onClick = {
                        addonChecking = true
                        updateScope.launch {
                            val result = SourceRegistry.identify(addonUrl.trim(), addon)
                            val source = result.getOrNull()
                            when {
                                source?.kind != SourceKind.ADDON ->
                                    addonError = result.exceptionOrNull()?.message ?: "This URL is not an audio add-on."
                                source.requiresDifferentClientAuth ->
                                    addonError = "This source requires authorization from another client."
                                SourceRegistry.duplicateOf(source.baseUrl, addon.id) != null ->
                                    addonError = "This source is already configured."
                                else -> {
                                    SourceRegistry.update(source.copy(enabled = true))
                                    addonToConfigure = null
                                }
                            }
                            addonChecking = false
                        }
                    },
                ) { Text(stringResource(R.string.save)) }
            },
            dismissButton = {
                TextButton(enabled = !addonChecking, onClick = { addonToConfigure = null }) {
                    Text(stringResource(R.string.cancel))
                }
            },
        )
    }

    sourceModel?.let { model ->
        AlertDialog(
            onDismissRequest = { sourceModel = null },
            title = { Text(stringResource(R.string.automix_model_source_title)) },
            text = {
                androidx.compose.foundation.layout.Column {
                    Text(stringResource(R.string.automix_model_source_message))
                    OutlinedTextField(
                        value = sourceDraft,
                        onValueChange = { sourceDraft = it; invalidSource = false },
                        label = { Text(stringResource(R.string.automix_model_source_hint)) },
                        singleLine = true,
                        isError = invalidSource,
                        supportingText = if (invalidSource) {
                            { Text(stringResource(R.string.automix_model_source_invalid)) }
                        } else null,
                    )
                }
            },
            confirmButton = {
                TextButton(onClick = {
                    if (app.aveu.night.playback.smart.AutomixModels.setSourceUrl(model, sourceDraft)) {
                        sourceModel = null
                    } else {
                        invalidSource = true
                    }
                }) { Text(stringResource(R.string.save)) }
            },
            dismissButton = {
                Row {
                    TextButton(onClick = {
                        app.aveu.night.playback.smart.AutomixModels.resetSourceUrl(model)
                        sourceDraft = app.aveu.night.playback.smart.AutomixModels.defaultSourceUrl(model)
                        invalidSource = false
                    }) { Text(stringResource(R.string.automix_model_source_reset)) }
                    TextButton(onClick = { sourceModel = null }) { Text(stringResource(R.string.cancel)) }
                }
            },
        )
    }
}

private fun onOff(value: Boolean) = if (value) "On" else "Off"

private fun String.toHttpHostLabel(): String =
    removePrefix("https://").substringBefore('/').takeIf(String::isNotBlank) ?: "Custom URL"
