package app.aveu.night.data

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.core.content.FileProvider
import android.content.pm.PackageInfo
import android.content.pm.PackageManager
import android.content.pm.Signature
import app.aveu.night.BuildConfig
import app.aveu.night.R
import app.aveu.night.data.settings.AppSettings
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import okhttp3.Request
import java.io.File
import java.security.MessageDigest

/**
 * aveu ships as a sideloaded APK off GitHub Releases rather than through
 * a store, so there's nothing to push an update notice on its own — this
 * polls the repo's "latest release" once per launch and compares its tag
 * against the running build.
 *
 * The update itself is also handled here: the release's `.apk` asset is
 * downloaded into the app's cache and handed to the system package installer,
 * so the whole round trip stays inside the app instead of bouncing out to a
 * browser.
 */
object AppUpdateChecker {

    data class UpdateInfo(
        val version: String,
        val releaseUrl: String,
        val apkUrl: String?,
        /** SHA-256 GitHub published for the asset, without the `sha256:` prefix. */
        val apkSha256: String? = null,
        val apkSize: Long? = null,
        /** The release's own Markdown body, shown as this update's "what's new". */
        val notes: String?,
    )

    internal data class UpdateAsset(
        val name: String,
        val url: String,
        val sha256: String?,
        val size: Long?,
    )

    private const val CACHE_SUBDIR = "updates"

    private const val RELEASES_URL =
        "https://api.github.com/repos/syrrnight/aveu/releases?per_page=100"
    private const val LATEST_RELEASE_URL =
        "https://api.github.com/repos/syrrnight/aveu/releases/latest"

    private val json = Json { ignoreUnknownKeys = true }
    private val releaseTag = Regex("[vV]?[0-9]+(?:\\.[0-9]+){0,2}(?:-[A-Za-z0-9]+(?:[.-][A-Za-z0-9]+)*)?")

    private val _available = MutableStateFlow<UpdateInfo?>(null)
    val available = _available.asStateFlow()

    /** Where this update's APK download currently stands, for the dialog's progress row. */
    sealed interface DownloadState {
        data object Idle : DownloadState
        data class Downloading(val fraction: Float) : DownloadState
        data class Ready(val file: File) : DownloadState
        data class Failed(val message: String) : DownloadState
    }

    private val _download = MutableStateFlow<DownloadState>(DownloadState.Idle)
    val download = _download.asStateFlow()

    /** Set from the UI thread when the user cancels; polled between network reads. */
    @Volatile
    private var downloadCancelled = false

    suspend fun check() = withContext(Dispatchers.IO) {
        runCatching {
            val nightly = AppSettings.nightlyUpdatesEnabled.value
            val request = Request.Builder()
                .url(if (nightly) RELEASES_URL else LATEST_RELEASE_URL)
                .build()
            val body = Http.client.newCall(request).execute().use { response ->
                if (!response.isSuccessful) null else response.body?.string()
            } ?: return@runCatching
            _available.value = selectUpdate(
                payload = json.parseToJsonElement(body),
                currentVersion = BuildConfig.VERSION_NAME,
                supportedAbis = Build.SUPPORTED_ABIS.toList(),
                apkPrefix = BuildConfig.UPDATE_APK_PREFIX,
                includeNightly = nightly,
            )
        }
    }

    internal fun selectUpdate(
        payload: JsonElement,
        currentVersion: String,
        supportedAbis: List<String>,
        apkPrefix: String,
        includeNightly: Boolean,
    ): UpdateInfo? {
        val releases = when (payload) {
            is JsonArray -> payload.filterIsInstance<JsonObject>()
            is JsonObject -> listOf(payload)
            else -> emptyList()
        }
        var best: UpdateInfo? = null
        for (release in releases) {
            if (release["draft"]?.jsonPrimitive?.booleanOrNull == true) continue
            if (!includeNightly && release["prerelease"]?.jsonPrimitive?.booleanOrNull == true) continue
            val tag = release["tag_name"]?.jsonPrimitive?.contentOrNull ?: continue
            if (!releaseTag.matches(tag)) continue
            val version = tag.removePrefix("v").removePrefix("V")
            if (!isNewer(version, best?.version ?: currentVersion)) continue
            val url = release["html_url"]?.jsonPrimitive?.contentOrNull ?: continue
            val asset = selectUpdateApk(release, supportedAbis, apkPrefix) ?: continue
            best = UpdateInfo(
                version = version,
                releaseUrl = url,
                apkUrl = asset.url,
                apkSha256 = asset.sha256,
                apkSize = asset.size,
                notes = release["body"]?.jsonPrimitive?.contentOrNull,
            )
        }
        return best
    }


