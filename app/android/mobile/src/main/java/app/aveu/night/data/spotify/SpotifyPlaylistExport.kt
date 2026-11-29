package app.aveu.night.data.spotify

import android.content.Context
import android.content.Intent
import android.net.Uri
import app.aveu.night.BuildConfig
import app.aveu.night.data.Http
import app.aveu.night.data.model.Song
import app.aveu.night.data.settings.AppSettings
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.add
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonArray
import okhttp3.FormBody
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import java.net.InetAddress
import java.net.ServerSocket
import java.net.URLDecoder
import java.nio.charset.StandardCharsets
import java.security.MessageDigest
import java.security.SecureRandom
import java.text.Normalizer
import java.util.Base64
import java.util.concurrent.atomic.AtomicInteger
import kotlin.math.abs

data class SpotifyPlaylistExportResult(
    val playlistUrl: String?,
    val matchedCount: Int,
    val totalCount: Int,
    val unmatched: List<Song>,
)

/** Spotify's supported, user-authorized playlist export. */
object SpotifyPlaylistExport {
    private const val REDIRECT_BASE = "http://127.0.0.1"
    private const val CALLBACK_TIMEOUT_MS = 180_000L
    private const val PLAYLISTS_URL = "https://api.spotify.com/v1/me/playlists"
    private const val MEDIA_TYPE_JSON = "application/json; charset=utf-8"
    private val json = Json { ignoreUnknownKeys = true }
    private val refreshMutex = kotlinx.coroutines.sync.Mutex()
    private val random = SecureRandom()

    val isConfigured: Boolean get() = BuildConfig.SPOTIFY_CLIENT_ID.isNotBlank()

    /** Creates a private playlist by default and appends confident track matches in source order. */
    suspend fun export(
        context: Context,
        songs: List<Song>,
        title: String,
        public: Boolean,
        onProgress: suspend (completed: Int, total: Int) -> Unit,
    ): SpotifyPlaylistExportResult {
        require(isConfigured) { "Spotify playlist export is not configured in this aveu build." }
        require(songs.isNotEmpty()) { "This playlist has no tracks to export." }
        val token = accessToken(context)
        val completed = AtomicInteger()
        val gate = Semaphore(2)
        val matches = coroutineScope {
            songs.map { song ->
                async(Dispatchers.IO) {
                    gate.withPermit {
                        val found = search(token, song)
                        val count = completed.incrementAndGet()
                        onProgress(count, songs.size)
                        found
                    }
                }
            }.awaitAll()
        }
        val matchedUris = matches.filterNotNull().map { "spotify:track:${it.id}" }
        val unmatched = songs.filterIndexed { index, _ -> matches[index] == null }
        if (matchedUris.isEmpty()) return SpotifyPlaylistExportResult(null, 0, songs.size, unmatched)

        val playlist = requestJson(
            token = token,
            method = "POST",
            url = PLAYLISTS_URL,
            body = buildJsonObject {
                put("name", title.trim().ifBlank { "aveu Playlist" })
                put("description", "Exported from aveu")
                put("public", public)
                put("collaborative", false)
            }.toString(),
            expectedCode = 201,
        )
        val playlistId = playlist["id"]?.jsonPrimitive?.contentOrNull
            ?: error("Spotify created the playlist but returned no playlist id.")
        val playlistUrl = playlist["external_urls"]?.jsonObject
            ?.get("spotify")?.jsonPrimitive?.contentOrNull
            ?: "https://open.spotify.com/playlist/$playlistId"

        try {
            matchedUris.chunked(100).forEach { batch ->
                requestJson(
                    token = token,
                    method = "POST",
                    url = "https://api.spotify.com/v1/playlists/$playlistId/items",
                    body = buildJsonObject {
                        putJsonArray("uris") { batch.forEach { add(it) } }
                    }.toString(),
                    expectedCode = 201,
                )
            }
        } catch (error: Exception) {
            throw SpotifyPartialExportException(playlistUrl, matchedUris.size, error.message.orEmpty())
        }
        return SpotifyPlaylistExportResult(playlistUrl, matchedUris.size, songs.size, unmatched)
    }

    suspend fun disconnect() = withContext(Dispatchers.IO) { AppSettings.clearSpotifyExportTokens() }

