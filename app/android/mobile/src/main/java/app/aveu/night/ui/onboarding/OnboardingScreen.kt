package app.aveu.night.ui.onboarding

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.isImeVisible
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.aveu.night.R
import app.aveu.night.data.settings.AppSettings
import app.aveu.night.data.stats.LiveListening
import app.aveu.night.data.AppUpdateChecker
import app.aveu.night.data.settings.ThemeMode
import app.aveu.night.playback.smart.AutomixModels
import app.aveu.night.sharedui.resources.Res
import app.aveu.night.sharedui.resources.ic_google_g
import org.jetbrains.compose.resources.painterResource
import kotlinx.coroutines.launch
import app.aveu.night.ui.icons.AveuIcons
import app.aveu.night.ui.icons.AveuBrand
import app.aveu.night.ui.player.MeshGradientBackground
import app.aveu.night.ui.player.MESH_CYCLE_MILLIS
import app.aveu.night.ui.player.MeshPalette
import app.aveu.night.ui.player.WelcomeMeshPalettes
import app.aveu.night.ui.player.cyclingMeshPalette
import kotlin.math.roundToInt

/**
 * The two welcome pages: a name for Listen Together, then the YouTube sign-in.
 *
 * Shown once — to new installs and, because the flag it sets is new, to anyone
 * updating from a build without it. The second page is skipped for an account
 * that is already signed in; asking somebody to connect what is connected
 * reads as the app having forgotten them.
 *
 * Always drawn dark, whatever the theme, for the same reason Replay is: the
 * mesh is colour, and white type is what sits on colour.
 */
@Composable
fun OnboardingScreen(
    signedIn: Boolean,
    initialName: String,
    /** Saves the party name. Called on Next, before the second page. */
    onNameChosen: (String) -> Unit,
    /** Opens the Google sign-in. The caller finishes onboarding once it lands. */
    onSignIn: () -> Unit,
    onFinish: () -> Unit,
    modifier: Modifier = Modifier,
) {
    var page by rememberSaveable { mutableIntStateOf(PAGE_NAME) }
    var name by rememberSaveable { mutableStateOf(initialName) }
    val focusManager = LocalFocusManager.current

    BackHandler(enabled = page > PAGE_NAME) { page-- }
    // "Sign in with Google" goes through the app's own sign-in WebView, raised
    // over this page; the account landing is what ends the welcome.
    LaunchedEffect(signedIn, page) {
        if (signedIn && page == PAGE_CONNECT) onFinish()
    }

    // The mesh never settles on one palette: each crossfade is as long as the
    // hold, so one runs straight into the next.
    val palette = cyclingMeshPalette(if (page == PAGE_NAME) WelcomeMeshPalettes else ConnectPalettes)

    Box(
        modifier
            .fillMaxSize()
            .background(Color.Black)
            // Swallows every touch the pages don't, so nothing reaches the app
            // laid out underneath — and a tap on the backdrop puts the keyboard
            // away, which is where a thumb goes to dismiss one.
            .pointerInput(Unit) { detectTapGestures { focusManager.clearFocus() } },
    ) {
        MeshGradientBackground(
            palette = palette,
            trackKey = page,
            continuous = true,
            driftMillis = 6_000,
            colorFadeMillis = MESH_CYCLE_MILLIS,
        )
        // The mesh carries its own light scrim for a player's controls; two
        // full-width buttons and a paragraph want the foot of it a shade deeper.
        Box(
            Modifier
                .fillMaxSize()
                .background(
                    Brush.verticalGradient(
                        0f to Color.Black.copy(alpha = 0.05f),
                        0.55f to Color.Transparent,
                        1f to Color.Black.copy(alpha = 0.45f),
                    ),
                ),
        )

        AnimatedContent(
            targetState = page,
            transitionSpec = {
                val forward = targetState > initialState
                val slide = tween<IntOffset>(420)
                (slideInHorizontally(slide) { if (forward) it / 3 else -it / 3 } + fadeIn(tween(320, 100)))
                    .togetherWith(
                        slideOutHorizontally(slide) { if (forward) -it / 3 else it / 3 } + fadeOut(tween(200)),
                    )
            },
            label = "onboardingPage",
            modifier = Modifier
                .fillMaxSize()
                .systemBarsPadding()
                .imePadding(),
        ) { shown ->
            OnboardingPage {
                when (shown) {
                    PAGE_NAME -> NamePage(
                        name = name,
                        onNameChange = { name = it.take(NAME_LIMIT) },
                        onNext = next@{
                            val chosen = name.trim()
                            if (chosen.isEmpty()) return@next
                            focusManager.clearFocus()
                            onNameChosen(chosen)
                            page = PAGE_PREFERENCES
                        },
                    )
                    PAGE_PREFERENCES -> PreferencesPage(
                        onBack = { page = PAGE_NAME },
                        onNext = { if (signedIn) onFinish() else page = PAGE_CONNECT },
                    )
                    else -> ConnectPage(
                        onBack = { page = PAGE_PREFERENCES },
                        onSignIn = onSignIn,
                        onSkip = onFinish,
                    )
                }
            }
        }
    }
}

