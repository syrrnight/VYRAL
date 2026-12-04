use std::collections::HashSet;

use super::{App, Page};
use crate::{
    backend::Collection,
    model::{Card, LocalPlaylist, Target, Thumb, Track},
};

impl LocalPlaylist {
    fn artwork(&self) -> Vec<Thumb> {
        self.artwork_path
            .as_ref()
            .map(|path| {
                vec![Thumb {
                    url: format!("localfile:{path}"),
                    width: 1024,
                    height: 1024,
                }]
            })
            .unwrap_or_else(|| self.tracks.first().map(|track| track.thumbs.clone()).unwrap_or_default())
    }

    fn visible(&self, account: Option<&str>, profile: Option<&str>) -> bool {
        self.account_id.is_none()
            || (self.account_id.as_deref() == account && self.profile_id.as_deref() == profile)
    }

    fn card(&self, local_only: bool) -> Card {
        let id = if local_only || self.revision != self.synced_revision {
            &self.id
        } else {
            self.remote_id.as_ref().unwrap_or(&self.id)
        };
        Card {
            title: self.title.clone(),
            subtitle: format!("{} songs", self.tracks.len()),
            thumbs: self.artwork(),
            target: Target::Playlist(id.clone()),
            round: false,
            links: Vec::new(),
        }
    }

    fn collection(&self) -> Collection {
        Collection {
            id: self.id.clone(),
            is_album: false,
            save_id: None,
            title: self.title.clone(),
            subtitle: "Local playlist".into(),
            artists: Vec::new(),
            description: Some(self.description.clone()),
            thumbs: self.artwork(),
            tracks: self.tracks.clone(),
            set_ids: (0..self.tracks.len())
                .map(|i| Some(format!("local-{i}")))
                .collect(),
            count: Some(self.tracks.len() as u64),
            owned: true,
        }
    }
}

impl App {
    pub(super) fn local_playlist(&self, id: &str) -> Option<&LocalPlaylist> {
        let (account, profile) = self.library_scope();
        self.local_library
            .playlists
            .iter()
            .find(|p| p.id == id && !p.deleted && p.visible(account.as_deref(), profile.as_deref()))
    }

    pub(super) fn local_playlist_cards(&self, force_local: bool) -> Vec<Card> {
        let (account, profile) = self.library_scope();
        self.local_library
            .playlists
            .iter()
            .filter(|p| !p.deleted && p.visible(account.as_deref(), profile.as_deref()))
            .map(|p| p.card(force_local || self.library_writes_deferred()))
            .collect()
    }

