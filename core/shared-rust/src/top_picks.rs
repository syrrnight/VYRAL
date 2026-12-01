use std::collections::{HashMap, HashSet};

use crate::model::{Card, Shelf, ShelfKind, Target, Thumb, Track};
use crate::{ui::shuffle, ytm, ytmapi::Api};
use futures_util::future::join_all;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mood {
    Energy,
    Relax,
    FeelingBlue,
    FeelGood,
    Focus,
    Heartbreak,
    Love,
}

impl Mood {
    pub const ALL: [Self; 7] = [
        Self::Energy,
        Self::Relax,
        Self::FeelingBlue,
        Self::FeelGood,
        Self::Focus,
        Self::Heartbreak,
        Self::Love,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Energy => "Energy",
            Self::Relax => "Relax",
            Self::FeelingBlue => "Feeling Blue",
            Self::FeelGood => "Feel Good",
            Self::Focus => "Focus",
            Self::Heartbreak => "Heartbreak",
            Self::Love => "Love",
        }
    }

    pub fn params(self) -> &'static str {
        match self {
            Self::Energy => "ggMPOg1uX2lRZUZiMnNrQnJW",
            Self::Relax => "ggMPOg1uX1JOQWZFeDByc2Jm",
            Self::FeelingBlue | Self::Heartbreak => "ggMPOg1uX0JLQ0gySWZKZVY1",
            Self::FeelGood => "ggMPOg1uXzZQbDB5eThLRTQ3",
            Self::Focus => "ggMPOg1uX0NvNGNhWThMYWRh",
            Self::Love => "ggMPOg1uX0FzQ2FhZWtUY211",
        }
    }

    fn words(self) -> &'static [&'static str] {
        match self {
            Self::Relax => &["unwind", "peaceful", "relaxing", "laidback"],
            Self::FeelingBlue => &["sad", "melanchol", "lonely"],
            Self::Heartbreak => &["heartbreak", "breakup", "break-up", "broken", "heartache"],
            _ => &[],
        }
    }

}

#[derive(Clone, Debug, PartialEq)]
pub enum Destination {
    Release(Target),
    Station { target: Target, discovery: bool },
    Mood(Mood),
}

#[derive(Clone, Copy)]
pub enum Art {
    Release,
    Personal,
    Discovery,
    Mood(Mood),
    Artist,
}

#[derive(Clone)]
pub struct Pick {
    pub title: String,
    pub subtitle: String,
    pub eyebrow: String,
    pub thumbs: Vec<Thumb>,
    pub art: Art,
    pub destination: Destination,
    seed: Option<Track>,
}

impl Pick {
    pub fn seed(&self) -> Option<&Track> { self.seed.as_ref() }

    pub fn key(&self) -> Option<String> {
        let target = match &self.destination {
            Destination::Release(target) => target,
            Destination::Station {
                target: Target::Song(track),
                discovery,
            } => {
                return Some(format!(
                    "station:{}:{}",
                    if *discovery { "discovery" } else { "personal" },
                    track.id
                ));
            }
            Destination::Station { target, .. } => target,
            Destination::Mood(mood) => {
                return Some(format!(
                    "mood:{}",
                    mood.title().to_lowercase().replace(' ', "-")
                ));
            }
        };
        match target {
            Target::Artist(id) => Some(format!("artist:{id}")),
            Target::Album(id) => Some(format!("album:{id}")),
            Target::Playlist(id) => Some(format!("playlist:{}", id.strip_prefix("VL").unwrap_or(id))),
            Target::Song(_) => None,
        }
    }
}

fn collection_pick(card: &Card, seed: Option<Track>) -> Option<Pick> {
    let (kind, mut art, id) = match &card.target {
        Target::Artist(id) => ("Artist for You", Art::Artist, id),
        Target::Album(id) => ("Album for You", Art::Release, id),
        Target::Playlist(id) => ("Playlist for You", Art::Release, id),
        Target::Song(_) => return None,
    };
    if id.is_empty() { return None; }
    let name = card.title.to_lowercase();
    let mut destination = Destination::Release(card.target.clone());
    if let Target::Playlist(id) = &card.target {
        let personal = name.contains("supermix");
        let discovery = name.contains("discover");
        if personal { art = Art::Personal; }
        else if discovery { art = Art::Discovery; }
        else if let Some(mood) = Mood::ALL.into_iter().find(|mood| name.contains(&mood.title().to_lowercase())) { art = Art::Mood(mood); }
        if (personal || discovery) && id.trim_start_matches("VL").starts_with("RD") {
            destination = Destination::Station { target: card.target.clone(), discovery };
        }
    }
    Some(Pick { title: card.title.clone(), subtitle: card.subtitle.clone(), eyebrow: kind.into(),
        thumbs: card.thumbs.clone(), art, destination, seed })
}

