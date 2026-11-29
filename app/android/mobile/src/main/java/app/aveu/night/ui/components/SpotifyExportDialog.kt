package app.aveu.night.ui.components

import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import app.aveu.night.R
import app.aveu.night.data.model.Song
import app.aveu.night.data.settings.AppSettings
import app.aveu.night.data.spotify.SpotifyPartialExportException
import app.aveu.night.data.spotify.SpotifyPlaylistExport
import app.aveu.night.data.spotify.SpotifyPlaylistExportResult
import kotlinx.coroutines.launch

@Composable
fun SpotifyExportDialog(
    title: String,
    songs: List<Song>,
    onDismiss: () -> Unit,
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val refreshToken by AppSettings.spotifyExportRefreshToken.collectAsState()
    var playlistTitle by remember(title) { mutableStateOf(title) }
    var isPublic by remember { mutableStateOf(false) }
    var working by remember { mutableStateOf(false) }
    var completed by remember { mutableStateOf(0) }
    var result by remember { mutableStateOf<SpotifyPlaylistExportResult?>(null) }
    var partialUrl by remember { mutableStateOf<String?>(null) }
    var error by remember { mutableStateOf<String?>(null) }

    AlertDialog(
        onDismissRequest = { if (!working) onDismiss() },
        title = { Text(stringResource(R.string.spotify_export_title)) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Text(
                    stringResource(R.string.spotify_export_description, songs.size),
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                OutlinedTextField(
                    value = playlistTitle,
                    onValueChange = { playlistTitle = it },
                    label = { Text(stringResource(R.string.spotify_export_name)) },
                    singleLine = true,
                    enabled = !working,
                    modifier = Modifier.fillMaxWidth(),
                )
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Column(Modifier.weight(1f)) {
                        Text(stringResource(R.string.spotify_export_public))
                        Text(
                            stringResource(R.string.spotify_export_public_subtitle),
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                    Spacer(Modifier.width(12.dp))
                    Switch(checked = isPublic, enabled = !working, onCheckedChange = { isPublic = it })
                }
                if (!SpotifyPlaylistExport.isConfigured) {
                    Text(
                        stringResource(R.string.spotify_export_not_configured),
                        color = MaterialTheme.colorScheme.error,
                    )
                }
                if (working) {
                    LinearProgressIndicator(
                        progress = { if (songs.isEmpty()) 0f else completed.toFloat() / songs.size },
                        modifier = Modifier.fillMaxWidth(),
                    )
                    Text(stringResource(R.string.spotify_export_matching, completed, songs.size))
                }
                result?.let { exported ->
                    Text(
                        if (exported.playlistUrl == null) stringResource(R.string.spotify_export_no_matches)
                        else stringResource(R.string.spotify_export_done, exported.matchedCount, exported.totalCount),
                        color = if (exported.playlistUrl == null) MaterialTheme.colorScheme.error
                        else MaterialTheme.colorScheme.primary,
                    )
                    if (exported.unmatched.isNotEmpty()) {
                        Text(
                            stringResource(R.string.spotify_export_unmatched, exported.unmatched.size),
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                        exported.unmatched.take(4).forEach { song ->
                            Text("• ${song.title} — ${song.artist}", style = MaterialTheme.typography.bodySmall)
                        }
                    }
                }
                error?.let { Text(it, color = MaterialTheme.colorScheme.error) }
                partialUrl?.let { url ->
                    TextButton(onClick = { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url))) }) {
                        Text(stringResource(R.string.spotify_export_open_partial))
                    }
                }
            }
        },
        confirmButton = {
            if (working) {
                CircularProgressIndicator(modifier = Modifier.padding(horizontal = 14.dp))
            } else if (result?.playlistUrl != null) {
                Button(onClick = {
                    context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(result!!.playlistUrl)))
                }) { Text(stringResource(R.string.spotify_export_open)) }
            } else {
                Button(
                    enabled = SpotifyPlaylistExport.isConfigured && playlistTitle.isNotBlank(),
                    onClick = {
                        working = true
                        completed = 0
                        error = null
                        result = null
                        partialUrl = null
                        scope.launch {
                            try {
                                result = SpotifyPlaylistExport.export(
                                    context = context,
                                    songs = songs,
                                    title = playlistTitle,
                                    public = isPublic,
                                    onProgress = { done, _ -> completed = done },
                                )
                            } catch (failure: SpotifyPartialExportException) {
                                partialUrl = failure.playlistUrl
                                error = failure.message
                            } catch (failure: Exception) {
                                error = failure.message ?: context.getString(R.string.spotify_export_failed)
                            } finally {
                                working = false
                            }
                        }
                    },
                ) {
                    Text(
                        stringResource(
                            if (refreshToken.isBlank()) R.string.spotify_export_connect
                            else R.string.spotify_export_button,
                        ),
                    )
                }
            }
        },
        dismissButton = {
            Row(verticalAlignment = Alignment.CenterVertically) {
                if (refreshToken.isNotBlank()) {
                    TextButton(
                        enabled = !working,
                        onClick = {
                            scope.launch {
                                SpotifyPlaylistExport.disconnect()
                                error = null
                                result = null
                                partialUrl = null
                            }
                        },
                    ) { Text(stringResource(R.string.spotify_export_disconnect)) }
                }
                TextButton(enabled = !working, onClick = onDismiss) {
                    Text(stringResource(if (result?.playlistUrl != null || partialUrl != null) R.string.done else R.string.cancel))
                }
            }
        },
    )
}