    private suspend fun accessToken(context: Context): String {
        val cached = AppSettings.spotifyExportAccessToken.value
        if (cached.isNotBlank() && AppSettings.spotifyExportExpiresAtMs.value > System.currentTimeMillis() + 60_000) {
            return cached
        }
        return refreshMutex.withLock {
            val latest = AppSettings.spotifyExportAccessToken.value
            if (latest.isNotBlank() && AppSettings.spotifyExportExpiresAtMs.value > System.currentTimeMillis() + 60_000) {
                return@withLock latest
            }
            val refreshed = refreshToken()
            if (refreshed != null) return@withLock refreshed
            authorize(context)
        }
    }

    private suspend fun refreshToken(): String? {
        val refresh = AppSettings.spotifyExportRefreshToken.value.takeIf { it.isNotBlank() } ?: return null
        val response = withContext(Dispatchers.IO) {
            val body = FormBody.Builder()
                .add("client_id", BuildConfig.SPOTIFY_CLIENT_ID)
                .add("grant_type", "refresh_token")
                .add("refresh_token", refresh)
                .build()
            val request = Request.Builder().url("https://accounts.spotify.com/api/token").post(body).build()
            Http.client.newCall(request).execute().use { result ->
                if (!result.isSuccessful) return@withContext null
                result.body?.string()
            }
        } ?: return null
        return persistTokenResponse(response, keepRefreshToken = refresh)
    }

