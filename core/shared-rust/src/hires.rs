use std::collections::{BTreeSet, HashMap};
use std::time::Duration;

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::model::{Link, Thumb, Track};

use crate::stream::Format;

pub const USER_AGENT: &str = concat!("aveu/v", env!("CARGO_PKG_VERSION"));
pub const DEFAULT_ADDON: &str = "https://aveu-multi-source-hires.syrrnight.workers.dev";
pub const DEFAULT_ADDONS: &[&str] = &[
    DEFAULT_ADDON,
    "https://aveu-archive-flac.syrrnight.workers.dev",
    "https://aveu-flac-streams.syrrnight.workers.dev",
];
const TIER: &str = "LOSSLESS";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(8);
const PROBE_TIMEOUT: Duration = Duration::from_secs(5);
const STREAM_TRIES: usize = 3;
const MIN_LOSSY_UPGRADE_KBPS: u32 = 96;

#[derive(Clone, Debug, PartialEq)]
pub struct Info {
    pub source: String,
    pub host: String,
    pub codec: String,
    pub quality: String,
    pub bitrate_kbps: Option<u32>,
    pub sample_rate: Option<u32>,
    pub bit_depth: Option<u32>,
    pub channels: Option<u8>,
    pub atmos: bool,
    pub size: u64,
    pub duration_ms: u64,
}

impl Info {
    pub fn lossless(&self) -> bool {
        matches!(self.codec.to_ascii_lowercase().as_str(), "flac" | "alac" | "wav" | "aiff") || has_lossless_word(&self.quality)
    }

    pub fn hires(&self) -> bool {
        self.lossless() && (self.sample_rate.is_some_and(|r| r > 48_000) || self.bit_depth.is_some_and(|b| b > 16))
    }

    pub fn playback_rank(&self) -> (bool, bool, bool, Option<u32>, Option<u32>, Option<u32>) {
        (self.atmos, self.lossless(), self.hires(), self.bit_depth, self.sample_rate, self.bitrate_kbps)
    }

    pub fn is_upgrade_over(&self, playing: &Self) -> bool {
        if playing.atmos {
            return self.atmos && self.playback_rank() > playing.playback_rank();
        }
        if self.atmos {
            return true;
        }
        if self.lossless() {
            return !playing.lossless() || (self.hires(), self.bit_depth, self.sample_rate)
                > (playing.hires(), playing.bit_depth, playing.sample_rate);
        }
        if playing.lossless() {
            return false;
        }
        self.bitrate_kbps.zip(playing.bitrate_kbps)
            .is_some_and(|(candidate, current)| candidate.saturating_sub(current) >= MIN_LOSSY_UPGRADE_KBPS)
    }

    pub fn badge(&self) -> &'static str {
        if self.atmos {
            "Dolby Atmos"
        } else if self.hires() {
            "Hi-Res Lossless"
        } else if self.lossless() {
            "Lossless"
        } else if self.bitrate_kbps.is_some_and(|k| k >= 320) {
            "320 kbps"
        } else {
            "High"
        }
    }
}

pub struct Stream {
    pub url: String,
    pub size: u64,
    pub duration_ms: u64,
    pub format: Format,
    pub info: Info,
    pub data: Option<Vec<u8>>,
}

pub struct Client {
    base: String,
    key: String,
    manifest: tokio::sync::Mutex<Option<Manifest>>,
    searches: tokio::sync::Mutex<HashMap<String, Vec<Candidate>>>,
}

struct Manifest {
    name: Option<String>,
    defaults: Vec<(String, String)>,
    quality: String,
}

#[derive(Clone)]
struct Candidate {
    id: String,
    title: String,
    artist: String,
    album: Option<String>,
    artwork: Option<String>,
    duration: Option<u32>,
    quality: String,
    format: String,
    atmos: bool,
    stream_url: Option<String>,
}

impl Client {
    pub fn new(raw: &str) -> Option<Self> {
        let base = normalize_base(raw);
        let parsed = url::Url::parse(&base).ok()?;
        if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none_or(str::is_empty) {
            return None;
        }
        let key = format!("{:x}", Sha256::digest(base.as_bytes()));
        Some(Self { base, key, manifest: Default::default(), searches: Default::default() })
    }

    pub fn host(&self) -> String {
        host_of(&self.base)
    }

    pub async fn search_tracks(&self, http: &reqwest::Client, query: &str) -> anyhow::Result<Vec<Track>> {
        let manifest = self.manifest(http).await?;
        Ok(self.search(http, &manifest, query, false).await?.into_iter()
            .filter(|row| matches_search_query(row, query))
            .take(20).map(|row| Track {
            id: format!("addon:{}:{}", self.key, URL_SAFE_NO_PAD.encode(row.id)),
            title: row.title,
            artists: (!row.artist.is_empty()).then(|| Link { name: row.artist, id: None }).into_iter().collect(),
            album: row.album.map(|name| Link { name, id: None }),
            duration: row.duration,
            thumbs: row.artwork.map(|url| Thumb { url, width: 0, height: 0 }).into_iter().collect(),
            track_nr: None,
            plays: None,
            music_video: false,
            youtube_video: false,
        }).collect())
    }

    pub fn owns(&self, id: &str) -> bool {
        id.strip_prefix("addon:").and_then(|id| id.split_once(':')).is_some_and(|(key, _)| key == self.key)
    }

