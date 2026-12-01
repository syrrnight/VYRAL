mod relay;

use std::sync::{Arc, Mutex, atomic::Ordering};
use std::time::{Duration, Instant};
use oxicast::{CastApp, CastClient, CastEvent, DeviceInfo, IdleReason, Image, MediaInfo, MediaMetadata, MediaStatus, PlayerState};
use tokio::sync::{mpsc, oneshot};
use crate::{audio::{AudioCmd, AudioStatus}, model::Track, stream::{Format, Shared}};

#[derive(Clone, Debug)]
pub struct Clock {
    pub generation: u64,
    pub at: Duration,
    pub duration: Option<Duration>,
    pub playing: bool,
    pub buffering: bool,
    sampled: Instant,
    seeked_at: Option<Instant>,
}

impl Clock {
    fn seek(&mut self, at: Duration) {
        self.at = self.duration.map_or(at, |duration| at.min(duration));
        self.sampled = Instant::now();
        self.seeked_at = Some(self.sampled);
    }
    pub fn position(&self) -> Duration {
        let at = self.at + if self.playing { self.sampled.elapsed().min(Duration::from_secs(3)) } else { Duration::ZERO };
        self.duration.map_or(at, |duration| at.min(duration))
    }
}

#[derive(Clone, Default)]
pub struct State {
    pub devices: Vec<DeviceInfo>,
    pub scanning: bool,
    pub connecting: bool,
    pub connected: Option<DeviceInfo>,
    pub volume: f32,
    pub error: Option<String>,
    scanned: Option<Instant>,
}

pub enum Event {
    Connected { at: Option<Duration>, playing: Option<bool> },
    Disconnected { at: Duration, playing: bool, resume: bool, error: Option<String> },
    Finished(u64),
    Error(String),
}

enum Command {
    Connect(DeviceInfo, Duration, bool),
    Load { track: Track, shared: Arc<Shared>, at: Duration, generation: u64, reply: oneshot::Sender<anyhow::Result<()>> },
    Play, Pause, Seek(Duration), Volume(f32), Stop, InitialPlay(bool), Disconnect(bool), Shutdown(crossbeam_channel::Sender<()>),
}

#[derive(Clone)]
pub struct Handle {
    state: Arc<Mutex<State>>,
    tx: mpsc::UnboundedSender<Command>,
    events: Arc<Mutex<crossbeam_channel::Receiver<Event>>>,
    runtime: tokio::runtime::Handle,
    wake: Arc<dyn Fn() + Send + Sync>,
    status: Arc<AudioStatus>,
}