/** The column every page is laid out in, capped so a tablet doesn't stretch it. */
@Composable
private fun OnboardingPage(content: @Composable ColumnScope.() -> Unit) {
    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
        Column(
            Modifier
                .fillMaxSize()
                .widthIn(max = 520.dp)
                .padding(horizontal = 28.dp),
            content = content,
        )
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun ColumnScope.NamePage(
    name: String,
    onNameChange: (String) -> Unit,
    onNext: () -> Unit,
) {
    // With the keyboard up there is room for the title or the logo, not both;
    // the title is the one that says where you are.
    val keyboardUp = WindowInsets.isImeVisible
    AnimatedVisibility(
        visible = !keyboardUp,
        enter = fadeIn() + expandVertically(),
        exit = fadeOut() + shrinkVertically(),
    ) {
        Column {
            Spacer(Modifier.height(56.dp))
            Icon(
                imageVector = AveuBrand.Mark,
                contentDescription = "aveu",
                tint = Color.White,
                modifier = Modifier.size(62.dp),
            )
        }
    }
    Spacer(Modifier.height(24.dp))
    val context = LocalContext.current
    val phrases = remember(context) { context.resources.getStringArray(R.array.onboarding_phrases) }
    var phraseIndex by rememberSaveable { mutableIntStateOf(0) }
    LaunchedEffect(phrases) {
        while (phrases.isNotEmpty()) {
            kotlinx.coroutines.delay(PHRASE_INTERVAL_MS)
            phraseIndex = (phraseIndex + 1) % phrases.size
        }
    }
    AnimatedContent(
        targetState = phrases.getOrElse(phraseIndex) { stringResource(R.string.onboarding_title) },
        transitionSpec = {
            (fadeIn(tween(260)) + slideInVertically(tween(360)) { it / 4 })
                .togetherWith(fadeOut(tween(180)) + slideOutVertically(tween(260)) { -it / 5 })
        },
        label = "onboardingPhrase",
        modifier = Modifier.heightIn(min = 102.dp),
    ) { phrase -> Title(phrase) }

    Spacer(Modifier.weight(1f))

    Text(
        text = stringResource(R.string.onboarding_name_prompt),
        style = MaterialTheme.typography.titleMedium,
        fontSize = 17.sp,
        color = Color.White.copy(alpha = 0.78f),
        modifier = Modifier.padding(start = 4.dp),
    )
    Spacer(Modifier.height(12.dp))
    NameField(value = name, onValueChange = onNameChange, onDone = onNext)
    Spacer(Modifier.height(10.dp))
    Text(
        text = stringResource(R.string.onboarding_name_footer),
        style = MaterialTheme.typography.bodyMedium,
        color = Color.White.copy(alpha = 0.55f),
        modifier = Modifier.padding(horizontal = 4.dp),
    )
    Spacer(Modifier.height(28.dp))
    PillButton(
        label = stringResource(R.string.onboarding_next),
        onClick = onNext,
        enabled = name.isNotBlank(),
        primary = true,
    )
    Spacer(Modifier.height(16.dp))
}

@Composable
private fun ColumnScope.PreferencesPage(onBack: () -> Unit, onNext: () -> Unit) {
    val offlineOnly by AppSettings.offlineOnlyMode.collectAsStateWithLifecycle()
    val keepPlaylistsUpdated by AppSettings.syncDownloadedPlaylists.collectAsStateWithLifecycle()
    val downloadListenedSongs by AppSettings.downloadListenedSongs.collectAsStateWithLifecycle()
    val wifiOnly by AppSettings.wifiOnlyDownloads.collectAsStateWithLifecycle()
    val listenTogether by AppSettings.showListenTogetherButton.collectAsStateWithLifecycle()
    val autoplay by AppSettings.autoplay.collectAsStateWithLifecycle()
    val avoidRepeats by AppSettings.dontRepeatSuggestions.collectAsStateWithLifecycle()
    val cellularCanvas by AppSettings.canvasOverCellular.collectAsStateWithLifecycle()
    val nightly by AppSettings.nightlyUpdatesEnabled.collectAsStateWithLifecycle()
    val shareListening by LiveListening.enabled.collectAsStateWithLifecycle()
    val updateScope = rememberCoroutineScope()
    val models by AppSettings.automixModelDownloadsEnabled.collectAsStateWithLifecycle()
    val appearance by AppSettings.themeMode.collectAsStateWithLifecycle()
    val navigationBarScale by AppSettings.navigationBarScale.collectAsStateWithLifecycle()
    val navigationTextScale by AppSettings.navigationTextScale.collectAsStateWithLifecycle()
    val miniPlayerScale by AppSettings.miniPlayerScale.collectAsStateWithLifecycle()
    val showListScrollbar by AppSettings.showListScrollbar.collectAsStateWithLifecycle()

    Spacer(Modifier.height(16.dp))
    BackButton(onBack)
    Spacer(Modifier.height(16.dp))
    Title(stringResource(R.string.onboarding_preferences_title))
    Spacer(Modifier.height(8.dp))
    Text(
        text = stringResource(R.string.onboarding_preferences_body),
        style = MaterialTheme.typography.bodyMedium,
        color = Color.White.copy(alpha = 0.72f),
    )
    Spacer(Modifier.height(16.dp))
    Column(
        Modifier
            .weight(1f)
            .verticalScroll(rememberScrollState()),
        verticalArrangement = Arrangement.spacedBy(7.dp),
    ) {
        Text(
            text = stringResource(R.string.appearance),
            color = Color.White.copy(alpha = 0.76f),
            style = MaterialTheme.typography.labelLarge,
            modifier = Modifier.padding(start = 4.dp, top = 3.dp),
        )
        Row(
            Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(18.dp))
                .background(Color.White.copy(alpha = 0.12f))
                .padding(4.dp),
            horizontalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            ThemeMode.entries.forEach { mode ->
                val selected = appearance == mode
                Text(
                    text = stringResource(
                        when (mode) {
                            ThemeMode.SYSTEM -> R.string.theme_system
                            ThemeMode.LIGHT -> R.string.theme_light
                            ThemeMode.DARK -> R.string.theme_dark
                        },
                    ),
                    color = if (selected) Color.Black else Color.White,
                    style = MaterialTheme.typography.labelLarge,
                    textAlign = TextAlign.Center,
                    modifier = Modifier
                        .weight(1f)
                        .clip(RoundedCornerShape(14.dp))
                        .background(if (selected) Color.White else Color.Transparent)
                        .clickable { AppSettings.setThemeMode(mode) }
                        .padding(vertical = 10.dp),
                )
            }
        }
        SetupSlider(
            title = stringResource(R.string.navigation_bar_size),
            subtitle = stringResource(R.string.navigation_bar_size_subtitle),
            value = navigationBarScale,
            onValueChange = AppSettings::setNavigationBarScale,
        )
        SetupSlider(
            title = stringResource(R.string.navigation_text_size),
            subtitle = stringResource(R.string.navigation_text_size_subtitle),
            value = navigationTextScale,
            onValueChange = AppSettings::setNavigationTextScale,
            range = .8f..1.4f,
            steps = 5,
        )
        SetupSlider(
            title = stringResource(R.string.mini_player_size),
            subtitle = stringResource(R.string.mini_player_size_subtitle),
            value = miniPlayerScale,
            onValueChange = AppSettings::setMiniPlayerScale,
        )
        SetupToggle(
            title = stringResource(R.string.list_scrollbar),
            subtitle = stringResource(R.string.list_scrollbar_subtitle),
            checked = showListScrollbar,
            onCheckedChange = AppSettings::setShowListScrollbar,
        )
        SetupToggle(
            title = stringResource(R.string.sync_downloaded_playlists),
            subtitle = stringResource(R.string.onboarding_keep_playlists_detail),
            checked = keepPlaylistsUpdated,
            onCheckedChange = AppSettings::setSyncDownloadedPlaylists,
        )
        SetupToggle(
            title = stringResource(R.string.wifi_only_downloads),
            subtitle = stringResource(R.string.onboarding_wifi_downloads_detail),
            checked = wifiOnly,
            onCheckedChange = AppSettings::setWifiOnlyDownloads,
        )
        SetupToggle(
            title = stringResource(R.string.download_listened_songs),
            subtitle = stringResource(R.string.download_listened_songs_subtitle),
            checked = downloadListenedSongs,
            onCheckedChange = AppSettings::setDownloadListenedSongs,
        )
        SetupToggle(
            title = stringResource(R.string.show_listen_together_button),
            subtitle = stringResource(R.string.show_listen_together_button_subtitle),
            checked = listenTogether,
            onCheckedChange = AppSettings::setShowListenTogetherButton,
        )
        SetupToggle(
            title = stringResource(R.string.onboarding_autoplay),
            subtitle = stringResource(R.string.onboarding_autoplay_detail),
            checked = autoplay,
            onCheckedChange = AppSettings::setAutoplay,
        )
        SetupToggle(
            title = stringResource(R.string.dont_repeat_songs),
            subtitle = stringResource(R.string.dont_repeat_songs_subtitle),
            checked = avoidRepeats,
            onCheckedChange = AppSettings::setDontRepeatSuggestions,
        )
        SetupToggle(
            title = stringResource(R.string.onboarding_cellular_canvas),
            subtitle = stringResource(R.string.onboarding_cellular_canvas_detail),
            checked = cellularCanvas,
            onCheckedChange = AppSettings::setCanvasOverCellular,
        )
        SetupToggle(
            title = stringResource(R.string.offline_only_mode),
            subtitle = stringResource(R.string.onboarding_offline_only_detail),
            checked = offlineOnly,
            onCheckedChange = AppSettings::setOfflineOnlyMode,
        )
        SetupToggle(
            title = stringResource(R.string.nightly_updates),
            subtitle = stringResource(R.string.nightly_updates_subtitle),
            checked = nightly,
            onCheckedChange = { enabled ->
                AppSettings.setNightlyUpdatesEnabled(enabled)
                updateScope.launch { AppUpdateChecker.check() }
            },
        )
        SetupToggle(
            title = stringResource(R.string.share_listening_status),
            subtitle = stringResource(R.string.share_listening_status_detail),
            checked = shareListening,
            onCheckedChange = LiveListening::setEnabled,
        )
        SetupToggle(
            title = stringResource(R.string.onboarding_models_title),
            subtitle = stringResource(R.string.onboarding_models_detail),
            checked = models,
            onCheckedChange = { enabled ->
                AppSettings.setAutomixModelDownloadsEnabled(enabled)
                if (enabled) AutomixModels.downloadMissing()
            },
        )
    }
    Spacer(Modifier.height(14.dp))
    PillButton(
        label = stringResource(R.string.onboarding_next),
        onClick = onNext,
        primary = true,
    )
    Spacer(Modifier.height(16.dp))
}