    pub async fn find(
        &self, http: &reqwest::Client, track: &Track, atmos: bool, prefer_best: bool,
        accept: impl Fn(&Stream) -> bool,
    ) -> anyhow::Result<Option<Stream>> {
        if track.id.starts_with("addon:") {
            if !self.owns(&track.id) {
                return Ok(None);
            }
            let encoded = track.id.rsplit_once(':').unwrap().1;
            let id = String::from_utf8(URL_SAFE_NO_PAD.decode(encoded)?)?;
            let cached = self.searches.lock().await.values().flatten().find(|row| row.id == id).cloned();
            let row = cached.unwrap_or_else(|| Candidate {
                id, title: track.title.clone(), artist: track.artist_line(),
                album: None, artwork: None, duration: track.duration, quality: String::new(),
                format: String::new(), atmos: false, stream_url: None,
            });
            let manifest = self.manifest(http).await?;
            return Ok(self.stream(http, &manifest, &row, atmos).await?.filter(accept));
        }
        let manifest = self.manifest(http).await?;
        let artist = track.artists.first().map(|a| a.name.clone()).unwrap_or_else(|| track.artist_line());
        let title = track.title.clone();
        let mut queries = Vec::new();
        let searchable = searchable_title(&title, &artist);
        let primary = primary_artist(&artist);
        if !searchable.is_empty() {
            queries.push(if primary.is_empty() { searchable.clone() } else { format!("{searchable} {primary}") });
            if !primary.is_empty() && queries.first().is_none_or(|q| q != &searchable) {
                queries.push(searchable);
            }
        }
        let passes: &[(bool, bool)] = if atmos { &[(true, true), (false, false)] } else { &[(false, false)] };
        let mut tried: BTreeSet<String> = BTreeSet::new();
        let mut last_err = None;
        for &(search_atmos, prefer_atmos) in passes {
            for query in &queries {
                let candidates = match self.search(http, &manifest, query, search_atmos).await {
                    Ok(c) => c,
                    Err(e) => { last_err = Some(e); continue; }
                };
                let ranked = rank(candidates, &title, &artist, track.duration, prefer_atmos);
                let mut best: Option<Stream> = None;
                for candidate in ranked.into_iter().filter(|c| tried.insert(c.id.clone())).take(STREAM_TRIES) {
                    let stream_atmos = prefer_atmos && candidate.atmos;
                    match self.stream(http, &manifest, &candidate, stream_atmos).await {
                        Ok(Some(s)) if accept(&s) => {
                            if !prefer_best || (atmos && s.info.atmos) || s.info.hires() {
                                return Ok(Some(s));
                            }
                            if best.as_ref().is_none_or(|held| s.info.playback_rank() > held.info.playback_rank()) {
                                best = Some(s);
                            }
                        }
                        Ok(_) => {}
                        Err(e) => {
                            log::info!("hi-res: \"{}\" candidate {} skipped: {e:#}", track.title, candidate.id);
                            last_err = Some(e);
                        }
                    }
                }
                if best.is_some() {
                    return Ok(best);
                }
            }
        }
        if let (true, Some(e)) = (tried.is_empty(), last_err) {
            return Err(e);
        }
        Ok(None)
    }