impl Handle {
    pub fn new(runtime: tokio::runtime::Handle, status: Arc<AudioStatus>, local: crossbeam_channel::Sender<AudioCmd>, http: reqwest::Client, wake: Arc<dyn Fn() + Send + Sync>) -> Self {
        let (tx, rx) = mpsc::unbounded_channel();
        let (events, receiver) = crossbeam_channel::unbounded();
        let state = Arc::new(Mutex::new(State::default()));
        runtime.spawn(run(rx, state.clone(), status.clone(), local, http, events, wake.clone()));
        Self { state, tx, events: Arc::new(Mutex::new(receiver)), runtime, wake, status }
    }
    pub fn state(&self) -> State { self.state.lock().unwrap().clone() }
    pub fn active(&self) -> bool { self.state.lock().unwrap().connected.is_some() }
    pub fn events(&self) -> Vec<Event> { self.events.lock().unwrap().try_iter().collect() }
    pub fn discover(&self, force: bool) {
        {
            let mut state = self.state.lock().unwrap();
            if state.scanning || (!force && state.scanned.is_some_and(|at| at.elapsed() < Duration::from_secs(30))) { return; }
            state.scanning = true;
            state.error = None;
        }
        let (state, wake) = (self.state.clone(), self.wake.clone());
        self.runtime.spawn(async move {
            let result = oxicast::discovery::discover(Duration::from_secs(10));
            match result {
                Ok(mut found) => {
                    let mut devices = Vec::new();
                    while let Some(device) = found.recv().await {
                        devices.push(device);
                        state.lock().unwrap().devices = devices.clone();
                        wake();
                    }
                    state.lock().unwrap().devices = devices;
                }
                Err(error) => state.lock().unwrap().error = Some(format!("Cast discovery failed: {error}")),
            }
            let mut state = state.lock().unwrap();
            state.scanning = false;
            state.scanned = Some(Instant::now());
            drop(state);
            wake();
        });
    }
    pub fn connect(&self, device: DeviceInfo, at: Duration, playing: bool) {
        let mut state = self.state.lock().unwrap();
        if state.connecting { return; }
        state.connecting = true;
        state.error = None;
        let _ = self.tx.send(Command::Connect(device, at, playing));
    }
    pub async fn load(&self, track: Track, shared: Arc<Shared>, at: Duration, generation: u64) -> anyhow::Result<()> {
        let (reply, done) = oneshot::channel();
        self.tx.send(Command::Load { track, shared, at, generation, reply }).map_err(|_| anyhow::anyhow!("Cast session closed"))?;
        done.await?
    }
    pub fn initial_play(&self, playing: bool) { let _ = self.tx.send(Command::InitialPlay(playing)); }
    pub fn play(&self) { if self.status.remote.lock().unwrap().is_some() { let _ = self.tx.send(Command::Play); } }
    pub fn pause(&self) { if self.status.remote.lock().unwrap().is_some() { let _ = self.tx.send(Command::Pause); } }
    pub fn seek(&self, at: Duration) {
        if let Some(clock) = self.status.remote.lock().unwrap().as_mut() { clock.seek(at); }
        let _ = self.tx.send(Command::Seek(at));
    }
    pub fn volume(&self, volume: f32) { let _ = self.tx.send(Command::Volume(volume.clamp(0.0, 1.0))); }
    pub fn stop(&self) { if self.status.remote.lock().unwrap().is_some() { let _ = self.tx.send(Command::Stop); } }
    pub fn disconnect(&self, resume: bool) { let _ = self.tx.send(Command::Disconnect(resume)); }
    pub fn shutdown(&self) {
        let (done, stopped) = crossbeam_channel::bounded(1);
        if self.tx.send(Command::Shutdown(done)).is_ok() { let _ = stopped.recv_timeout(Duration::from_secs(2)); }
    }
}