fn balanced_picks(picks: Vec<Pick>, exclude: &[String], limit: usize) -> Vec<Pick> {
    let mut seen: HashSet<_> = exclude.iter().cloned().collect();
    let mut buckets: [Vec<Pick>; 3] = std::array::from_fn(|_| Vec::new());
    for pick in picks {
        let Some(key) = pick.key() else { continue; };
        if !seen.insert(key.clone()) { continue; }
        let kind = if key.starts_with("artist:") { 0 } else if key.starts_with("album:") { 1 } else { 2 };
        buckets[kind].push(pick);
    }
    for bucket in &mut buckets { shuffle(bucket); }
    let mut order = [0, 1, 2];
    shuffle(&mut order);
    let mut result = Vec::new();
    while result.len() < limit && buckets.iter().any(|bucket| !bucket.is_empty()) {
        for &index in &order {
            if result.len() == limit { break; }
            if let Some(pick) = buckets[index].pop() { result.push(pick); }
        }
    }
    result
}

pub fn from_shelves(shelves: &[Shelf]) -> Vec<Pick> {
    let picks = cards(shelves)
        .filter_map(|card| collection_pick(card, None))
        .collect();
    balanced_picks(with_stations(picks, &source_tracks(shelves), &[]), &[], 24)
}

fn with_stations(mut picks: Vec<Pick>, seeds: &[Track], history: &[Track]) -> Vec<Pick> {
    let seed = history
        .first()
        .or_else(|| seeds.first())
        .filter(|track| !track.youtube_video && !track.id.is_empty());

    if let Some(seed) = seed {
        for discovery in [false, true] {
            let present = picks.iter().any(|pick| {
                matches!(&pick.destination, Destination::Station { discovery: found, .. } if *found == discovery)
            });
            if !present {
                picks.push(Pick {
                    title: if discovery {
                        "Discovery Station".into()
                    } else {
                        "Your Station".into()
                    },
                    subtitle: if discovery {
                        "Fresh finds beyond your listening history".into()
                    } else {
                        "A changing mix made from your listening".into()
                    },
                    eyebrow: "Made for You".into(),
                    thumbs: seed.thumbs.clone(),
                    art: if discovery { Art::Discovery } else { Art::Personal },
                    destination: Destination::Station {
                        target: Target::Song(seed.clone()),
                        discovery,
                    },
                    seed: Some(seed.clone()),
                });
            }
        }
    }

    if !picks
        .iter()
        .any(|pick| matches!(&pick.destination, Destination::Mood(_)))
    {
        let mood = featured_mood();
        picks.push(Pick {
            title: mood.title().into(),
            subtitle: "A mood-led station for the moment".into(),
            eyebrow: "Mood for You".into(),
            thumbs: Vec::new(),
            art: Art::Mood(mood),
            destination: Destination::Mood(mood),
            seed: None,
        });
    }
    picks
}

fn featured_mood() -> Mood {
    let hour = time::OffsetDateTime::now_local()
        .unwrap_or_else(|_| time::OffsetDateTime::now_utc())
        .hour();
    match hour {
        5..=9 => Mood::Energy,
        10..=15 => Mood::Focus,
        16..=19 => Mood::FeelGood,
        20..=22 => Mood::Relax,
        23 | 0..=4 => Mood::Love,
        _ => Mood::Relax,
    }
}

fn source_tracks(shelves: &[Shelf]) -> Vec<Track> {
    shelves.iter().flat_map(|shelf| match &shelf.kind {
        ShelfKind::Songs { tracks, .. } => tracks.clone(),
        ShelfKind::Cards(cards) => cards.iter().filter_map(|card| if let Target::Song(track) = &card.target { Some(track.clone()) } else { None }).collect(),
    }).collect()
}