    /**
     * Wipes any APK left over from a previous run. Called once at cold start
     * so a downloaded update is only ever "Install Now" for the session that
     * downloaded it — the next launch starts clean rather than trying to work
     * out whether a leftover file is still good.
     */
    suspend fun clearCache(context: Context) = withContext(Dispatchers.IO) {
        File(context.cacheDir, CACHE_SUBDIR).listFiles()?.forEach { it.delete() }
    }

    /**
     * Pick this device's APK: its own ABI split first, then the universal file.
     * Every asset's published digest and size travel with it so the download
     * can be verified before the installer sees it.
     */
    internal fun selectUpdateApk(
        release: JsonObject,
        supportedAbis: List<String>,
        prefix: String,
    ): UpdateAsset? {
        val apks = release["assets"]?.jsonArray
            ?.mapNotNull { it as? JsonObject }
            ?.mapNotNull { asset ->
                val name = asset["name"]?.jsonPrimitive?.contentOrNull ?: return@mapNotNull null
                val url = asset["browser_download_url"]?.jsonPrimitive?.contentOrNull ?: return@mapNotNull null
                val ours = name.startsWith(prefix, ignoreCase = true) &&
                    name.endsWith(".apk", ignoreCase = true) &&
                    (prefix != "aveu-" || !name.startsWith("aveu-tv-", ignoreCase = true)) &&
                    asset["state"]?.jsonPrimitive?.contentOrNull == "uploaded"
                if (!ours) return@mapNotNull null
                val digest = asset["digest"]?.jsonPrimitive?.contentOrNull
                    ?.removePrefix("sha256:")
                    ?.takeIf { it.length == 64 }
                val size = asset["size"]?.jsonPrimitive?.contentOrNull?.toLongOrNull()
                UpdateAsset(name, url, digest, size)
            }
            .orEmpty()

        supportedAbis.forEach { abi ->
            apks.firstOrNull { it.name.substringBeforeLast('.').endsWith("_$abi", ignoreCase = true) }
                ?.let { return it }
        }
        return apks.firstOrNull { asset ->
            asset.name.substringBeforeLast('.').drop(prefix.length).none { it == '_' }
        }
    }

    /**
     * Streams the current update's APK into the app cache, reporting progress
     * through [download]. A finished file survives a cancelled dialog: until
     * the state is reset, "Install Now" comes straight back without a second
     * download.
     */
    suspend fun downloadApk(context: Context): Unit = withContext(Dispatchers.IO) {
        val info = _available.value ?: return@withContext
        val url = info.apkUrl ?: return@withContext
        downloadCancelled = false
        _download.value = DownloadState.Downloading(0f)

        runCatching {
            val dir = File(context.cacheDir, CACHE_SUBDIR).apply { mkdirs() }
            // Drop anything left over from an earlier attempt.
            dir.listFiles()?.forEach { it.delete() }
            val target = File(dir, "aveu-${info.version}.apk")

            val request = Request.Builder().url(url).build()
            val digest = MessageDigest.getInstance("SHA-256")
            var readTotal = 0L
            Http.client.newCall(request).execute().use { response ->
                check(response.isSuccessful) { "Download failed: HTTP ${response.code}" }
                val body = response.body ?: error("Empty download body")
                val total = body.contentLength().takeIf { it > 0 }

                body.byteStream().use { input ->
                    target.outputStream().use { output ->
                        val buffer = ByteArray(64 * 1024)
                        while (true) {
                            if (downloadCancelled) {
                                target.delete()
                                _download.value = DownloadState.Idle
                                return@withContext
                            }
                            val read = input.read(buffer)
                            if (read == -1) break
                            output.write(buffer, 0, read)
                            digest.update(buffer, 0, read)
                            readTotal += read
                            total?.let {
                                _download.value =
                                    DownloadState.Downloading((readTotal.toFloat() / it).coerceIn(0f, 1f))
                            }
                        }
                    }
                }
            }
            val actual = digest.digest().joinToString("") { "%02x".format(java.util.Locale.ROOT, it) }
            val expectedSize = info.apkSize
            val failure = when {
                expectedSize != null && readTotal != expectedSize -> "Downloaded APK size does not match the release"
                info.apkSha256 != null && !info.apkSha256.equals(actual, ignoreCase = true) ->
                    "Downloaded APK failed its SHA-256 check"
                else -> null
            }
            if (failure != null) {
                // Never leave a file that failed verification where a later
                // install could pick it up.
                target.delete()
                error(failure)
            }
            _download.value = DownloadState.Ready(target)
        }.onFailure { error ->
            _download.value = if (downloadCancelled) {
                DownloadState.Idle
            } else {
                DownloadState.Failed(error.message ?: "Download failed")
            }
        }
    }