async fn run(mut commands: mpsc::UnboundedReceiver<Command>, state: Arc<Mutex<State>>, audio: Arc<AudioStatus>, local: crossbeam_channel::Sender<AudioCmd>, http: reqwest::Client, events: crossbeam_channel::Sender<Event>, wake: Arc<dyn Fn() + Send + Sync>) {
    let mut client: Option<CastClient> = None;
    let mut server: Option<relay::Server> = None;
    let mut generation = 0;
    let mut media_session = None;
    let mut initial_play = None;
    let mut finished = false;
    let mut timer = tokio::time::interval(Duration::from_secs(1));
    loop {
        let event = async { match &client { Some(client) => client.next_event().await, None => std::future::pending().await } };
        let mut disconnect = None;
        tokio::select! {
            command = commands.recv() => {
                let Some(command) = command else { break; };
                match command {
                    Command::Shutdown(done) => {
                        if let Some(cast) = client.take() { let _ = tokio::time::timeout(Duration::from_secs(1), cast.stop_and_close()).await; }
                        drop(server.take());
                        let _ = done.send(());
                        break;
                    }
                    Command::Connect(device, at, playing) => {
                        let was_casting = client.is_some();
                        let connected_generation = audio.wanted_gen.load(Ordering::Relaxed);
                        state.lock().unwrap().connected = None;
                        if let Some(old) = client.take() { let _ = old.stop_and_close().await; }
                        audio.remote.lock().unwrap().take();
                        server = None;
                        let result = async {
                            let cast = CastClient::builder(device.ip.to_string(), device.port)
                                .connect_timeout(Duration::from_secs(8)).request_timeout(Duration::from_secs(10)).auto_reconnect(false).connect().await?;
                            cast.launch_app(&CastApp::DefaultMediaReceiver).await?;
                            anyhow::Ok(cast)
                        }.await;
                        let mut state = state.lock().unwrap();
                        state.connecting = false;
                        match result {
                            Ok(cast) => {
                                client = Some(cast);
                                state.connected = Some(device);
                                initial_play = Some(playing);
                                media_session = None;
                                let unchanged = was_casting && audio.wanted_gen.load(Ordering::Relaxed) == connected_generation;
                                let _ = events.send(Event::Connected { at: unchanged.then_some(at), playing: unchanged.then_some(playing) });
                            }
                            Err(error) => {
                                state.connected = None;
                                state.error = Some(format!("Could not connect to Chromecast: {error}"));
                                if was_casting {
                                    audio.remote.lock().unwrap().take();
                                    let _ = events.send(Event::Disconnected { at, playing, resume: false, error: state.error.clone() });
                                } else { let _ = events.send(Event::Error(state.error.clone().unwrap())); }
                            }
                        }
                    }
                    Command::Load { track, shared, at, generation: wanted, reply } => {
                        let result = async {
                            let cast = client.as_ref().ok_or_else(|| anyhow::anyhow!("Cast disconnected"))?;
                            anyhow::ensure!(audio.wanted_gen.load(Ordering::Relaxed) == wanted, "Playback changed");
                            let device = state.lock().unwrap().connected.clone().ok_or_else(|| anyhow::anyhow!("Cast disconnected"))?;
                            let artwork = artwork(&http, &track).await;
                            let has_art = artwork.is_some();
                            let relay = relay::Server::start(shared.clone(), content_type(&shared.format)?.to_owned(), artwork, device.ip)?;
                            let media = media_info(&track, &shared, &relay.base, has_art);
                            let status = cast.load_media(&media, initial_play.take().unwrap_or(true), at.as_secs_f64(), None).await?;
                            anyhow::ensure!(audio.wanted_gen.load(Ordering::Relaxed) == wanted, "Playback changed");
                            server = Some(relay);
                            generation = wanted;
                            audio.duration_ms.store(shared.duration_ms, Ordering::Relaxed);
                            media_session = Some(status.media_session_id);
                            finished = false;
                            let _ = local.send(AudioCmd::Pause);
                            update_clock(&audio, &status, generation);
                            anyhow::Ok(())
                        }.await;
                        if let Err(error) = &result && audio.wanted_gen.load(Ordering::Relaxed) == wanted {
                            let _ = events.send(Event::Error(format!("Chromecast could not play this track: {error}")));
                        }
                        let _ = reply.send(result);
                    }
                    Command::Disconnect(resume) => disconnect = Some((resume, None)),
                    Command::InitialPlay(playing) => initial_play = Some(playing),
                    command => if let Some(cast) = &client {
                        let result = match command {
                            Command::Play => cast.play().await.map(Some),
                            Command::Pause => cast.pause().await.map(Some),
                            Command::Seek(at) => cast.seek(at.as_secs_f64()).await.map(Some),
                            Command::Volume(level) => cast.set_volume(level).await.map(|volume| { state.lock().unwrap().volume = volume.level; None }),
                            Command::Stop => {
                                drop(server.take());
                                media_session = None;
                                let result = cast.stop_media().await;
                                audio.remote.lock().unwrap().take();
                                result.map(|_| None)
                            },
                            _ => unreachable!(),
                        };
                        match result {
                            Ok(Some(status)) => update_clock(&audio, &status, generation),
                            Ok(None) => {},
                            Err(error) => { let _ = events.send(Event::Error(format!("Cast control failed: {error}"))); }
                        }
                    }
                }
            }
            event = event => match event {
                Some(CastEvent::MediaStatusChanged(status)) if media_session == Some(status.media_session_id) => {
                    update_clock(&audio, &status, generation);
                    if status.idle_reason == Some(IdleReason::Finished) && !finished {
                        finished = true;
                        let _ = events.send(Event::Finished(generation));
                    }
                }
                Some(CastEvent::ReceiverStatusChanged(status)) => state.lock().unwrap().volume = status.volume.level,
                Some(CastEvent::MediaSessionEnded { media_session_id, idle_reason: IdleReason::Finished })
                    if media_session == Some(media_session_id) && !finished => {
                        finished = true;
                        let _ = events.send(Event::Finished(generation));
                    }
                Some(CastEvent::LoadFailed { .. }) => disconnect = Some((false, Some("Chromecast could not open the stream".to_owned()))),
                Some(CastEvent::Disconnected(reason)) => disconnect = Some((false, reason.or(Some("Chromecast disconnected".to_owned())))),
                None => disconnect = Some((false, Some("Chromecast disconnected".to_owned()))),
                _ => {},
            },
            _ = timer.tick(), if client.is_some() => {
                if let Some(cast) = &client {
                    match cast.media_status().await {
                        Ok(Some(status)) if media_session == Some(status.media_session_id) => update_clock(&audio, &status, generation),
                        Err(error) if !cast.is_connected() => disconnect = Some((false, Some(format!("Chromecast disconnected: {error}")))),
                        _ => {},
                    }
                }
            }
        }
        if let Some((resume, error)) = disconnect {
            let clock = audio.remote.lock().unwrap().take();
            let at = clock.as_ref().map_or_else(|| audio.position_smooth(), Clock::position);
            let playing = clock.is_some_and(|clock| clock.playing);
            if let Some(cast) = client.take() { let _ = cast.stop_and_close().await; }
            server = None;
            let mut state = state.lock().unwrap();
            state.connected = None;
            state.connecting = false;
            media_session = None;
            let _ = events.send(Event::Disconnected { at, playing, resume, error });
        }
        wake();
    }
    if let Some(client) = client { let _ = client.stop_and_close().await; }
}

