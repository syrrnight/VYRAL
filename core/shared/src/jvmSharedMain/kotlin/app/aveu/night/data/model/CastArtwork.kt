package app.aveu.night.data.model

import java.net.URI

fun castArtworkUrl(artwork: String?, videoId: String): String? {
    val cover = artwork?.takeIf { value ->
        runCatching { URI(value) }.getOrNull()?.let {
            it.scheme?.lowercase() in setOf("http", "https") && !it.host.isNullOrBlank() && it.rawUserInfo == null
        } == true
    }?.artworkAt(NOTIFICATION_ART_PX)
    if (cover != null) return youTubeThumbnailFallback(cover) ?: cover
    return videoId.takeIf { it.matches(Regex("[A-Za-z0-9_-]{11}")) }
        ?.let { "https://i.ytimg.com/vi/$it/hqdefault.jpg" }
}