    /** Stops an in-flight download; the next read loop sees this and bails. */
    fun cancelDownload() {
        downloadCancelled = true
    }

    /** Back to square one after a failure, so the dialog offers Download again. */
    fun resetDownload() {
        _download.value = DownloadState.Idle
    }

    /**
     * Hands a downloaded APK to the system installer.
     *
     * Sideloaded apps need the user's blessing per app ("install unknown apps");
     * without it the installer intent silently does nothing on most ROMs, so
     * the user is sent to that one switch first and taps Install again after.
     * Some TV builds have no such settings screen; there the installer is
     * launched anyway and shows its own "not allowed" prompt with a way in.
     */
    fun installApk(context: Context, file: File) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O &&
            !context.packageManager.canRequestPackageInstalls()
        ) {
            val opened = runCatching {
                context.startActivity(
                    Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES)
                        .setData(Uri.parse("package:${context.packageName}"))
                        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
                )
            }.isSuccess
            if (opened) return
        }
        // Digest and size are checked before this point; also refuse an APK
        // that is a different package, which would otherwise hand the user a
        // silent failed install after a 100 MB download.
        //
        // Reported through the download state, never thrown: both the phone
        // and TV dialogs call this straight from a click handler, so an
        // exception here would crash the app (e.g. a dev build offered the
        // release package).
        val archive = runCatching { context.packageManager.getPackageArchiveInfo(file.absolutePath, 0) }.getOrNull()
        if (!isExpectedPackage(archive?.packageName, context.packageName)) {
            file.delete()
            _download.value = DownloadState.Failed("Downloaded APK is not ${context.packageName}")
            return
        }
        val signingFlags = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            PackageManager.GET_SIGNING_CERTIFICATES
        } else {
            PackageManager.GET_SIGNATURES
        }
        val signedArchive = runCatching {
            context.packageManager.getPackageArchiveInfo(file.absolutePath, signingFlags)
        }.getOrNull()
        val installed = runCatching {
            context.packageManager.getPackageInfo(context.packageName, signingFlags)
        }.getOrNull()
        if (signedArchive == null || installed == null || !signersCanUpdate(installed, signedArchive)) {
            _download.value = DownloadState.Failed(
                context.getString(R.string.update_signing_key_mismatch),
            )
            return
        }
        val uri = FileProvider.getUriForFile(context, "${context.packageName}.fileprovider", file)
        runCatching {
            context.startActivity(
                Intent(Intent.ACTION_INSTALL_PACKAGE)
                    .setDataAndType(uri, "application/vnd.android.package-archive")
                    .putExtra(Intent.EXTRA_NOT_UNKNOWN_SOURCE, true)
                    .putExtra(Intent.EXTRA_RETURN_RESULT, true)
                    .addFlags(
                        Intent.FLAG_GRANT_READ_URI_PERMISSION or
                            Intent.FLAG_ACTIVITY_NEW_TASK,
                    ),
            )
        }.onFailure { error ->
            _download.value = DownloadState.Failed(error.message ?: "Could not open the system installer")
        }
    }

    /** Whether a downloaded APK's package is the one installed; an unreadable archive is not. */
    internal fun isExpectedPackage(archivePackage: String?, ownPackage: String): Boolean =
        archivePackage != null && archivePackage == ownPackage

    /** Android only accepts an in-place update signed by the installed publisher key. */
    internal fun signersCanUpdate(installed: PackageInfo, candidate: PackageInfo): Boolean {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.P) {
            val installedSigners = signatureDigests(installed.signatures)
            return installedSigners.isNotEmpty() && installedSigners == signatureDigests(candidate.signatures)
        }

        val installedInfo = installed.signingInfo ?: return false
        val candidateInfo = candidate.signingInfo ?: return false
        val installedCurrent = signatureDigests(installedInfo.apkContentsSigners)
        val candidateCurrent = signatureDigests(candidateInfo.apkContentsSigners)
        return signerSetsAllowUpdate(
            installedCurrent = installedCurrent,
            installedHistory = signatureDigests(installedInfo.signingCertificateHistory),
            installedHasMultipleSigners = installedInfo.hasMultipleSigners(),
            candidateCurrent = candidateCurrent,
            candidateHistory = signatureDigests(candidateInfo.signingCertificateHistory),
            candidateHasMultipleSigners = candidateInfo.hasMultipleSigners(),
        )
    }

    internal fun signerSetsAllowUpdate(
        installedCurrent: Set<String>,
        installedHistory: Set<String>,
        installedHasMultipleSigners: Boolean,
        candidateCurrent: Set<String>,
        candidateHistory: Set<String>,
        candidateHasMultipleSigners: Boolean,
    ): Boolean {
        if (installedCurrent.isEmpty() || candidateCurrent.isEmpty()) return false
        if (installedCurrent == candidateCurrent) return true
        if (installedHasMultipleSigners || candidateHasMultipleSigners) return false
        return installedCurrent.any(candidateHistory::contains) ||
            candidateCurrent.any(installedHistory::contains)
    }

    private fun signatureDigests(signatures: Array<Signature>?): Set<String> =
        signatures.orEmpty().map { signature ->
            MessageDigest.getInstance("SHA-256")
                .digest(signature.toByteArray())
                .joinToString("") { byte -> "%02x".format(java.util.Locale.ROOT, byte.toInt() and 0xff) }
        }.toSet()

    /** A version split into its numeric dotted parts and whether it carries a "-suffix" (e.g. "-beta2"). */
    private data class ParsedVersion(val parts: List<Int>, val preRelease: String?)

    private fun parseVersion(raw: String): ParsedVersion {
        val normalized = raw.removePrefix("v").removePrefix("V")
        val dash = normalized.indexOf('-')
        val base = if (dash >= 0) normalized.substring(0, dash) else normalized
        val preRelease = if (dash >= 0) normalized.substring(dash + 1).takeIf(String::isNotBlank) else null
        return ParsedVersion(base.split(".").map { it.toIntOrNull() ?: 0 }, preRelease)
    }

    /**
     * Numeric, dot-separated comparison — "1.10" outranks "1.9" — with one
     * extra rule: a "-betaN" build (see the debug build type's
     * `versionNameSuffix` in app/build.gradle.kts) is treated as older than a
     * plain release of the same numbers, since the beta by definition predates
     * the tag it was testing toward. Without this, a beta and the release it
     * matches compare equal and testers never get nudged onto the real build.
     */
    private fun isNewer(latest: String, current: String): Boolean {
        val l = parseVersion(latest)
        val c = parseVersion(current)
        for (i in 0 until maxOf(l.parts.size, c.parts.size)) {
            val a = l.parts.getOrElse(i) { 0 }
            val b = c.parts.getOrElse(i) { 0 }
            if (a != b) return a > b
        }
        if (l.preRelease == c.preRelease) return false
        if (l.preRelease == null) return c.preRelease != null
        if (c.preRelease == null) return false
        return comparePreRelease(l.preRelease, c.preRelease) > 0
    }

    private fun comparePreRelease(left: String, right: String): Int {
        val l = left.split('.', '-')
        val r = right.split('.', '-')
        for (i in 0 until maxOf(l.size, r.size)) {
            val a = l.getOrNull(i) ?: return -1
            val b = r.getOrNull(i) ?: return 1
            val aNumber = a.toLongOrNull()
            val bNumber = b.toLongOrNull()
            val compared = if (aNumber != null && bNumber != null) {
                aNumber.compareTo(bNumber)
            } else {
                a.compareTo(b, ignoreCase = true)
            }
            if (compared != 0) return compared
        }
        return 0
    }
}
