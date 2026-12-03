package app.aveu.night.data.stats

import android.content.Context
import android.content.SharedPreferences
import app.aveu.night.BuildConfig
import app.aveu.night.data.Http
import app.aveu.night.data.settings.AppSettings
import io.ktor.client.plugins.websocket.WebSockets
import io.ktor.client.plugins.websocket.webSocket
import io.ktor.websocket.Frame
import io.ktor.websocket.readText
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

object LiveListening {
    private const val ENDPOINT = "wss://aveu.syrrnight.workers.dev/ws/listeners"
    private val consent = MutableStateFlow(false)
    private val playing = MutableStateFlow(false)
    val enabled = consent.asStateFlow()
    private lateinit var prefs: SharedPreferences

    private val client by lazy {
        Http.createClient(engineConfig = {
            readTimeout(0, TimeUnit.MILLISECONDS)
            connectTimeout(10, TimeUnit.SECONDS)
        }) {
            followRedirects = false
            install(WebSockets)
        }
    }

    fun init(context: Context) {
        prefs = context.getSharedPreferences("aveu_live_listening", Context.MODE_PRIVATE)
        consent.value = prefs.getBoolean("enabled", false)
        if (BuildConfig.FLAVOR != "prod") return
        CoroutineScope(SupervisorJob() + Dispatchers.IO).launch {
            combine(enabled, playing, AppSettings.offlineOnlyMode) { share, active, offline ->
                share && active && !offline
            }.collectLatest { active ->
                if (active) connectWhilePlaying()
            }
        }
    }

    fun setEnabled(enabled: Boolean) {
        prefs.edit().putBoolean("enabled", enabled).apply()
        consent.value = enabled
    }

    fun setPlaying(active: Boolean) {
        playing.value = active
    }

    private suspend fun connectWhilePlaying() {
        var retryMs = 5_000L
        while (currentCoroutineContext().isActive) {
            try {
                client.webSocket(urlString = ENDPOINT) {
                    while (isActive) {
                        send(Frame.Text("ping"))
                        val reply = withTimeoutOrNull(10_000L) { incoming.receiveCatching().getOrNull() }
                        if (reply !is Frame.Text || reply.readText() != "pong") return@webSocket
                        delay(30_000L)
                        retryMs = 5_000L
                    }
                }
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: Exception) {
                // The counter can be unreachable while listening continues.
            }
            delay(retryMs)
            retryMs = (retryMs * 2).coerceAtMost(60_000L)
        }
    }
}
