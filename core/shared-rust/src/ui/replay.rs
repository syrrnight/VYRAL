use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::model::Track;

const FLUSH_INTERVAL: Duration = Duration::from_secs(8);
const MAX_SAMPLE_MS: u64 = 8_000;
const PLAY_THRESHOLD_MS: u64 = 240_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReplayPeriod {
    ThisWeek,
    ThisMonth,
    ThisYear,
    #[default]
    AllTime,
}

impl ReplayPeriod {
    pub const ALL: [Self; 4] = [
        Self::ThisWeek,
        Self::ThisMonth,
        Self::ThisYear,
        Self::AllTime,
    ];

    pub fn label(self, now: time::OffsetDateTime) -> String {
        match self {
            Self::ThisWeek => "This week".to_owned(),
            Self::ThisMonth => format!("{:?} {}", now.month(), now.year()),
            Self::ThisYear => now.year().to_string(),
            Self::AllTime => "All time".to_owned(),
        }
    }

    fn includes(self, day: &str, now: time::OffsetDateTime) -> bool {
        match self {
            Self::ThisWeek => {
                let today = now.date();
                let offset = i64::from(today.weekday().number_from_monday() - 1);
                let first = (today - time::Duration::days(offset)).to_string();
                day >= first.as_str() && day <= today.to_string().as_str()
            }
            Self::ThisMonth => {
                day.starts_with(&format!("{:04}-{:02}-", now.year(), now.month() as u8))
            }
            Self::ThisYear => day.starts_with(&format!("{:04}-", now.year())),
            Self::AllTime => true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReplayStoryPage {
    Minutes,
    Songs,
    Artists,
    Albums,
    Habits,
}

#[derive(Clone, Serialize, Deserialize, Default)]
struct DayStats {
    listened_ms: u64,
    plays: u32,
}

#[derive(Clone, Serialize, Deserialize)]
struct TrackStats {
    track: Track,
    days: BTreeMap<String, DayStats>,
}

#[derive(Serialize, Deserialize, Default)]
struct StoredStats {
    version: u8,
    tracks: BTreeMap<String, TrackStats>,
    hours: BTreeMap<String, [u64; 24]>,
}

struct Sample {
    id: String,
    generation: u64,
    position_ms: u64,
    sampled_at: Instant,
    listened_ms: u64,
    counted_play: bool,
}

pub struct ReplayStats {
    path: PathBuf,
    stored: StoredStats,
    sample: Option<Sample>,
    dirty: bool,
    last_flush: Instant,
}

#[derive(Clone)]
pub struct RankedSong {
    pub track: Track,
    pub listened_ms: u64,
    pub plays: u32,
}

#[derive(Clone)]
pub struct RankedArtist {
    pub name: String,
    pub id: Option<String>,
    pub artwork_url: Option<String>,
    pub listened_ms: u64,
    pub plays: u32,
}

#[derive(Clone)]
pub struct RankedAlbum {
    pub name: String,
    pub artist: String,
    pub id: Option<String>,
    pub artwork_url: Option<String>,
    pub listened_ms: u64,
    pub plays: u32,
}

pub struct ReplaySummary {
    pub label: String,
    pub total_ms: u64,
    pub total_plays: u64,
    pub songs: Vec<RankedSong>,
    pub artists: Vec<RankedArtist>,
    pub albums: Vec<RankedAlbum>,
    pub hours: [u64; 24],
    pub busiest_day: Option<String>,
    pub busiest_day_ms: u64,
    pub distinct_songs: usize,
    pub distinct_artists: usize,
    pub distinct_albums: usize,
    pub since: Option<String>,
}

pub struct HeroCard {
    pub label: &'static str,
    pub value: String,
    pub detail: String,
    pub artwork_url: Option<String>,
    pub page: ReplayStoryPage,
}

impl ReplayStats {
    pub fn load(data_dir: &Path) -> Self {
        let path = data_dir.join("replay-stats.json");
        let stored = fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        Self {
            path,
            stored,
            sample: None,
            dirty: false,
            last_flush: Instant::now(),
        }
    }

    pub fn tick(
        &mut self,
        track: Option<Track>,
        generation: u64,
        position_ms: u64,
        duration_ms: u64,
        playing: bool,
    ) -> Option<Track> {
        let now = Instant::now();
        let track = track.filter(|track| playing && !track.id.is_empty());
        let Some(track) = track else {
            self.sample = None;
            self.flush_if_due(now);
            return None;
        };

        let Some(sample) = &mut self.sample else {
            self.sample = Some(Sample {
                id: track.id,
                generation,
                position_ms,
                sampled_at: now,
                listened_ms: 0,
                counted_play: false,
            });
            self.flush_if_due(now);
            return None;
        };
        if sample.id != track.id || sample.generation != generation {
            self.sample = Some(Sample {
                id: track.id,
                generation,
                position_ms,
                sampled_at: now,
                listened_ms: 0,
                counted_play: false,
            });
            self.flush_if_due(now);
            return None;
        }

        let elapsed_ms = now
            .duration_since(sample.sampled_at)
            .as_millis()
            .min(u128::from(MAX_SAMPLE_MS)) as u64;
        let played_ms = position_ms.saturating_sub(sample.position_ms);
        let valid_sample = played_ms > 0
            && played_ms <= elapsed_ms.saturating_add(750)
            && played_ms <= MAX_SAMPLE_MS;
        sample.position_ms = position_ms;
        sample.sampled_at = now;
        if valid_sample {
            let listened_ms = played_ms.min(elapsed_ms.saturating_add(250));
            sample.listened_ms = sample.listened_ms.saturating_add(listened_ms);
            let threshold = if duration_ms > 0 {
                (duration_ms / 2).clamp(30_000, PLAY_THRESHOLD_MS)
            } else {
                30_000
            };
            let counted_play = !sample.counted_play && sample.listened_ms >= threshold;
            if counted_play {
                sample.counted_play = true;
            }
            self.record(&track, listened_ms, counted_play);
            if counted_play {
                self.flush_if_due(now);
                return Some(track);
            }
        }
        self.flush_if_due(now);
        None
    }

    fn record(&mut self, track: &Track, listened_ms: u64, counted_play: bool) {
        let now = local_now();
        let day = day_key(now);
        let hour = usize::from(now.hour());
        let entry = self
            .stored
            .tracks
            .entry(track.id.clone())
            .or_insert_with(|| TrackStats {
                track: track.clone(),
                days: BTreeMap::new(),
            });
        let mut metadata = track.clone();
        if metadata.album.is_none() {
            metadata.album = entry.track.album.clone();
        }
        if metadata.thumbs.is_empty() {
            metadata.thumbs = entry.track.thumbs.clone();
        }
        for artist in &mut metadata.artists {
            if artist.id.is_none() {
                artist.id = entry
                    .track
                    .artists
                    .iter()
                    .find(|old| old.name.eq_ignore_ascii_case(&artist.name))
                    .and_then(|old| old.id.clone());
            }
        }
        entry.track = metadata;
        let daily = entry.days.entry(day.clone()).or_default();
        daily.listened_ms = daily.listened_ms.saturating_add(listened_ms);
        if counted_play {
            daily.plays = daily.plays.saturating_add(1);
        }
        let hours = self.stored.hours.entry(day).or_insert([0; 24]);
        hours[hour] = hours[hour].saturating_add(listened_ms);
        self.dirty = true;
    }

    pub fn summary(&self, period: ReplayPeriod) -> ReplaySummary {
        let now = local_now();
        let mut song_totals = BTreeMap::<String, (Track, u64, u32)>::new();
        let mut artists = BTreeMap::<String, RankedArtist>::new();
        let mut albums = BTreeMap::<String, RankedAlbum>::new();
        let mut hours = [0u64; 24];
        let mut days = BTreeMap::<String, u64>::new();
        let mut total_ms = 0u64;
        let mut total_plays = 0u64;
        let mut since: Option<String> = None;

        for (day, daily_hours) in &self.stored.hours {
            if period.includes(day, now) {
                for (sum, value) in hours.iter_mut().zip(daily_hours) {
                    *sum = sum.saturating_add(*value);
                }
            }
        }

        for (id, entry) in &self.stored.tracks {
            for (day, stats) in &entry.days {
                since = Some(since.map_or_else(|| day.clone(), |old| old.min(day.clone())));
                if !period.includes(day, now) {
                    continue;
                }
                total_ms = total_ms.saturating_add(stats.listened_ms);
                total_plays = total_plays.saturating_add(u64::from(stats.plays));
                let day_total = days.entry(day.clone()).or_default();
                *day_total = day_total.saturating_add(stats.listened_ms);
                let song = song_totals
                    .entry(id.clone())
                    .or_insert_with(|| (entry.track.clone(), 0, 0));
                song.1 = song.1.saturating_add(stats.listened_ms);
                song.2 = song.2.saturating_add(stats.plays);

                if let Some(artist) = entry
                    .track
                    .artists
                    .first()
                    .filter(|artist| !artist.name.trim().is_empty())
                {
                    let key = artist.name.to_lowercase();
                    let ranked = artists.entry(key).or_insert_with(|| RankedArtist {
                        name: artist.name.clone(),
                        id: artist.id.clone(),
                        artwork_url: entry.track.thumbs.first().map(|thumb| thumb.url.clone()),
                        listened_ms: 0,
                        plays: 0,
                    });
                    ranked.listened_ms = ranked.listened_ms.saturating_add(stats.listened_ms);
                    ranked.plays = ranked.plays.saturating_add(stats.plays);
                    if ranked.id.is_none() {
                        ranked.id = artist.id.clone();
                    }
                }
                if let Some(album) = entry
                    .track
                    .album
                    .as_ref()
                    .filter(|album| !album.name.trim().is_empty())
                {
                    let key = album.id.clone().unwrap_or_else(|| {
                        format!(
                            "{}\u{1}{}",
                            album.name.to_lowercase(),
                            entry.track.artist_line().to_lowercase()
                        )
                    });
                    let ranked = albums.entry(key).or_insert_with(|| RankedAlbum {
                        name: album.name.clone(),
                        artist: entry.track.artist_line(),
                        id: album.id.clone(),
                        artwork_url: entry.track.thumbs.first().map(|thumb| thumb.url.clone()),
                        listened_ms: 0,
                        plays: 0,
                    });
                    ranked.listened_ms = ranked.listened_ms.saturating_add(stats.listened_ms);
                    ranked.plays = ranked.plays.saturating_add(stats.plays);
                }
            }
        }

        let mut songs: Vec<_> = song_totals
            .into_values()
            .map(|(track, listened_ms, plays)| RankedSong {
                track,
                listened_ms,
                plays,
            })
            .collect();
        songs.sort_by(|a, b| {
            b.listened_ms
                .cmp(&a.listened_ms)
                .then_with(|| b.plays.cmp(&a.plays))
        });
        let mut artists: Vec<_> = artists.into_values().collect();
        artists.sort_by(|a, b| {
            b.listened_ms
                .cmp(&a.listened_ms)
                .then_with(|| b.plays.cmp(&a.plays))
        });
        let mut albums: Vec<_> = albums.into_values().collect();
        albums.sort_by(|a, b| {
            b.id.is_some()
                .cmp(&a.id.is_some())
                .then_with(|| b.listened_ms.cmp(&a.listened_ms))
        });
        let mut folded = BTreeMap::<(String, String), RankedAlbum>::new();
        for album in albums {
            let key = (
                album.name.trim().to_lowercase(),
                album.artist.trim().to_lowercase(),
            );
            if let Some(existing) = folded.get_mut(&key) {
                existing.listened_ms = existing.listened_ms.saturating_add(album.listened_ms);
                existing.plays = existing.plays.saturating_add(album.plays);
                if existing.artwork_url.is_none() {
                    existing.artwork_url = album.artwork_url;
                }
            } else {
                folded.insert(key, album);
            }
        }
        let mut albums: Vec<_> = folded.into_values().collect();
        albums.sort_by(|a, b| {
            b.listened_ms
                .cmp(&a.listened_ms)
                .then_with(|| b.plays.cmp(&a.plays))
        });
        let (busiest_day, busiest_day_ms) = days
            .into_iter()
            .max_by_key(|(_, ms)| *ms)
            .map_or((None, 0), |(day, ms)| (Some(day), ms));

        ReplaySummary {
            label: period.label(now),
            total_ms,
            total_plays,
            distinct_songs: songs.len(),
            distinct_artists: artists.len(),
            distinct_albums: albums.len(),
            songs,
            artists,
            albums,
            hours,
            busiest_day,
            busiest_day_ms,
            since,
        }
    }

    fn flush_if_due(&mut self, now: Instant) {
        if self.dirty && now.duration_since(self.last_flush) >= FLUSH_INTERVAL {
            self.flush();
        }
    }

    pub fn flush(&mut self) {
        if !self.dirty {
            return;
        }
        let Some(parent) = self.path.parent() else {
            return;
        };
        if fs::create_dir_all(parent).is_err() {
            return;
        }
        let temporary = self.path.with_extension("json.tmp");
        let result = (|| {
            let file = File::create(&temporary)?;
            let mut writer = BufWriter::new(file);
            serde_json::to_writer(&mut writer, &self.stored)?;
            use std::io::Write;
            writer.flush()?;
            writer.get_ref().sync_all()?;
            drop(writer);
            if self.path.exists() {
                let _ = fs::remove_file(&self.path);
            }
            fs::rename(&temporary, &self.path)
        })();
        if result.is_ok() {
            self.dirty = false;
            self.last_flush = Instant::now();
        } else {
            log::warn!("Replay history could not be saved");
        }
    }
}

impl Drop for ReplayStats {
    fn drop(&mut self) {
        self.flush();
    }
}

impl ReplaySummary {
    pub fn is_empty(&self) -> bool {
        self.songs.is_empty()
    }

    pub fn cards(&self) -> Vec<HeroCard> {
        if self.is_empty() {
            return Vec::new();
        }
        let member_since = self.since.as_deref().map(|date| {
            date.get(5..7).unwrap_or("").to_owned() + "/" + date.get(2..4).unwrap_or("")
        });
        let mut cards = vec![HeroCard {
            label: "Minutes listened",
            value: grouped(self.total_ms / 60_000),
            detail: format!("{} · {}", counted(self.total_plays, "play"), self.label),
            artwork_url: self
                .songs
                .first()
                .and_then(|song| song.track.thumbs.first())
                .map(|thumb| thumb.url.clone()),
            page: ReplayStoryPage::Minutes,
        }];
        if let Some(song) = self.songs.first() {
            cards.push(HeroCard {
                label: "Top song",
                value: song.track.title.clone(),
                detail: format!(
                    "{} · {}",
                    song.track.artist_line(),
                    counted(u64::from(song.plays), "play")
                ),
                artwork_url: song.track.thumbs.first().map(|thumb| thumb.url.clone()),
                page: ReplayStoryPage::Songs,
            });
        }
        if let Some(artist) = self.artists.first() {
            cards.push(HeroCard {
                label: "Top artist",
                value: artist.name.clone(),
                detail: format!(
                    "{} · {}",
                    listening_time(artist.listened_ms),
                    counted(u64::from(artist.plays), "play")
                ),
                artwork_url: artist.artwork_url.clone(),
                page: ReplayStoryPage::Artists,
            });
        }
        if let Some(album) = self.albums.first() {
            cards.push(HeroCard {
                label: "Top album",
                value: album.name.clone(),
                detail: format!("{} · {}", album.artist, listening_time(album.listened_ms)),
                artwork_url: album.artwork_url.clone(),
                page: ReplayStoryPage::Albums,
            });
        }
        if let Some(member_since) = member_since {
            if let Some(card) = cards.first_mut() {
                card.detail
                    .push_str(&format!(" · member since {member_since}"));
            }
        }
        cards
    }

    pub fn share_text(&self, page: Option<ReplayStoryPage>) -> String {
        let heading = match page {
            Some(ReplayStoryPage::Songs) => self
                .songs
                .first()
                .map(|song| format!("My top song was {}.", song.track.title)),
            Some(ReplayStoryPage::Artists) => self
                .artists
                .first()
                .map(|artist| format!("My top artist was {}.", artist.name)),
            Some(ReplayStoryPage::Albums) => self
                .albums
                .first()
                .map(|album| format!("My top album was {}.", album.name)),
            _ => None,
        };
        format!(
            "{}\n{} listened across {} and {} in {}.\nhttps://aveu.syrrnight.workers.dev/replay",
            heading.unwrap_or_else(|| "My aveu Replay".to_owned()),
            counted(self.total_ms / 60_000, "minute"),
            counted(self.total_plays, "play"),
            counted(self.distinct_songs as u64, "song"),
            self.label,
        )
    }
}

pub(super) fn local_now() -> time::OffsetDateTime {
    time::OffsetDateTime::now_local().unwrap_or_else(|_| time::OffsetDateTime::now_utc())
}

fn day_key(date: time::OffsetDateTime) -> String {
    format!(
        "{:04}-{:02}-{:02}",
        date.year(),
        date.month() as u8,
        date.day()
    )
}

pub(super) fn counted(value: u64, noun: &str) -> String {
    format!(
        "{} {noun}{}",
        grouped(value),
        if value == 1 { "" } else { "s" }
    )
}

fn grouped(value: u64) -> String {
    let digits = value.to_string();
    let mut result = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            result.push(',');
        }
        result.push(c);
    }
    result
}

fn listening_time(ms: u64) -> String {
    let minutes = ms / 60_000;
    if minutes < 60 {
        format!("{minutes} min")
    } else if minutes < 1_440 {
        format!("{} hr {} min", minutes / 60, minutes % 60)
    } else {
        format!("{} days", minutes / 1_440)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Link;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEST_ID: AtomicU64 = AtomicU64::new(0);

    fn test_dir() -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "aveu-replay-{}-{}",
            std::process::id(),
            TEST_ID.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn track(id: &str, artist: &str, album: &str) -> Track {
        Track {
            id: id.into(),
            title: format!("Song {id}"),
            artists: vec![Link {
                name: artist.into(),
                id: Some(format!("artist-{artist}")),
            }],
            album: Some(Link {
                name: album.into(),
                id: Some(format!("album-{album}")),
            }),
            duration: Some(180),
            thumbs: Vec::new(),
            track_nr: None,
            plays: None,
            music_video: false,
            youtube_video: false,
        }
    }

    #[test]
    fn summary_ranks_local_tracks_artists_and_albums() {
        let root = test_dir();
        let mut replay = ReplayStats::load(&root);
        let first = track("first", "Ava", "Blue");
        replay.record(&first, 120_000, true);
        replay.record(&first, 60_000, false);
        replay.record(&track("second", "Ava", "Blue"), 80_000, true);
        let summary = replay.summary(ReplayPeriod::AllTime);
        assert_eq!(summary.songs[0].track.id, "first");
        assert_eq!(summary.artists[0].name, "Ava");
        assert_eq!(summary.albums[0].name, "Blue");
        assert_eq!(summary.total_ms, 260_000);
        assert_eq!(summary.total_plays, 2);
        assert_eq!(summary.cards().len(), 4);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn local_replay_survives_a_reload() {
        let root = test_dir();
        let mut replay = ReplayStats::load(&root);
        replay.record(&track("reload", "Ava", "Blue"), 42_000, true);
        replay.flush();
        drop(replay);
        let loaded = ReplayStats::load(&root);
        assert_eq!(loaded.summary(ReplayPeriod::AllTime).total_ms, 42_000);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn minute_and_share_format_are_stable() {
        assert_eq!(grouped(1_234_567), "1,234,567");
        assert!(listening_time(3_660_000).contains("1 hr 1 min"));
    }

    #[test]
    fn play_threshold_matches_android_and_seeking_cannot_inflate_it() {
        for duration in [0, 45_000, 600_000] {
            let root = test_dir();
            let mut replay = ReplayStats::load(&root);
            let mut song = track("threshold", "Ava", "Blue");
            song.duration = None;
            replay.tick(Some(song.clone()), 1, 0, duration, true);
            for tick in 1..=4 {
                replay.sample.as_mut().unwrap().sampled_at =
                    Instant::now() - Duration::from_secs(8);
                replay.tick(Some(song.clone()), 1, tick * 8_000, duration, true);
                let expected = u64::from(tick == 4 && duration < 600_000);
                assert_eq!(replay.summary(ReplayPeriod::AllTime).total_plays, expected);
            }
            let before = replay.summary(ReplayPeriod::AllTime).total_ms;
            replay.tick(Some(song), 1, 500_000, duration, true);
            assert_eq!(replay.summary(ReplayPeriod::AllTime).total_ms, before);
            let _ = fs::remove_dir_all(root);
        }
    }

    #[test]
    fn later_sparse_queue_metadata_keeps_the_album_and_artist_id() {
        let root = test_dir();
        let mut replay = ReplayStats::load(&root);
        let mut song = track("metadata", "Ava", "Blue");
        replay.record(&song, 30_000, true);
        song.album = None;
        song.artists[0].id = None;
        replay.record(&song, 30_000, false);
        let summary = replay.summary(ReplayPeriod::AllTime);
        assert_eq!(summary.albums[0].listened_ms, 60_000);
        assert_eq!(summary.artists[0].id.as_deref(), Some("artist-Ava"));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn album_rows_fold_by_title_and_artist_like_android() {
        let root = test_dir();
        let mut replay = ReplayStats::load(&root);
        replay.record(&track("first", "Ava", "Blue"), 30_000, true);
        let mut second = track("second", "Ava", "Blue");
        second.album.as_mut().unwrap().id = None;
        replay.record(&second, 40_000, true);
        let summary = replay.summary(ReplayPeriod::AllTime);
        assert_eq!(summary.distinct_albums, 1);
        assert_eq!(summary.albums[0].id.as_deref(), Some("album-Blue"));
        assert_eq!(summary.albums[0].listened_ms, 70_000);
        let _ = fs::remove_dir_all(root);
    }
}