fn album_picks(tracks: &[Track]) -> Vec<Pick> {
    tracks.iter().filter_map(|track| {
        let album = track.album.as_ref()?;
        let card = Card { title: album.name.clone(), subtitle: track.artist_line(), thumbs: track.thumbs.clone(),
            target: Target::Album(album.id.clone()?), round: false, links: Vec::new() };
        collection_pick(&card, Some(track.clone()))
    }).collect()
}

fn artist_picks(pages: &[crate::backend::ArtistPage]) -> Vec<Pick> {
    let mut picks = Vec::new();
    for page in pages {
        let seed = page.top.first().cloned();
        let artist = Card { title: page.name.clone(), subtitle: String::new(), thumbs: page.banner.clone(),
            target: Target::Artist(page.id.clone()), round: true, links: Vec::new() };
        picks.extend(collection_pick(&artist, seed.clone()));
        for card in page.albums.iter().chain(&page.playlists).chain(&page.similar) {
            picks.extend(collection_pick(card, seed.clone()));
        }
    }
    picks
}

fn cards(shelves: &[Shelf]) -> impl Iterator<Item = &Card> {
    shelves.iter().flat_map(|s| match &s.kind {
        ShelfKind::Cards(c) => c.as_slice(),
        _ => &[],
    })
}

fn ranked_artists(history: &[Track], local: &[Track]) -> Vec<String> {
    let mut weights: HashMap<&str, usize> = HashMap::new();
    for (tracks, weight) in [(history, 3), (local, 1)] {
        for t in tracks.iter().take(200).filter(|t| !t.youtube_video) {
            for a in &t.artists {
                if let Some(id) = a.id.as_deref().filter(|id| id.starts_with("UC")) {
                    *weights.entry(id).or_default() += weight;
                }
            }
        }
    }
    let mut ranked: Vec<_> = weights.into_iter().collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    ranked
        .into_iter()
        .take(10)
        .map(|(id, _)| id.to_owned())
        .collect()
}

pub async fn build(api: &Api, shelves: &[Shelf], local: &[Track], auth: bool) -> Vec<Pick> {
    let history_task = async {
        if auth { ytm::history(api).await.unwrap_or_default() } else { Vec::new() }
    };
    let mixes_task = async {
        let from_home: Vec<_> = cards(shelves)
            .filter(|card| matches!(&card.target, Target::Playlist(id) if id.trim_start_matches("VL").starts_with("RDTMAK")))
            .cloned().collect();
        if !from_home.is_empty() || !auth { from_home } else { ytm::mixed_for_you(api).await.unwrap_or_default() }
    };
    let (history, mixes) = tokio::join!(history_task, mixes_task);
    let mut seeds = source_tracks(shelves);
    seeds.extend_from_slice(local);
    let pool = ranked_artists(&history, &seeds);
    let mut weighted: Vec<_> = pool.iter().enumerate()
        .flat_map(|(index, id)| std::iter::repeat_n(id.clone(), pool.len() - index)).collect();
    shuffle(&mut weighted);
    let mut seen = HashSet::new();
    let artists: Vec<_> = weighted.into_iter().filter(|id| seen.insert(id.clone())).take(3).collect();
    let pages: Vec<_> = join_all(artists.iter().map(|id| ytm::artist(api, id))).await
        .into_iter().filter_map(Result::ok).collect();
    let mut candidates: Vec<_> = cards(shelves).chain(mixes.iter()).filter_map(|card| collection_pick(card, None)).collect();
    candidates.extend(album_picks(&history));
    candidates.extend(album_picks(&seeds));
    candidates.extend(artist_picks(&pages));
    let lead = pages.iter().flat_map(|artist| artist.albums.iter().map(move |card| (artist, card)))
        .filter(|(_, card)| collection_pick(card, None).is_some())
        .max_by_key(|(_, card)| release_year(&card.subtitle))
        .and_then(|(artist, card)| {
            let mut pick = collection_pick(card, artist.top.first().cloned())?;
            pick.eyebrow = format!("New from {}", artist.name);
            Some(pick)
        });
    let mut picks = balanced_picks(with_stations(candidates, &seeds, &history), &[], 24);
    if let Some(lead) = lead {
        let key = lead.key();
        picks.retain(|pick| pick.key() != key);
        picks.insert(0, lead);
        picks.truncate(24);
    }
    picks
}
fn release_year(subtitle: &str) -> (u16, bool) {
    let year = subtitle
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|s| s.parse::<u16>().ok())
        .filter(|y| (1900..=2200).contains(y))
        .max()
        .unwrap_or(0);
    (year, subtitle.contains("Single"))
}

