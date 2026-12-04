use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, RwLock};

use serde::{Deserialize, Serialize};

use crate::model::Track;
use crate::stream::Shared;

#[derive(Clone, Serialize, Deserialize)]
struct Entry {
    path: PathBuf,
    duration_ms: u64,
    loudness_db: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stands_for: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    song: Option<Track>,
}

const COLLECTION_PREFIX: &str = "aveu-downloaded:";

#[derive(Clone, Serialize, Deserialize)]
struct SavedCollection {
    id: String,
    title: String,
    subtitle: String,
    album: bool,
    thumbs: Vec<crate::model::Thumb>,
    tracks: Vec<String>,
}

impl SavedCollection {
    fn card(&self) -> crate::model::Card {
        use crate::model::{Card, Target};
        let id = format!("{COLLECTION_PREFIX}{}", self.id);
        Card {
            title: self.title.clone(),
            subtitle: self.subtitle.clone(),
            thumbs: self.thumbs.clone(),
            target: if self.album {
                Target::Album(id)
            } else {
                Target::Playlist(id)
            },
            round: false,
            links: Vec::new(),
        }
    }

    fn available(&self, index: &HashMap<String, Entry>) -> bool {
        !self.tracks.is_empty()
            && self.tracks.iter().all(|id| {
                index
                    .get(id)
                    .is_some_and(|entry| entry.song.is_some() && entry.path.is_file())
            })
    }
}

pub fn original_collection_id(id: &str) -> Option<&str> {
    id.strip_prefix(COLLECTION_PREFIX)
}

pub fn collection_cards() -> Vec<crate::model::Card> {
    let state = STATE.read().unwrap();
    state
        .collections
        .iter()
        .filter(|entry| entry.available(&state.index))
        .map(SavedCollection::card)
        .collect()
}

pub fn open_collection(id: &str) -> Option<crate::backend::Collection> {
    let remote_id = original_collection_id(id)?;
    let state = STATE.read().unwrap();
    let entry = state
        .collections
        .iter()
        .find(|entry| entry.id == remote_id)?;
    let tracks = entry
        .tracks
        .iter()
        .filter_map(|track_id| {
            let track = state.index.get(track_id)?;
            track.path.is_file().then(|| track.song.clone()).flatten()
        })
        .collect::<Vec<_>>();
    Some(crate::backend::Collection {
        id: id.to_owned(),
        is_album: entry.album,
        save_id: None,
        title: entry.title.clone(),
        subtitle: entry.subtitle.clone(),
        artists: Vec::new(),
        description: None,
        thumbs: entry.thumbs.clone(),
        count: Some(tracks.len() as u64),
        tracks,
        set_ids: Vec::new(),
        owned: false,
    })
}

pub fn save_collection(collection: crate::backend::Collection) -> anyhow::Result<()> {
    let record = SavedCollection {
        id: collection.id,
        title: collection.title,
        subtitle: collection.subtitle,
        album: collection.is_album,
        thumbs: collection.thumbs,
        tracks: collection
            .tracks
            .into_iter()
            .map(|track| track.id)
            .collect(),
    };
    let mut state = STATE.write().unwrap();
    if !record.available(&state.index) {
        return Ok(());
    }
    let mut collections = state.collections.clone();
    collections.retain(|entry| entry.id != record.id);
    collections.insert(0, record);
    let path = state.file.with_file_name("downloaded-collections.json");
    let temporary = path.with_extension("json.part");
    std::fs::write(&temporary, serde_json::to_vec(&collections)?)?;
    std::fs::rename(temporary, path)?;
    state.collections = collections;
    Ok(())
}

struct State {
    index: HashMap<String, Entry>,
    collections: Vec<SavedCollection>,
    file: PathBuf,
    folder: PathBuf,
}

static STATE: LazyLock<RwLock<State>> =
    LazyLock::new(|| RwLock::new(State { index: HashMap::new(), collections: Vec::new(), file: PathBuf::new(), folder: default_folder() }));

pub fn default_folder() -> PathBuf {
    let base = directories::UserDirs::new()
        .and_then(|u| u.audio_dir().map(Path::to_path_buf).or_else(|| Some(u.home_dir().join("Music"))))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("aveu")
}