@Composable
private fun SetupSlider(
    title: String,
    subtitle: String,
    value: Float,
    onValueChange: (Float) -> Unit,
    range: ClosedFloatingPointRange<Float> = 1f..1.4f,
    steps: Int = 3,
) {
    Column(
        Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(18.dp))
            .background(Color.White.copy(alpha = 0.12f))
            .padding(horizontal = 14.dp, vertical = 10.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f).padding(end = 10.dp)) {
                Text(
                    text = title,
                    color = Color.White,
                    style = MaterialTheme.typography.bodyMedium,
                    fontWeight = FontWeight.SemiBold,
                )
                Text(
                    text = subtitle,
                    color = Color.White.copy(alpha = 0.68f),
                    style = MaterialTheme.typography.bodySmall,
                    lineHeight = 16.sp,
                )
            }
            Text(
                text = stringResource(R.string.size_percent, (value * 100).roundToInt()),
                color = Color.White.copy(alpha = 0.78f),
                style = MaterialTheme.typography.labelLarge,
            )
        }
        Slider(
            value = value,
            onValueChange = onValueChange,
            valueRange = range,
            steps = steps,
            colors = SliderDefaults.colors(
                thumbColor = Color.White,
                activeTrackColor = Color.White,
                inactiveTrackColor = Color.White.copy(alpha = 0.24f),
            ),
        )
    }
}

