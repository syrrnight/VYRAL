package app.aveu.night.data

import android.content.Context
import app.aveu.night.data.model.Song
import org.json.JSONObject

object LocalSongEdits {
    private const val PREFS = "aveu_local_song_edits"
    private const val KEY = "edits"
    private val lock = Any()

    fun apply(context: Context, song: Song): Song {
        val key = song.localUri ?: return song
        val edit = read(context).optJSONObject(key) ?: return song
        return song.copy(
            title = edit.optString("title").takeIf(String::isNotBlank) ?: song.title,
            thumbnailUrl = edit.optString("artwork").takeIf(String::isNotBlank) ?: song.thumbnailUrl,
        )
    }

    fun save(context: Context, song: Song, title: String, artworkUri: String?) {
        val key = requireNotNull(song.localUri) { "Only device-owned tracks can be edited" }
        val cleanTitle = title.trim()
        require(cleanTitle.isNotEmpty()) { "A song title cannot be empty" }
        synchronized(lock) {
            val edits = read(context)
            edits.put(key, JSONObject().put("title", cleanTitle).putOpt("artwork", artworkUri))
            context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
                .edit()
                .putString(KEY, edits.toString())
                .apply()
        }
    }

    private fun read(context: Context): JSONObject = synchronized(lock) {
        runCatching {
            JSONObject(context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(KEY, "{}") ?: "{}")
        }.getOrDefault(JSONObject())
    }
}
