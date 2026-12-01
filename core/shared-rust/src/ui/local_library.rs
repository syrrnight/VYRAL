use std::io::Write;
use std::path::Path;

use crate::backend::Explore;
use crate::backend::Req;
use crate::model::{
    Card, LibraryMutation, LocalRating, PendingLibraryChange, Shelf, ShelfKind, Target, Track,
};

use super::App;

const FILE: &str = "local-library.json";

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub(super) struct LocalLibrary {
    changes: Vec<PendingLibraryChange>,
    #[serde(default)]
    pub(super) playlists: Vec<crate::model::LocalPlaylist>,
}

impl LocalLibrary {
    pub fn load(directory: &Path) -> Self {
        let path = directory.join(FILE);
        std::fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_else(|| {
                if path.exists() {
                    log::warn!("local library: couldn't read {}", path.display());
                }
                Self::default()
            })
    }

    pub fn save(&self, directory: &Path) {
        if let Err(error) = std::fs::create_dir_all(directory) {
            log::warn!(
                "local library: couldn't create {}: {error}",
                directory.display()
            );
            return;
        }
        let path = directory.join(FILE);
        let temporary = directory.join(format!("{FILE}.tmp"));
        let Ok(bytes) = serde_json::to_vec(self) else {
            return;
        };
        let result = (|| {
            let mut file = std::fs::File::create(&temporary)?;
            file.write_all(&bytes)?;
            file.sync_all()?;
            drop(file);
            std::fs::rename(&temporary, &path)
        })();
        if let Err(error) = result {
            log::warn!("local library: couldn't save {}: {error}", path.display());
        }
    }

    pub fn pending_count_for(&self, account_id: Option<&str>, profile_id: Option<&str>) -> usize {
        let playlists = self
            .playlists
            .iter()
            .filter(|p| {
                p.revision != p.synced_revision
                    && (p.account_id.is_none()
                        || (p.account_id.as_deref() == account_id
                            && p.profile_id.as_deref() == profile_id))
            })
            .count();
        playlists
            + match account_id {
                Some(account) => {
                    self.pending_for(account, profile_id).len()
                        + self
                            .changes
                            .iter()
                            .filter(|item| item.account_id.is_none())
                            .count()
                }
                None => self
                    .changes
                    .iter()
                    .filter(|item| item.account_id.is_none())
                    .count(),
            }
    }

    pub fn upsert(&mut self, change: PendingLibraryChange) {
        let key = change_key(&change);
        self.changes.retain(|existing| change_key(existing) != key);
        self.changes.push(change);
    }

    pub fn upsert_all(&mut self, changes: impl IntoIterator<Item = PendingLibraryChange>) {
        for change in changes {
            self.upsert(change);
        }
    }

    pub fn remove_if_current(&mut self, change: &PendingLibraryChange) -> bool {
        let before = self.changes.len();
        self.changes.retain(|current| current != change);
        self.changes.len() != before
    }

    pub fn bind_unassigned(&mut self, account_id: &str, profile_id: Option<&str>) -> bool {
        let mut changed = false;
        for item in &mut self.changes {
            if item.account_id.is_none() {
                item.account_id = Some(account_id.to_owned());
                item.profile_id = profile_id.map(str::to_owned);
                changed = true;
            }
        }
        for playlist in &mut self.playlists {
            if playlist.account_id.is_none() {
                playlist.account_id = Some(account_id.to_owned());
                playlist.profile_id = profile_id.map(str::to_owned);
                changed = true;
            }
        }
        changed
    }

    pub fn pending_for(
        &self,
        account_id: &str,
        profile_id: Option<&str>,
    ) -> Vec<PendingLibraryChange> {
        self.changes
            .iter()
            .filter(|item| {
                item.account_id.as_deref() == Some(account_id)
                    && item.profile_id.as_deref() == profile_id
            })
            .cloned()
            .collect()
    }

