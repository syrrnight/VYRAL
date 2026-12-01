package app.aveu.night.ui

import app.aveu.night.data.model.HomeShelf
import app.aveu.night.data.model.ShelfItem
import app.aveu.night.data.model.ShelfLayout
import app.aveu.night.data.model.Song

/** Builds feed shelves only from media the device can open without a network request. */
internal fun offlineRecommendationShelves(
    media: List<Song>,
    playlistItems: List<ShelfItem>,
    preferredIds: List<String> = emptyList(),
    madeForYouTitle: String,
    musicTitle: String,
    videosTitle: String,
    playlistsTitle: String,
): List<HomeShelf> {
    val available = media.filter { it.localUri != null }.distinctBy { it.localUri ?: it.videoId }
    val byId = available.associateBy(Song::videoId)
    val recommended = (preferredIds.mapNotNull(byId::get) + available)
        .distinctBy { it.localUri ?: it.videoId }

    fun Song.toShelfItem() = ShelfItem(
        title = title,
        subtitle = listOfNotNull(artist.takeIf(String::isNotBlank), albumName?.takeIf(String::isNotBlank)).joinToString(" • "),
        thumbnailUrl = thumbnailUrl,
        videoId = videoId,
        browseId = null,
        isVideo = isVideo,
        localUri = localUri,
    )

    val music = available.filterNot(Song::isVideo)
    val videos = available.filter(Song::isVideo)
    return buildList {
        if (recommended.isNotEmpty()) add(
            HomeShelf(
                title = madeForYouTitle,
                subtitle = "From downloads and media on this device",
                items = recommended.map { it.toShelfItem() },
            ),
        )
        if (music.isNotEmpty()) add(
            HomeShelf(
                title = musicTitle,
                subtitle = "Available without a connection",
                items = music.map { it.toShelfItem() },
                layout = ShelfLayout.LIST,
            ),
        )
        if (videos.isNotEmpty()) add(
            HomeShelf(
                title = videosTitle,
                subtitle = "Videos stored on this device",
                items = videos.map { it.toShelfItem() },
                layout = ShelfLayout.VIDEO,
            ),
        )
        if (playlistItems.isNotEmpty()) add(HomeShelf(playlistsTitle, playlistItems))
    }
}
