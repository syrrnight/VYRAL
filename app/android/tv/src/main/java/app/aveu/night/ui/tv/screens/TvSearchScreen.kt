package app.aveu.night.ui.tv.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Search
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.media3.session.MediaController
import app.aveu.night.data.model.BrowseItem
import app.aveu.night.data.model.BrowseType
import app.aveu.night.data.model.EntityType
import app.aveu.night.data.model.MoodGenre
import app.aveu.night.data.model.SearchFilter
import app.aveu.night.data.model.SearchHistoryEntity
import app.aveu.night.data.model.SearchResult
import app.aveu.night.data.model.Song
import app.aveu.night.data.model.UiState
import app.aveu.night.playback.playSongs
import app.aveu.night.ui.MainViewModel
import app.aveu.night.ui.SearchSource
import app.aveu.night.ui.tv.components.TvActivityIndicator
import app.aveu.night.ui.tv.components.TvButton
import app.aveu.night.ui.tv.components.TvChromeScrollEffect
import app.aveu.night.ui.tv.components.TvEmptyState
import app.aveu.night.ui.tv.components.TvErrorState
import app.aveu.night.ui.tv.components.TvListRow
import app.aveu.night.ui.tv.components.TvLockup
import app.aveu.night.ui.tv.components.TvMoodCard
import app.aveu.night.ui.tv.components.TvSegmented
import app.aveu.night.ui.tv.components.TvShelf
import app.aveu.night.ui.tv.components.TvShelfTitle
import app.aveu.night.ui.tv.components.TvSongRow
import app.aveu.night.ui.tv.components.TvTextField
import app.aveu.night.ui.tv.dialogs.TvSongMenu
import app.aveu.night.ui.tv.theme.TvDimensions
import app.aveu.night.sharedui.resources.*
import kotlinx.coroutines.launch
import org.jetbrains.compose.resources.stringResource

private val SearchFilters = listOf(
    SearchFilter.ALL,
    SearchFilter.SONGS,
    SearchFilter.ALBUMS,
    SearchFilter.ARTISTS,
    SearchFilter.PLAYLISTS,
)