    fn visible<'a>(
        &'a self,
        account_id: Option<&str>,
        profile_id: Option<&str>,
    ) -> impl Iterator<Item = &'a PendingLibraryChange> {
        self.changes.iter().filter(move |item| match account_id {
            Some(account) => {
                (item.account_id.as_deref() == Some(account)
                    && item.profile_id.as_deref() == profile_id)
                    || item.account_id.is_none()
            }
            None => item.account_id.is_none(),
        })
    }

    pub fn liked_ids(
        &self,
        existing: &std::collections::HashSet<String>,
        account_id: Option<&str>,
        profile_id: Option<&str>,
    ) -> std::collections::HashSet<String> {
        let mut liked = existing.clone();
        for item in self.visible(account_id, profile_id) {
            if let LibraryMutation::Rate { track, rating } = &item.mutation {
                if *rating == LocalRating::Like {
                    liked.insert(track.id.clone());
                } else {
                    liked.remove(&track.id);
                }
            }
        }
        liked
    }

    pub fn liked_tracks(
        &self,
        existing: &[Track],
        account_id: Option<&str>,
        profile_id: Option<&str>,
    ) -> Vec<Track> {
        let mut tracks = existing.to_vec();
        for item in self.visible(account_id, profile_id) {
            let LibraryMutation::Rate { track, rating } = &item.mutation else {
                continue;
            };
            tracks.retain(|current| current.id != track.id);
            if *rating == LocalRating::Like {
                tracks.insert(0, track.clone());
            }
        }
        tracks
    }

    pub fn collection_saved(
        &self,
        browse_id: &str,
        account_id: Option<&str>,
        profile_id: Option<&str>,
    ) -> Option<bool> {
        self.visible(account_id, profile_id)
            .filter_map(|item| match &item.mutation {
                LibraryMutation::SaveCollection {
                    browse_id: id,
                    saved,
                    ..
                } if id == browse_id => Some(*saved),
                _ => None,
            })
            .last()
    }

    pub fn artist_followed(
        &self,
        browse_id: &str,
        account_id: Option<&str>,
        profile_id: Option<&str>,
    ) -> Option<bool> {
        self.visible(account_id, profile_id)
            .filter_map(|item| match &item.mutation {
                LibraryMutation::FollowArtist {
                    browse_id: id,
                    followed,
                    ..
                } if id == browse_id => Some(*followed),
                _ => None,
            })
            .last()
    }

    pub fn saved_collections(
        &self,
        existing: &[Card],
        albums: bool,
        account_id: Option<&str>,
        profile_id: Option<&str>,
    ) -> Vec<Card> {
        let mut cards = existing.to_vec();
        for item in self.visible(account_id, profile_id) {
            let LibraryMutation::SaveCollection {
                browse_id,
                card,
                saved,
                ..
            } = &item.mutation
            else {
                continue;
            };
            if matches!(card.target, Target::Album(_)) != albums {
                continue;
            }
            cards.retain(|current| card_id(current) != Some(browse_id.as_str()));
            if *saved {
                cards.insert(0, card.clone());
            }
        }
        cards
    }

    pub fn followed_artists(
        &self,
        existing: &[Card],
        account_id: Option<&str>,
        profile_id: Option<&str>,
    ) -> Vec<Card> {
        let mut cards = existing.to_vec();
        for item in self.visible(account_id, profile_id) {
            let LibraryMutation::FollowArtist {
                browse_id,
                card,
                followed,
                ..
            } = &item.mutation
            else {
                continue;
            };
            cards.retain(|current| card_id(current) != Some(browse_id.as_str()));
            if *followed {
                cards.insert(0, card.clone());
            }
        }
        cards
    }
}

impl App {
    pub(super) fn offline_tracks(query: &str) -> Vec<Track> {
        crate::downloads::local_media()
            .into_iter()
            .filter(|track| matches_offline_query(track, query))
            .collect()
    }

