package app.aveu.night.playback.smart

import android.content.Context
import android.content.SharedPreferences
import android.os.SystemClock
import android.util.Log
import app.aveu.night.data.Http
import app.aveu.night.data.settings.AppSettings
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import okhttp3.Request
import java.io.File
import java.io.FileNotFoundException
import java.io.IOException
import java.security.MessageDigest

/** Downloads Automix's optional AI models separately from the APK. */
object AutomixModels {

    data class Model(val fileName: String, val bytes: Long, val sha256: String)

    val BEAT = Model(
        "beat_this_final0_q8.onnx",
        23_138_816,
        "7801f9c1adfd5ff193f37ececa3320bf1fda1ddee2bf7de341cea4c25ffd0acd",
    )
    val VOCALS = Model(
        "vocals_umxhq_int8.onnx",
        9_054_206,
        "a2be987b55a29bc149d3a6ae99b08175d81f85ee292a8ea21f96c3a473bc94cb",
    )
    val all = listOf(BEAT, VOCALS)

    sealed interface ModelState {
        data object Missing : ModelState
        data class Downloading(val fraction: Float) : ModelState
        data object Ready : ModelState
        data object Failed : ModelState
    }

    private const val GITHUB_RELEASE_URL =
        "https://github.com/syrrnight/aveu/releases/download/AIModels/"
    private const val TAG = "AutomixModels"
    private const val RETRY_AFTER_MS = 2 * 60_000L

    private val _states = MutableStateFlow<Map<String, ModelState>>(
        all.associate { it.fileName to ModelState.Missing },
    )
    val states: StateFlow<Map<String, ModelState>> = _states.asStateFlow()

    private val _sourceUrls = MutableStateFlow(all.associate { it.fileName to defaultSource(it) })
    val sourceUrls: StateFlow<Map<String, String>> = _sourceUrls.asStateFlow()

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val lock = Any()
    @Volatile private var filesDir: File? = null
    private var preferences: SharedPreferences? = null
    private val jobs = mutableMapOf<String, Job>()
    private val failedAt = mutableMapOf<String, Long>()

    /** Opens persisted sources and automatically fetches models when Automix is enabled. */
    fun install(context: Context) {
        synchronized(lock) {
            if (filesDir != null) return
            val app = context.applicationContext
            filesDir = app.filesDir
            preferences = app.getSharedPreferences("aveu_settings", Context.MODE_PRIVATE)
            _sourceUrls.value = all.associate { model ->
                model.fileName to preferences?.getString(sourceKey(model), null)
                    ?.takeIf(::isHttpsUrl)
                    .orDefaultSource(model)
            }
            refreshStates()
        }
        scope.launch {
            AppSettings.automixModelDownloadsEnabled
                .collect { enabled -> if (enabled) downloadMissing() }
        }
    }

    /** Returns a model's local path, scheduling its individual download if needed. */
    fun path(model: Model): String {
        val file = fileFor(model) ?: throw FileNotFoundException("AutomixModels.install was never called")
        if (isPresent(model)) return file.absolutePath
        request(model, force = false)
        throw FileNotFoundException("${model.fileName} has not been downloaded yet")
    }

    /** One-click install for a single model. */
    fun download(model: Model) = request(model, force = true)

    /** Automix still fetches any missing models automatically when enabled. */
    fun downloadMissing() = all.filterNot(::isPresent).forEach { request(it, force = true) }

    fun sourceUrl(model: Model): String = sourceUrls.value[model.fileName] ?: defaultSource(model)

    /** Saves a direct HTTPS file URL. SHA-256 and size checks remain mandatory. */
    fun setSourceUrl(model: Model, url: String): Boolean {
        val cleaned = url.trim()
        if (!isHttpsUrl(cleaned)) return false
        synchronized(lock) {
            preferences?.edit()?.putString(sourceKey(model), cleaned)?.apply()
            _sourceUrls.value = _sourceUrls.value + (model.fileName to cleaned)
        }
        return true
    }

    fun resetSourceUrl(model: Model) {
        synchronized(lock) {
            preferences?.edit()?.remove(sourceKey(model))?.apply()
            _sourceUrls.value = _sourceUrls.value + (model.fileName to defaultSource(model))
        }
    }

    fun defaultSourceUrl(model: Model): String = defaultSource(model)

    /** Removes one model and any partial file; a running download is left intact. */
    fun delete(model: Model): Boolean {
        synchronized(lock) {
            if (jobs[model.fileName]?.isActive == true) return false
            fileFor(model)?.let { file ->
                file.delete()
                File(file.parentFile, "${model.fileName}.part").delete()
            }
            failedAt.remove(model.fileName)
            setState(model, ModelState.Missing)
        }
        Log.i(TAG, "${model.fileName} deleted")
        return true
    }

