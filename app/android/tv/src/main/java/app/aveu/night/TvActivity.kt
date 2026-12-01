package app.aveu.night

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.viewModels
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.getValue
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.core.splashscreen.SplashScreen.Companion.installSplashScreen
import androidx.core.content.ContextCompat
import androidx.core.view.WindowCompat
import app.aveu.night.data.listentogether.JamInviteLink
import app.aveu.night.data.settings.AppSettings
import app.aveu.night.playback.MusicLink
import app.aveu.night.playback.PlayerDeepLink
import app.aveu.night.playback.rememberMediaController
import app.aveu.night.playback.rememberPlayerState
import app.aveu.night.ui.MainViewModel
import app.aveu.night.ui.theme.AveuTheme
import app.aveu.night.ui.tv.TvApp
import app.aveu.night.ui.tv.display.TvRefreshRateController
import app.aveu.night.ui.tv.theme.AveuTvTheme

/**
 * Dedicated TV Activity for Android TV, Google TV, and Fire TV devices.
 * Launched via `android.intent.category.LEANBACK_LAUNCHER`.
 */
class TvActivity : ComponentActivity() {

    private val viewModel: MainViewModel by viewModels()

    override fun onCreate(savedInstanceState: Bundle?) {
        installSplashScreen()
        super.onCreate(savedInstanceState)
        consumeLinks(intent)

        // Attach TV Refresh Rate and Display Controller
        TvRefreshRateController.attach(this)

        // Make window full edge-to-edge for 1080p/4K television screens
        WindowCompat.setDecorFitsSystemWindows(window, false)
        window.addFlags(WindowManager.LayoutParams.FLAG_DRAWS_SYSTEM_BAR_BACKGROUNDS)

        val playIntro = savedInstanceState == null && shouldPlayAveuIntro()
        setContent {
            var showIntro by remember { mutableStateOf(playIntro) }
            val offlineOnly by AppSettings.offlineOnlyMode.collectAsState()
            val offlineMediaPermissions = rememberLauncherForActivityResult(
                ActivityResultContracts.RequestMultiplePermissions(),
            ) {
                viewModel.loadHome()
                viewModel.loadExplore()
            }
            LaunchedEffect(offlineOnly) {
                if (!offlineOnly) return@LaunchedEffect
                val wanted = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                    listOf(Manifest.permission.READ_MEDIA_AUDIO, Manifest.permission.READ_MEDIA_VIDEO)
                } else {
                    listOf(Manifest.permission.READ_EXTERNAL_STORAGE)
                }
                val missing = wanted.filter {
                    ContextCompat.checkSelfPermission(this@TvActivity, it) != PackageManager.PERMISSION_GRANTED
                }
                if (missing.isNotEmpty()) offlineMediaPermissions.launch(missing.toTypedArray())
            }
            AveuTvTheme {
                // Apply the phone’s type scale to shared lyrics and mood cards.
                AveuTheme(darkTheme = true) {
                    val mediaController = rememberMediaController()
                    val playerState = rememberPlayerState(mediaController)

                    Box(Modifier.fillMaxSize().onPreviewKeyEvent { showIntro }) {
                        TvApp(
                            viewModel = viewModel,
                            mediaController = mediaController,
                            playerState = playerState,
                        )
                        if (showIntro) AveuSplash(hapticFeedback = false) { showIntro = false }
                    }
                }
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        consumeLinks(intent)
    }

    private fun consumeLinks(intent: Intent) {
        PlayerDeepLink.consume(intent)
        JamInviteLink.consume(intent)
        MusicLink.consume(intent)
    }

    override fun onDestroy() {
        // Closing the app (back out of Home, or the task being swiped away)
        // pauses the music rather than leaving it playing behind the launcher.
        if (isFinishing) {
            runCatching {
                val future = androidx.media3.session.MediaController.Builder(
                    applicationContext,
                    androidx.media3.session.SessionToken(
                        applicationContext,
                        android.content.ComponentName(
                            applicationContext,
                            app.aveu.night.playback.PlaybackService::class.java,
                        ),
                    ),
                ).buildAsync()
                future.addListener({
                    runCatching { future.get().run { pause(); release() } }
                }, androidx.core.content.ContextCompat.getMainExecutor(applicationContext))
            }
        }
        super.onDestroy()
        TvRefreshRateController.detach()
    }
}