pub fn init(data_dir: &Path, folder: &str) {
    let file = data_dir.join("downloads.json");
    let index = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let mut st = STATE.write().unwrap();
    st.index = index;
    st.collections = std::fs::read(data_dir.join("downloaded-collections.json")).ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
    st.file = file;
    st.folder = if folder.is_empty() { default_folder() } else { PathBuf::from(folder) };
}

pub fn folder() -> PathBuf {
    STATE.read().unwrap().folder.clone()
}

pub fn set_folder(folder: PathBuf) {
    STATE.write().unwrap().folder = folder;
}

pub fn pick_folder(ctx: &egui::Context) {
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        if let Some(dir) = rfd::FileDialog::new().set_title("Download folder").set_directory(folder()).pick_folder() {
            set_folder(dir);
            ctx.request_repaint();
        }
    });
}

pub fn open_folder() {
    let dir = folder();
    let _ = std::fs::create_dir_all(&dir);
    #[cfg(windows)]
    let _ = std::process::Command::new("explorer").arg(dir).spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(dir).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
}

pub fn show_file(path: &Path) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("explorer").raw_arg(format!("/select,\"{}\"", path.display())).spawn();
    }
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg("-R").arg(path).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let uri = url::Url::from_file_path(path).map(|u| u.to_string()).unwrap_or_default();
        let shown = std::process::Command::new("dbus-send")
            .args(["--session", "--print-reply", "--dest=org.freedesktop.FileManager1", "/org/freedesktop/FileManager1", "org.freedesktop.FileManager1.ShowItems"])
            .arg(format!("array:string:{uri}"))
            .arg("string:")
            .output()
            .is_ok_and(|o| o.status.success());
        if !shown && let Some(dir) = path.parent() {
            let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
        }
    }
}

pub fn path(video_id: &str) -> Option<PathBuf> {
    STATE.read().unwrap().index.get(video_id).map(|e| e.path.clone()).filter(|p| p.is_file())
}

/// Media available in Offline Only mode, including files the user put in the selected media folder.
pub fn local_media() -> Vec<Track> {
    local_media_in(&folder())
}

pub fn local_media_in(folder: &Path) -> Vec<Track> {
    let mut tracks = list();
    let state = STATE.read().unwrap();
    let known: HashSet<PathBuf> = state.index.values().filter_map(|entry| entry.path.canonicalize().ok()).collect();
    drop(state);

    fn scan(folder: &Path, known: &HashSet<PathBuf>, out: &mut Vec<Track>, depth: usize) {
        if depth == 0 { return; }
        let Ok(entries) = std::fs::read_dir(folder) else { return };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if !entry.file_name().to_string_lossy().starts_with('.') {
                    scan(&path, known, out, depth - 1);
                }
                continue;
            }
            if !path.is_file() || !supported_media(&path) || path.extension().is_some_and(|e| e == "part") {
                continue;
            }
            if path.canonicalize().ok().is_some_and(|canonical| known.contains(&canonical)) {
                continue;
            }
            if let Some(track) = local_file_track(&path) {
                out.push(track);
            }
        }
    }

    scan(folder, &known, &mut tracks, 5);
    tracks.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
    tracks
}

pub fn local_path(video_id: &str) -> Option<PathBuf> {
    let url = url::Url::parse(video_id).ok().filter(|url| url.scheme() == "file")?;
    let path = url.to_file_path().ok()?;
    path.is_file().then_some(path)
}

fn supported_media(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|ext| ext.to_str()).map(|ext| ext.to_ascii_lowercase()).as_deref(),
        Some("mp3" | "m4a" | "mp4" | "flac" | "ogg" | "opus" | "aac" | "wav" | "webm" | "mkv" | "avi" | "mov" | "3gp")
    )
}