    private fun request(model: Model, force: Boolean) {
        synchronized(lock) {
            if (filesDir == null || jobs[model.fileName]?.isActive == true) return
            if (!force && !AppSettings.automixModelDownloadsEnabled.value) return
            if (isPresent(model)) {
                setState(model, ModelState.Ready)
                return
            }
            val failed = failedAt[model.fileName] ?: 0L
            if (!force && failed != 0L && SystemClock.elapsedRealtime() - failed < RETRY_AFTER_MS) return
            setState(model, ModelState.Downloading(0f))
            jobs[model.fileName] = scope.launch { fetch(model) }
        }
    }

    private fun fetch(model: Model) {
        try {
            fetchFile(model) { read ->
                setState(model, ModelState.Downloading((read.toFloat() / model.bytes).coerceIn(0f, 1f)))
            }
            synchronized(lock) { failedAt.remove(model.fileName) }
            setState(model, ModelState.Ready)
            Log.i(TAG, "${model.fileName} ready")
        } catch (e: Exception) {
            Log.w(TAG, "Automix model download failed: ${model.fileName}", e)
            synchronized(lock) { failedAt[model.fileName] = SystemClock.elapsedRealtime() }
            setState(model, ModelState.Failed)
        }
    }

    private fun fetchFile(model: Model, progress: (Long) -> Unit) {
        val target = fileFor(model) ?: throw FileNotFoundException("AutomixModels.install was never called")
        val part = File(target.parentFile, "${model.fileName}.part")
        var failure: Exception? = null
        for (url in sourceCandidates(model).distinct()) {
            try {
                val parsed = url.toHttpUrlOrNull()?.takeIf { it.isHttps }
                    ?: throw IOException("Model source must be an HTTPS URL")
                val request = Request.Builder().url(parsed).build()
                Log.i(TAG, "Fetching ${model.fileName} from ${parsed.host}")
                Http.transportClient.newCall(request).execute().use { response ->
                    if (!response.isSuccessful) throw IOException("HTTP ${response.code} for ${model.fileName}")
                    if (!response.request.url.isHttps) throw IOException("Model source redirected to an insecure URL")
                    val body = response.body
                    val digest = MessageDigest.getInstance("SHA-256")
                    var read = 0L
                    part.outputStream().use { output ->
                        body.byteStream().use { input ->
                            val buffer = ByteArray(64 * 1024)
                            var lastReport = 0L
                            while (true) {
                                val count = input.read(buffer)
                                if (count < 0) break
                                output.write(buffer, 0, count)
                                digest.update(buffer, 0, count)
                                read += count
                                if (read > model.bytes) throw IOException("${model.fileName} is larger than expected")
                                if (read - lastReport >= 256 * 1024) {
                                    lastReport = read
                                    progress(read)
                                }
                            }
                        }
                    }
                    val hash = digest.digest().joinToString("") { "%02x".format(java.util.Locale.ROOT, it) }
                    if (read != model.bytes || hash != model.sha256) {
                        throw IOException("${model.fileName} failed verification ($read bytes, sha256 $hash)")
                    }
                }
                if (!part.renameTo(target)) throw IOException("Could not move ${model.fileName} into place")
                progress(model.bytes)
                return
            } catch (e: Exception) {
                part.delete()
                failure = e
            }
        }
        throw failure ?: IOException("No download source is available for ${model.fileName}")
    }

    private fun refreshStates() {
        _states.value = all.associate { model ->
            model.fileName to if (isPresent(model)) ModelState.Ready else ModelState.Missing
        }
    }

    private fun setState(model: Model, state: ModelState) {
        _states.value = _states.value + (model.fileName to state)
    }

    private fun fileFor(model: Model): File? = filesDir?.let { File(it, model.fileName) }

    private fun isPresent(model: Model): Boolean = fileFor(model)?.length() == model.bytes

    private fun sourceKey(model: Model): String = "automix_model_source_${model.fileName}"

    private fun defaultSource(model: Model): String = GITHUB_RELEASE_URL + "model_${model.fileName}"

    private fun sourceCandidates(model: Model): List<String> = listOf(
        sourceUrl(model),
        GITHUB_RELEASE_URL + model.fileName,
    )

    private fun String?.orDefaultSource(model: Model): String = this ?: defaultSource(model)

    private fun isHttpsUrl(value: String): Boolean =
        value.toHttpUrlOrNull()?.isHttps == true
}