    pub(super) fn load_offline_pages(&mut self) {
        let mut tracks = crate::downloads::local_media();
        let preferred: Vec<String> = self
            .replay_stats
            .summary(super::replay::ReplayPeriod::ThisMonth)
            .songs
            .into_iter()
            .map(|song| song.track.id)
            .collect();
        tracks.sort_by_key(|track| {
            preferred
                .iter()
                .position(|id| id == &track.id)
                .unwrap_or(usize::MAX)
        });

        let music: Vec<Track> = tracks
            .iter()
            .filter(|track| !track.music_video)
            .cloned()
            .collect();
        let videos: Vec<Track> = tracks
            .iter()
            .filter(|track| track.music_video)
            .cloned()
            .collect();
        let mut shelves = Vec::new();
        if !tracks.is_empty() {
            shelves.push(Shelf {
                title: "Made for offline listening".into(),
                strapline: Some("From downloads and files in your selected media folder".into()),
                strap_thumb: None,
                kind: ShelfKind::Songs {
                    tracks: tracks.clone(),
                    rows: 4,
                },
                more: None,
            });
        }
        if !music.is_empty() {
            shelves.push(Shelf {
                title: "Music on this computer".into(),
                strapline: Some("Available without a connection".into()),
                strap_thumb: None,
                kind: ShelfKind::Songs {
                    tracks: music,
                    rows: 4,
                },
                more: None,
            });
        }
        if !videos.is_empty() {
            shelves.push(Shelf {
                title: "Videos on this computer".into(),
                strapline: Some("Files in your selected media folder".into()),
                strap_thumb: None,
                kind: ShelfKind::Songs {
                    tracks: videos,
                    rows: 4,
                },
                more: None,
            });
        }

        self.home = Some(super::HomeState {
            chips: Vec::new(),
            shelves: shelves.clone(),
            continuation: None,
            loading_more: None,
            picks_loading: false,
            picks_expanded: true,
        });
        self.explore = Some(Explore {
            shelves,
            new_albums: Vec::new(),
            charts: Vec::new(),
            top: Vec::new(),
            fresh_tracks: Vec::new(),
        });
        self.home_loading = false;
        self.home_picks.clear();
        self.home_picks_more_pending = false;
        self.home_picks_more_failed = false;
        self.home_picks_seeds.clear();
        self.shelf_loads = Default::default();
        self.loading = false;
        self.load_failed = false;
    }

    pub(super) fn library_scope(&self) -> (Option<String>, Option<String>) {
        self.backend
            .api()
            .library_scope()
            .map_or((None, None), |(account, profile)| (Some(account), profile))
    }

    pub(super) fn queue_library_change(&mut self, mutation: LibraryMutation) {
        let (account_id, profile_id) = self.library_scope();
        self.local_library.upsert(PendingLibraryChange {
            mutation,
            account_id,
            profile_id,
        });
        self.local_library.save(self.backend.data_dir());
        if !self.library_writes_deferred() {
            self.local_sync_retry_at = 0.0;
        }
    }

    pub(super) fn queue_library_changes(
        &mut self,
        mutations: impl IntoIterator<Item = LibraryMutation>,
    ) {
        let (account_id, profile_id) = self.library_scope();
        self.local_library
            .upsert_all(mutations.into_iter().map(|mutation| PendingLibraryChange {
                mutation,
                account_id: account_id.clone(),
                profile_id: profile_id.clone(),
            }));
        self.local_library.save(self.backend.data_dir());
        if !self.library_writes_deferred() {
            self.local_sync_retry_at = 0.0;
        }
    }

