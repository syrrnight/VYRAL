package app.aveu.night.ui.tv.screens

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.foundation.background
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.res.stringResource
import androidx.media3.session.MediaController
import app.aveu.night.R
import app.aveu.night.data.model.BrowseType
import app.aveu.night.data.model.HomeShelf
import app.aveu.night.data.model.MoodGenre
import app.aveu.night.data.model.MoodGenreSection
import app.aveu.night.data.model.Song
import app.aveu.night.data.model.ShelfItem
import app.aveu.night.data.model.UiState
import app.aveu.night.playback.playSongs
import app.aveu.night.ui.MainViewModel
import app.aveu.night.sharedui.resources.Res
import app.aveu.night.sharedui.resources.moods_and_genres
import app.aveu.night.ui.screens.MOOD_CARD_ASPECT
import app.aveu.night.ui.tv.components.TvChromeScrollEffect
import app.aveu.night.ui.tv.components.TvErrorState
import app.aveu.night.ui.tv.components.TvMoodCard
import app.aveu.night.ui.tv.components.TvLockup
import app.aveu.night.ui.tv.components.TvShelf
import app.aveu.night.ui.tv.dialogs.TvSongMenu
import app.aveu.night.ui.tv.theme.TvDimensions
import app.aveu.night.ui.tv.theme.TvGlass
import app.aveu.night.ui.tv.theme.TvType
import kotlinx.coroutines.launch
import org.jetbrains.compose.resources.stringResource as composeStringResource

/**
 * Explore, laid out as the phone's: every mood and genre in one grid (the
 * server's sections only decide the order), each a colour-striped duotone
 * sleeve. Choosing one opens its playlists as shelves; Back returns to the grid.
 */
@Composable
fun TvExploreScreen(
    viewModel: MainViewModel,
    mediaController: MediaController?,
    onNavigateToDetail: (browseId: String, title: String, subtitle: String, thumbnailUrl: String?, type: BrowseType) -> Unit,
    onNavigateToNowPlaying: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val selected by viewModel.selectedMoodGenre.collectAsState()
    val mood = selected
    if (mood == null) {
        val explore by viewModel.explore.collectAsState()
        val exploreShelves by viewModel.exploreShelves.collectAsState()
        val scope = rememberCoroutineScope()
        LaunchedEffect(Unit) { viewModel.onExploreShown() }
        TvMoodGrid(
            state = explore,
            shelvesState = exploreShelves,
            onCategory = viewModel::openMoodGenre,
            onFeaturedItemClick = { item ->
                openShelfItem(
                    item = item,
                    onPlaySong = { song ->
                        scope.launch { mediaController?.playSongs(listOf(song), 0) }
                        onNavigateToNowPlaying()
                    },
                    onNavigateToDetail = onNavigateToDetail,
                )
            },
            onRetry = { viewModel.loadExplore() },
            modifier = modifier,
        )
    } else {
        BackHandler { viewModel.closeMoodGenre() }
        TvMoodPage(
            mood = mood,
            viewModel = viewModel,
            mediaController = mediaController,
            onNavigateToDetail = onNavigateToDetail,
            onNavigateToNowPlaying = onNavigateToNowPlaying,
            modifier = modifier,
        )
    }
}