pub async fn more(api: &Api, mut seeds: Vec<Track>, exclude: Vec<String>, used: Vec<String>, auth: bool) -> (Vec<String>, Result<Vec<Pick>, String>) {
    let used: HashSet<_> = used.into_iter().collect();
    seeds.retain(|track| !used.contains(&track.id));
    if seeds.is_empty() {
        seeds = ytm::charts(api).await.map(|charts| charts.top).unwrap_or_default();
        seeds.retain(|track| !used.contains(&track.id));
    }
    if seeds.is_empty() {
        let home = ytm::home(api, None, auth).await.map(|home| home.shelves).unwrap_or_default();
        seeds = source_tracks(&home).into_iter().filter(|track| !used.contains(&track.id)).collect();
    }
    let mut seen_seeds = HashSet::new();
    seeds.retain(|track| seen_seeds.insert(track.id.clone()));
    shuffle(&mut seeds);
    seeds.truncate(3);
    let seed_ids = seeds.iter().map(|track| track.id.clone()).collect();
    let results = join_all(seeds.iter().map(|track| ytm::radio(api, &track.id, auth, 50))).await;
    let failure = results.iter().find_map(|result| result.as_ref().err()).map(|error| format!(" {error:#}")).unwrap_or_default();
    let mut seen = HashSet::new();
    let mut tracks: Vec<_> = results.into_iter().filter_map(Result::ok).flatten()
        .filter(|track| !track.youtube_video && seen.insert(track.id.clone())).collect();
    shuffle(&mut tracks);
    tracks.truncate(48);
    let mut artists = ranked_artists(&[], &tracks);
    shuffle(&mut artists);
    artists.truncate(3);
    let pages: Vec<_> = join_all(artists.iter().map(|id| ytm::artist(api, id))).await
        .into_iter().filter_map(Result::ok).collect();
    let mut candidates = album_picks(&tracks);
    candidates.extend(artist_picks(&pages));
    let playlists = candidates.iter().filter(|pick| pick.key().is_some_and(|key| key.starts_with("playlist:"))).count();
    if playlists < 8 {
        let queries: Vec<_> = pages.iter().take(2).map(|page| format!("{} mix", page.name)).collect();
        let lists = join_all(queries.iter().map(|query| ytm::search_cards(api, query, ytm::Filter::Playlists, auth))).await;
        for card in lists.into_iter().filter_map(Result::ok).flatten() {
            candidates.extend(collection_pick(&card, tracks.first().cloned()));
        }
    }
    let picks = balanced_picks(candidates, &exclude, 24);
    let result = if picks.is_empty() { Err(format!("No new artists, albums or playlists arrived. Try loading more again.{failure}")) } else { Ok(picks) };
    (seed_ids, result)
}
async fn target_queue(api: &Api, target: &Target, auth: bool) -> anyhow::Result<Vec<Track>> {
    match target {
        Target::Song(t) => ytm::radio(api, &t.id, auth, 50).await,
        Target::Playlist(id) if id.trim_start_matches("VL").starts_with("RD") => {
            ytm::watch_queue(api, id.trim_start_matches("VL"), auth).await
        }
        Target::Playlist(id) => Ok(ytm::playlist(api, id, auth, None).await?.tracks),
        Target::Album(id) => Ok(ytm::album(api, id).await?.tracks),
        Target::Artist(id) => Ok(ytm::artist(api, id).await?.top),
    }
}

