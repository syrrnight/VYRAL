use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::Deserialize;
use sha2::Digest;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Source {
    Apple,
    Tidal,
    Community,
    Spotify,
}

#[derive(Clone, Debug)]
pub struct Artwork {
    pub url: String,
    pub portrait: Option<String>,
    pub source: Source,
}

impl Artwork {
    pub fn playback_url(&self, portrait: bool) -> &str {
        if portrait {
            self.portrait.as_deref().unwrap_or(&self.url)
        } else {
            &self.url
        }
    }
}

fn artwork(url: String, portrait: Option<String>, source: Source) -> Option<Artwork> {
    fn valid(url: &str) -> bool {
        url::Url::parse(url).is_ok_and(|url| {
            url.scheme() == "https"
                && url.host_str().is_some()
                && url.username().is_empty()
                && url.password().is_none()
        })
    }
    valid(&url).then(|| Artwork {
        url,
        portrait: portrait.filter(|url| valid(url)),
        source,
    })
}

pub async fn resolve(
    http: &reqwest::Client,
    data_dir: &Path,
    title: Option<&str>,
    artist: &str,
    album: Option<&str>,
    spotify_enabled: bool,
    spotify_first: bool,
) -> Option<Artwork> {
    if spotify_enabled
        && spotify_first
        && let Some(clip) = spotify(data_dir, title, artist, album).await
    {
        return Some(clip);
    }
    let apple = match (title, album) {
        (Some(title), _) => crate::apple::song_motion(http, title, artist, album).await,
        (None, Some(album)) => crate::apple::album_motion(http, album, artist).await,
        _ => None,
    };
    if let Some(motion) = apple
        && let Some(url) = motion.square.clone().or_else(|| motion.portrait.clone())
        && let Some(clip) = artwork(url, motion.portrait, Source::Apple)
    {
        return Some(clip);
    }
    let tidal = match (title, album) {
        (Some(title), _) => crate::tidal::cover(http, title, artist, album, false).await,
        (None, Some(album)) => crate::tidal::cover(http, album, artist, None, true).await,
        _ => None,
    };
    if let Some(url) = tidal
        && let Some(clip) = artwork(url, None, Source::Tidal)
    {
        return Some(clip);
    }
    if let Some(clip) = community(http, title, artist, album).await {
        return Some(clip);
    }
    if spotify_enabled && !spotify_first {
        return spotify(data_dir, title, artist, album).await;
    }
    None
}

type SpotifyClient = ([u8; 32], Instant, Arc<crate::transfer::spotify::Client>);
static SPOTIFY: tokio::sync::Mutex<Option<SpotifyClient>> = tokio::sync::Mutex::const_new(None);

async fn spotify(
    data_dir: &Path,
    title: Option<&str>,
    artist: &str,
    album: Option<&str>,
) -> Option<Artwork> {
    let title = title?;
    let cookie = crate::transfer::spotify_cookie(data_dir)?;
    let key: [u8; 32] = sha2::Sha256::digest(cookie.as_bytes()).into();
    let client = {
        let mut cached = SPOTIFY.lock().await;
        if cached
            .as_ref()
            .is_none_or(|(old, at, _)| old != &key || at.elapsed() >= Duration::from_secs(600))
        {
            let client = tokio::time::timeout(
                Duration::from_secs(12),
                crate::transfer::spotify::Client::connect(Some(&cookie), data_dir),
            )
            .await
            .ok()?
            .ok()?;
            *cached = Some((key, Instant::now(), Arc::new(client)));
        }
        cached.as_ref()?.2.clone()
    };
    let url = tokio::time::timeout(Duration::from_secs(18), client.canvas(title, artist, album))
        .await
        .ok()??;
    artwork(url, None, Source::Spotify)
}

#[derive(Clone, Deserialize)]
struct Entry {
    song: String,
    artist: String,
    #[serde(default)]
    album: String,
    url: String,
}

type Manifest = (Instant, Arc<Vec<Entry>>);
static COMMUNITY: tokio::sync::Mutex<Option<Manifest>> = tokio::sync::Mutex::const_new(None);

async fn community(
    http: &reqwest::Client,
    title: Option<&str>,
    artist: &str,
    album: Option<&str>,
) -> Option<Artwork> {
    let entries = {
        let mut cached = COMMUNITY.lock().await;
        if cached
            .as_ref()
            .is_none_or(|(at, _)| at.elapsed() >= Duration::from_secs(1800))
        {
            let entries = async {
                let mut response = http
                    .get("https://vivimusicanvas.mkmdevilmi.workers.dev/canvas.json")
                    .timeout(Duration::from_secs(8))
                    .send()
                    .await
                    .ok()?
                    .error_for_status()
                    .ok()?;
                let mut bytes = Vec::new();
                while let Some(chunk) = response.chunk().await.ok()? {
                    if bytes.len() + chunk.len() > 4 * 1024 * 1024 {
                        return None;
                    }
                    bytes.extend_from_slice(&chunk);
                }
                let value: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
                serde_json::from_value::<Vec<Entry>>(value.get("items")?.clone()).ok()
            }
            .await;
            let entries = entries
                .map(Arc::new)
                .or_else(|| cached.as_ref().map(|(_, entries)| entries.clone()))
                .unwrap_or_default();
            *cached = Some((Instant::now(), entries));
        }
        cached.as_ref()?.1.clone()
    };
    community_hit(&entries, title, artist, album)
}

fn community_hit(
    entries: &[Entry],
    title: Option<&str>,
    artist: &str,
    album: Option<&str>,
) -> Option<Artwork> {
    entries.iter().find_map(|entry| {
        if crate::apple::norm(&entry.artist).is_empty()
            || !crate::apple::artists_match(artist, &entry.artist)
        {
            return None;
        }
        if let Some(title) = title {
            if crate::apple::norm(title) != crate::apple::norm(&entry.song) {
                return None;
            }
        } else if album
            .is_none_or(|album| crate::apple::norm(album) != crate::apple::norm(&entry.album))
        {
            return None;
        }
        if let Some(album) = album.filter(|s| !s.is_empty())
            && !entry.album.is_empty()
            && crate::apple::norm(album) != crate::apple::norm(&entry.album)
        {
            return None;
        }
        artwork(entry.url.clone(), None, Source::Community)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn portrait_has_its_own_url_and_invalid_sources_are_ignored() {
        let clip = artwork(
            "https://host/square.m3u8".into(),
            Some("https://host/tall.m3u8".into()),
            Source::Apple,
        )
        .unwrap();
        assert_eq!(clip.playback_url(false), "https://host/square.m3u8");
        assert_eq!(clip.playback_url(true), "https://host/tall.m3u8");
        assert!(artwork("file:///private".into(), None, Source::Community).is_none());
        assert!(
            artwork(
                "https://user:password@host/video.mp4".into(),
                None,
                Source::Community
            )
            .is_none()
        );
    }
    #[test]
    fn community_artwork_requires_the_matching_song_artist_and_release() {
        let entries = vec![Entry {
            song: "Song".into(),
            artist: "Artist".into(),
            album: "Album".into(),
            url: "https://host/clip.mp4".into(),
        }];
        assert!(community_hit(&entries, Some("Song"), "Artist", Some("Album")).is_some());
        assert!(community_hit(&entries, Some("Other song"), "Artist", Some("Album")).is_none());
        assert!(community_hit(&entries, Some("Song"), "Someone else", None).is_none());
        assert!(community_hit(&entries, None, "Artist", Some("Other album")).is_none());
    }
}