@Composable
fun TvSearchScreen(
    viewModel: MainViewModel,
    mediaController: MediaController?,
    onNavigateToDetail: (browseId: String, title: String, subtitle: String, thumbnailUrl: String?, type: BrowseType) -> Unit,
    onNavigateToNowPlaying: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val query by viewModel.query.collectAsState()
    val resultsState by viewModel.results.collectAsState()
    val filter by viewModel.filter.collectAsState()
    val searchSource by viewModel.searchSource.collectAsState()
    val libraryResults by viewModel.libraryResults.collectAsState()
    val addonResults by viewModel.addonResults.collectAsState()
    val history by viewModel.searchHistory.collectAsState()
    val suggestions by viewModel.suggestions.collectAsState()
    val exploreState by viewModel.explore.collectAsState()
    val loadingMore by viewModel.searchLoadingMore.collectAsState()
    val context = androidx.compose.ui.platform.LocalContext.current
    val keyboard = LocalSoftwareKeyboardController.current
    val scope = rememberCoroutineScope()
    var menuSong by remember { mutableStateOf<Song?>(null) }

    val listState = rememberLazyListState()
    TvChromeScrollEffect(listState)
    LaunchedEffect(Unit) { viewModel.onExploreShown() }
    val moodGenres = remember(exploreState) {
        (exploreState as? UiState.Success)?.data
            ?.flatMap { it.items }
            ?.distinctBy { it.browseId to it.params }
            .orEmpty()
    }

    val playSong: (Song) -> Unit = { song ->
        val config = app.aveu.night.data.sources.SourceRegistry
        if (config.permitsForPlayback(config.parseTrackKey(song.videoId)?.first)) {
            scope.launch { mediaController?.playSongs(listOf(song), 0) }
            onNavigateToNowPlaying()
        } else {
            android.widget.Toast.makeText(context, "Select Lossless audio quality to play this source.", android.widget.Toast.LENGTH_SHORT).show()
        }
    }
    // Whatever is played or opened from here is remembered, as the phone does,
    // so it shows under Recent Searches next time.
    val playResult: (Song) -> Unit = { song ->
        viewModel.recordEntity(
            SearchHistoryEntity(
                id = song.videoId,
                title = song.title,
                subtitle = song.artist,
                artworkUrl = song.thumbnailUrl,
                entityType = EntityType.TRACK,
            ),
        )
        playSong(song)
    }
    val openBrowse: (BrowseItem) -> Unit = { item ->
        viewModel.recordEntity(
            SearchHistoryEntity(
                id = item.browseId,
                title = item.title,
                subtitle = item.subtitle,
                artworkUrl = item.thumbnailUrl,
                entityType = when (item.type) {
                    BrowseType.ALBUM -> EntityType.ALBUM
                    BrowseType.ARTIST -> EntityType.ARTIST
                    BrowseType.PLAYLIST -> EntityType.PLAYLIST
                    BrowseType.OTHER -> EntityType.OTHER
                },
            ),
        )
        onNavigateToDetail(item.browseId, item.title, item.subtitle, item.thumbnailUrl, item.type)
    }

    val results = (resultsState as? UiState.Success)?.data
    val deduped = remember(results) { results?.deduplicated().orEmpty() }
    if (results != null && filter != SearchFilter.ALL) {
        val nearEnd by remember(listState) {
            derivedStateOf {
                val last = listState.layoutInfo.visibleItemsInfo.lastOrNull()?.index ?: 0
                last >= listState.layoutInfo.totalItemsCount - 3
            }
        }
        LaunchedEffect(nearEnd, results.size) { if (nearEnd) viewModel.loadMoreSearchResults() }
    }

    LazyColumn(
        state = listState,
        modifier = modifier.fillMaxSize(),
        contentPadding = PaddingValues(top = TvDimensions.ContentTop, bottom = 45.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        item(key = "field") {
            Column(
                modifier = Modifier.padding(horizontal = TvDimensions.SafeMarginHorizontal),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                TvTextField(
                    value = query,
                    onValueChange = viewModel::onQueryChange,
                    placeholder = when (searchSource) {
                        SearchSource.LIBRARY -> "Search Library"
                        SearchSource.ADDONS -> "Search Add-ons"
                        SearchSource.ALL -> "Artists, Songs, Albums and More"
                    },
                    leadingIcon = Icons.Rounded.Search,
                    imeAction = ImeAction.Search,
                    onImeAction = {
                        keyboard?.hide()
                        viewModel.submitSearch()
                    },
                    modifier = Modifier.widthIn(max = 576.dp),
                )
                Spacer(modifier = Modifier.height(12.dp))
                TvSegmented(
                    options = listOf("All", "Library", "Add-ons"),
                    selectedIndex = SearchSource.entries.indexOf(searchSource),
                    onSelect = { viewModel.setSearchSource(SearchSource.entries[it]) },
                )
                if (searchSource == SearchSource.ALL && resultsState != null) {
                    Spacer(modifier = Modifier.height(14.dp))
                    TvSegmented(
                        options = SearchFilters.map { it.label },
                        selectedIndex = SearchFilters.indexOf(filter).coerceAtLeast(0),
                        onSelect = { viewModel.onFilterChange(SearchFilters[it]) },
                    )
                }
                Spacer(modifier = Modifier.height(11.dp))
            }
        }

        if (searchSource != SearchSource.ALL) {
            val sourceResults = when (searchSource) {
                SearchSource.LIBRARY -> libraryResults
                SearchSource.ADDONS -> addonResults
                SearchSource.ALL -> null
            }
            when (val state = sourceResults) {
                null -> item(key = "source-empty") {
                    TvEmptyState(
                        title = if (searchSource == SearchSource.LIBRARY) "Search Library" else "Search Add-ons",
                        message = when {
                            query.isBlank() -> "Enter a track, artist or album to search this source."
                            searchSource == SearchSource.ADDONS -> "Press Search to look across enabled add-ons."
                            else -> "No local tracks matched this search."
                        },
                        modifier = Modifier.height(240.dp),
                    )
                }
                UiState.Loading -> item(key = "source-loading") {
                    Box(Modifier.fillMaxWidth().padding(top = 48.dp), contentAlignment = Alignment.Center) {
                        TvActivityIndicator()
                    }
                }
                is UiState.Error -> item(key = "source-error") {
                    TvErrorState(
                        message = state.message,
                        onRetry = if (searchSource == SearchSource.LIBRARY) viewModel::loadLibrarySongs else viewModel::submitSearch,
                        modifier = Modifier.height(256.dp),
                    )
                }
                is UiState.Success -> if (state.data.isEmpty()) {
                    item(key = "source-no-results") {
                        TvEmptyState(
                            title = "No Results",
                            message = "Nothing matched “$query”. Check the spelling or try other words.",
                            modifier = Modifier.height(256.dp),
                        )
                    }
                } else {
                    items(state.data, key = { "${searchSource.name}:${it.videoId}" }) { song ->
                        TvSongRow(
                            song = song,
                            onClick = { playResult(song) },
                            modifier = Modifier.widthIn(max = 820.dp),
                        )
                    }
                }
            }
        } else when (val state = resultsState) {
            null -> if (query.isNotBlank() && suggestions.isNotEmpty()) {
                items(suggestions, key = { "suggest:$it" }) { suggestion ->
                    Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
                        TvListRow(
                            title = suggestion,
                            leadingIcon = Icons.Rounded.Search,
                            resting = androidx.compose.ui.graphics.Color.Transparent,
                            modifier = Modifier.widthIn(max = 576.dp),
                            onClick = {
                                keyboard?.hide()
                                viewModel.searchFor(suggestion)
                            },
                        )
                    }
                }
            } else {
                idleContent(
                    moodGenres = moodGenres,
                    onMoodGenre = viewModel::openMoodGenre,
                    history = history,
                    onHistory = { entity ->
                        val type = when (entity.entityType) {
                            EntityType.ALBUM -> BrowseType.ALBUM
                            EntityType.ARTIST -> BrowseType.ARTIST
                            EntityType.PLAYLIST -> BrowseType.PLAYLIST
                            EntityType.TRACK -> null
                            else -> BrowseType.OTHER
                        }
                        when {
                            type != null -> onNavigateToDetail(entity.id, entity.title, entity.subtitle, entity.artworkUrl, type)
                            // A typed query with nothing behind it: run it again.
                            entity.id.startsWith("q:") || entity.id.isBlank() -> viewModel.searchFor(entity.title)
                            else -> playSong(
                                Song(
                                    videoId = entity.id,
                                    title = entity.title,
                                    artist = entity.subtitle,
                                    thumbnailUrl = entity.artworkUrl,
                                ),
                            )
                        }
                    },
                    onClearHistory = viewModel::clearSearchHistory,
                )
            }
            UiState.Loading -> item(key = "loading") {
                Box(Modifier.fillMaxWidth().padding(top = 48.dp), contentAlignment = Alignment.Center) {
                    TvActivityIndicator()
                }
            }
            is UiState.Error -> item(key = "error") {
                TvErrorState(message = state.message, onRetry = viewModel::submitSearch, modifier = Modifier.height(256.dp))
            }
            is UiState.Success -> if (deduped.isEmpty()) {
                item(key = "empty") {
                    TvEmptyState(
                        title = "No Results",
                        message = "Nothing matched “$query”. Check the spelling or try other words.",
                        modifier = Modifier.height(256.dp),
                    )
                }
            } else if (filter == SearchFilter.ALL) {
                groupedResults(deduped, playResult, openBrowse, onSongMenu = { menuSong = it })
            } else {
                filteredResults(deduped, playResult, openBrowse, onSongMenu = { menuSong = it })
                if (loadingMore) {
                    item(key = "more") {
                        Box(Modifier.fillMaxWidth().padding(16.dp), contentAlignment = Alignment.Center) {
                            TvActivityIndicator()
                        }
                    }
                }
            }
        }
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

/**
 * Before a search: what was searched for lately, laid out as the results are —
 * a grid of lockups — with a Clear on its heading.
 */
private fun LazyListScope.idleContent(
    moodGenres: List<MoodGenre>,
    onMoodGenre: (MoodGenre) -> Unit,
    history: List<app.aveu.night.data.model.SearchHistoryEntity>,
    onHistory: (app.aveu.night.data.model.SearchHistoryEntity) -> Unit,
    onClearHistory: () -> Unit,
) {
    if (history.isEmpty()) {
        if (moodGenres.isEmpty()) {
            item(key = "idleEmpty") {
                TvEmptyState(
                    title = "Search aveu",
                    message = "Find songs, albums, artists and playlists.",
                    modifier = Modifier.height(240.dp),
                )
            }
        } else {
            browseMoodGenres(moodGenres, onMoodGenre)
        }
        return
    }
    item(key = "recentTitle") {
        TvShelfTitle(
            title = "Recent Searches",
            trailing = { TvButton(text = "Clear", onClick = onClearHistory) },
            modifier = Modifier.padding(top = 6.dp, bottom = 5.dp),
        )
    }
    items(history.chunked(GridColumns), key = { row -> "recent:" + row.first().let { "${it.entityType}:${it.id}:${it.title}" } }) { row ->
        TvGridRow(count = row.size) { index, cell ->
            val entity = row[index]
            TvLockup(
                title = entity.title,
                subtitle = entity.subtitle.takeIf { it.isNotBlank() },
                artworkUrl = entity.artworkUrl,
                circle = entity.entityType == EntityType.ARTIST,
                width = Dp.Unspecified,
                onClick = { onHistory(entity) },
                modifier = cell,
            )
        }
    }
    browseMoodGenres(moodGenres, onMoodGenre)
}

private fun LazyListScope.browseMoodGenres(
    moodGenres: List<MoodGenre>,
    onMoodGenre: (MoodGenre) -> Unit,
) {
    if (moodGenres.isEmpty()) return
    item(key = "moodsTitle") {
        TvShelfTitle(
            title = stringResource(Res.string.moods_and_genres),
            modifier = Modifier.padding(top = 6.dp, bottom = 5.dp),
        )
    }
    items(
        moodGenres.chunked(GridColumns),
        key = { row -> "moods:" + row.first().let { "${it.browseId}|${it.params}" } },
    ) { row ->
        TvGridRow(count = row.size) { index, cell ->
            val category = row[index]
            TvMoodCard(
                item = category,
                onClick = { onMoodGenre(category) },
                modifier = cell,
            )
        }
    }
}

/** Columns in Search's grids: the recent searches and a single-kind result list. */
private const val GridColumns = 5

/**
 * One row of a five-column grid, aligned to the safe margins. Short rows keep
 * their cells the width of a full row's.
 */
@Composable
private fun TvGridRow(count: Int, cell: @Composable RowScope.(index: Int, cell: Modifier) -> Unit) {
    Row(
        modifier = Modifier.padding(horizontal = TvDimensions.SafeMarginHorizontal, vertical = 8.dp),
        horizontalArrangement = Arrangement.spacedBy(TvDimensions.CardSpacing),
    ) {
        repeat(count) { index -> cell(index, Modifier.weight(1f)) }
        repeat(GridColumns - count) { Spacer(Modifier.weight(1f)) }
    }
}

/** "All": the best matches first, then a shelf per kind. */
private fun LazyListScope.groupedResults(
    results: List<SearchResult>,
    onPlaySong: (Song) -> Unit,
    onOpen: (BrowseItem) -> Unit,
    onSongMenu: (Song) -> Unit,
) {
    val songs = results.mapNotNull { it.song() }
    val browse = results.filterIsInstance<SearchResult.Browse>().map { it.item }

    item(key = "top") {
        TvShelf(title = "Top Results", items = results.take(10), key = { it.resultKey() }) { result ->
            ResultLockup(result, onPlaySong, onOpen, onSongMenu)
        }
    }
    if (songs.isNotEmpty()) {
        item(key = "songsTitle") { TvShelfTitle(title = "Songs") }
        songGrid(songs.take(12), onPlaySong, onSongMenu, keyPrefix = "song")
    }
    listOf(
        BrowseType.ARTIST to "Artists",
        BrowseType.ALBUM to "Albums",
        BrowseType.PLAYLIST to "Playlists",
        BrowseType.OTHER to "More",
    ).forEach { (type, title) ->
        val group = browse.filter { it.type == type }
        if (group.isNotEmpty()) {
            item(key = "group:$type") {
                TvShelf(title = title, items = group, key = { it.browseId }) { item ->
                    TvLockup(
                        title = item.title,
                        subtitle = if (type == BrowseType.ARTIST) null else item.subtitle,
                        artworkUrl = item.thumbnailUrl,
                        circle = type == BrowseType.ARTIST,
                        width = if (type == BrowseType.ARTIST) 120.dp else 131.dp,
                        onClick = { onOpen(item) },
                    )
                }
            }
        }
    }
}

/** One kind only: songs as a three-column list, everything else as a grid of lockups. */
private fun LazyListScope.filteredResults(
    results: List<SearchResult>,
    onPlaySong: (Song) -> Unit,
    onOpen: (BrowseItem) -> Unit,
    onSongMenu: (Song) -> Unit,
) {
    val songs = results.mapNotNull { it.song() }
    if (songs.size >= results.size / 2) {
        songGrid(songs, onPlaySong, onSongMenu, keyPrefix = "fsong")
        return
    }
    val browse = results.filterIsInstance<SearchResult.Browse>().map { it.item }
    items(browse.chunked(GridColumns), key = { row -> "frow:${row.first().browseId}" }) { row ->
        TvGridRow(count = row.size) { index, cell ->
            val item = row[index]
            TvLockup(
                title = item.title,
                subtitle = if (item.type == BrowseType.ARTIST) null else item.subtitle,
                artworkUrl = item.thumbnailUrl,
                circle = item.type == BrowseType.ARTIST,
                width = Dp.Unspecified,
                onClick = { onOpen(item) },
                modifier = cell,
            )
        }
    }
}

private fun LazyListScope.songGrid(
    songs: List<Song>,
    onPlaySong: (Song) -> Unit,
    onSongMenu: (Song) -> Unit,
    keyPrefix: String,
) {
    items(songs.chunked(3), key = { row -> "$keyPrefix:${row.first().videoId}" }) { row ->
        Row(
            modifier = Modifier.padding(horizontal = TvDimensions.SafeMarginHorizontal - 11.dp),
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            row.forEach { song ->
                TvSongRow(
                    song = song,
                    showArtwork = true,
                    onClick = { onPlaySong(song) },
                    onLongClick = { onSongMenu(song) },
                    modifier = Modifier.weight(1f),
                )
            }
            repeat(3 - row.size) { Spacer(Modifier.weight(1f)) }
        }
    }
}

@Composable
private fun ResultLockup(
    result: SearchResult,
    onPlaySong: (Song) -> Unit,
    onOpen: (BrowseItem) -> Unit,
    onSongMenu: (Song) -> Unit,
) {
    val song = result.song()
    if (song != null) {
        TvLockup(
            title = song.title,
            subtitle = song.artist,
            artworkUrl = song.thumbnailUrl,
            width = 131.dp,
            onClick = { onPlaySong(song) },
            onLongClick = { onSongMenu(song) },
        )
    } else if (result is SearchResult.Browse) {
        val item = result.item
        TvLockup(
            title = item.title,
            subtitle = if (item.type == BrowseType.ARTIST) null else item.subtitle,
            artworkUrl = item.thumbnailUrl,
            circle = item.type == BrowseType.ARTIST,
            width = if (item.type == BrowseType.ARTIST) 120.dp else 131.dp,
            onClick = { onOpen(item) },
        )
    }
}

private fun SearchResult.song(): Song? = when (this) {
    is SearchResult.TopTrack -> song
    is SearchResult.Track -> song
    is SearchResult.Browse -> null
}

private fun SearchResult.resultKey(): String = when (this) {
    is SearchResult.TopTrack -> "t:${song.videoId}"
    is SearchResult.Track -> "t:${song.videoId}"
    is SearchResult.Browse -> "b:${item.browseId}"
}

/** Drops repeats: the same video id, the same title-and-artist, or the same browse id. */
private fun List<SearchResult>.deduplicated(): List<SearchResult> {
    val ids = HashSet<String>()
    val names = HashSet<String>()
    return filter { result ->
        when (result) {
            is SearchResult.Browse -> result.item.browseId.isBlank() || ids.add("b:" + result.item.browseId)
            else -> {
                val song = result.song() ?: return@filter true
                val name = song.title.trim().lowercase() + "|" + song.artist.trim().lowercase()
                (song.videoId.isBlank() || ids.add("t:" + song.videoId)) && names.add(name)
            }
        }
    }
}