@Composable
private fun SetupToggle(
    title: String,
    subtitle: String,
    checked: Boolean,
    onCheckedChange: (Boolean) -> Unit,
) {
    Row(
        Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(18.dp))
            .background(Color.White.copy(alpha = 0.12f))
            .clickable { onCheckedChange(!checked) }
            .padding(start = 14.dp, end = 9.dp, top = 10.dp, bottom = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f).padding(end = 10.dp)) {
            Text(
                text = title,
                color = Color.White,
                style = MaterialTheme.typography.bodyMedium,
                fontWeight = FontWeight.SemiBold,
            )
            Text(
                text = subtitle,
                color = Color.White.copy(alpha = 0.68f),
                style = MaterialTheme.typography.bodySmall,
                lineHeight = 16.sp,
            )
        }
        Switch(
            checked = checked,
            onCheckedChange = onCheckedChange,
            colors = SwitchDefaults.colors(
                checkedThumbColor = Color.Black,
                checkedTrackColor = Color.White,
                uncheckedThumbColor = Color.White.copy(alpha = 0.85f),
                uncheckedTrackColor = Color.Black.copy(alpha = 0.26f),
                uncheckedBorderColor = Color.White.copy(alpha = 0.45f),
            ),
        )
    }
}

@Composable
private fun ColumnScope.ConnectPage(
    onBack: () -> Unit,
    onSignIn: () -> Unit,
    onSkip: () -> Unit,
) {
    Spacer(Modifier.height(16.dp))
    BackButton(onBack)
    Spacer(Modifier.height(20.dp))
    Title(stringResource(R.string.onboarding_connect_title))
    Spacer(Modifier.height(14.dp))
    Text(
        text = stringResource(R.string.onboarding_connect_body),
        style = MaterialTheme.typography.bodyLarge,
        fontSize = 17.sp,
        lineHeight = 23.sp,
        color = Color.White.copy(alpha = 0.72f),
    )

    Spacer(Modifier.weight(1f))

    PillButton(
        label = stringResource(R.string.onboarding_sign_in_google),
        onClick = onSignIn,
        primary = true,
        leading = {
            Image(
                painter = painterResource(Res.drawable.ic_google_g),
                contentDescription = null,
                modifier = Modifier.size(20.dp),
            )
        },
    )
    Spacer(Modifier.height(12.dp))
    PillButton(
        label = stringResource(R.string.onboarding_skip_sign_in),
        onClick = onSkip,
        primary = false,
    )
    Spacer(Modifier.height(16.dp))
}