pub async fn queue(
    api: &Api,
    destination: &Destination,
    history: &[Track],
    auth: bool,
) -> anyhow::Result<Vec<Track>> {
    let mut tracks = match destination {
        Destination::Release(target) => target_queue(api, target, auth).await?,
        Destination::Mood(mood) => {
            let page = ytm::mood_page(
                api,
                "FEmusic_moods_and_genres_category",
                Some(mood.params()),
                auth,
            )
            .await?;
            let mut shelves: Vec<_> = page
                .shelves
                .iter()
                .filter(|s| {
                    cards(std::slice::from_ref(s)).any(|c| matches!(c.target, Target::Playlist(_)))
                })
                .collect();
            let score = |s: &Shelf| {
                mood.words()
                    .iter()
                    .filter(|word| s.title.to_lowercase().contains(**word))
                    .count()
            };
            shuffle(&mut shelves);
            shelves.sort_by_key(|s| std::cmp::Reverse(score(s)));
            let shelf = shelves.first().ok_or_else(|| {
                anyhow::anyhow!("No playlists are available for {}", mood.title())
            })?;
            let mut choices: Vec<_> = cards(std::slice::from_ref(*shelf))
                .filter(|c| matches!(c.target, Target::Playlist(_)))
                .take(6)
                .collect();
            shuffle(&mut choices);
            let lists = join_all(
                choices
                    .iter()
                    .take(2)
                    .map(|c| target_queue(api, &c.target, auth)),
            )
            .await;
            let mut tracks = Vec::new();
            let mut failure = None;
            for list in lists {
                match list {
                    Ok(t) => tracks.extend(t),
                    Err(e) => failure = Some(e),
                }
            }
            if tracks.is_empty()
                && let Some(error) = failure
            {
                return Err(error);
            }
            tracks
        }
        Destination::Station { target, discovery } => {
            let mut seeds: Vec<_> = history
                .iter()
                .filter(|t| !t.youtube_video)
                .take(40)
                .collect();
            shuffle(&mut seeds);
            let (mix, radios) = tokio::join!(
                target_queue(api, target, auth),
                join_all(
                    seeds
                        .iter()
                        .take(3)
                        .map(|t| ytm::radio(api, &t.id, auth, 30))
                )
            );
            let mut mix = match mix {
                Ok(mix) => mix,
                Err(error)
                    if !radios
                        .iter()
                        .any(|r| r.as_ref().is_ok_and(|r| !r.is_empty())) =>
                {
                    return Err(error);
                }
                Err(_) => Vec::new(),
            };
            shuffle(&mut mix);
            let mut station: Vec<_> = mix
                .iter()
                .take(30)
                .cloned()
                .chain(radios.into_iter().filter_map(Result::ok).flatten())
                .collect();
            station = station_tracks(station, history, *discovery);
            shuffle(&mut station);
            station.truncate(60);
            // An empty discovery queue stays empty rather than repeating heard songs.
            if !*discovery && station.len() < 12 && !mix.is_empty() {
                mix
            } else {
                station
            }
        }
    };
    let mut seen = HashSet::new();
    tracks.retain(|t| !t.youtube_video && seen.insert(t.id.clone()));
    shuffle(&mut tracks);
    anyhow::ensure!(
        !tracks.is_empty(),
        "No songs are available for this station. Try another card."
    );
    Ok(tracks)
}

