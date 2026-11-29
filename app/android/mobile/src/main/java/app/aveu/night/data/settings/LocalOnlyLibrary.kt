package app.aveu.night.data.settings

import app.aveu.night.data.model.HomeShelf
import app.aveu.night.data.model.LibraryPage
import app.aveu.night.data.model.LikeStatus
import app.aveu.night.data.model.ShelfItem
import app.aveu.night.data.model.Song

internal const val LOCAL_ONLY_LIKED_BROWSE_ID = "local:library:liked"

internal fun pendingLibraryChangesForListener(
    changes: List<PendingLibraryChange>,
    accountId: String?,
    profileId: String?,
): List<PendingLibraryChange> = changes.filter {
    it.accountId == null || (it.accountId == accountId && it.profileId == profileId)
}

internal fun pendingLikedSongs(
    existing: List<Song>,
    changes: List<PendingLibraryChange>,
): List<Song> {
    val songs = LinkedHashMap(existing.associateBy { it.videoId })
    changes.filter { it.kind == LibraryChangeKind.LIKE }.forEach { change ->
        if (change.value == LikeStatus.LIKE.name) {
            songs.remove(change.entityId)
            songs[change.entityId] = Song(
                videoId = change.entityId,
                title = change.title ?: change.entityId,
                artist = change.subtitle.orEmpty(),
                thumbnailUrl = change.thumbnailUrl,
            )
        } else {
            songs.remove(change.entityId)
        }
    }
    return songs.values.toList()
}

internal fun applyPendingLibraryChanges(
    page: LibraryPage,
    changes: List<PendingLibraryChange>,
): LibraryPage {
    val liked = pendingLikedSongs(page.likedSongs, changes)
    val collectionChanges = changes.filter {
        it.kind == LibraryChangeKind.RELEASE || it.kind == LibraryChangeKind.ARTIST
    }
    val shelfNames = listOf("Playlists", "Albums", "Artists")
    val shelves = page.shelves.filterNot { it.title in shelfNames }.map { shelf ->
        if (shelf.title == "Subscriptions") {
            val followedIds = collectionChanges.filter { it.kind == LibraryChangeKind.ARTIST }
                .mapTo(HashSet()) { it.entityId }
            shelf.copy(items = shelf.items.filterNot { it.browseId in followedIds })
        } else {
            shelf
        }
    }.toMutableList()

    shelfNames.forEach { shelfName ->
        val kind = if (shelfName == "Artists") LibraryChangeKind.ARTIST else LibraryChangeKind.RELEASE
        val updates = collectionChanges.filter { change ->
            val collection = change.collection ?: when {
                change.kind == LibraryChangeKind.ARTIST -> "Artists"
                change.entityId.startsWith("MPREb") || change.entityId.startsWith("OLAK") -> "Albums"
                else -> "Playlists"
            }
            change.kind == kind && collection == shelfName
        }
        val items = page.shelves.firstOrNull { it.title == shelfName }?.items.orEmpty()
            .filterNot { item ->
                updates.lastOrNull { it.entityId == item.browseId }?.value == "false"
            }.toMutableList()
        updates.filter { it.value == "true" }.asReversed().forEach { change ->
            items.removeAll { it.browseId == change.entityId }
            items.add(
                0,
                ShelfItem(
                    title = change.title ?: change.entityId,
                    subtitle = change.subtitle.orEmpty(),
                    thumbnailUrl = change.thumbnailUrl,
                    videoId = null,
                    browseId = change.entityId,
                ),
            )
        }
        if (items.isNotEmpty()) shelves += HomeShelf(shelfName, items)
    }

    if (liked.isNotEmpty()) {
        val playlists = shelves.firstOrNull { it.title == "Playlists" }
        val card = ShelfItem(
            title = "Liked Songs",
            subtitle = "${liked.size} songs",
            thumbnailUrl = liked.firstNotNullOfOrNull { it.thumbnailUrl },
            videoId = null,
            browseId = LOCAL_ONLY_LIKED_BROWSE_ID,
        )
        val updated = playlists?.copy(items = listOf(card) + playlists.items.filterNot {
            it.browseId == LOCAL_ONLY_LIKED_BROWSE_ID || it.browseId == "VLLM"
        }) ?: HomeShelf("Playlists", listOf(card))
        shelves.removeAll { it.title == "Playlists" }
        shelves.add(0, updated)
    }

    return page.copy(likedSongs = liked, shelves = shelves)
}