    private suspend fun authorize(context: Context): String {
        val clientId = BuildConfig.SPOTIFY_CLIENT_ID.trim()
        require(clientId.isNotBlank()) { "Spotify playlist export is not configured in this aveu build." }
        val verifier = randomUrlToken(64)
        val challenge = Base64.getUrlEncoder().withoutPadding().encodeToString(
            MessageDigest.getInstance("SHA-256").digest(verifier.toByteArray(StandardCharsets.US_ASCII)),
        )
        val state = randomUrlToken(24)

        ServerSocket().use { server ->
            server.reuseAddress = true
            server.bind(java.net.InetSocketAddress(InetAddress.getByName("127.0.0.1"), 0))
            server.soTimeout = CALLBACK_TIMEOUT_MS.toInt()
            val redirectUri = "$REDIRECT_BASE:${server.localPort}"
            val authUri = Uri.parse("https://accounts.spotify.com/authorize").buildUpon()
                .appendQueryParameter("client_id", clientId)
                .appendQueryParameter("response_type", "code")
                .appendQueryParameter("redirect_uri", redirectUri)
                .appendQueryParameter("scope", "playlist-modify-private playlist-modify-public")
                .appendQueryParameter("state", state)
                .appendQueryParameter("code_challenge_method", "S256")
                .appendQueryParameter("code_challenge", challenge)
                .build()
            withContext(Dispatchers.Main) {
                context.startActivity(Intent(Intent.ACTION_VIEW, authUri).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
            }
            val code = withTimeout(CALLBACK_TIMEOUT_MS) {
                withContext(Dispatchers.IO) { receiveAuthorizationCode(server, state) }
            }
            val body = withContext(Dispatchers.IO) {
                val payload = FormBody.Builder()
                    .add("client_id", clientId)
                    .add("grant_type", "authorization_code")
                    .add("code", code)
                    .add("redirect_uri", redirectUri)
                    .add("code_verifier", verifier)
                    .build()
                val request = Request.Builder().url("https://accounts.spotify.com/api/token").post(payload).build()
                Http.client.newCall(request).execute().use { response ->
                    val text = response.body?.string().orEmpty()
                    if (!response.isSuccessful) error("Spotify sign-in failed (${response.code}).")
                    text
                }
            }
            return persistTokenResponse(body, keepRefreshToken = "")
                ?: error("Spotify sign-in did not return an access token.")
        }
    }

    private fun receiveAuthorizationCode(server: ServerSocket, expectedState: String): String {
        while (true) {
            server.accept().use { socket ->
                socket.soTimeout = 15_000
                val input = socket.getInputStream().bufferedReader(StandardCharsets.US_ASCII)
                val requestLine = input.readLine().orEmpty()
                while (input.readLine()?.isNotEmpty() == true) Unit
                val target = requestLine.split(' ').getOrNull(1).orEmpty()
                val uri = runCatching { java.net.URI("http://127.0.0.1$target") }.getOrNull()
                val query = uri?.rawQuery.orEmpty().split('&').mapNotNull { part ->
                    val pieces = part.split('=', limit = 2)
                    pieces.firstOrNull()?.let { key ->
                        URLDecoder.decode(key, StandardCharsets.UTF_8) to
                            URLDecoder.decode(pieces.getOrElse(1) { "" }, StandardCharsets.UTF_8)
                    }
                }.toMap()
                if (uri?.path != "/" || query.isEmpty()) {
                    respond(socket, 404, "Return to aveu to finish Spotify sign-in.")
                    continue
                }
                respond(socket, 200, "Spotify is connected. You can return to aveu.")
                if (query["state"] != expectedState) error("Spotify sign-in could not be verified. Try again.")
                query["error"]?.let { error("Spotify sign-in was cancelled: $it") }
                return query["code"]?.takeIf { it.isNotBlank() }
                    ?: error("Spotify did not return an authorization code.")
            }
        }
    }

    private fun respond(socket: java.net.Socket, status: Int, message: String) {
        val body = "<!doctype html><meta charset=utf-8><title>aveu</title><p>$message</p>".toByteArray(StandardCharsets.UTF_8)
        val output = socket.getOutputStream()
        output.write("HTTP/1.1 $status ${if (status == 200) "OK" else "Not Found"}\r\n".toByteArray(StandardCharsets.US_ASCII))
        output.write("Content-Type: text/html; charset=utf-8\r\nConnection: close\r\nContent-Length: ${body.size}\r\n\r\n".toByteArray(StandardCharsets.US_ASCII))
        output.write(body)
        output.flush()
    }

    private fun persistTokenResponse(body: String, keepRefreshToken: String): String? {
        val token = runCatching { json.parseToJsonElement(body).jsonObject }.getOrNull() ?: return null
        val access = token["access_token"]?.jsonPrimitive?.contentOrNull ?: return null
        val refresh = token["refresh_token"]?.jsonPrimitive?.contentOrNull ?: keepRefreshToken
        val seconds = token["expires_in"]?.jsonPrimitive?.contentOrNull?.toLongOrNull() ?: 3600L
        AppSettings.setSpotifyExportTokens(access, refresh, System.currentTimeMillis() + seconds * 1000)
        return access
    }

    private suspend fun search(token: String, song: Song): SpotifyCandidate? {
        val query = buildString {
            append("track:").append(song.title)
            song.artist.takeIf { it.isNotBlank() }?.let { append(" artist:").append(it) }
        }
        val url = Uri.parse("https://api.spotify.com/v1/search").buildUpon()
            .appendQueryParameter("q", query)
            .appendQueryParameter("type", "track")
            .appendQueryParameter("limit", "10")
            .build()
        val root = requestJson(token, "GET", url.toString())
        val tracks = root["tracks"]?.jsonObject?.get("items")?.jsonArray.orEmpty()
        return tracks.mapNotNull { element ->
            val item = element.jsonObject
            val id = item["id"]?.jsonPrimitive?.contentOrNull ?: return@mapNotNull null
            val title = item["name"]?.jsonPrimitive?.contentOrNull.orEmpty()
            val artists = item["artists"]?.jsonArray.orEmpty().mapNotNull {
                it.jsonObject["name"]?.jsonPrimitive?.contentOrNull
            }
            val duration = item["duration_ms"]?.jsonPrimitive?.contentOrNull?.toLongOrNull() ?: 0L
            val score = SpotifyTrackMatcher.score(song.title, song.artist, durationMs(song.durationText), title, artists, duration)
                ?: return@mapNotNull null
            SpotifyCandidate(id, score)
        }.maxByOrNull { it.score }
    }

    private suspend fun requestJson(
        token: String,
        method: String,
        url: String,
        body: String? = null,
        expectedCode: Int = 200,
    ): kotlinx.serialization.json.JsonObject = withContext(Dispatchers.IO) {
        val request = Request.Builder().url(url).header("Authorization", "Bearer $token").apply {
            if (body != null) {
                method(method, body.toRequestBody(MEDIA_TYPE_JSON.toMediaType()))
            } else when (method) {
                "GET" -> get()
                else -> method(method, ByteArray(0).toRequestBody(null))
            }
        }.build()
        var attempt = 0
        var payload = ""
        while (true) {
            val response = Http.client.newCall(request).execute()
            val status = response.code
            val retryAfter = response.header("Retry-After")?.toLongOrNull()
            val text = response.body?.string().orEmpty()
            response.close()
            if (status == 429 && attempt++ < 2 && retryAfter != null) {
                delay(retryAfter.coerceIn(1L, 30L) * 1000)
                continue
            }
            if (status != expectedCode) error("Spotify request failed ($status).")
            payload = text
            break
        }
        if (payload.isBlank()) kotlinx.serialization.json.buildJsonObject {} else json.parseToJsonElement(payload).jsonObject
    }

    private fun durationMs(text: String?): Long = text.orEmpty().split(':').takeIf { it.size in 2..3 }
        ?.fold(0L) { total, part -> total * 60 + part.toLongOrNull().orZero() }
        ?.times(1000) ?: 0L

    private fun Long?.orZero() = this ?: 0L
    private fun randomUrlToken(bytes: Int): String = ByteArray(bytes).also(random::nextBytes)
        .let { Base64.getUrlEncoder().withoutPadding().encodeToString(it) }

    private data class SpotifyCandidate(val id: String, val score: Double)
}

class SpotifyPartialExportException(
    val playlistUrl: String,
    val matchedCount: Int,
    causeMessage: String,
) : IllegalStateException("The playlist was created, but tracks could not all be added ($causeMessage).")

/** Conservative title/artist matching: uncertain candidates are left for review instead of exported. */
internal object SpotifyTrackMatcher {
    fun score(
        sourceTitle: String,
        sourceArtist: String,
        sourceDurationMs: Long,
        candidateTitle: String,
        candidateArtists: List<String>,
        candidateDurationMs: Long,
    ): Double? {
        val title = similarity(sourceTitle, candidateTitle)
        val artist = candidateArtists.maxOfOrNull { similarity(sourceArtist, it) } ?: 0.0
        if (title < 0.72 || artist < 0.43) return null
        val durationDelta = if (sourceDurationMs > 0 && candidateDurationMs > 0) {
            abs(sourceDurationMs - candidateDurationMs).toDouble() / maxOf(sourceDurationMs, candidateDurationMs)
        } else 0.0
        if (durationDelta > 0.35) return null
        return title * 0.74 + artist * 0.26 - durationDelta.coerceAtMost(0.35) * 0.12
    }