    pub(super) fn sync_local_library(&mut self, now: f64) {
        if !self.logged_in
            || self.local_sync_inflight.is_some()
            || self.playlist_sync_inflight.is_some()
            || now < self.local_sync_retry_at
        {
            return;
        }
        let Some((account_id, profile_id)) = self.backend.api().library_scope() else {
            return;
        };
        if self
            .local_library
            .bind_unassigned(&account_id, profile_id.as_deref())
        {
            self.local_library.save(self.backend.data_dir());
        }
        if let Some(playlist) = self
            .local_library
            .playlists
            .iter()
            .find(|p| {
                p.revision != p.synced_revision
                    && p.account_id.as_deref() == Some(account_id.as_str())
                    && p.profile_id.as_deref() == profile_id.as_deref()
            })
            .cloned()
        {
            self.playlist_sync_inflight = Some((playlist.id.clone(), playlist.revision));
            self.local_sync_retry_at = now + 30.0;
            self.backend.request(Req::SyncLocalPlaylist(playlist));
            return;
        }
        if let Some(change) = self
            .local_library
            .pending_for(&account_id, profile_id.as_deref())
            .into_iter()
            .next()
        {
            self.local_sync_inflight = Some(change.clone());
            self.local_sync_retry_at = now + 30.0;
            self.backend.request(Req::SyncLibraryChange(change));
        }
    }
}

fn change_key(change: &PendingLibraryChange) -> (u8, String, Option<String>, Option<String>) {
    let (kind, id) = match &change.mutation {
        LibraryMutation::Rate { track, .. } => (0, track.id.clone()),
        LibraryMutation::SaveCollection { browse_id, .. } => (1, browse_id.clone()),
        LibraryMutation::FollowArtist { browse_id, .. } => (2, browse_id.clone()),
    };
    (
        kind,
        id,
        change.account_id.clone(),
        change.profile_id.clone(),
    )
}

fn card_id(card: &Card) -> Option<&str> {
    match &card.target {
        Target::Album(id) | Target::Playlist(id) | Target::Artist(id) => Some(id),
        Target::Song(_) => None,
    }
}

fn matches_offline_query(track: &Track, query: &str) -> bool {
    let query = query.trim().to_lowercase();
    query.is_empty()
        || track.title.to_lowercase().contains(&query)
        || track.artist_line().to_lowercase().contains(&query)
        || track
            .album
            .as_ref()
            .is_some_and(|album| album.name.to_lowercase().contains(&query))
}

#[cfg(test)]
mod tests {
    use super::{LocalLibrary, matches_offline_query};
    use crate::model::{
        Card, LibraryMutation, Link, LocalRating, PendingLibraryChange, Target, Thumb, Track,
    };

    fn track(id: &str) -> Track {
        Track {
            id: id.into(),
            title: id.into(),
            artists: vec![],
            album: None,
            duration: None,
            thumbs: vec![],
            track_nr: None,
            plays: None,
            music_video: false,
            youtube_video: false,
        }
    }

    #[test]
    fn offline_search_matches_title_artist_and_album_case_insensitively() {
        let mut song = track("1");
        song.title = "Night Drive".into();
        song.artists.push(crate::model::Link {
            name: "Ava North".into(),
            id: None,
        });
        song.album = Some(crate::model::Link {
            name: "Blue Hour".into(),
            id: None,
        });
        assert!(matches_offline_query(&song, "NIGHT"));
        assert!(matches_offline_query(&song, "ava north"));
        assert!(matches_offline_query(&song, "Blue Hour"));
        assert!(!matches_offline_query(&song, "not here"));
    }

    fn card(id: &str, target: Target) -> Card {
        Card {
            title: id.into(),
            subtitle: String::new(),
            thumbs: vec![Thumb {
                url: String::new(),
                width: 0,
                height: 0,
            }],
            target,
            round: false,
            links: vec![Link {
                name: id.into(),
                id: None,
            }],
        }
    }

    fn pending(mutation: LibraryMutation) -> PendingLibraryChange {
        PendingLibraryChange {
            mutation,
            account_id: Some("account".into()),
            profile_id: Some("profile".into()),
        }
    }

    #[test]
    fn local_ratings_merge_into_liked_songs_and_can_remove_remote_likes() {
        let mut library = LocalLibrary::default();
        library.upsert(pending(LibraryMutation::Rate {
            track: track("added"),
            rating: LocalRating::Like,
        }));
        library.upsert(pending(LibraryMutation::Rate {
            track: track("removed"),
            rating: LocalRating::Clear,
        }));
        assert_eq!(
            library
                .liked_tracks(
                    &[track("remote"), track("removed")],
                    Some("account"),
                    Some("profile")
                )
                .iter()
                .map(|t| t.id.as_str())
                .collect::<Vec<_>>(),
            ["added", "remote"]
        );
    }