fn station_tracks(tracks: Vec<Track>, history: &[Track], discovery: bool) -> Vec<Track> {
    let heard: HashSet<_> = history.iter().map(|t| &t.id).collect();
    let mut seen = HashSet::new();
    tracks
        .into_iter()
        .filter(|t| {
            !t.youtube_video && (!discovery || !heard.contains(&t.id)) && seen.insert(t.id.clone())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visible_top_picks_are_artists_albums_and_playlists_never_tracks() {
        let card = |target| Card { title: "Recommendation".into(), subtitle: String::new(), thumbs: vec![], target, round: false, links: vec![] };
        assert!(collection_pick(&card(Target::Song(song("song"))), None).is_none());
        for target in [Target::Artist("UCartist".into()), Target::Album("MPREalbum".into()), Target::Playlist("PLplaylist".into())] {
            let pick = collection_pick(&card(target.clone()), Some(song("discovery-seed"))).expect("missing collection card");
            assert_eq!(pick.destination, Destination::Release(target));
        }
    }

    #[test]
    fn top_picks_add_playable_personal_discovery_and_mood_stations() {
        let seed = song("recent-song");
        let picks = with_stations(Vec::new(), std::slice::from_ref(&seed), &[]);
        let personal = picks
            .iter()
            .find(|pick| matches!(&pick.destination, Destination::Station { discovery: false, .. }))
            .expect("missing personal station");
        let discovery = picks
            .iter()
            .find(|pick| matches!(&pick.destination, Destination::Station { discovery: true, .. }))
            .expect("missing discovery station");
        let mood = picks
            .iter()
            .find(|pick| matches!(&pick.destination, Destination::Mood(_)))
            .expect("missing mood station");
        assert_eq!(personal.key(), Some("station:personal:recent-song".into()));
        assert_eq!(discovery.key(), Some("station:discovery:recent-song".into()));
        assert!(mood.key().is_some_and(|key| key.starts_with("mood:")));
        assert_eq!(picks.len(), 3);
    }

    #[test]
    fn top_picks_balance_types_and_collapse_duplicate_album_recommendations() {
        let card = |target| Card { title: "Recommendation".into(), subtitle: String::new(), thumbs: vec![], target, round: false, links: vec![] };
        let mut picks = Vec::new();
        for index in 0..10 {
            for target in [Target::Album(format!("album{index}")), Target::Artist(format!("artist{index}")), Target::Playlist(format!("list{index}"))] {
                picks.push(collection_pick(&card(target), None).unwrap());
            }
        }
        picks.push(collection_pick(&card(Target::Album("album0".into())), Some(song("different-song-same-album"))).unwrap());
        let picks = balanced_picks(picks, &["album:album0".into()], 12);
        assert_eq!(picks.len(), 12);
        let mut kinds = [0; 3];
        let mut keys = HashSet::new();
        for pick in picks {
            let Destination::Release(target) = pick.destination else { panic!("not a collection"); };
            let key = match target {
                Target::Artist(id) => { kinds[0] += 1; format!("artist:{id}") }
                Target::Album(id) => { kinds[1] += 1; format!("album:{id}") }
                Target::Playlist(id) => { kinds[2] += 1; format!("playlist:{id}") }
                Target::Song(_) => panic!("song card leaked into Top Picks"),
            };
            assert!(keys.insert(key.clone()));
            assert_ne!(key, "album:album0");
        }
        assert_eq!(kinds, [4, 4, 4]);
    }
    fn song(id: &str) -> Track {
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
    fn discovery_excludes_history_and_duplicate_results() {
        let result = station_tracks(
            vec![song("heard"), song("new"), song("new")],
            &[song("heard")],
            true,
        );
        assert_eq!(
            result.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(),
            ["new"]
        );
        assert_eq!(
            station_tracks(vec![song("heard")], &[song("heard")], false).len(),
            1
        );
    }

    #[test]
    fn moods_keep_the_android_category_identifiers() {
        assert_eq!(Mood::Heartbreak.params(), Mood::FeelingBlue.params());
        assert_eq!(Mood::FeelGood.params(), "ggMPOg1uXzZQbDB5eThLRTQ3");
        assert_eq!(release_year("Album • 2025"), (2025, false));
        assert!(release_year("Single • 2026") > release_year("Album • 2025"));
    }

    #[tokio::test]
    #[ignore = "requires YouTube Music network access"]
    async fn mood_station_loads_real_songs() {
        let dir = std::env::temp_dir().join(format!("aveu-mood-station-{}", std::process::id()));
        let api = Api::new(&dir);
        let tracks = queue(&api, &Destination::Mood(Mood::FeelGood), &[], false)
            .await
            .unwrap();
        assert!(
            tracks.len() >= 10,
            "a station must contain a playable queue"
        );
        assert_eq!(
            tracks.len(),
            tracks.iter().map(|t| &t.id).collect::<HashSet<_>>().len()
        );
    }

    #[tokio::test]
    #[ignore = "requires YouTube Music network access"]
    async fn recommendations_continue_with_new_collections() {
        let dir = std::env::temp_dir().join(format!("aveu-pick-paging-{}", std::process::id()));
        let api = Api::new(&dir);
        let (used, first) = more(&api, Vec::new(), Vec::new(), Vec::new(), false).await;
        let first = first.unwrap();
        assert!(first.len() >= 12);
        assert!(first.iter().all(|pick| pick.key().is_some()));
        let seen: HashSet<_> = first.iter().filter_map(Pick::key).collect();
        let seeds = first.iter().filter_map(Pick::seed).cloned().collect();
        let (_, next) = more(&api, seeds, seen.iter().cloned().collect(), used, false).await;
        let next = next.unwrap();
        assert!(next.len() >= 12);
        assert!(next.iter().all(|pick| pick.key().is_some_and(|key| !seen.contains(&key))));
    }
}