fn local_file_track(path: &Path) -> Option<Track> {
    let id = url::Url::from_file_path(path).ok()?.to_string();
    let title = path.file_stem()?.to_string_lossy().trim().to_owned();
    if title.is_empty() { return None; }
    let video = matches!(
        path.extension().and_then(|ext| ext.to_str()).map(|ext| ext.to_ascii_lowercase()).as_deref(),
        Some("mp4" | "mkv" | "avi" | "mov" | "3gp")
    );
    Some(Track {
        id,
        title,
        artists: Vec::new(),
        album: None,
        duration: None,
        thumbs: Vec::new(),
        track_nr: None,
        plays: None,
        music_video: video,
        youtube_video: false,
    })
}

pub fn list() -> Vec<Track> {
    let st = STATE.read().unwrap();
    let mut out: Vec<(std::time::SystemTime, Track)> = st
        .index
        .values()
        .filter(|e| e.path.is_file())
        .filter_map(|e| {
            let modified = std::fs::metadata(&e.path).and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH);
            e.song.clone().map(|t| (modified, t))
        })
        .collect();
    out.sort_by(|a, b| b.0.cmp(&a.0));
    out.into_iter().map(|(_, t)| t).collect()
}

pub fn song_for(video_id: &str) -> Option<Track> {
    let st = STATE.read().unwrap();
    st.index.values().find(|e| e.stands_for.as_deref() == Some(video_id) && e.path.is_file()).and_then(|e| e.song.clone())
}

pub fn open(video_id: &str) -> Option<Arc<Shared>> {
    if let Some(entry) = STATE.read().unwrap().index.get(video_id).cloned() {
        let data = std::fs::read(&entry.path).ok()?;
        log::info!("{video_id}: playing the downloaded file");
        return Some(Shared::from_bytes(data, entry.duration_ms, entry.loudness_db));
    }
    let path = local_path(video_id)?;
    let data = std::fs::read(&path).ok()?;
    let hint = file_hint(&path)?;
    log::info!("{video_id}: playing a local media file");
    Some(Shared::from_bytes_with_format(data, 0, None, crate::stream::Format::File { hint, mime: None }, None))
}

fn file_hint(path: &Path) -> Option<&'static str> {
    Some(match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "mp3" => "mp3",
        "m4a" | "mp4" => "mp4",
        "flac" => "flac",
        "ogg" | "opus" => "ogg",
        "aac" => "aac",
        "wav" => "wav",
        "webm" => "webm",
        "mkv" => "mkv",
        "avi" => "avi",
        "mov" => "mov",
        "3gp" => "3gp",
        _ => return None,
    })
}

pub fn save(t: &Track, audio: &[u8], duration_ms: u64, loudness_db: Option<f32>, cover: Option<Vec<u8>>, stands_for: Option<String>) -> anyhow::Result<PathBuf> {
    let folder = folder();
    std::fs::create_dir_all(&folder)?;
    let ext = if audio.get(4..8) == Some(b"ftyp") { "m4a" } else { "webm" };
    let mine = STATE.read().unwrap().index.get(&t.id).map(|e| e.path.clone());
    let stem = file_stem(t);
    let mut path = folder.join(format!("{stem}.{ext}"));
    let mut n = 2;
    while path.exists() && Some(&path) != mine.as_ref() {
        path = folder.join(format!("{stem} ({n}).{ext}"));
        n += 1;
    }
    let part = path.with_extension(format!("{ext}.part"));
    let mut audio = audio.to_vec();
    if audio.get(8..12) == Some(b"dash") {
        audio[8..12].copy_from_slice(b"M4A ");
    }
    std::fs::write(&part, &audio)?;
    if ext == "m4a"
        && let Err(e) = tag(&part, t, cover)
    {
        log::warn!("couldn't tag {}: {e:#}", path.display());
    }
    std::fs::rename(&part, &path)?;
    let mut st = STATE.write().unwrap();
    let song = Some(t.clone());
    st.index.insert(t.id.clone(), Entry { path: path.clone(), duration_ms, loudness_db, stands_for, song });
    if let Ok(json) = serde_json::to_vec(&st.index) {
        let _ = std::fs::write(&st.file, json);
    }
    Ok(path)
}

