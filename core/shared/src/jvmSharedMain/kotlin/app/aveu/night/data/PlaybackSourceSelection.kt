package app.aveu.night.data

import kotlinx.coroutines.Deferred
import kotlinx.coroutines.selects.select
import kotlinx.coroutines.withTimeoutOrNull

sealed interface PlaybackSourceSelection<out Y, out S> {
    data class YouTube<Y>(val stream: Y) : PlaybackSourceSelection<Y, Nothing>
    data class Source<S>(val stream: S) : PlaybackSourceSelection<Nothing, S>
}

suspend fun <Y : Any, S : Any> youtubeFirst(
    youtube: Deferred<Result<Y>>,
    sources: Deferred<S?>,
    youtubeWaitMs: Long = 6_000,
): PlaybackSourceSelection<Y, S> {
    suspend fun primary(result: Result<Y>): PlaybackSourceSelection<Y, S> =
        result.getOrNull()?.let { PlaybackSourceSelection.YouTube(it) }
            ?: sources.await()?.let { PlaybackSourceSelection.Source(it) }
            ?: throw result.exceptionOrNull()!!
    val preferred = withTimeoutOrNull(youtubeWaitMs) { youtube.await() }
    if (preferred != null) return primary(preferred)
    return select {
        sources.onAwait { stream -> stream?.let { PlaybackSourceSelection.Source(it) } ?: primary(youtube.await()) }
        youtube.onAwait { primary(it) }
    }
}