fn update_clock(audio: &AudioStatus, status: &MediaStatus, generation: u64) {
    let mut clock = audio.remote.lock().unwrap();
    let mut at = Duration::try_from_secs_f64(status.current_time).unwrap_or_default();
    let pending = clock.as_ref().filter(|old| old.generation == generation)
        .filter(|old| old.seeked_at.is_some_and(|seek| seek.elapsed() < Duration::from_millis(1500)));
    let seeked_at = pending.and_then(|old| old.seeked_at);
    if let Some(old) = pending && old.position().abs_diff(at) > Duration::from_secs(3) { at = old.position(); }
    *clock = Some(Clock {
        generation, at,
        duration: status.duration.filter(|d| *d > 0.0).and_then(|d| Duration::try_from_secs_f64(d).ok())
            .or_else(|| { let ms = audio.duration_ms.load(Ordering::Relaxed); (ms > 0).then_some(Duration::from_millis(ms)) }),
        playing: status.player_state == PlayerState::Playing, buffering: status.player_state == PlayerState::Buffering,
        sampled: Instant::now(), seeked_at,
    });
}

fn content_type(format: &Format) -> anyhow::Result<&str> {
    Ok(match format {
        Format::Aac => "audio/mp4", Format::Opus => "audio/webm",
        Format::File { mime: Some(mime), .. } => {
            anyhow::ensure!(mime.contains('/') && !mime.contains(['\r', '\n']), "Invalid audio content type");
            mime
        },
        Format::File { hint, .. } => match *hint { "flac" => "audio/flac", "mp3" => "audio/mpeg", "wav" => "audio/wav", "ogg" | "opus" => "audio/ogg", _ => "audio/mp4" },
        Format::Pcm { .. } => anyhow::bail!("This raw audio format cannot be cast. Choose a YouTube version."),
    })
}

fn media_info(track: &Track, shared: &Shared, base: &str, artwork: bool) -> MediaInfo {
    MediaInfo::new(format!("{base}/media"), content_type(&shared.format).unwrap_or("audio/mp4"))
        .maybe_duration((shared.duration_ms > 0).then_some(shared.duration_ms as f64 / 1000.0))
        .metadata(MediaMetadata::MusicTrack {
            title: Some(track.title.clone()), artist: Some(track.artist_line()), album_name: track.album.as_ref().map(|a| a.name.clone()),
            composer: None, track_number: track.track_nr.map(u32::from), disc_number: None,
            images: if artwork { vec![Image { url: format!("{base}/artwork"), width: None, height: None }] } else { Vec::new() },
        })
}