@Composable
private fun TvMoodGrid(
    state: UiState<List<MoodGenreSection>>,
    shelvesState: UiState<List<HomeShelf>>,
    onCategory: (MoodGenre) -> Unit,
    onFeaturedItemClick: (ShelfItem) -> Unit,
    onRetry: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val listState = rememberLazyListState()
    TvChromeScrollEffect(listState)

    LazyColumn(
        state = listState,
        modifier = modifier.fillMaxSize(),
        contentPadding = PaddingValues(
            top = TvDimensions.ContentTop + 3.dp,
            bottom = 38.dp,
        ),
        verticalArrangement = Arrangement.spacedBy(24.dp),
    ) {
        when (shelvesState) {
            UiState.Loading -> item(key = "explore:shelves-loading") { TvEditorialSkeleton() }
            is UiState.Error -> item(key = "explore:shelves-error") {
                TvErrorState(message = shelvesState.message, onRetry = onRetry)
            }
            is UiState.Success -> {
                val shelves = shelvesState.data.filter { it.items.isNotEmpty() }
                shelves.firstOrNull()?.let { lead ->
                    item(key = "explore:hero") {
                        TvShelf(
                            title = lead.title,
                            subtitle = lead.subtitle.takeIf { it.isNotBlank() },
                            items = lead.items.take(HERO_COUNT),
                            key = { it.videoId ?: it.browseId ?: it.title },
                        ) { item ->
                            TvLockup(
                                title = item.title,
                                subtitle = item.subtitle,
                                artworkUrl = item.thumbnailUrl,
                                width = HERO_CARD_WIDTH,
                                aspectRatio = 1.5f,
                                onClick = { onFeaturedItemClick(item) },
                            )
                        }
                    }
                    val rest = lead.items.drop(HERO_COUNT)
                    if (rest.isNotEmpty()) item(key = "explore:lead-rest") {
                        TvShelf(
                            title = lead.title,
                            items = rest,
                            key = { it.videoId ?: it.browseId ?: it.title },
                        ) { item ->
                            TvLockup(
                                title = item.title,
                                subtitle = item.subtitle,
                                artworkUrl = item.thumbnailUrl,
                                width = SHELF_CARD_WIDTH,
                                aspectRatio = if (item.isVideo) 16f / 9f else 1f,
                                onClick = { onFeaturedItemClick(item) },
                            )
                        }
                    }
                }
                shelves.drop(1).forEachIndexed { index, shelf ->
                    item(key = "explore:shelf:$index") {
                        TvShelf(
                            title = shelf.title,
                            subtitle = shelf.subtitle.takeIf { it.isNotBlank() },
                            items = shelf.items,
                            key = { it.videoId ?: it.browseId ?: it.title },
                        ) { item ->
                            TvLockup(
                                title = item.title,
                                subtitle = item.subtitle,
                                artworkUrl = item.thumbnailUrl,
                                width = SHELF_CARD_WIDTH,
                                aspectRatio = if (item.isVideo) 16f / 9f else 1f,
                                onClick = { onFeaturedItemClick(item) },
                            )
                        }
                    }
                }
            }
        }
        when (state) {
            UiState.Loading -> item(key = "explore:moods-loading") { TvMoodSkeleton() }
            is UiState.Error -> item(key = "explore:moods-error") {
                TvErrorState(message = state.message, onRetry = onRetry, modifier = Modifier.padding(top = 48.dp))
            }
            is UiState.Success -> {
                state.data.filter { it.items.isNotEmpty() }.forEachIndexed { index, section ->
                    item(key = "explore:moods:$index") {
                        TvShelf(
                            title = section.title,
                            items = section.items.distinctBy { it.browseId to it.params },
                            key = { "${it.browseId}|${it.params}" },
                        ) { item ->
                            TvMoodCard(
                                item = item,
                                onClick = { onCategory(item) },
                                modifier = Modifier.width(MOOD_TILE_WIDTH),
                            )
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun TvEditorialSkeleton() {
    TvShelf(
        title = stringResource(R.string.explore),
        items = listOf(0, 1, 2),
        key = { it },
    ) {
        Box(
            Modifier
                .width(HERO_CARD_WIDTH)
                .aspectRatio(1.5f)
                .clip(RoundedCornerShape(13.dp))
                .background(Color.White.copy(alpha = 0.06f)),
        )
    }
}

@Composable
private fun TvMoodSkeleton() {
    TvShelf(
        title = composeStringResource(Res.string.moods_and_genres),
        items = listOf(0, 1, 2, 3),
        key = { it },
    ) {
        Box(
            Modifier
                .width(MOOD_TILE_WIDTH)
                .aspectRatio(MOOD_CARD_ASPECT)
                .clip(RoundedCornerShape(13.dp))
                .background(Color.White.copy(alpha = 0.06f)),
        )
    }
}

@Composable
private fun TvMoodPage(
    mood: MoodGenre,
    viewModel: MainViewModel,
    mediaController: MediaController?,
    onNavigateToDetail: (browseId: String, title: String, subtitle: String, thumbnailUrl: String?, type: BrowseType) -> Unit,
    onNavigateToNowPlaying: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val shelves by viewModel.moodGenreShelves.collectAsState()
    val scope = rememberCoroutineScope()
    var menuSong by remember { mutableStateOf<Song?>(null) }

    when (val state = shelves) {
        UiState.Loading -> TvShelvesLoading(modifier)
        is UiState.Error -> TvErrorState(
            message = state.message,
            onRetry = { viewModel.openMoodGenre(mood) },
            modifier = modifier,
        )
        is UiState.Success -> TvShelfFeed(
            shelves = state.data,
            onPlaySong = { song ->
                scope.launch { mediaController?.playSongs(listOf(song), 0) }
                onNavigateToNowPlaying()
            },
            onSongMenu = { menuSong = it },
            onNavigateToDetail = onNavigateToDetail,
            header = {
                Text(
                    text = mood.title,
                    style = TvType.LargeTitle,
                    color = TvGlass.TextPrimary,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.padding(
                        start = TvDimensions.SafeMarginHorizontal,
                        end = TvDimensions.SafeMarginHorizontal,
                        bottom = 3.dp,
                    ),
                )
            },
            modifier = modifier,
        )
    }

    menuSong?.let { song ->
        TvSongMenu(
            song = song,
            viewModel = viewModel,
            mediaController = mediaController,
            onNavigateToDetail = onNavigateToDetail,
            onDismiss = { menuSong = null },
        )
    }
}

private val HERO_CARD_WIDTH = 360.dp
private val SHELF_CARD_WIDTH = 170.dp
private val MOOD_TILE_WIDTH = 220.dp
private const val HERO_COUNT = 6