    private fun similarity(left: String, right: String): Double {
        val a = normalize(left)
        val b = normalize(right)
        if (a.isEmpty() || b.isEmpty()) return 0.0
        if (a == b) return 1.0
        if (a.contains(b) || b.contains(a)) return minOf(a.length, b.length).toDouble() / maxOf(a.length, b.length)
        val wordsA = a.split(' ').toSet()
        val wordsB = b.split(' ').toSet()
        val dice = 2.0 * wordsA.intersect(wordsB).size / (wordsA.size + wordsB.size)
        val edits = editDistance(a, b).toDouble()
        val editSimilarity = 1.0 - edits / maxOf(a.length, b.length)
        return maxOf(dice, editSimilarity)
    }

    private fun normalize(value: String): String {
        val plain = Normalizer.normalize(value, Normalizer.Form.NFD)
            .replace(Regex("\\p{Mn}+"), "")
            .lowercase()
            .replace(Regex("\\([^)]*(official|audio|video|lyrics?|visuali[sz]er)[^)]*\\)"), " ")
        return plain.replace(Regex("[^a-z0-9]+"), " ").trim().replace(Regex("\\s+"), " ")
    }

    private fun editDistance(a: String, b: String): Int {
        var previous = IntArray(b.length + 1) { it }
        for (i in a.indices) {
            val current = IntArray(b.length + 1)
            current[0] = i + 1
            for (j in b.indices) {
                current[j + 1] = minOf(
                    current[j] + 1,
                    previous[j + 1] + 1,
                    previous[j] + if (a[i] == b[j]) 0 else 1,
                )
            }
            previous = current
        }
        return previous[b.length]
    }
}
