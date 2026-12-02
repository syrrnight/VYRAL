package app.aveu.night.ui.tv.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.media3.session.MediaController
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Radio
import androidx.compose.material3.Icon
import app.aveu.night.data.model.BrowseType
import app.aveu.night.data.model.Song
import app.aveu.night.data.model.UiState
import app.aveu.night.ui.tv.dialogs.startRadioStation
import app.aveu.night.ui.MainViewModel
import app.aveu.night.ui.tv.components.TvActivityIndicator
import app.aveu.night.ui.tv.components.TvEmptyState
import app.aveu.night.ui.tv.components.TvErrorState
import app.aveu.night.ui.tv.components.TvLockup
import app.aveu.night.ui.tv.components.TvShelfTitle
import app.aveu.night.ui.tv.components.TvButton
import kotlinx.coroutines.delay
import app.aveu.night.ui.tv.theme.TvDimensions
import app.aveu.night.ui.tv.theme.TvGlass
import kotlinx.coroutines.launch

@Composable
fun TvRadioScreen(
    viewModel: MainViewModel,
    mediaController: MediaController?,
    onNavigateToDetail: (browseId: String, title: String, subtitle: String, thumbnailUrl: String?, type: BrowseType) -> Unit,
    onNavigateToNowPlaying: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val signedIn by viewModel.signedIn.collectAsState()
    val history by viewModel.history.collectAsState()
    val mixes by viewModel.mixes.collectAsState()
    val randomStations by viewModel.radioStations.collectAsState()
    val radioLoading by viewModel.radioStationsLoading.collectAsState()
    val scope = rememberCoroutineScope()

    LaunchedEffect(signedIn) {
        if (signedIn) viewModel.loadHistory()
        viewModel.onMixesShown()
        viewModel.randomizeRadio()
        while (true) { delay(60_000); viewModel.randomizeRadio() }
    }

    LazyVerticalGrid(
        columns = GridCells.Adaptive(220.dp),
        modifier = modifier.fillMaxSize(),
        contentPadding = PaddingValues(
            start = TvDimensions.SafeMarginHorizontal,
            end = TvDimensions.SafeMarginHorizontal,
            top = TvDimensions.ContentTop + 4.dp,
            bottom = 45.dp,
        ),
        horizontalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(20.dp),
        verticalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(20.dp),
    ) {
        item(key = "randomize-radio", span = { GridItemSpan(maxLineSpan) }) {
            TvButton(text = "Randomize stations", onClick = viewModel::randomizeRadio)
        }
        when (val state = when {
            randomStations.isNotEmpty() -> UiState.Success(randomStations)
            radioLoading -> UiState.Loading
            signedIn -> history
            else -> UiState.Success(emptyList())
        }) {
            UiState.Loading -> item(span = { GridItemSpan(maxLineSpan) }) {
                Box(Modifier.fillMaxSize().padding(48.dp), contentAlignment = Alignment.Center) {
                    TvActivityIndicator()
                }
            }
            is UiState.Error -> item(span = { GridItemSpan(maxLineSpan) }) {
                TvErrorState(message = state.message, onRetry = viewModel::loadHistory)
            }
            is UiState.Success -> {
                val stations = state.data.distinctBy(Song::videoId).take(12)
                if (stations.isEmpty()) {
                    item(span = { GridItemSpan(maxLineSpan) }) {
                        TvEmptyState(
                            title = "No Stations Yet",
                            message = "Choose Randomize stations to find music. Radio works without signing in.",
                        )
                    }
                } else {
                    item(key = "recent-title", span = { GridItemSpan(maxLineSpan) }) {
                        TvShelfTitle("Recent Tracks")
                    }
                    items(stations, key = { "station:${it.videoId}" }) { song ->
                        TvLockup(
                            title = "Radio for ${song.artist.ifBlank { song.title }}",
                            subtitle = song.title,
                            artworkUrl = song.thumbnailUrl,
                            width = Dp.Unspecified,
                            onClick = {
                                scope.launch { mediaController?.startRadioStation(song) }
                                onNavigateToNowPlaying()
                            },
                            overlay = {
                                Box(
                                    Modifier.align(Alignment.TopEnd).padding(13.dp).size(42.dp)
                                        .clip(CircleShape).background(TvGlass.Bar),
                                    contentAlignment = Alignment.Center,
                                ) {
                                    Icon(
                                        imageVector = Icons.Rounded.Radio,
                                        contentDescription = "Start radio",
                                        tint = Color.White,
                                    )
                                }
                            },
                        )
                    }
                }
            }
        }

        val mixItems = (mixes as? UiState.Success)?.data.orEmpty().map { it.item }
        if (mixItems.isNotEmpty()) {
            item(key = "mixes-title", span = { GridItemSpan(maxLineSpan) }) {
                TvShelfTitle("Your Mixes", modifier = Modifier.padding(top = 12.dp))
            }
            items(mixItems, key = { "mix:${it.browseId ?: it.title}" }) { item ->
                TvLockup(
                    title = item.title,
                    subtitle = item.subtitle,
                    artworkUrl = item.thumbnailUrl,
                    width = Dp.Unspecified,
                    onClick = {
                        item.browseId?.let { browseId ->
                            onNavigateToDetail(
                                browseId,
                                item.title,
                                item.subtitle,
                                item.thumbnailUrl,
                                browseTypeOf(browseId),
                            )
                        }
                    },
                )
            }
        }
    }
}