    #[test]
    fn local_saves_and_follows_overlay_remote_cards_without_crossing_profiles() {
        let mut library = LocalLibrary::default();
        library.upsert(pending(LibraryMutation::SaveCollection {
            browse_id: "PL-local".into(),
            remote_id: "PL-local".into(),
            card: card("Local playlist", Target::Playlist("PL-local".into())),
            saved: true,
        }));
        library.upsert(pending(LibraryMutation::FollowArtist {
            browse_id: "UC-local".into(),
            channel_id: "UC-local".into(),
            card: card("Local artist", Target::Artist("UC-local".into())),
            followed: true,
        }));
        assert_eq!(
            library.saved_collections(&[], false, Some("account"), Some("profile"))[0].title,
            "Local playlist"
        );
        assert_eq!(
            library.followed_artists(&[], Some("account"), Some("profile"))[0].title,
            "Local artist"
        );
        assert!(
            library
                .saved_collections(&[], false, Some("other"), Some("profile"))
                .is_empty()
        );
        assert!(
            library
                .followed_artists(&[], Some("account"), Some("other-profile"))
                .is_empty()
        );
    }

    #[test]
    fn a_new_value_replaces_the_same_queued_change_and_sync_removal_is_exact() {
        let mut library = LocalLibrary::default();
        let first = pending(LibraryMutation::Rate {
            track: track("song"),
            rating: LocalRating::Like,
        });
        let second = pending(LibraryMutation::Rate {
            track: track("song"),
            rating: LocalRating::Clear,
        });
        library.upsert(first.clone());
        library.upsert(second.clone());
        assert_eq!(library.changes.len(), 1);
        assert!(!library.remove_if_current(&first));
        assert!(library.remove_if_current(&second));
        assert!(library.changes.is_empty());
    }

    #[test]
    fn unassigned_changes_bind_once_and_stay_with_the_selected_profile() {
        let mut library = LocalLibrary::default();
        let mut change = pending(LibraryMutation::Rate {
            track: track("song"),
            rating: LocalRating::Like,
        });
        change.account_id = None;
        change.profile_id = None;
        library.upsert(change);
        library.playlists.push(crate::model::LocalPlaylist {
            id: "local".into(),
            revision: 1,
            ..Default::default()
        });
        assert!(library.bind_unassigned("account", Some("profile")));
        assert!(!library.bind_unassigned("other", Some("other-profile")));
        assert_eq!(library.playlists[0].account_id.as_deref(), Some("account"));
        assert_eq!(library.playlists[0].profile_id.as_deref(), Some("profile"));
        assert_eq!(
            library.pending_count_for(Some("other"), Some("other-profile")),
            0
        );
        assert_eq!(
            library
                .liked_tracks(&[], Some("account"), Some("profile"))
                .len(),
            1
        );
        assert!(
            library
                .liked_tracks(&[], Some("other"), Some("other-profile"))
                .is_empty()
        );
        assert!(library.liked_tracks(&[], None, None).is_empty());
    }

    #[test]
    fn queued_library_changes_survive_a_reload() {
        let dir = std::env::temp_dir().join(format!(
            "aveu-local-library-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut library = LocalLibrary::default();
        library.upsert(pending(LibraryMutation::Rate {
            track: track("saved"),
            rating: LocalRating::Like,
        }));
        library.playlists.push(crate::model::LocalPlaylist {
            id: "aveu-local-test".into(),
            title: "My playlist".into(),
            tracks: vec![track("saved")],
            revision: 2,
            ..Default::default()
        });
        library.save(&dir);
        let loaded = LocalLibrary::load(&dir);
        assert_eq!(loaded.changes, library.changes);
        assert_eq!(loaded.playlists, library.playlists);
        assert_eq!(loaded.pending_count_for(None, None), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