    pub(super) fn create_local_playlist(&mut self, title: String, tracks: Vec<Track>) {
        let id = format!(
            "aveu-local-{:x}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        );
        let (account_id, profile_id) = self.library_scope();
        let mut seen = HashSet::new();
        let tracks = tracks
            .into_iter()
            .filter(|t| seen.insert(t.id.clone()))
            .collect();
        self.local_library.playlists.push(LocalPlaylist {
            id: id.clone(),
            title,
            tracks,
            account_id,
            profile_id,
            revision: 1,
            ..Default::default()
        });
        self.local_playlist_changed(&id);
        self.go(Page::Playlist(id));
        self.toast("Playlist created on this device");
    }

    pub(super) fn load_local_playlist(&mut self, id: &str) -> bool {
        let Some(playlist) = self.local_playlist(id) else {
            return false;
        };
        let collection = playlist.collection();
        let keep = self.keep_lists();
        let keep = keep.iter().map(String::as_str).collect::<Vec<_>>();
        self.lists.put_local(collection, &keep);
        self.loading = false;
        true
    }

    fn local_playlist_changed(&mut self, id: &str) {
        self.local_library.save(self.backend.data_dir());
        self.sidebar_cache = None;
        self.local_sync_retry_at = 0.0;
        if self.page_list() == Some(id) {
            self.load_local_playlist(id);
        }
    }

    pub(super) fn add_to_local_playlist(&mut self, id: &str, tracks: &[Track]) {
        if self.local_playlist(id).is_none() {
            return;
        }
        let playlist = self
            .local_library
            .playlists
            .iter_mut()
            .find(|p| p.id == id)
            .unwrap();
        let mut seen: HashSet<_> = playlist.tracks.iter().map(|t| t.id.clone()).collect();
        playlist
            .tracks
            .extend(tracks.iter().filter(|t| seen.insert(t.id.clone())).cloned());
        playlist.revision += 1;
        self.local_playlist_changed(id);
        self.toast("Added to local playlist");
    }

    pub(super) fn remove_from_local_playlist(&mut self, id: &str, rows: &[usize]) -> bool {
        if self.local_playlist(id).is_none() {
            return false;
        }
        let playlist = self
            .local_library
            .playlists
            .iter_mut()
            .find(|p| p.id == id)
            .unwrap();
        let rows: HashSet<_> = rows.iter().copied().collect();
        let mut index = 0;
        playlist.tracks.retain(|_| {
            let keep = !rows.contains(&index);
            index += 1;
            keep
        });
        playlist.revision += 1;
        self.local_playlist_changed(id);
        true
    }

    pub(super) fn edit_local_playlist(
        &mut self,
        id: &str,
        title: String,
        description: String,
    ) -> bool {
        if self.local_playlist(id).is_none() {
            return false;
        }
        let playlist = self
            .local_library
            .playlists
            .iter_mut()
            .find(|p| p.id == id)
            .unwrap();
        playlist.title = title;
        playlist.description = description;
        playlist.revision += 1;
        self.local_playlist_changed(id);
        true
    }

    pub(super) fn set_local_playlist_artwork(&mut self, id: &str, path: String) -> bool {
        if self.local_playlist(id).is_none() {
            return false;
        }
        let playlist = self
            .local_library
            .playlists
            .iter_mut()
            .find(|playlist| playlist.id == id)
            .unwrap();
        playlist.artwork_path = Some(path);
        playlist.revision += 1;
        self.local_playlist_changed(id);
        true
    }

    pub(super) fn edit_local_track(
        &mut self,
        id: &str,
        index: usize,
        track: &Track,
        title: String,
        artwork_path: Option<String>,
    ) -> bool {
        if title.trim().is_empty() || self.local_playlist(id).is_none() {
            return false;
        }
        let Some(playlist) = self.local_library.playlists.iter_mut().find(|p| p.id == id) else {
            return false;
        };
        let Some(entry) = playlist.tracks.get_mut(index).filter(|entry| entry.id == track.id) else {
            return false;
        };
        entry.title = title;
        if let Some(path) = artwork_path {
            entry.thumbs = vec![Thumb { url: format!("localfile:{path}"), width: 1024, height: 1024 }];
        }
        self.local_library.save(self.backend.data_dir());
        self.sidebar_cache = None;
        self.load_local_playlist(id);
        self.toast("Song updated on this device");
        true
    }

    pub(super) fn delete_local_playlist(&mut self, id: &str) -> bool {
        if self.local_playlist(id).is_none() {
            return false;
        }
        let playlist = self
            .local_library
            .playlists
            .iter_mut()
            .find(|p| p.id == id)
            .unwrap();
        if playlist.remote_id.is_none()
            && self
                .playlist_sync_inflight
                .as_ref()
                .is_none_or(|(pending, _)| pending != id)
        {
            self.local_library.playlists.retain(|p| p.id != id);
        } else {
            playlist.deleted = true;
            playlist.revision += 1;
        }
        self.local_playlist_changed(id);
        self.go(Page::Library(super::LibTab::Playlists));
        self.toast("Playlist deleted");
        true
    }

    pub(super) fn on_local_playlist_synced(
        &mut self,
        snapshot: LocalPlaylist,
        remote_id: Option<String>,
        error: Option<String>,
        now: f64,
    ) {
        if self.playlist_sync_inflight.as_ref() == Some(&(snapshot.id.clone(), snapshot.revision)) {
            self.playlist_sync_inflight = None;
        }
        if let Some(playlist) = self.local_library.playlists.iter_mut().find(|p| {
            p.id == snapshot.id
                && p.account_id == snapshot.account_id
                && p.profile_id == snapshot.profile_id
        }) {
            if remote_id.is_some() {
                playlist.remote_id = remote_id;
            }
            if error.is_some() {
                let mut seen: HashSet<_> = playlist.base_tracks.iter().cloned().collect();
                playlist.base_tracks.extend(
                    snapshot
                        .tracks
                        .iter()
                        .map(|t| t.id.clone())
                        .filter(|id| seen.insert(id.clone())),
                );
            }
            if error.is_none() {
                playlist.synced_revision = snapshot.revision;
                playlist.base_tracks = snapshot.tracks.iter().map(|t| t.id.clone()).collect();
            }
        }
        if error.is_none() && snapshot.deleted {
            self.local_library
                .playlists
                .retain(|p| p.id != snapshot.id || p.revision != snapshot.revision);
        }
        self.local_library.save(self.backend.data_dir());
        self.local_sync_retry_at = now + if error.is_some() { 30.0 } else { 0.0 };
        if let Some(error) = error {
            log::warn!("Local playlist sync will retry: {error}");
        } else if self.logged_in
            && self.library_scope() == (snapshot.account_id, snapshot.profile_id)
        {
            self.request_library();
        }
    }
}