async fn artwork(http: &reqwest::Client, track: &Track) -> Option<(Vec<u8>, String)> {
    let url = crate::backend::art_url(track).or_else(|| {
        (track.id.len() == 11 && track.id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-'))
            .then(|| format!("https://i.ytimg.com/vi/{}/hqdefault.jpg", track.id))
    })?;
    let url = reqwest::Url::parse(&url).ok()?;
    if !matches!(url.scheme(), "http" | "https") { return None; }
    let mut response = http.get(url).timeout(Duration::from_secs(3)).send().await.ok()?.error_for_status().ok()?;
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.ok()? {
        if bytes.len() + chunk.len() > 4 * 1024 * 1024 { return None; }
        bytes.extend_from_slice(&chunk);
    }
    let mime = image::guess_format(&bytes).ok()?.to_mime_type().to_owned();
    Some((bytes, mime))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Link;

    #[test]
    fn cast_clock_replaces_the_paused_local_clock_and_ignores_old_tracks() {
        let audio = AudioStatus::default();
        audio.wanted_gen.store(5, Ordering::Relaxed);
        audio.position_ms.store(0, Ordering::Relaxed);
        *audio.remote.lock().unwrap() = Some(Clock { generation: 5, at: Duration::from_secs(42), duration: Some(Duration::from_secs(180)), playing: true, buffering: false, sampled: Instant::now() - Duration::from_secs(1), seeked_at: None });
        assert!(audio.is_playing());
        assert!(audio.position() >= Duration::from_secs(43));
        assert_eq!(audio.duration(), Some(Duration::from_secs(180)));
        audio.remote.lock().unwrap().as_mut().unwrap().playing = false;
        assert_eq!(audio.position_smooth(), Duration::from_secs(42));
        assert!(!audio.is_playing());
        audio.wanted_gen.store(6, Ordering::Relaxed);
        assert_eq!(audio.position(), Duration::ZERO);
        assert!(audio.remote_clock().is_none());
    }

    #[test]
    fn cast_metadata_includes_album_art_and_actual_stream_duration() {
        let shared = Shared::from_bytes(vec![1,2,3], 240_000, None);
        let track = Track { id: "video".into(), title: "Song".into(), artists: vec![Link { id: None, name: "Artist".into() }], album: Some(Link { id: None, name: "Album".into() }), duration: Some(180), thumbs: vec![], track_nr: Some(3), plays: None, music_video: false, youtube_video: false };
        let media = media_info(&track, &shared, "http://192.168.1.2:1234", true);
        assert_eq!(media.duration, Some(240.0));
        let Some(MediaMetadata::MusicTrack { title, artist, album_name, images, .. }) = media.metadata else { panic!("Missing music metadata"); };
        assert_eq!(title.as_deref(), Some("Song"));
        assert_eq!(artist.as_deref(), Some("Artist"));
        assert_eq!(album_name.as_deref(), Some("Album"));
        assert_eq!(images[0].url, "http://192.168.1.2:1234/artwork");
        assert!(content_type(&Format::Pcm { rate: 48_000, channels: 2 }).is_err());
        assert!(content_type(&Format::File { hint: "mp3", mime: Some("audio/mp3\r\nInjected: value".into()) }).is_err());
    }

    #[test]
    fn a_stale_receiver_frame_does_not_undo_a_seek() {
        let audio = AudioStatus::default();
        audio.wanted_gen.store(7, Ordering::Relaxed);
        let mut status = MediaStatus { media_session_id: 1, player_state: PlayerState::Paused, idle_reason: None,
            current_time: 42.0, duration: Some(180.0), volume: oxicast::Volume { level: 0.5, muted: false }, media: None };
        update_clock(&audio, &status, 7);
        audio.remote.lock().unwrap().as_mut().unwrap().seek(Duration::from_secs(100));
        update_clock(&audio, &status, 7);
        assert_eq!(audio.position(), Duration::from_secs(100));
        status.current_time = 100.0;
        update_clock(&audio, &status, 7);
        status.current_time = 42.0;
        update_clock(&audio, &status, 7);
        assert_eq!(audio.position(), Duration::from_secs(100));
        audio.remote.lock().unwrap().as_mut().unwrap().seeked_at = Some(Instant::now() - Duration::from_secs(2));
        update_clock(&audio, &status, 7);
        assert_eq!(audio.position(), Duration::from_secs(42));
    }
}