/** Replay's heading, scaled up: the one line each page exists to say. */
@Composable
private fun Title(text: String) {
    Text(
        text = text,
        style = MaterialTheme.typography.displayLarge.copy(
            fontSize = 40.sp,
            lineHeight = 44.sp,
            letterSpacing = (-1.2).sp,
        ),
        color = Color.White,
    )
}

/**
 * The name, set in the heading's own face and weight so what you type reads
 * as part of the page rather than a form on top of it.
 */
@Composable
private fun NameField(value: String, onValueChange: (String) -> Unit, onDone: () -> Unit) {
    val style = MaterialTheme.typography.displayLarge.copy(
        fontSize = 26.sp,
        lineHeight = 30.sp,
        letterSpacing = (-0.6).sp,
        color = Color.White,
    )
    Box(
        Modifier
            .fillMaxWidth()
            .height(64.dp)
            .clip(CircleShape)
            .background(Color.White.copy(alpha = 0.14f))
            .padding(horizontal = 24.dp),
        contentAlignment = Alignment.CenterStart,
    ) {
        if (value.isEmpty()) {
            Text(
                text = stringResource(R.string.onboarding_name_hint),
                style = style,
                color = Color.White.copy(alpha = 0.38f),
                maxLines = 1,
            )
        }
        BasicTextField(
            value = value,
            onValueChange = onValueChange,
            singleLine = true,
            textStyle = style,
            cursorBrush = SolidColor(Color.White),
            keyboardOptions = KeyboardOptions(
                capitalization = KeyboardCapitalization.Words,
                autoCorrectEnabled = false,
                imeAction = ImeAction.Next,
            ),
            keyboardActions = KeyboardActions(onNext = { onDone() }),
            modifier = Modifier.fillMaxWidth(),
        )
    }
}