    async fn manifest(&self, http: &reqwest::Client) -> anyhow::Result<Manifest> {
        let mut slot = self.manifest.lock().await;
        if let Some(m) = slot.as_ref() {
            return Ok(Manifest { name: m.name.clone(), defaults: m.defaults.clone(), quality: m.quality.clone() });
        }
        let url = format!("{}/manifest.json", self.base);
        let json = get_json(http, &url).await?;
        let id = json.get("id").and_then(Value::as_str).unwrap_or("").trim();
        anyhow::ensure!(!id.is_empty(), "that URL answered, but not with an addon manifest");
        let resources: Vec<&str> = json.get("resources").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
        anyhow::ensure!(resources.is_empty() || resources.iter().any(|r| r.eq_ignore_ascii_case("search")), "the addon doesn't offer search");
        let name = json.get("name").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned);
        let (defaults, quality) = settings(json.get("settings"));
        let manifest = Manifest { name, defaults, quality };
        *slot = Some(Manifest { name: manifest.name.clone(), defaults: manifest.defaults.clone(), quality: manifest.quality.clone() });
        Ok(manifest)
    }

    async fn search(&self, http: &reqwest::Client, manifest: &Manifest, query: &str, atmos: bool) -> anyhow::Result<Vec<Candidate>> {
        let key = format!("{}|{query}|{atmos}", manifest.quality);
        if let Some(hit) = self.searches.lock().await.get(&key) {
            return Ok(hit.clone());
        }
        let mut params = manifest.defaults.clone();
        params.push(("quality".to_owned(), manifest.quality.clone()));
        if atmos {
            params.push(("atmos".to_owned(), "auto".to_owned()));
        }
        params.push(("q".to_owned(), query.to_owned()));
        let url = self.endpoint(&["search"], &params)?;
        let json = get_json(http, &url).await?;
        let tracks = json.get("tracks").and_then(Value::as_array).cloned().unwrap_or_default();
        let found: Vec<Candidate> = tracks.iter().filter_map(candidate).take(400).collect();
        let mut cache = self.searches.lock().await;
        if cache.len() > 64 {
            cache.clear();
        }
        cache.insert(key, found.clone());
        Ok(found)
    }

    async fn stream(&self, http: &reqwest::Client, manifest: &Manifest, candidate: &Candidate, atmos: bool) -> anyhow::Result<Option<Stream>> {
        let mut params = manifest.defaults.clone();
        params.push(("quality".to_owned(), manifest.quality.clone()));
        if atmos {
            params.push(("atmos".to_owned(), "auto".to_owned()));
        }
        let url = self.endpoint(&["stream", &candidate.id], &params)?;
        let json = match get_json(http, &url).await {
            Ok(j) => j,
            Err(e) if e.to_string().contains("not found") => Value::Null,
            Err(e) => return Err(e),
        };
        let stated_url = json.get("url").and_then(Value::as_str).unwrap_or("").trim().to_owned();
        let stated_url = if stated_url.is_empty() { candidate.stream_url.clone().unwrap_or_default() } else { stated_url };
        anyhow::ensure!(!stated_url.is_empty(), "the addon returned no stream URL");
        anyhow::ensure!(playable_url(&stated_url), "the addon returned a URL that isn't http(s)");
        anyhow::ensure!(!encrypted(&json), "the addon returned an encrypted stream");
        let transport = json.get("manifest").and_then(Value::as_str).or(json.get("mediaType").and_then(Value::as_str)).unwrap_or("");
        let quality = json.get("quality").and_then(Value::as_str).or(json.get("streamQuality").and_then(Value::as_str)).or(json.get("audioQuality").and_then(Value::as_str)).unwrap_or("").trim().to_owned();
        let label = format!("{quality} {} {}", candidate.quality, candidate.format);
        let codec = json.get("codec").and_then(Value::as_str).or(json.get("fileCodec").and_then(Value::as_str)).map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned).unwrap_or_default();
        let container = json.get("container").and_then(Value::as_str).or(json.get("containerFormat").and_then(Value::as_str)).unwrap_or("");
        let mime = json.get("mimeType").and_then(Value::as_str).unwrap_or("");
        if is_manifest(transport) {
            let dash = matches!(transport.trim().to_ascii_lowercase().as_str(), "dash" | "mpd" | "application/dash+xml");
            let dolby = ["eac3", "ec-3", "ac3", "ac-3", "dolby", "atmos"].iter().any(|w| codec.to_ascii_lowercase().contains(w)) || json_is_atmos(&json);
            anyhow::ensure!(dash && dolby, "the addon returned a streaming manifest, not a file");
            let audio = crate::dash::fetch(http, &stated_url).await?;
            let size = audio.pcm.len() as u64;
            let info = Info {
                source: manifest.name.clone().unwrap_or_else(|| host_of(&self.base)),
                host: host_of(&stated_url),
                codec: "E-AC-3".to_owned(),
                quality: if quality.is_empty() { candidate.quality.clone() } else { quality },
                bitrate_kbps: Some(audio.bitrate_kbps).filter(|k| *k > 0),
                sample_rate: Some(audio.sample_rate),
                bit_depth: Some(16),
                channels: Some(2),
                atmos: true,
                size,
                duration_ms: audio.duration_ms,
            };
            return Ok(Some(Stream { url: stated_url, size, duration_ms: audio.duration_ms, format: Format::Pcm { rate: audio.sample_rate, channels: 2 }, info, data: Some(audio.pcm) }));
        }
        let Some(format) = format_of(&codec, container, mime, &stated_url, &label) else {
            anyhow::bail!("the addon's format isn't playable ({codec} {container} {mime})");
        };
        let mut size = json_size(&json);
        let mut data = None;
        if size == 0 {
            size = content_size(http, &stated_url).await.unwrap_or(0);
        }
        if size == 0 {
            const MAX_BUFFER: usize = 128 * 1024 * 1024;
            let mut response = http.get(&stated_url).header("User-Agent", USER_AGENT)
                .timeout(REQUEST_TIMEOUT).send().await.and_then(reqwest::Response::error_for_status)
                .map_err(reqwest::Error::without_url)?;
            let mut bytes = Vec::new();
            while let Some(chunk) = response.chunk().await.map_err(reqwest::Error::without_url)? {
                anyhow::ensure!(bytes.len() + chunk.len() <= MAX_BUFFER, "the addon file is too large to buffer");
                bytes.extend_from_slice(&chunk);
            }
            anyhow::ensure!(!bytes.is_empty(), "the addon returned an empty audio file");
            size = bytes.len() as u64;
            data = Some(bytes);
        }
        let sample_rate = json.get("sampleRate").and_then(Value::as_f64).filter(|r| *r > 0.0).map(|r| if r < 1000.0 { (r * 1000.0) as u32 } else { r as u32 })
            .or_else(|| number_before(&label, "khz").map(|r| (r * 1000.0) as u32));
        let bit_depth = json.get("bitDepth").and_then(Value::as_f64).filter(|b| *b > 0.0).map(|b| b as u32)
            .or_else(|| number_before(&label, "bit").filter(|b| (8.0..=32.0).contains(b)).map(|b| b as u32));
        let bitrate_kbps = json.get("bitrate").and_then(Value::as_f64).filter(|k| *k > 0.0).map(|k| if k > 3000.0 { (k / 1000.0) as u32 } else { k as u32 })
            .or_else(|| number_before(&label, "kbps").map(|k| k as u32));
        let duration_ms = candidate.duration.map_or(0, |s| s as u64 * 1000);
        let atmos = candidate.atmos || json_is_atmos(&json);
        let info = Info {
            source: manifest.name.clone().unwrap_or_else(|| host_of(&self.base)),
            host: host_of(&stated_url),
            codec: codec_name(&codec, &format),
            quality: if quality.is_empty() { candidate.quality.clone() } else { quality },
            bitrate_kbps,
            sample_rate,
            bit_depth,
            channels: None,
            atmos,
            size,
            duration_ms,
        };
        Ok(Some(Stream { url: stated_url, size, duration_ms, format, info, data }))
    }

    fn endpoint(&self, segments: &[&str], params: &[(String, String)]) -> anyhow::Result<String> {
        let mut url = url::Url::parse(&self.base)?;
        {
            let mut path = url.path_segments_mut().map_err(|_| anyhow::anyhow!("that addon address can't take paths"))?;
            path.pop_if_empty();
            for segment in segments {
                path.push(segment);
            }
        }
        {
            let mut query = url.query_pairs_mut();
            for (key, value) in params {
                query.append_pair(key, value);
            }
        }
        Ok(url.into())
    }
}