fn file_stem(t: &Track) -> String {
    let artists = t.artist_line();
    let name = if artists.is_empty() { t.title.clone() } else { format!("{artists} - {}", t.title) };
    let clean: String = name.chars().map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { '_' } else { c }).collect();
    let clean = clean.trim().trim_end_matches('.').trim();
    let clean: String = clean.chars().take(150).collect();
    if clean.is_empty() { t.id.clone() } else { clean }
}

fn tag(path: &Path, t: &Track, cover: Option<Vec<u8>>) -> anyhow::Result<()> {
    let mut tag = mp4ameta::Tag::read_from_path(path)?;
    tag.set_title(&t.title);
    for (i, a) in t.artists.iter().enumerate() {
        if i == 0 {
            tag.set_artist(&a.name);
        } else {
            tag.add_artist(&a.name);
        }
    }
    if let Some(a) = t.artists.first() {
        tag.set_album_artist(&a.name);
    }
    if let Some(album) = &t.album {
        tag.set_album(&album.name);
    }
    if let Some(n) = t.track_nr {
        tag.set_track_number(n);
    }
    let img = cover.and_then(|c| match c.get(..4) {
        Some([0xff, 0xd8, ..]) => Some(mp4ameta::Img::jpeg(c)),
        Some([0x89, b'P', b'N', b'G']) => Some(mp4ameta::Img::png(c)),
        _ => None,
    });
    if let Some(img) = img {
        tag.set_artwork(img);
    }
    tag.write_to_path(path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Link;

    #[test]
    fn file_names_are_safe_on_windows() {
        let track = |title: &str, artists: Vec<Link>| Track {
            id: "abc".into(),
            title: title.into(),
            artists,
            album: None,
            duration: None,
            thumbs: Vec::new(),
            track_nr: None,
            plays: None,
            music_video: false,
            youtube_video: false,
        };
        let t = track("What? / Why: \"Now\"...", vec![Link { name: "AC/DC".into(), id: None }]);
        assert_eq!(file_stem(&t), "AC_DC - What_ _ Why_ _Now_");
        assert_eq!(file_stem(&track("...", Vec::new())), "abc");
    }

    #[test]
    fn local_media_tracks_keep_a_file_uri_and_mark_video_files() {
        let path = std::env::temp_dir().join(format!("aveu-offline-video-{}.mp4", std::process::id()));
        let track = local_file_track(&path).unwrap();
        assert!(track.id.starts_with("file:"));
        assert!(track.music_video);
        assert!(!track.youtube_video);
        assert!(track.title.starts_with("aveu-offline-video-"));
        assert_eq!(local_path(&track.id), None);
    }

    #[test]
    fn downloaded_collection_requires_every_track_on_disk() {
        let path = std::env::temp_dir().join(format!("aveu-collection-{}.mp3", std::process::id()));
        std::fs::write(&path, b"local media").unwrap();
        let mut index = HashMap::new();
        index.insert("one".to_owned(), Entry {
            path: path.clone(),
            duration_ms: 0,
            loudness_db: None,
            stands_for: None,
            song: local_file_track(&path),
        });
        let mut saved = SavedCollection {
            id: "PL-collection".into(),
            title: "Offline playlist".into(),
            subtitle: String::new(),
            album: false,
            thumbs: Vec::new(),
            tracks: vec!["one".into(), "missing".into()],
        };
        assert!(!saved.available(&index));
        saved.tracks.pop();
        assert!(saved.available(&index));
        match saved.card().target {
            crate::model::Target::Playlist(id) => assert_eq!(original_collection_id(&id), Some("PL-collection")),
            target => panic!("expected a downloaded playlist, got {target:?}"),
        }
        std::fs::remove_file(path).unwrap();
        assert!(!saved.available(&index));
    }

    #[test]
    fn local_path_only_resolves_existing_file_uris() {
        let path = std::env::temp_dir().join(format!("aveu-offline-{}.mp3", std::process::id()));
        std::fs::write(&path, b"local media").unwrap();
        let id = url::Url::from_file_path(&path).unwrap().to_string();
        assert_eq!(local_path(&id), Some(path.clone()));
        let _ = std::fs::remove_file(path);
    }
}