/**
 * A full-width capsule. Primary is white on the mesh, the way Apple Music's
 * own welcome sheet does it; secondary is the same shape in frosted white, so
 * the pair reads as a choice rather than a button and an afterthought.
 */
@Composable
private fun PillButton(
    label: String,
    onClick: () -> Unit,
    primary: Boolean,
    enabled: Boolean = true,
    leading: (@Composable () -> Unit)? = null,
) {
    val interaction = remember { MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    val scale by animateFloatAsState(if (pressed) 0.97f else 1f, spring(stiffness = 900f), label = "pillScale")
    val alpha by animateFloatAsState(if (enabled) 1f else 0.4f, tween(180), label = "pillAlpha")
    Row(
        Modifier
            .fillMaxWidth()
            .height(56.dp)
            .graphicsLayer {
                scaleX = scale
                scaleY = scale
                this.alpha = alpha
            }
            .clip(CircleShape)
            .background(if (primary) Color.White else Color.White.copy(alpha = 0.16f))
            .clickable(
                interactionSource = interaction,
                indication = null,
                enabled = enabled,
                onClick = onClick,
            ),
        horizontalArrangement = Arrangement.Center,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (leading != null) {
            leading()
            Spacer(Modifier.width(10.dp))
        }
        Text(
            text = label,
            style = MaterialTheme.typography.titleMedium,
            fontSize = 17.sp,
            fontWeight = FontWeight.W700,
            color = if (primary) Color.Black else Color.White,
            textAlign = TextAlign.Center,
            maxLines = 1,
        )
    }
}

@Composable
private fun BackButton(onClick: () -> Unit) {
    Box(
        Modifier
            .size(40.dp)
            .clip(CircleShape)
            .background(Color.White.copy(alpha = 0.16f))
            .clickable(onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        Icon(
            imageVector = AveuIcons.ChevronRight,
            contentDescription = stringResource(R.string.onboarding_back),
            tint = Color.White,
            modifier = Modifier
                .size(18.dp)
                .graphicsLayer { scaleX = -1f },
        )
    }
}

private const val PAGE_NAME = 0
private const val PAGE_PREFERENCES = 1
private const val PAGE_CONNECT = 2
private const val PHRASE_INTERVAL_MS = 3_000L

/** Long enough for a full name; the party server keeps the first 80. */
private const val NAME_LIMIT = 40

/** The account page keeps leaning into YouTube's red while it moves. */
private val ConnectPalettes = listOf(
    MeshPalette(listOf(Color(0xFFFF1E3C), Color(0xFFC2185B), Color(0xFFFF8F3D), Color(0xFF4A1C8C))),
    MeshPalette(listOf(Color(0xFFE53935), Color(0xFFFF6E40), Color(0xFFAD1457), Color(0xFF311B92))),
    MeshPalette(listOf(Color(0xFFFF3D00), Color(0xFFD81B60), Color(0xFF8E24AA), Color(0xFFB71C1C))),
    MeshPalette(listOf(Color(0xFFF50057), Color(0xFFFF9100), Color(0xFFC51162), Color(0xFF4527A0))),
)