pub fn normalize_base(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches('/');
    let last = trimmed.rsplit('/').next().unwrap_or("");
    if last.to_ascii_lowercase().ends_with(".json") && trimmed.contains("://") {
        trimmed[..trimmed.len() - last.len()].trim_end_matches('/').to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn host_of(url: &str) -> String {
    url::Url::parse(url).ok().and_then(|u| u.host_str().map(str::to_owned)).unwrap_or_default()
}

fn settings(value: Option<&Value>) -> (Vec<(String, String)>, String) {
    let mut defaults = Vec::new();
    let mut quality = TIER.to_owned();
    let Some(list) = value.and_then(Value::as_array) else { return (defaults, quality) };
    for entry in list {
        let Some(key) = entry.get("key").and_then(Value::as_str).map(str::trim).filter(|k| !k.is_empty()) else { continue };
        let Some(default) = entry.get("default").and_then(query_value) else { continue };
        if key.eq_ignore_ascii_case("quality") {
            let options: Vec<String> = entry.get("options").and_then(Value::as_array).map(|a| a.iter().filter_map(|o| o.get("value").and_then(query_value)).collect()).unwrap_or_default();
            quality = match_tier(&options);
        } else {
            defaults.push((key.to_owned(), default));
        }
    }
    (defaults, quality)
}

fn query_value(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()).filter(|s| !s.is_empty()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

fn match_tier(options: &[String]) -> String {
    if options.is_empty() {
        return TIER.to_owned();
    }
    if let Some(exact) = options.iter().find(|o| o.eq_ignore_ascii_case(TIER)) {
        return exact.clone();
    }
    const WORDS: [&str; 7] = ["lossless", "flac", "hifi", "hi-res", "hires", "max", "best"];
    options.iter().find(|o| WORDS.iter().any(|w| o.to_ascii_lowercase().contains(w))).cloned().unwrap_or_else(|| options[0].clone())
}

fn candidate(v: &Value) -> Option<Candidate> {
    let field = |name| v.get(name).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty());
    let id = field("id").unwrap_or("");
    let title = v.get("title").and_then(Value::as_str).unwrap_or("").trim();
    if id.is_empty() || title.is_empty() {
        return None;
    }
    Some(Candidate {
        id: id.to_owned(),
        title: title.to_owned(),
        artist: v.get("artist").and_then(Value::as_str).unwrap_or("").trim().to_owned(),
        album: field("album").or_else(|| field("albumTitle")).map(str::to_owned),
        artwork: field("artwork").or_else(|| field("artworkUrl")).or_else(|| field("artworkURL"))
            .or_else(|| field("thumbnailUrl")).or_else(|| field("thumbnailURL"))
            .or_else(|| field("albumArtworkUrl")).or_else(|| field("albumArtworkURL"))
            .filter(|url| playable_url(url)).map(str::to_owned),
        duration: seconds(v.get("duration").unwrap_or(&Value::Null)),
        quality: v.get("audioQuality").and_then(Value::as_str).unwrap_or("").trim().to_owned(),
        format: v.get("format").and_then(Value::as_str).unwrap_or("").trim().to_owned(),
        atmos: json_is_atmos(v),
        stream_url: v.get("streamURL").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned),
    })
}

fn matches_search_query(candidate: &Candidate, query: &str) -> bool {
    let terms: Vec<String> = query
        .split(|character: char| !character.is_alphanumeric())
        .filter(|term| !term.is_empty())
        .map(str::to_lowercase)
        .collect();
    if terms.is_empty() {
        return true;
    }
    let words: std::collections::HashSet<String> = [
        candidate.title.as_str(),
        candidate.artist.as_str(),
        candidate.album.as_deref().unwrap_or_default(),
    ]
    .into_iter()
    .flat_map(|text| text.split(|character: char| !character.is_alphanumeric()))
    .filter(|word| !word.is_empty())
    .map(str::to_lowercase)
    .collect();
    terms.iter().all(|term| words.contains(term))
}

fn seconds(v: &Value) -> Option<u32> {
    if let Some(n) = v.as_f64() {
        return (n > 0.0).then_some(n as u32);
    }
    let text = v.as_str()?.trim();
    if let Some((m, s)) = text.split_once(':') {
        let m: u32 = m.parse().ok()?;
        let s: f64 = s.parse().ok()?;
        return Some(m * 60 + s as u32);
    }
    text.parse::<f64>().ok().filter(|n| *n > 0.0).map(|n| n as u32)
}

fn json_size(v: &Value) -> u64 {
    for key in ["fileSize", "filesize", "size", "contentLength", "content_length", "length", "bytes"] {
        if let Some(n) = v.get(key) {
            if let Some(u) = n.as_u64().filter(|u| *u > 0) {
                return u;
            }
            if let Some(f) = n.as_f64().filter(|f| *f > 0.0) {
                return f as u64;
            }
            if let Some(s) = n.as_str().and_then(|s| s.trim().parse::<u64>().ok()).filter(|u| *u > 0) {
                return s;
            }
        }
    }
    0
}

fn json_is_atmos(v: &Value) -> bool {
    const KEYS: [&str; 7] = ["audioMode", "audioModes", "quality", "streamQuality", "audioQuality", "format", "codec"];
    KEYS.iter().any(|key| v.get(*key).is_some_and(value_is_atmos))
}

fn value_is_atmos(v: &Value) -> bool {
    match v {
        Value::String(s) => {
            let s = s.to_ascii_lowercase();
            ["atmos", "dolby", "ac-3", "ac3", "eac3", "ec-3"].iter().any(|w| s.contains(w))
        }
        Value::Array(items) => items.iter().any(value_is_atmos),
        _ => false,
    }
}

fn encrypted(v: &Value) -> bool {
    match v.get("encrypted") {
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => {
            let s = s.trim().to_ascii_lowercase();
            !s.is_empty() && s != "false" && s != "none" && s != "0"
        }
        Some(Value::Number(n)) => n.as_f64().is_some_and(|n| n != 0.0),
        _ => false,
    }
}

fn is_manifest(transport: &str) -> bool {
    matches!(transport.trim().to_ascii_lowercase().as_str(), "hls" | "m3u8" | "dash" | "mpd" | "application/x-mpegurl" | "application/vnd.apple.mpegurl" | "application/dash+xml")
}

fn playable_url(url: &str) -> bool {
    url::Url::parse(url).is_ok_and(|u| matches!(u.scheme(), "http" | "https") && u.host_str().is_some_and(|h| !h.is_empty()))
}

fn format_of(codec: &str, container: &str, mime: &str, url: &str, label: &str) -> Option<Format> {
    let codec = codec.to_ascii_lowercase();
    let container = container.to_ascii_lowercase();
    let mime = mime.to_ascii_lowercase();
    let ext = url.split(['?', '#']).next().unwrap_or(url).rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    let all = format!("{codec} {container} {mime} {ext}");
    if ["ac-3", "ac3", "eac-3", "eac3", "ec-3", "truehd", "mlp"].iter().any(|w| all.contains(w)) {
        return None;
    }
    let file = |hint: &'static str, mime: &str| Format::File { hint, mime: Some(mime.to_owned()) };
    if all.contains("flac") {
        return Some(file("flac", "audio/flac"));
    }
    if (all.contains("alac") || ext == "m4a" || ext == "mp4" || mime.contains("mp4")) && has_lossless_word(label) {
        return Some(file("m4a", "audio/mp4"));
    }
    if all.contains("wav") && !all.contains("wave") {
        return Some(file("wav", "audio/wav"));
    }
    if all.contains("mp3") || mime.contains("mpeg") {
        return Some(file("mp3", "audio/mpeg"));
    }
    if all.contains("vorbis") || ext == "ogg" || mime.contains("ogg") {
        return Some(file("ogg", "audio/ogg"));
    }
    if all.contains("opus") || ext == "webm" || mime.contains("webm") {
        return Some(Format::Opus);
    }
    if all.contains("aac") || all.contains("m4a") || ext == "m4a" {
        return Some(file("m4a", "audio/mp4"));
    }
    if has_lossless_word(label) {
        return Some(file("flac", "audio/flac"));
    }
    None
}

fn codec_name(codec: &str, format: &Format) -> String {
    let codec = codec.trim();
    if !codec.is_empty() {
        return codec.to_ascii_uppercase();
    }
    match format {
        Format::Aac => "AAC",
        Format::Opus => "OPUS",
        Format::Pcm { .. } => "PCM",
        Format::File { hint, .. } => match *hint {
            "flac" => "FLAC",
            "wav" => "WAV",
            "mp3" => "MP3",
            "ogg" => "VORBIS",
            _ => "ALAC",
        },
    }
    .to_owned()
}

fn has_lossless_word(text: &str) -> bool {
    let text = text.to_ascii_lowercase();
    ["lossless", "flac", "hifi", "hi-res", "hires", "master", "24bit", "24-bit"].iter().any(|w| text.contains(w))
}

fn number_before(text: &str, unit: &str) -> Option<f64> {
    let lower = text.to_ascii_lowercase();
    let mut from = 0;
    while let Some(found) = lower[from..].find(unit) {
        let at = from + found;
        let mut end = at;
        while end > 0 && matches!(lower.as_bytes()[end - 1], b' ' | b'-') {
            end -= 1;
        }
        let mut start = end;
        while start > 0 && (lower.as_bytes()[start - 1].is_ascii_digit() || lower.as_bytes()[start - 1] == b'.') {
            start -= 1;
        }
        if start < end
            && let Ok(n) = lower[start..end].trim_matches('.').parse::<f64>()
            && n > 0.0
        {
            return Some(n);
        }
        from = at + unit.len();
        if from >= lower.len() {
            break;
        }
    }
    None
}

fn rank(mut candidates: Vec<Candidate>, title: &str, artist: &str, duration: Option<u32>, prefer_atmos: bool) -> Vec<Candidate> {
    let mut scored: Vec<(Candidate, i32)> = candidates.drain(..).filter_map(|c| score(&c, title, artist, duration, prefer_atmos).map(|s| (c, s))).collect();
    scored.sort_by(|a, b| b.1.cmp(&a.1));
    scored.into_iter().map(|(c, _)| c).collect()
}

fn score(candidate: &Candidate, title: &str, artist: &str, duration: Option<u32>, prefer_atmos: bool) -> Option<i32> {
    let wanted = title_parts(title, artist);
    let got = title_parts(&candidate.title, &candidate.artist);
    if wanted.0.is_empty() || wanted.0 != got.0 || wanted.1 != got.1 {
        return None;
    }
    let target_artists = artist_names(artist);
    let candidate_artists = artist_names(&candidate.artist);
    if !target_artists.is_empty()
        && (candidate_artists.is_empty() || !target_artists.iter().any(|w| candidate_artists.iter().any(|g| same_artist(w, g))))
    {
        return None;
    }
    if let (Some(wanted), Some(got)) = (duration, candidate.duration)
        && wanted.abs_diff(got) > 30
    {
        return None;
    }
    let artist_score = match (target_artists.is_empty() || candidate_artists.is_empty(), target_artists == candidate_artists) {
        (true, _) => 0,
        (false, true) => 30,
        (false, false) => 20,
    };
    let duration_score = match (duration, candidate.duration) {
        (Some(wanted), Some(got)) => (20 - wanted.abs_diff(got) as i32).max(0),
        _ => 0,
    };
    let atmos_score = if prefer_atmos && candidate.atmos { 8 } else { 0 };
    Some(100 + artist_score + duration_score + atmos_score)
}

fn searchable_title(title: &str, artist: &str) -> String {
    let (words, versions) = title_parts(title, artist);
    let mut out = words;
    for version in versions {
        out.push(' ');
        out.push_str(&version);
    }
    out.trim().to_owned()
}

fn primary_artist(artist: &str) -> String {
    artist.to_ascii_lowercase().split([',', '&', '/', ';', '·', '|']).next().unwrap_or("").trim().to_owned()
}

type TitleParts = (String, Vec<String>);

fn title_parts(raw: &str, artist: &str) -> TitleParts {
    let mut versions = BTreeSet::new();
    let mut text = raw.to_ascii_lowercase().replace('&', " and ");
    for _ in 0..3 {
        let Some((start, end)) = bracket_span(&text) else { break };
        classify(&text[start + 1..end], &mut versions);
        text.replace_range(start..=end, " ");
    }
    if let Some(at) = text.find(['(', '[']) {
        classify(&text[at..], &mut versions);
        text.truncate(at);
    }
    for _ in 0..3 {
        let Some(at) = text.find(" - ") else { break };
        let (head, tail) = (text[..at].to_owned(), text[at + 3..].to_owned());
        if is_artist_name(&head, artist) {
            classify(&head, &mut versions);
            text = tail;
        } else if is_artist_name(&tail, artist) {
            classify(&tail, &mut versions);
            text = head;
        } else {
            classify(&tail, &mut versions);
            text = head;
        }
    }
    for marker in [" feat.", " feat ", " ft.", " ft ", " featuring ", " with "] {
        if let Some(at) = text.find(marker) {
            text.truncate(at);
        }
    }
    let mut words: Vec<String> = text.split([' ', '.', '·']).map(clean).filter(|w| !w.is_empty() && w != "and").collect();
    while words.len() > 1 && matches!(words.last().map(String::as_str), Some("song" | "songs" | "video" | "audio" | "lyrics" | "official" | "full" | "hd" | "hq" | "4k" | "mp3" | "ost" | "soundtrack")) {
        words.pop();
    }
    (words.join(" "), versions.into_iter().collect())
}

fn bracket_span(text: &str) -> Option<(usize, usize)> {
    let open = text.find(['(', '['])?;
    let close = text[open..].find([')', ']'])? + open;
    Some((open, close))
}

fn classify(segment: &str, versions: &mut BTreeSet<String>) {
    let words: Vec<String> = segment.split([' ', '.', '·']).map(clean).filter(|w| !w.is_empty()).collect();
    if words.is_empty() {
        return;
    }
    let joined = words.join("");
    if matches!(joined.as_str(), "albumversion" | "originalversion" | "originalmix" | "singleversion" | "radioversion" | "radioedit" | "stereoversion" | "monoversion" | "studioversion" | "fullversion" | "standardversion" | "explicitversion" | "deluxeversion" | "originaltrack") {
        return;
    }
    for word in words {
        if VERSION_WORDS.contains(&word.as_str()) {
            versions.insert(word);
        }
    }
}

fn is_artist_name(text: &str, artist: &str) -> bool {
    if artist.is_empty() {
        return false;
    }
    let words: Vec<String> = text.split([' ', '.', '·']).map(clean).filter(|w| !w.is_empty()).collect();
    if words.is_empty() {
        return false;
    }
    let credited: Vec<String> = artist.to_ascii_lowercase().split([' ', '.', '·']).map(clean).filter(|w| !w.is_empty()).collect();
    words.iter().all(|w| credited.contains(w))
}

fn artist_names(value: &str) -> Vec<Vec<String>> {
    let normalized = value.to_ascii_lowercase().trim().to_owned();
    if normalized.is_empty() || matches!(normalized.as_str(), "unknown" | "unknown artist" | "unknown artist(s)") {
        return Vec::new();
    }
    normalized
        .split([',', '&', '/', ';', '·', '|'])
        .map(|name| {
            let mut parts: Vec<String> = name.split([' ', '.']).map(clean).filter(|w| w.len() > 1).collect();
            if parts.is_empty() {
                parts = vec![name.trim().to_owned()];
            }
            parts
        })
        .collect::<Vec<Vec<String>>>()
        .into_iter()
        .filter(|parts| parts.iter().any(|w| !w.is_empty()))
        .collect()
}

fn same_artist(first: &[String], second: &[String]) -> bool {
    if contains_words(first, second) || contains_words(second, first) {
        return true;
    }
    ordered_subset(first, second) || ordered_subset(second, first)
}

fn ordered_subset(shorter: &[String], longer: &[String]) -> bool {
    if shorter.is_empty() || shorter.len() >= longer.len() {
        return false;
    }
    let mut at = 0;
    for word in shorter {
        let Some(pos) = longer[at..].iter().position(|w| w == word) else { return false };
        at += pos + 1;
    }
    true
}

fn contains_words(outer: &[String], inner: &[String]) -> bool {
    !inner.is_empty() && inner.len() <= outer.len() && (0..=outer.len() - inner.len()).any(|start| outer[start..start + inner.len()] == *inner)
}

fn clean(word: &str) -> String {
    word.chars().filter(|c| c.is_ascii_alphanumeric()).collect()
}

const VERSION_WORDS: &[&str] = &[
    "remix", "remixes", "rmx", "refix", "flip", "bootleg", "mashup", "medley", "live", "concert", "unplugged", "acoustic", "instrumental", "karaoke", "vocals", "vocal",
    "acapella", "acappella", "backing", "stems", "stem", "cover", "demo", "reprise", "remake", "rework", "extended", "edit", "version", "mix", "dub", "vip", "session",
    "sessions", "sped", "slowed", "reverb", "nightcore", "lofi", "orchestral", "symphonic", "part", "pt", "chapter",
];

async fn get_json(http: &reqwest::Client, url: &str) -> anyhow::Result<Value> {
    let response = http.get(url).timeout(REQUEST_TIMEOUT).header("Accept", "application/json").header("User-Agent", USER_AGENT)
        .send().await.map_err(reqwest::Error::without_url)?;
    let status = response.status();
    if status == reqwest::StatusCode::NOT_FOUND {
        anyhow::bail!("not found");
    }
    anyhow::ensure!(status.is_success(), "HTTP {}", status.as_u16());
    let bytes = response.bytes().await?;
    anyhow::ensure!(!bytes.is_empty(), "the addon answered with nothing");
    Ok(serde_json::from_slice(&bytes)?)
}

async fn content_size(http: &reqwest::Client, url: &str) -> Option<u64> {
    let response = http.get(url).timeout(PROBE_TIMEOUT).header("User-Agent", USER_AGENT)
        .header("Range", "bytes=0-0").header("Accept-Encoding", "identity")
        .send().await.ok()?.error_for_status().ok()?;
    if response.status() == reqwest::StatusCode::PARTIAL_CONTENT {
        return response.headers().get(reqwest::header::CONTENT_RANGE)?.to_str().ok()?
            .rsplit_once('/')?.1.parse::<u64>().ok().filter(|size| *size > 0);
    }
    response.content_length().filter(|size| *size > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_is_normalized_like_the_addon_protocol() {
        assert_eq!(normalize_base(" https://music.example/addon/ "), "https://music.example/addon");
        assert_eq!(normalize_base("https://music.example/addon/manifest.json"), "https://music.example/addon");
        assert_eq!(normalize_base("https://music.example/addon/MANIFEST.JSON"), "https://music.example/addon");
        assert_eq!(normalize_base("https://music.example"), "https://music.example");
    }

    #[test]
    fn artwork_url_fields_used_by_the_default_addons_are_loaded() {
        for field in ["artworkURL", "albumArtworkURL", "thumbnailURL"] {
            let mut row = serde_json::json!({"id": "track-1", "title": "No Surprises"});
            row[field] = serde_json::json!("https://covers.example/no-surprises.jpg");
            assert_eq!(candidate(&row).unwrap().artwork.as_deref(), Some("https://covers.example/no-surprises.jpg"));
        }
    }

    #[test]
    fn addon_search_discards_rows_missing_any_query_term() {
        let row = |title: &str, artist: &str| Candidate {
            id: "1".into(), title: title.into(), artist: artist.into(), album: None, artwork: None,
            duration: None, quality: String::new(), format: String::new(), atmos: false, stream_url: None,
        };
        assert!(matches_search_query(&row("No Surprises", "Radiohead"), "Radiohead No Surprises"));
        assert!(matches_search_query(&row("No Surprises - Remastered", "Radiohead"), "Radiohead No Surprises"));
        assert!(!matches_search_query(&row("Creep", "Radiohead"), "Radiohead No Surprises"));
        assert!(!matches_search_query(&row("No Surprises", "Juliana Chahayed"), "Radiohead No Surprises"));
    }

    #[test]
    fn quality_labels_are_read() {
        assert_eq!(number_before("Hi-Res FLAC 24-bit 96 kHz", "khz"), Some(96.0));
        assert_eq!(number_before("Hi-Res FLAC 24-bit 96 kHz", "bit"), Some(24.0));
        assert_eq!(number_before("320 kbps", "kbps"), Some(320.0));
        assert_eq!(number_before("lossless", "kbps"), None);
    }

    #[test]
    fn a_row_matches_only_its_own_recording() {
        let target = |title: &str| Candidate {
            id: "1".into(),
            title: title.into(),
            artist: "Carly Rae Jepsen".into(),
            album: None,
            artwork: None,
            duration: Some(200),
            quality: String::new(),
            format: String::new(),
            atmos: false,
            stream_url: None,
        };
        let pick = |title: &str| rank(vec![target(title)], "Call Me Maybe", "Carly Rae Jepsen", Some(202), false).len();
        assert_eq!(pick("Call Me Maybe"), 1);
        assert_eq!(pick("Call Me Maybe (Live at Wembley)"), 0);
        assert_eq!(pick("Call Me Maybe (Official Audio)"), 1);
    }

    #[test]
    fn a_copy_without_the_artist_is_not_the_song() {
        let row = |artist: &str| Candidate {
            id: "1".into(),
            title: "Call Me Maybe".into(),
            artist: artist.into(),
            album: None,
            artwork: None,
            duration: Some(200),
            quality: String::new(),
            format: String::new(),
            atmos: false,
            stream_url: None,
        };
        let pick = |artist: &str| rank(vec![row(artist)], "Call Me Maybe", "Carly Rae Jepsen", Some(202), false).len();
        assert_eq!(pick(""), 0);
        assert_eq!(pick("Someone Else"), 0);
        assert_eq!(pick("Carly Rae Jepsen"), 1);
        assert_eq!(pick("Carly Jepsen"), 1);
    }

    #[test]
    fn the_badge_says_what_the_stream_is() {
        let info = |codec: &str, rate: Option<u32>, bits: Option<u32>| Info {
            source: "Addon".into(),
            host: "example".into(),
            codec: codec.into(),
            quality: String::new(),
            bitrate_kbps: None,
            sample_rate: rate,
            bit_depth: bits,
            channels: None,
            atmos: false,
            size: 1,
            duration_ms: 1,
        };
        assert_eq!(info("FLAC", Some(44_100), Some(16)).badge(), "Lossless");
        assert_eq!(info("FLAC", Some(96_000), Some(24)).badge(), "Hi-Res Lossless");
        assert_eq!(info("MP3", None, None).badge(), "High");
        let atmos = Info { atmos: true, ..info("EAC3", None, None) };
        assert_eq!(atmos.badge(), "Dolby Atmos");
    }

    #[test]
    fn quality_upgrades_require_a_real_improvement_without_leaving_atmos() {
        let info = |codec: &str, bitrate_kbps: Option<u32>, sample_rate: Option<u32>, bit_depth: Option<u32>, atmos: bool| Info {
            source: "test".into(), host: "example.test".into(), codec: codec.into(), quality: String::new(),
            bitrate_kbps, sample_rate, bit_depth, channels: None, atmos, size: 1, duration_ms: 1,
        };
        let youtube = info("Opus", Some(160), None, None, false);
        assert!(info("AAC", Some(256), None, None, false).is_upgrade_over(&youtube));
        assert!(!info("AAC", Some(255), None, None, false).is_upgrade_over(&youtube));
        assert!(info("FLAC", None, None, None, false).is_upgrade_over(&youtube));
        assert!(!info("AAC", Some(320), None, None, false).is_upgrade_over(&info("FLAC", None, None, None, false)));
        assert!(!info("FLAC", None, None, None, false).is_upgrade_over(&info("EAC3", None, None, None, true)));
        assert!(info("FLAC", None, Some(96_000), Some(24), false)
            .is_upgrade_over(&info("FLAC", None, Some(44_100), Some(16), false)));
        assert!(!info("FLAC", None, Some(44_100), Some(16), false)
            .is_upgrade_over(&info("FLAC", None, Some(44_100), Some(16), false)));
    }

    #[test]
    fn lossy_candidate_ranking_prefers_higher_bitrate() {
        let info = |bitrate_kbps| Info {
            source: "test".into(), host: "example.test".into(), codec: "AAC".into(), quality: String::new(),
            bitrate_kbps, sample_rate: None, bit_depth: None, channels: None, atmos: false, size: 1, duration_ms: 1,
        };
        assert!(info(Some(320)).playback_rank() > info(Some(128)).playback_rank());
    }

    #[test]
    fn atmos_rows_are_read_off_the_names_addons_use() {
        let row = |json: Value| json_is_atmos(&json);
        assert!(row(serde_json::json!({"audioMode": "DOLBY_ATMOS"})));
        assert!(row(serde_json::json!({"audioModes": ["STEREO", "DOLBY_ATMOS"]})));
        assert!(row(serde_json::json!({"quality": "E-AC-3 JOC"})));
        assert!(!row(serde_json::json!({"audioMode": "STEREO", "format": "FLAC"})));
    }
}
