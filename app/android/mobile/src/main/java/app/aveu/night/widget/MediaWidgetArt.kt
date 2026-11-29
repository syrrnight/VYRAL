package app.aveu.night.widget

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapShader
import android.graphics.Canvas
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.RectF
import android.graphics.Shader
import android.os.SystemClock
import android.util.LruCache
import app.aveu.night.data.model.NOTIFICATION_ART_PX
import app.aveu.night.data.model.PLAYER_ART_MEMORY_CACHE_KEY_EXTRA
import app.aveu.night.data.model.PLAYER_ART_PX
import app.aveu.night.data.model.artworkAt
import coil3.SingletonImageLoader
import coil3.request.ImageRequest
import coil3.request.SuccessResult
import coil3.request.allowHardware
import coil3.toBitmap
import java.util.concurrent.ConcurrentHashMap
import kotlin.math.max

/** Small, rounded artwork tiles shared by the home-screen widgets. */
internal object MediaWidgetArt {
    private const val MAX_CACHE_BYTES = 8 * 1024 * 1024
    private const val FAILURE_COOLDOWN_MS = 2 * 60_000L

    private val covers = object : LruCache<String, Bitmap>(MAX_CACHE_BYTES) {
        override fun sizeOf(key: String, value: Bitmap) = value.byteCount
    }
    private val failures = ConcurrentHashMap<String, Long>()

    fun peekCover(url: String?, sizePx: Int, cornerRadiusPx: Float): Bitmap? {
        if (url.isNullOrBlank()) return null
        return covers[coverKey(url, sizePx, cornerRadiusPx)]?.takeIf { !it.isRecycled }
    }

    suspend fun cover(
        context: Context,
        url: String?,
        sizePx: Int,
        cornerRadiusPx: Float,
    ): Bitmap? {
        if (url.isNullOrBlank() || sizePx <= 0) return null
        val key = coverKey(url, sizePx, cornerRadiusPx)
        peekCover(url, sizePx, cornerRadiusPx)?.let { return it }
        if (coolingOff(url)) return null

        val px = sizePx.coerceAtMost(PLAYER_ART_PX)
        val source = load(context, url, px)
            ?: if (px != NOTIFICATION_ART_PX) load(context, url, NOTIFICATION_ART_PX) else null
        if (source == null) {
            failures[url] = SystemClock.elapsedRealtime()
            return null
        }

        val bitmap = Bitmap.createBitmap(sizePx, sizePx, Bitmap.Config.ARGB_8888)
        val scale = max(sizePx / source.width.toFloat(), sizePx / source.height.toFloat())
        val matrix = Matrix().apply {
            setScale(scale, scale)
            postTranslate(
                (sizePx - source.width * scale) / 2f,
                (sizePx - source.height * scale) / 2f,
            )
        }
        val paint = Paint(Paint.ANTI_ALIAS_FLAG or Paint.FILTER_BITMAP_FLAG).apply {
            shader = BitmapShader(source, Shader.TileMode.CLAMP, Shader.TileMode.CLAMP).apply {
                setLocalMatrix(matrix)
            }
        }
        val radius = cornerRadiusPx.coerceIn(0f, sizePx / 2f)
        Canvas(bitmap).drawRoundRect(RectF(0f, 0f, sizePx.toFloat(), sizePx.toFloat()), radius, radius, paint)
        if (source !== bitmap) source.recycle()
        failures.remove(url)
        covers.put(key, bitmap)
        return bitmap
    }

    fun clear() {
        covers.evictAll()
        failures.clear()
    }

    private fun coolingOff(url: String): Boolean {
        val failedAt = failures[url] ?: return false
        if (SystemClock.elapsedRealtime() - failedAt in 0 until FAILURE_COOLDOWN_MS) return true
        failures.remove(url)
        return false
    }

    private suspend fun load(context: Context, url: String, px: Int): Bitmap? {
        val request = ImageRequest.Builder(context)
            .data(url.artworkAt(px) ?: url)
            .size(px)
            .apply {
                if (px == PLAYER_ART_PX) {
                    memoryCacheKeyExtra(PLAYER_ART_MEMORY_CACHE_KEY_EXTRA, px.toString())
                }
            }
            .allowHardware(false)
            .build()
        val result = runCatching { SingletonImageLoader.get(context).execute(request) }.getOrNull()
        return (result as? SuccessResult)?.image?.toBitmap()
    }

    private fun coverKey(url: String, sizePx: Int, cornerRadiusPx: Float) =
        "$url|$sizePx|${cornerRadiusPx.toInt()}"
}
