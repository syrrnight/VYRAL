mod account;
mod actions;
mod cast;
mod collections;
mod dev;
mod dialogs;
mod glyphs;
mod home_picks;
mod integrations;
mod jam;
mod karaoke;
mod lists;
mod live_canvas;
mod local_library;
mod local_playlists;
mod lyric_prefs;
mod mini;
mod notes;
mod nowplaying;
mod onboarding;
mod pages;
mod playback;
mod player_output;
mod queue;
mod radio;
mod replay;
mod replay_share;
mod responses;
mod shell;
mod shelves;
mod titlebar;
pub use titlebar::{custom as custom_titlebar, set_hwnd as set_titlebar_hwnd};
mod transfer;
mod widgets;

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use crossbeam_channel::Receiver;
use egui::{Color32, Ui};
use souvlaki::MediaControlEvent;

use crate::audio::{AudioEvent, AudioHandle};
use crate::backend::{ArtistPage, Backend, Explore, Library, Req, Resp, SearchResults};
use crate::lyrics::LyricsSet;
use crate::media::Media;
use crate::model::{Card, Chip, Shelf, Target, Track};
use crate::shader::Background;
use crate::theme;
use dev::{dev_pace, dev_screenshot, dev_var};
use dialogs::text_field;
use lists::{LIKED_MUSIC, Lists};
use queue::Queue;
pub use queue::Repeat;

#[derive(Clone, PartialEq, Hash, Debug)]
pub enum Page {
    Home,
    New,
    Library(LibTab),
    Search(String),
    Mood {
        browse_id: String,
        params: Option<String>,
        title: String,
    },
    Radio,
    Downloads,
    Album(String),
    Playlist(String),
    Artist(String),
    Settings,
    Setting(SettingsPane),
    Transfer,
    Jam,
    Replay,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum SettingsPane {
    Account,
    Playback,
    Equalizer,
    Downloads,
    Lyrics,
    Artists,
    Appearance,
    Window,
    Network,
    Shortcuts,
    Miscellaneous,
}

#[derive(Clone, Copy, PartialEq, Hash, Debug)]
pub enum LibTab {
    Overview,
    OnDevice,
    LocalMusic,
    Playlists,
    Songs,
    Albums,
    Artists,
    History,
    Uploads,
}

#[derive(Clone, Copy, PartialEq)]
pub enum NpTab {
    Lyrics,
    UpNext,
    Art,
}

pub enum Action {
    Play(Vec<Track>, usize),
    PlayCollection(Target, bool),
    Open(Target),
    PlayNext(Track),
    Enqueue(Track),
    Radio(Track),
    HomeStation(crate::top_picks::Destination),
    Go(Page),
    QueueJump(usize),
    QueueRemove(usize),
    ViewQueue,
    Seek(f32),
    Like(Track, bool),
    LikeMany(Vec<Track>, bool),
    Dislike(Track),
    FollowArtist {
        browse_id: String,
        channel_id: String,
        card: Card,
        followed: bool,
    },
    Share(Target),
    AddToPlaylist(Vec<Track>),
    RemoveFromPlaylist(Vec<usize>),
    Download(Track),
    DownloadAll(String, Vec<Target>),
    NewPlaylist(Vec<Track>),
    EditPlaylist,
    EditLocalTrack {
        playlist_id: String,
        index: usize,
        track: Track,
    },
    Collaborate,
    DeletePlaylist,
    SaveCollection(String, bool),
    OpenNowPlaying(bool),
    Mini(bool),
    TogglePlay,
    RevertQuality,
    UpgradeQuality,
    TransferPick(Track),
}

enum Dialog {
    PickPlaylist(Vec<Track>),
    NewPlaylist {
        title: String,
        tracks: Vec<Track>,
    },
    EditPlaylist {
        id: String,
        title: String,
        description: String,
        privacy: Option<String>,
    },
    EditLocalTrack {
        playlist_id: String,
        index: usize,
        track: Track,
        title: String,
        artwork_path: Option<String>,
    },
    ConfirmDelete {
        id: String,
        title: String,
    },
    Collaborate {
        id: String,
        info: Option<crate::ytm::Collaboration>,
        busy: bool,
        confirm_off: bool,
    },
}

#[derive(Default)]
pub struct Selection {
    pub page: Option<Page>,
    pub rows: std::collections::BTreeSet<usize>,
    pub anchor: Option<usize>,
    pub active: bool,
}

impl Selection {
    pub fn on(&self, page: &Page) -> bool {
        self.page.as_ref() == Some(page) && (self.active || !self.rows.is_empty())
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn start(&mut self, page: &Page) {
        *self = Self {
            page: Some(page.clone()),
            active: true,
            ..Self::default()
        };
    }

    pub fn pick(&mut self, page: &Page, i: usize, range: bool) {
        if self.page.as_ref() != Some(page) {
            *self = Self {
                page: Some(page.clone()),
                ..Self::default()
            };
        }
        match self.anchor.filter(|_| range) {
            Some(a) => self.rows.extend(a.min(i)..=a.max(i)),
            None => {
                if !self.rows.remove(&i) {
                    self.rows.insert(i);
                }
                self.anchor = Some(i);
            }
        }
    }
}

pub struct HomeState {
    pub chips: Vec<Chip>,
    pub shelves: Vec<Shelf>,
    pub continuation: Option<String>,
    pub loading_more: Option<f64>,
    pub picks_loading: bool,
    pub picks_expanded: bool,
}

pub struct Channels {
    pub resp_rx: Receiver<Resp>,
    pub audio_rx: Receiver<AudioEvent>,
    pub media_rx: Receiver<MediaControlEvent>,
}

type ProxyTest = Option<Option<(bool, String)>>;

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct RecentSearch {
    pub query: String,
    #[serde(default)]
    pub target: Option<Target>,
    pub title: String,
    pub subtitle: String,
    pub thumb: Option<String>,
    pub round: bool,
}

pub struct MotionView {
    motion: std::sync::Arc<crate::motion::Motion>,
    tex: Option<egui::TextureHandle>,
    seen: u64,
    width: u32,
    used: std::time::Instant,
}

impl MotionView {
    fn new(motion: std::sync::Arc<crate::motion::Motion>, width: u32) -> Self {
        Self {
            motion,
            tex: None,
            seen: 0,
            width,
            used: std::time::Instant::now(),
        }
    }

    fn texture(&mut self, ctx: &egui::Context) -> Option<&egui::TextureHandle> {
        self.used = std::time::Instant::now();
        if let Some((version, frame)) = self.motion.latest()
            && version != self.seen
        {
            self.seen = version;
            let image = egui::ColorImage::from_rgba_unmultiplied([frame.w, frame.h], &frame.rgba);
            match &mut self.tex {
                Some(tex) => tex.set(image, egui::TextureOptions::LINEAR),
                None => {
                    self.tex =
                        Some(ctx.load_texture("apple-motion", image, egui::TextureOptions::LINEAR))
                }
            }
        }
        self.tex.as_ref()
    }
}

pub enum VideoState {
    Saved(crate::motion::Clip),
    Playing {
        view: MotionView,
        duration: Option<Duration>,
    },
    Failed,
}

const VIDEO_START_HEIGHT: u32 = 360;

impl VideoState {
    fn prepare(&mut self, ctx: &egui::Context, clock: &std::sync::Arc<crate::audio::AudioStatus>) {
        if let Self::Saved(clip) = self {
            let video = crate::motion::video(ctx, clip.path.clone(), clock.clone());
            *self = Self::Playing { view: MotionView::new(video, 0), duration: clip.duration };
        }
    }
}

impl Drop for MotionView {
    fn drop(&mut self) {
        self.motion.stop();
    }
}

pub struct App {
    backend: Backend,
    audio: AudioHandle,
    ch: Channels,
    media: Option<Media>,
    discord: Option<crate::discord::Discord>,
    discord_enabled: bool,
    discord_sent: Option<crate::discord::Presence>,
    lastfm_user: Option<String>,
    lastfm_busy: Arc<AtomicBool>,
    lastfm_result: Arc<std::sync::Mutex<Option<Result<String, String>>>>,
    scrobble: Option<(u64, bool)>,
    resume_at: Option<Duration>,
    resume_from: Option<String>,
    resume_song_version: bool,
    resume_counts: bool,
    listened_at: u64,
    queue_checked: Option<f64>,
    was_focused: bool,
    queue_source: Option<Target>,
    play_pending: Option<(Target, bool)>,
    bg: Option<Background>,

    page: Page,
    onboarding_open: bool,
    onboarding_complete: bool,
    onboarding_step: usize,
    onboarding_pane: SettingsPane,
    back: Vec<Page>,
    forward: Vec<Page>,
    page_changed: f64,
    loading: bool,
    load_failed: bool,
    search_text: String,
    search_synced: String,
    library_search: String,
    library_sort: pages::LibrarySort,
    local_music: Option<Vec<Track>>,
    local_music_folder: Option<std::path::PathBuf>,
    downloaded_library_cards: Vec<Card>,
    settings_search: String,
    recent_searches: Vec<RecentSearch>,
    search_pending: bool,
    suggestions: (String, Vec<crate::ytm::Suggestion>),
    suggest_cache: VecDeque<(String, Vec<crate::ytm::Suggestion>)>,
    suggest_sel: Option<usize>,
    suggest_round: u64,
    forgets_pending: u32,
    suggest_due: Option<f64>,

    home: Option<HomeState>,
    shelf_loads: shelves::State,
    home_loading: bool,
    home_picks: Vec<crate::top_picks::Pick>,
    home_picks_more_pending: bool,
    home_picks_more_failed: bool,
    home_picks_seeds: HashSet<String>,
    replay_art: HashMap<String, Option<crate::art::Art>>,
    home_picks_built: Option<std::time::Instant>,
    home_station_pending: Option<(crate::top_picks::Destination, u64)>,
    explore: Option<Explore>,
    search: Option<SearchResults>,
    search_addons_only: bool,
    addon_search_asked: Option<String>,
    addon_search_results: Option<(String, Result<Vec<Track>, String>)>,
    lists: Lists,
    artist: Option<ArtistPage>,
    library: Option<Library>,
    library_requested: std::time::Instant,
    history: Option<Vec<Track>>,
    pub(super) mixes: Option<Result<Vec<Card>, String>>,
    pub(super) mixes_asked: bool,
    uploads: Option<Vec<Track>>,
    picked_uploads: Arc<std::sync::Mutex<Option<Vec<std::path::PathBuf>>>>,
    liked: HashSet<String>,
    local_only: bool,
    offline_only: bool,
    pub(super) hide_ai_music: bool,
    download_listened_songs: bool,
    listened_downloads: HashSet<String>,
    local_library: local_library::LocalLibrary,
    local_sync_inflight: Option<crate::model::PendingLibraryChange>,
    playlist_sync_inflight: Option<(String, u64)>,
    local_sync_retry_at: f64,
    replay_stats: replay::ReplayStats,
    replay_period: replay::ReplayPeriod,
    replay_story: Option<replay::ReplayStoryPage>,
    unliking: HashMap<String, Track>,
    selection: Selection,
    account_name: Option<String>,
    account_avatar: Option<String>,
    channels: Option<crate::backend::Channels>,
    channels_asked: Option<f64>,
    switching_to: Option<String>,
    sidebar_cache: Option<Vec<Card>>,

    queue: Queue,
    generation: u64,
    buffering: bool,
    skip_streak: u32,
    recoveries: u32,
    autoplay: bool,
    normalize: bool,
    spatial: bool,
    eq: crate::eq::Prefs,
    log_volume: bool,
    high_quality: bool,
    play_songs: bool,
    playing_as: Option<PlayingAs>,
    output_device: Option<(String, String)>,
    output_devices: Vec<crate::audio::OutputDevice>,
    show_listen_together: bool,
    show_player_volume: bool,
    radio_pending: Option<String>,
    radio_search: radio::Search,
    seek_drag: Option<f32>,

    art_key: Option<String>,
    art_changed: f64,
    apple_artists: std::collections::HashMap<String, Option<crate::apple::Artwork>>,
    apple_covers: std::collections::HashMap<String, Option<crate::canvas::Artwork>>,
    song_covers: std::collections::HashMap<String, Option<Track>>,
    video: Option<(String, Option<VideoState>)>,
    video_upgrade: Option<VideoState>,
    next_as: Option<Track>,
    video_of: Option<(String, Option<Track>)>,
    video_wanted: bool,
    pub video_height: u32,
    show_music_videos: bool,
    pub load_both: bool,
    apple_missed: std::collections::HashMap<String, std::time::Instant>,
    apple_motion: std::collections::HashMap<String, MotionView>,
    apple_waiting: std::collections::HashSet<String>,
    signature_api: String,
    signature_tex: std::collections::HashMap<String, egui::TextureHandle>,
    signature_images: std::collections::HashMap<String, (usize, usize, Vec<u8>)>,
    signature_missed: std::collections::HashMap<String, std::time::Instant>,
    signature_waiting: std::collections::HashSet<String>,
    hires_sources: Vec<String>,
    youtube_music_enabled: bool,
    download_quality: crate::backend::DownloadQuality,
    hires_adding: bool,
    hires_draft: String,
    hires_focus: bool,
    prefer_atmos: bool,
    audio_info: Option<(u64, crate::hires::Info)>,
    accent: Color32,
    theme_id: String,
    chrome_applied: Option<String>,
    appearance: theme::Appearance,
    anim_bg: bool,
    anim_canvas: bool,
    live_canvas: bool,
    canvas_auto_hide: bool,
    spotify_canvas: bool,
    prefer_spotify_canvas: bool,
    lastfm_now_playing: bool,
    lastfm_primary_only: bool,
    pub(super) reduce_motion: bool,
    pub(super) hide_quick_picks: bool,
    pub(super) hide_top_picks: bool,
    pub(super) hide_home_moods: bool,
    pub(super) drag_shelves: bool,
    pub(super) hide_home_videos: bool,
    reactive_bg: bool,
    sponsorblock: bool,
    crossfade: bool,
    automix: bool,
    crossfade_secs: u32,
    handoff: bool,
    pending_mix: Option<MixFrom>,
    mix_from: Option<MixFrom>,
    segments: Option<(String, Vec<crate::sponsorblock::Segment>)>,
    segment_skipped: f64,
    bg_time: f64,
    last_frame: f64,
    search_rect: Option<egui::Rect>,
    search_focused: bool,
    search_refocus: bool,
    forget_held: bool,
    forgetting: Option<(String, f64)>,
    wheel_pending: egui::Vec2,
    wheel_mods: egui::Modifiers,

    np_open: bool,
    np_tab: NpTab,
    queue_open: bool,
    lyrics_open: bool,
    fullscreen: bool,
    mini: mini::Mini,
    lyrics: Option<(String, LyricsSet)>,
    lyrics_extras: Option<(String, String, String, crate::translate::Extras)>,
    extras_asked: Option<(String, String, String)>,
    show_roman: bool,
    show_trans: bool,
    lyric_prefs: lyric_prefs::Prefs,
    lyric_view: karaoke::View,
    lyric_clock: lyric_prefs::Clock,
    record_angle: f64,

    logged_in: bool,
    transfer: Arc<crate::transfer::Transfer>,
    xfer: transfer::Setup,
    jam: jam::Session,
    jam_server: String,
    signing_in: Arc<AtomicBool>,
    toast: Option<(String, f64)>,

    updater: Option<crate::update::Updater>,
    update_checked: Option<f64>,
    update_announced: bool,
    pub(super) nightly_updates: bool,
    listening_presence: crate::live_listening::ListeningPresence,
    notes_dialog: Option<notes::NotesDialog>,
    whats_new: Option<String>,
    restart_for_update: bool,
    proxy_saved: crate::proxy::Setting,
    proxy_mode: crate::proxy::Setting,
    proxy_url: String,
    proxy_error: Option<String>,
    proxy_test: Arc<std::sync::Mutex<ProxyTest>>,
    restart_app: bool,
    media_cover: Arc<std::sync::Mutex<Option<(String, String)>>>,

    close_to_tray: bool,
    pub(super) youtube_search: bool,
    pub(super) search_youtube: bool,
    pub(super) youtube_results: Option<(String, Result<Vec<crate::model::Track>, String>)>,
    pub(super) youtube_asked: String,
    pub(super) hide_radio: bool,
    pub(super) hide_podcasts: bool,
    pub(super) podcasts_intro_shown: bool,
    pub(super) moods: Option<Vec<crate::model::MoodSection>>,
    moods_asked: bool,
    pub(super) mood: Option<crate::model::MoodPage>,
    pub(super) wgpu_renderer: bool,
    app_icon: &'static str,
    tray: Option<crate::tray::Tray>,
    #[cfg_attr(not(windows), allow(dead_code))]
    tray_registered_at: Option<std::time::Instant>,
    show_asserts: u8,
    started_at: std::time::Instant,
    exiting: bool,
    window_hidden: bool,
    good_window: Option<String>,
    sidebar_collapsed: bool,
    playlist_order: Vec<String>,
    hidden_playlists: HashSet<String>,
    coll_search: Option<(String, String)>,
    actions: Vec<Action>,
    dialog: Option<Dialog>,
    share_pending: Option<String>,
    smoke: Option<String>,
}

pub(super) const CROSSFADE_MAX: u32 = 12;

pub(super) struct MixFrom {
    pub(super) track: Track,
    pub(super) total: f32,
    pub(super) mix: f32,
    pub(super) started: bool,
    pub(super) released: bool,
}

impl App {
    pub fn new(
        backend: Backend,
        audio: AudioHandle,
        ch: Channels,
        media: Option<Media>,
        bg: Option<Background>,
        no_tray: bool,
        storage: Option<&dyn eframe::Storage>,
    ) -> Self {
        let get = |k: &str| storage.and_then(|s| s.get_string(k));
        let offline_only = get("offline_only_mode").is_some_and(|v| v == "1");
        let hide_ai_music = get("hide_ai_music").is_none_or(|v| v == "1");
        let download_listened_songs = get("download_listened_songs").is_some_and(|v| v == "1");
        backend.set_offline_only(offline_only);
        crate::ytm::set_hide_ai_music(hide_ai_music);
        titlebar::set_mac(get("window_buttons").is_some_and(|v| v == "mac"));
        theme::set_reduce_motion(get("reduce_motion").is_some_and(|v| v == "1"));
        theme::set_font_choice(
            &dev_var("AVEU_FONT")
                .map(str::to_owned)
                .or_else(|| get("font"))
                .unwrap_or_default(),
        );
        let discord_enabled = get("discord_enabled").is_none_or(|v| v == "1");
        let app_icon = crate::appicon::load(backend.data_dir());
        let wgpu_renderer =
            crate::renderer::load(backend.data_dir()) == crate::renderer::Renderer::Wgpu;
        crate::appicon::sync_shortcuts(app_icon, backend.data_dir());
        crate::downloads::init(backend.data_dir(), &get("download_dir").unwrap_or_default());
        crate::lastfm::init(backend.data_dir());
        let logged_in = backend.is_logged_in();
        let mut local_library = local_library::LocalLibrary::load(backend.data_dir());
        let replay_stats = replay::ReplayStats::load(backend.data_dir());
        let local_scope = backend.api().library_scope();
        if let Some((account_id, profile_id)) = &local_scope
            && local_library.bind_unassigned(account_id, profile_id.as_deref())
        {
            local_library.save(backend.data_dir());
        }
        let liked = local_library.liked_ids(
            &HashSet::new(),
            local_scope.as_ref().map(|(account, _)| account.as_str()),
            local_scope
                .as_ref()
                .and_then(|(_, profile)| profile.as_deref()),
        );
        backend.set_high_quality(get("high_quality").is_none_or(|v| v == "1"));
        let hires_source = get("hires_source").unwrap_or_default();
        let legacy_hires_endpoint = "https://fakeoomblues-addon-vercel.vercel.app";
        let mut hires_sources: Vec<String> = Vec::new();
        for source in hires_source.lines().map(str::trim).filter(|line| !line.is_empty()) {
            let normalized = crate::hires::normalize_base(source);
            let source = if normalized == legacy_hires_endpoint {
                crate::hires::DEFAULT_ADDON
            } else {
                source
            };
            if !hires_sources.iter().any(|existing| existing == source) {
                hires_sources.push(source.to_owned());
            }
        }
        if get("hires_default_initialized").is_none()
            && !hires_sources
                .iter()
                .any(|url| crate::hires::normalize_base(url) == crate::hires::DEFAULT_ADDON)
        {
            hires_sources.push(crate::hires::DEFAULT_ADDON.to_owned());
        }
        if get("hires_addon_pack_v1").is_none() {
            for addon in crate::hires::DEFAULT_ADDONS {
                if !hires_sources
                    .iter()
                    .any(|url| crate::hires::normalize_base(url) == *addon)
                {
                    hires_sources.push((*addon).to_owned());
                }
            }
        }
        backend.set_hires_source(&hires_sources.join("\n"));
        let youtube_music_enabled = get("youtube_music_enabled").is_none_or(|v| v == "1");
        backend.set_youtube_music_enabled(youtube_music_enabled);
        let download_quality = crate::backend::DownloadQuality::from_label(get("download_quality").as_deref());
        backend.set_download_quality(download_quality);
        let prefer_atmos = get("prefer_atmos").is_none_or(|v| v == "1");
        let onboarding_complete = get("onboarding_complete").is_some_and(|v| v == "1");
        backend.set_prefer_atmos(prefer_atmos);
        if !offline_only {
            backend.request(Req::Home(None));
        }
        if logged_in && !offline_only {
            backend.request(Req::Library);
            backend.request(Req::Account);
            backend.warm_signed_in();
        }
        let transfer_handle = {
            let b = backend.clone();
            crate::transfer::Transfer::new(backend.data_dir(), Arc::new(move || b.wake()))
        };
        let mut app = Self {
            backend,
            audio,
            ch,
            media,
            discord: discord_enabled
                .then(crate::discord::Discord::spawn)
                .flatten(),
            discord_enabled,
            discord_sent: None,
            lastfm_user: crate::lastfm::user(),
            lastfm_busy: Default::default(),
            lastfm_result: Default::default(),
            scrobble: None,
            resume_at: None,
            resume_from: None,
            resume_song_version: false,
            resume_counts: false,
            listened_at: 0,
            queue_checked: None,
            was_focused: false,
            queue_source: None,
            play_pending: None,
            bg,
            page: Page::Home,
            onboarding_open: !onboarding_complete,
            onboarding_complete,
            onboarding_step: 0,
            onboarding_pane: SettingsPane::Appearance,
            back: Vec::new(),
            forward: Vec::new(),
            page_changed: 0.0,
            loading: false,
            load_failed: false,
            search_text: String::new(),
            search_synced: String::new(),
            library_search: String::new(),
            library_sort: pages::LibrarySort::from_storage(get("library_sort").as_deref()),
            local_music: None,
            local_music_folder: None,
            downloaded_library_cards: Vec::new(),
            settings_search: String::new(),
            recent_searches: get("recent_searches")
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default(),
            search_pending: false,
            suggestions: Default::default(),
            suggest_cache: VecDeque::new(),
            suggest_sel: None,
            suggest_round: 0,
            forgets_pending: 0,
            suggest_due: None,
            home: None,
            shelf_loads: shelves::State::default(),
            home_loading: !offline_only,
            home_picks: Vec::new(),
            home_picks_more_pending: false,
            home_picks_more_failed: false,
            home_picks_seeds: HashSet::new(),
            replay_art: HashMap::new(),
            home_picks_built: None,
            home_station_pending: None,
            explore: None,
            search: None,
            search_addons_only: false,
            addon_search_asked: None,
            addon_search_results: None,
            lists: Lists::default(),
            artist: None,
            library: None,
            library_requested: std::time::Instant::now(),
            history: None,
            mixes: None,
            mixes_asked: false,
            uploads: None,
            picked_uploads: Default::default(),
            liked,
            local_only: get("local_only_mode").is_none_or(|v| v == "1"),
            offline_only,
            hide_ai_music,
            download_listened_songs,
            listened_downloads: HashSet::new(),
            local_library,
            local_sync_inflight: None,
            playlist_sync_inflight: None,
            local_sync_retry_at: 0.0,
            replay_stats,
            replay_period: replay::ReplayPeriod::AllTime,
            replay_story: None,
            unliking: HashMap::new(),
            selection: Selection::default(),
            account_name: None,
            account_avatar: None,
            channels: None,
            channels_asked: None,
            switching_to: None,
            sidebar_cache: None,
            queue: Queue::new(match get("repeat").as_deref() {
                Some("all") => Repeat::All,
                Some("one") => Repeat::One,
                _ => Repeat::Off,
            }),
            generation: 0,
            buffering: false,
            skip_streak: 0,
            recoveries: 0,
            autoplay: get("autoplay").is_none_or(|v| v == "1"),
            normalize: get("normalize").is_none_or(|v| v == "1"),
            spatial: get("spatial_audio").is_none_or(|v| v == "1"),
            eq: get("equalizer")
                .and_then(|v| serde_json::from_str(&v).ok())
                .unwrap_or_default(),
            log_volume: get("log_volume").is_none_or(|v| v == "1"),
            high_quality: get("high_quality").is_none_or(|v| v == "1"),
            play_songs: get("play_songs").is_none_or(|v| v == "1"),
            playing_as: None,
            output_device: get("output_device")
                .filter(|d| !d.is_empty())
                .map(|id| (id, get("output_device_name").unwrap_or_default())),
            output_devices: Vec::new(),
            show_listen_together: get("show_listen_together").as_deref() != Some("0"),
            show_player_volume: get("show_player_volume").as_deref() == Some("1"),
            updater: None,
            close_to_tray: !no_tray && get("close_to_tray").is_none_or(|v| v == "1"),
            youtube_search: get("youtube_search_enabled").is_none_or(|v| v == "1"),
            search_youtube: false,
            youtube_results: None,
            youtube_asked: String::new(),
            hide_radio: get("hide_radio_tab").is_some_and(|v| v == "1"),
            hide_podcasts: get("hide_podcasts_tab").is_some_and(|v| v == "1"),
            podcasts_intro_shown: get("podcasts_intro_shown").is_some_and(|v| v == "1"),
            moods: None,
            moods_asked: false,
            mood: None,
            wgpu_renderer,
            app_icon,
            tray: None,
            tray_registered_at: None,
            show_asserts: 0,
            started_at: std::time::Instant::now(),
            exiting: false,
            window_hidden: false,
            good_window: get("window"),
            sidebar_collapsed: get("sidebar_collapsed").is_some_and(|v| v == "1"),
            playlist_order: get("playlist_order")
                .map(|v| {
                    v.lines()
                        .filter(|l| !l.is_empty())
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default(),
            hidden_playlists: get("hidden_playlists")
                .map(|v| {
                    v.lines()
                        .filter(|l| !l.is_empty())
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default(),
            coll_search: None,
            update_checked: None,
            update_announced: false,
            nightly_updates: get("nightly_updates").is_some_and(|v| v == "1"),
            listening_presence: crate::live_listening::ListeningPresence::new(
                get("share_listening_status").is_none_or(|v| v == "1"),
            ),
            notes_dialog: None,
            whats_new: {
                let current = crate::update::current_version();
                let last = get("last_version");
                (std::env::var_os("AVEU_WHATS_NEW").is_some()
                    || last.is_some_and(|v| crate::update::newer(&current, &v)))
                .then_some(current)
            },
            restart_for_update: false,
            proxy_saved: crate::proxy::active().clone(),
            proxy_mode: crate::proxy::active().clone(),
            proxy_url: match crate::proxy::active() {
                crate::proxy::Setting::Custom(u) => u.clone(),
                _ => String::new(),
            },
            proxy_error: None,
            proxy_test: Default::default(),
            restart_app: false,
            media_cover: Default::default(),
            radio_pending: None,
            radio_search: Default::default(),
            seek_drag: None,
            art_key: None,
            apple_artists: Default::default(),
            apple_covers: Default::default(),
            song_covers: Default::default(),
            video: None,
            video_upgrade: None,
            next_as: None,
            video_of: None,
            video_wanted: false,
            video_height: get("video_height")
                .and_then(|v| v.parse().ok())
                .unwrap_or(480),
            show_music_videos: get("show_music_videos").is_none_or(|v| v == "1"),
            load_both: get("load_both").is_some_and(|v| v == "1"),
            apple_missed: Default::default(),
            apple_motion: Default::default(),
            apple_waiting: Default::default(),
            signature_api: get("signature_api")
                .filter(|url| !url.trim().is_empty())
                .unwrap_or_else(|| crate::artist_signature::DEFAULT_ENDPOINT.to_owned()),
            signature_tex: Default::default(),
            signature_images: Default::default(),
            signature_missed: Default::default(),
            signature_waiting: Default::default(),
            hires_sources,
            youtube_music_enabled,
            download_quality,
            hires_adding: false,
            hires_draft: String::new(),
            hires_focus: false,
            prefer_atmos,
            audio_info: None,
            art_changed: -10.0,
            accent: theme::RED,
            theme_id: crate::preset::DEFAULT_ID.to_owned(),
            chrome_applied: None,
            appearance: theme::Appearance::from_key(
                &dev_var("AVEU_APPEARANCE")
                    .map(str::to_owned)
                    .or_else(|| get("appearance"))
                    .unwrap_or_default(),
            ),
            anim_bg: get("anim_bg").is_none_or(|v| v == "1"),
            anim_canvas: get("anim_canvas").is_none_or(|v| v == "1"),
            live_canvas: get("live_canvas").as_deref() != Some("0"),
            canvas_auto_hide: get("canvas_auto_hide").as_deref() != Some("0"),
            spotify_canvas: get("spotify_canvas").as_deref() != Some("0"),
            prefer_spotify_canvas: get("prefer_spotify_canvas").as_deref() == Some("1"),
            lastfm_now_playing: get("lastfm_now_playing").is_none_or(|v| v == "1"),
            lastfm_primary_only: get("lastfm_primary_only").is_none_or(|v| v == "1"),
            reduce_motion: get("reduce_motion").is_some_and(|v| v == "1"),
            hide_quick_picks: get("hide_quick_picks").is_some_and(|v| v == "1"),
            hide_top_picks: get("hide_top_picks").is_some_and(|v| v == "1"),
            hide_home_moods: get("hide_home_moods").is_some_and(|v| v == "1"),
            drag_shelves: get("drag_shelves").is_none_or(|v| v == "1"),
            hide_home_videos: get("hide_home_videos").is_some_and(|v| v == "1"),
            reactive_bg: get("reactive_bg").is_none_or(|v| v == "1"),
            sponsorblock: get("sponsorblock").is_some_and(|v| v == "1"),
            crossfade: get("crossfade").is_some_and(|v| v == "1"),
            automix: get("automix").is_some_and(|v| v == "1"),
            handoff: false,
            pending_mix: None,
            mix_from: None,
            crossfade_secs: get("crossfade_secs")
                .and_then(|v| v.parse().ok())
                .unwrap_or(5)
                .clamp(1, CROSSFADE_MAX),
            segments: None,
            segment_skipped: f64::NEG_INFINITY,
            bg_time: 0.0,
            last_frame: 0.0,
            search_rect: None,
            search_focused: false,
            search_refocus: false,
            forget_held: false,
            forgetting: None,
            wheel_pending: egui::Vec2::ZERO,
            wheel_mods: egui::Modifiers::NONE,
            np_open: false,
            np_tab: if get("np_art").is_some_and(|v| v == "1") {
                NpTab::Art
            } else {
                NpTab::Lyrics
            },
            queue_open: false,
            lyrics_open: false,
            fullscreen: false,
            mini: mini::Mini::load(get),
            lyrics: None,
            lyrics_extras: None,
            extras_asked: None,
            show_roman: get("show_roman").is_none_or(|v| v == "1"),
            show_trans: get("show_trans").is_none_or(|v| v == "1"),
            lyric_prefs: lyric_prefs::Prefs::load(&get),
            lyric_view: Default::default(),
            lyric_clock: Default::default(),
            record_angle: 0.0,
            logged_in,
            signing_in: Default::default(),
            transfer: transfer_handle,
            xfer: Default::default(),
            jam: Default::default(),
            jam_server: crate::jam::server_url(get("jam_server").as_deref().unwrap_or_default())
                .trim_start_matches("https://").to_owned(),
            toast: None,
            actions: Vec::new(),
            dialog: None,
            share_pending: None,
            smoke: None,
        };
        if app.offline_only {
            app.load_offline_pages();
        }
        app.request_liked(false);
        if let Some(s) = get(SESSION_KEY).filter(|_| std::env::var_os("AVEU_SMOKE").is_none()) {
            app.restore_session(&s);
        }
        let smoke = std::env::var("AVEU_SMOKE").ok().filter(|q| !q.is_empty());
        if let Some(ids) = smoke.as_deref().and_then(|q| q.strip_prefix("id:")) {
            let track = |id: &str| Track {
                id: id.to_owned(),
                title: id.to_owned(),
                artists: vec![],
                album: None,
                duration: None,
                thumbs: vec![],
                track_nr: None,
                plays: None,
                music_video: false,
                youtube_video: false,
            };
            app.play_list(ids.split(',').map(track).collect(), 0);
        } else if let Some(q) = smoke {
            app.go(Page::Search(q.clone()));
            app.smoke = Some(q);
        } else if let Some(q) = std::env::var("AVEU_SEARCH").ok().filter(|q| !q.is_empty()) {
            app.go(Page::Search(q));
        }
        match std::env::var("AVEU_PAGE").as_deref() {
            Ok("home") => app.go(Page::Home),
            Ok("new") | Ok("explore") => app.go(Page::New),
            Ok("search") => app.go(Page::Search(String::new())),
            Ok("library") => app.go(Page::Library(LibTab::Overview)),
            Ok("uploads") => app.go(Page::Library(LibTab::Uploads)),
            Ok("liked") => app.go(Page::Library(LibTab::Songs)),
            Ok("history") => app.go(Page::Library(LibTab::History)),
            Ok("settings") => app.go(Page::Settings),
            Ok("appearance-settings") => app.go(Page::Setting(SettingsPane::Appearance)),
            Ok("radio") => app.go(Page::Radio),
            Ok("podcasts") => app.go(Page::Mood {
                browse_id: crate::ytm::PODCASTS.into(),
                params: None,
                title: "Podcasts".into(),
            }),
            Ok("equalizer-settings") => app.go(Page::Setting(SettingsPane::Equalizer)),
            Ok("lyrics-settings") => app.go(Page::Setting(SettingsPane::Lyrics)),
            Ok("account-settings") => app.go(Page::Setting(SettingsPane::Account)),
            Ok("import-settings") => app.go(Page::Transfer),
            Ok("transfer") => app.go(Page::Transfer),
            Ok("jam") => app.go(Page::Jam),
            Ok(p) if p.starts_with("album:") => app.go(Page::Album(p[6..].to_owned())),
            Ok(p) if p.starts_with("artist:") => app.go(Page::Artist(p[7..].to_owned())),
            Ok(p) if p.starts_with("playlist:") => app.go(Page::Playlist(p[9..].to_owned())),
            _ => {}
        }
        if let Some(f) = std::env::var_os("AVEU_UPLOAD") {
            *app.picked_uploads.lock().unwrap() = Some(vec![f.into()]);
        }
        if let Some(v) = dev_var("AVEU_PROXY_INPUT") {
            app.proxy_mode = crate::proxy::Setting::Custom(String::new());
            app.proxy_url = v.to_owned();
        }
        if std::env::var("AVEU_NOWPLAYING").is_ok() {
            app.np_open = true;
        }
        app.jam.name = get("jam_name").unwrap_or_default();
        if app.logged_in
            && let Some(c) =
                get("account_cache").and_then(|j| serde_json::from_str::<AccountCache>(&j).ok())
        {
            app.account_name = c.name;
            app.account_avatar = c.avatar;
            app.sidebar_cache = Some(c.playlists).filter(|p| !p.is_empty());
        }
        if std::env::var_os("AVEU_QUEUE").is_some() {
            app.queue_open = true;
        }
        jam::dev_hooks(&mut app);
        app.audio.set_normalize(app.normalize);
        app.audio.set_spatial(app.spatial);
        app.audio.set_eq(app.eq.tuning());
        app.set_crossfade();
        app
    }

    pub(super) fn library_writes_deferred(&self) -> bool {
        self.local_only || self.offline_only
    }

    fn go(&mut self, page: Page) {
        self.np_open = false;
        if page == self.page {
            self.refresh();
            return;
        }
        self.apple_motion.clear();
        let prev = std::mem::replace(&mut self.page, page);
        self.back.push(prev);
        self.forward.clear();
        self.page_loaded();
    }

    fn nav_back(&mut self) {
        if self.np_open {
            self.np_open = false;
        } else if let Some(p) = self.back.pop() {
            self.apple_motion.clear();
            self.forward.push(std::mem::replace(&mut self.page, p));
            self.page_loaded();
        }
    }

    fn nav_forward(&mut self) {
        if let Some(p) = self.forward.pop() {
            self.apple_motion.clear();
            self.back.push(std::mem::replace(&mut self.page, p));
            self.page_loaded();
        }
    }

    fn refresh(&mut self) {
        let changed = self.page_changed;
        self.page_loaded();
        self.page_changed = changed;
    }

    fn page_loaded(&mut self) {
        self.page_changed = -1.0;
        self.search_synced = match &self.page {
            Page::Search(q) => q.clone(),
            _ => String::new(),
        };
        self.search_text = self.search_synced.clone();
        self.suggestions = Default::default();
        self.suggest_sel = None;
        if !matches!(self.page, Page::Search(_)) {
            self.xfer.picking = None;
        }
        if let Some(id) = self.page_list().map(str::to_owned) {
            self.lists.move_to_front(&id);
        }
        let tiles = matches!(&self.page, Page::Search(q) if q.trim().is_empty());
        if !self.offline_only
            && (matches!(self.page, Page::Home | Page::New) || tiles)
            && self.moods.is_none()
            && !self.moods_asked
        {
            self.moods_asked = true;
            self.backend.request(Req::Moods);
        }
        if self.page == Page::Radio && self.logged_in && !self.offline_only {
            if self.history.is_none() {
                self.backend.request(Req::History);
            }
            if self.mixes.is_none() && !self.mixes_asked {
                self.mixes_asked = true;
                self.backend.request(Req::Mixes);
            }
        }
        if matches!(self.page, Page::Library(LibTab::Overview | LibTab::OnDevice)) {
            self.downloaded_library_cards = crate::downloads::collection_cards();
        }
        let req = match &self.page.clone() {
            Page::Mood {
                browse_id, params, ..
            } if !self.offline_only
                && self
                    .mood
                    .as_ref()
                    .is_none_or(|m| &m.browse_id != browse_id || &m.params != params) =>
            {
                Some(Req::Mood {
                    browse_id: browse_id.clone(),
                    params: params.clone(),
                })
            }
            Page::Home if self.offline_only => None,
            Page::Home if !self.home_loading => {
                self.home_loading = true;
                Some(Req::Home(None))
            }
            Page::New if self.offline_only => None,
            Page::New => Some(Req::Explore(self.preferred_artist_ids())),
            Page::Search(q)
                if !self.offline_only
                    && !self.search_addons_only
                    && !q.trim().is_empty()
                    && self.search.as_ref().is_none_or(|s| &s.query != q) =>
            {
                Some(Req::Search(q.clone()))
            }
            Page::Album(id) | Page::Playlist(id) => {
                self.visit_list(id, matches!(self.page, Page::Album(_)));
                None
            }
            Page::Artist(id) => Some(Req::Artist(id.clone())),
            Page::Library(LibTab::LocalMusic) => {
                let folder = crate::downloads::folder();
                if self.local_music_folder.as_ref() != Some(&folder) {
                    self.local_music = None;
                    self.local_music_folder = Some(folder.clone());
                    self.selection.clear();
                }
                Some(Req::LocalMusic(folder))
            }
            Page::Library(LibTab::OnDevice) => None,
            Page::Library(LibTab::History) if self.logged_in => Some(Req::History),
            Page::Library(LibTab::Uploads) if self.logged_in => Some(Req::Uploads),
            Page::Library(LibTab::Songs) => {
                if self.logged_in {
                    self.visit_list(LIKED_MUSIC, false);
                }
                None
            }
            Page::Library(_) if self.logged_in => Some(Req::Library),
            _ => None,
        };
        let cached = match &self.page {
            Page::Home => self.home.is_some(),
            Page::New => self.explore.is_some(),
            Page::Album(id) | Page::Playlist(id) => self.opened(id).is_some(),
            Page::Artist(id) => self.artist.as_ref().is_some_and(|a| &a.id == id),
            Page::Library(LibTab::LocalMusic) => self.local_music.is_some(),
            Page::Library(LibTab::History) => self.history.is_some(),
            Page::Library(LibTab::Uploads) => self.uploads.is_some(),
            Page::Library(LibTab::Songs) => self.opened(LIKED_MUSIC).is_some(),
            Page::Library(_) => self.library.is_some(),
            _ => false,
        };
        let coming = self.page_list().is_some_and(|id| self.lists.loading(id));
        self.loading = (req.is_some() || coming) && !cached;
        self.load_failed = false;
        match req {
            Some(Req::Library) => self.request_library(),
            Some(r) => self.backend.request(r),
            None => {}
        }
    }

    fn page_list(&self) -> Option<&str> {
        match &self.page {
            Page::Album(id) | Page::Playlist(id) => Some(id),
            Page::Library(LibTab::Songs) => Some(LIKED_MUSIC),
            _ => None,
        }
    }

    fn with_cover(&mut self, t: &Track) -> Track {
        if !t
            .thumbs
            .first()
            .is_some_and(|th| th.url.contains("ytimg.com"))
        {
            return t.clone();
        }
        let song = match self
            .playing_as()
            .filter(|_| self.current_id() == Some(t.id.as_str()))
        {
            Some(song) => Some(song.clone()),
            None => match self.song_covers.get(&t.id) {
                Some(found) => found.clone(),
                None => {
                    if self.song_covers.len() >= 512 {
                        self.song_covers.clear();
                    }
                    self.song_covers.insert(t.id.clone(), None);
                    self.backend.request(Req::SongCover { track: t.clone() });
                    None
                }
            },
        };
        match song.filter(|s| !s.thumbs.is_empty()) {
            Some(s) => Track {
                thumbs: s.thumbs,
                album: s.album.or_else(|| t.album.clone()),
                ..t.clone()
            },
            None => t.clone(),
        }
    }

    fn song_canvas(
        &mut self,
        ctx: &egui::Context,
        t: &Track,
        max_width: u32,
        portrait: bool,
    ) -> Option<widgets::MotionSprite> {
        let album = t.album.as_ref().map_or("", |a| a.name.as_str());
        let artist = t
            .artists
            .first()
            .map(|a| a.name.clone())
            .unwrap_or_else(|| t.artist_line());
        self.canvas(
            ctx,
            format!("song\u{1}{}\u{1}{album}", t.id),
            album,
            &artist,
            Some(&t.title),
            max_width,
            portrait,
        )
    }

    fn album_canvas(
        &mut self,
        ctx: &egui::Context,
        album: &str,
        artist: &str,
        max_width: u32,
    ) -> Option<widgets::MotionSprite> {
        if album.is_empty() {
            return None;
        }
        self.canvas(
            ctx,
            format!("{album}\u{1}{artist}"),
            album,
            artist,
            None,
            max_width,
            false,
        )
    }

    fn canvas(
        &mut self,
        ctx: &egui::Context,
        key: String,
        album: &str,
        artist: &str,
        title: Option<&str>,
        max_width: u32,
        portrait: bool,
    ) -> Option<widgets::MotionSprite> {
        if !crate::motion::supported() || !self.anim_canvas || artist.is_empty() {
            return None;
        }
        let key = format!(
            "{key}\u{1}{}{}",
            self.spotify_canvas as u8, self.prefer_spotify_canvas as u8
        );
        if let Some(clip) = self.apple_covers.get(&key) {
            let clip = clip.clone()?;
            return self.motion_sprite(ctx, key, clip.playback_url(portrait), max_width);
        }
        let cooling = self
            .apple_missed
            .get(&key)
            .is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(300));
        if !cooling && self.apple_waiting.insert(key.clone()) {
            self.backend.request(Req::Canvas {
                key,
                album: album.to_owned(),
                artist: artist.to_owned(),
                title: title.map(str::to_owned),
                spotify_enabled: self.spotify_canvas,
                spotify_first: self.prefer_spotify_canvas,
            });
        }
        None
    }

    fn signature_texture(
        &mut self,
        ctx: &egui::Context,
        name: &str,
    ) -> Option<egui::TextureHandle> {
        let endpoint = crate::artist_signature::endpoint(&self.signature_api);
        let canon = crate::artist_signature::key(name);
        if endpoint.is_empty() || canon.is_empty() {
            return None;
        }
        let key = format!("{endpoint}\u{1}{canon}");
        if let Some(tex) = self.signature_tex.get(&key) {
            return Some(tex.clone());
        }
        if let Some((w, h, rgba)) = self.signature_images.remove(&key) {
            let image = egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba);
            let tex = ctx.load_texture("artist-signature", image, egui::TextureOptions::LINEAR);
            if self.signature_tex.len() >= 8 {
                self.signature_tex.clear();
            }
            self.signature_tex.insert(key, tex.clone());
            return Some(tex);
        }
        if self
            .signature_missed
            .get(&key)
            .is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(60))
        {
            return None;
        }
        if self.signature_waiting.insert(key.clone()) {
            self.backend.request(Req::ArtistSignature {
                key,
                endpoint,
                name: name.to_owned(),
            });
        }
        None
    }

    pub(super) fn signature_reset(&mut self) {
        self.signature_tex.clear();
        self.signature_images.clear();
        self.signature_missed.clear();
        self.signature_waiting.clear();
    }

    fn video_sprite(&mut self, ctx: &egui::Context) -> Option<widgets::MotionSprite> {
        let Some(id) = self
            .playing_track()
            .filter(|t| self.shows_video(t))
            .map(|t| t.id.clone())
        else {
            self.video = None;
            self.video_upgrade = None;
            return None;
        };
        if self.video.as_ref().is_none_or(|(v, _)| *v != id) {
            self.backend.request(Req::Video {
                id: id.clone(),
                height: self.video_height.min(VIDEO_START_HEIGHT),
            });
            self.video = Some((id, None));
            self.video_upgrade = None;
            return None;
        }
        if let Some(upgrade) = self.video_upgrade.as_mut() {
            upgrade.prepare(ctx, &self.audio.status);
            if matches!(upgrade, VideoState::Playing { view, .. } if view.motion.latest().is_some()) {
                self.video.as_mut()?.1 = self.video_upgrade.take();
            }
        }
        let state = self.video.as_mut()?.1.as_mut()?;
        state.prepare(ctx, &self.audio.status);
        let VideoState::Playing { view, .. } = state else {
            return None;
        };
        let tex = view.texture(ctx)?.clone();
        let (version, frame) = view.motion.latest()?;
        Some(widgets::MotionSprite {
            id: tex.id(),
            size: tex.size_vec2(),
            version,
            frame,
        })
    }

    fn version_loading(&self) -> bool {
        let picture = self.playing_track().is_some_and(|t| self.shows_video(t))
            && self.video.as_ref().is_none_or(|(_, s)| s.is_none());
        self.buffering || self.video_wanted || picture
    }

    fn shows_video(&self, track: &Track) -> bool {
        self.youtube_music_enabled && crate::motion::supported()
            && (track.youtube_video || (self.show_music_videos && track.music_video))
    }

    fn video_duration(&self) -> Option<Duration> {
        let track = self.playing_track()?;
        if !self.shows_video(track) {
            return None;
        }
        let clip = self
            .video
            .as_ref()
            .filter(|(id, _)| *id == track.id)
            .and_then(|(_, state)| match state.as_ref()? {
                VideoState::Saved(clip) => clip.duration,
                VideoState::Playing { duration, .. } => *duration,
                VideoState::Failed => None,
            });
        clip.or_else(|| {
            track
                .duration
                .map(|seconds| Duration::from_secs(seconds as u64))
        })
    }

    pub fn set_video_height(&mut self, height: u32) {
        self.video_height = height;
        self.video_upgrade = None;
        if let Some((id, _)) = self.video.as_ref() {
            self.backend.request(Req::Video { id: id.clone(), height });
        }
    }

    fn motion_sprite(
        &mut self,
        ctx: &egui::Context,
        key: String,
        url: &str,
        max_width: u32,
    ) -> Option<widgets::MotionSprite> {
        let key = format!("{key}\u{1}{url}");
        let max_width = max_width.clamp(256, 1280).div_ceil(256) * 256;
        let stale = self
            .apple_motion
            .get(&key)
            .map_or(true, |v| v.width < max_width);
        if stale {
            if self.apple_motion.len() >= 8 {
                self.apple_motion.clear();
            }
            self.apple_motion.insert(
                key.clone(),
                MotionView::new(crate::motion::play(ctx, url, max_width), max_width),
            );
        }
        let view = self.apple_motion.get_mut(&key)?;
        let tex = view.texture(ctx)?.clone();
        let (version, frame) = view.motion.latest()?;
        Some(widgets::MotionSprite {
            id: tex.id(),
            size: tex.size_vec2(),
            version,
            frame,
        })
    }

    fn accent_color(&self) -> Color32 {
        let c = self.look().accent(self.accent);
        if theme::light() {
            let luma = 0.299 * c.r() as f32 + 0.587 * c.g() as f32 + 0.114 * c.b() as f32;
            if luma > 150.0 {
                return theme::lerp_color(
                    c,
                    Color32::BLACK,
                    ((luma - 150.0) / 105.0 * 0.45).min(0.45),
                );
            }
        }
        c
    }

    fn light_pages(&self, ctx: &egui::Context) -> bool {
        self.look().id == crate::preset::DEFAULT_ID && self.appearance.is_light(ctx)
    }

    fn look(&self) -> &'static crate::preset::Preset {
        crate::preset::active()
    }

    fn sync_look(&self) {
        let id = self.theme_id.as_str();
        if crate::preset::active().id != id {
            crate::preset::set_active(id);
        }
    }

    fn toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), -1.0));
    }
}

impl eframe::App for App {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        if crate::material::see_through() {
            [0.0; 4]
        } else {
            [0.0, 0.0, 0.0, 1.0]
        }
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        dev_pace();
        crate::material::set_dark(!theme::light());
        self.lyric_view.release_hidden(ctx.cumulative_pass_nr());
        let now = ctx.input(|i| i.time);
        self.sync_look();
        self.pump(now);
        self.skip_segments(ctx, now);
        let playing = self.playing() || self.buffering;
        if let Some(m) = &mut self.media {
            m.set_playing(playing);
        }
        self.request_lyric_extras();
        let mut files = self
            .picked_uploads
            .lock()
            .unwrap()
            .take()
            .unwrap_or_default();
        files.extend(ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_owned())
                .filter(|p| !p.as_os_str().is_empty())
                .collect::<Vec<_>>()
        }));
        if !files.is_empty() {
            self.upload_files(files);
        }
        transfer::poll(self, ctx, now);
        if crate::deeplink::take_show() {
            self.show_window(ctx);
        }
        for link in crate::deeplink::take() {
            self.show_window(ctx);
            match link {
                crate::deeplink::Link::Party(code) => jam::open_link(self, code),
                crate::deeplink::Link::Track(id) => self.actions.push(Action::Radio(Track {
                    title: id.clone(),
                    id,
                    artists: vec![],
                    album: None,
                    duration: None,
                    thumbs: vec![],
                    track_nr: None,
                    plays: None,
                    music_video: false,
                    youtube_video: false,
                })),
                crate::deeplink::Link::Album(id) => self.actions.push(Action::Go(Page::Album(id))),
                crate::deeplink::Link::Playlist(id) => {
                    self.actions.push(Action::Go(Page::Playlist(id)))
                }
                crate::deeplink::Link::Artist(id) => {
                    self.actions.push(Action::Go(Page::Artist(id)))
                }
                crate::deeplink::Link::Replay => self.actions.push(Action::Go(Page::Replay)),
            }
        }
        for a in std::mem::take(&mut self.actions) {
            self.apply(a);
        }
        let replay_track = self.playing_track().cloned();
        let replay_duration_ms = self
            .video_duration()
            .or_else(|| self.audio.status.duration())
            .map(|duration| duration.as_millis() as u64)
            .or_else(|| {
                replay_track
                    .as_ref()
                    .and_then(|track| track.duration)
                    .map(|seconds| u64::from(seconds) * 1000)
            })
            .unwrap_or(0);
        if let Some(track) = self.replay_stats.tick(
            replay_track,
            self.generation,
            self.audio.status.position().as_millis() as u64,
            replay_duration_ms,
            self.playing() && !self.buffering,
        ) && self.download_listened_songs
            && !track.id.starts_with("file:")
            && crate::downloads::path(&track.id).is_none()
            && self.listened_downloads.insert(track.id.clone())
        {
            self.backend.request(crate::backend::Req::Download {
                track,
                for_video: None,
            });
        }
        jam::tick(self);
        jam::dev_script(self, ctx, now);
        if self.page_changed < 0.0 {
            self.page_changed = now;
        }
        if let Some(v) = dev_var("AVEU_NP_TOGGLE_AT") {
            let times: Vec<f64> = v.split(',').filter_map(|t| t.parse().ok()).collect();
            let id = egui::Id::unique("dev-np-toggles");
            let done: usize = ctx.data(|d| d.get_temp(id)).unwrap_or(0);
            if let Some(&t) = times.get(done) {
                if now >= t {
                    ctx.data_mut(|d| d.insert_temp(id, done + 1));
                    self.np_tab = if self.np_tab == NpTab::Lyrics {
                        NpTab::Art
                    } else {
                        NpTab::Lyrics
                    };
                } else {
                    ctx.request_repaint_after(Duration::from_secs_f64(t - now));
                }
            }
        }
        fit_window_to_monitor(ctx);
        if let Some(v) = dev_var("AVEU_MINI") {
            let times: Vec<f64> = v.split(',').filter_map(|t| t.parse().ok()).collect();
            let id = egui::Id::unique("dev-mini");
            let done: usize = ctx.data(|d| d.get_temp(id)).unwrap_or(0);
            if let Some(&t) = times.get(done) {
                if now >= t {
                    ctx.data_mut(|d| d.insert_temp(id, done + 1));
                    self.mini.request(done.is_multiple_of(2));
                } else {
                    ctx.request_repaint_after(Duration::from_secs_f64((t - now).min(0.2)));
                }
            }
        }
        if let Some(on) = self.mini.take_request() {
            self.set_mini(ctx, on, now);
        }
        self.mini.tick(ctx, now);
        self.tray_window(ctx);
        self.window_hidden =
            self.tray.is_some() || ctx.input(|i| i.viewport().minimized == Some(true));
        if self.mini.popup_open
            && (self.window_hidden || ctx.input(|i| i.viewport().visible() == Some(false)))
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaintWhileHidden);
        }
        self.sync_discord();
        self.sync_lastfm();
        self.sync_server_queue(ctx, now);
        self.tick_updates(ctx, now);
        let listening = self.playing() && !self.buffering && !self.offline_only;
        self.listening_presence.sync(&self.backend, listening);
        let np = widgets::NowPlaying {
            song: self.current_id().map(str::to_owned),
            source: self.queue_source.clone(),
            playing: self.playing() || self.buffering,
        };
        ctx.data_mut(|d| d.insert_temp(widgets::NowPlaying::id(), np));
        if let Some((_, t)) = &mut self.toast {
            if *t < 0.0 {
                *t = now;
            } else if now - *t > 4.5 {
                self.toast = None;
            }
        }
        let playing = self.playing();
        if self.window_hidden {
            if playing || self.buffering {
                ctx.request_repaint_after(Duration::from_millis(250));
            } else {
                ctx.request_repaint_after(Duration::from_secs(2));
            }
        } else if self.np_open && playing && !self.mini.busy() {
            ctx.request_repaint_after(Duration::from_millis(33));
        } else if playing && widgets::equalizer_shown(ctx) {
            ctx.request_repaint_after(Duration::from_millis(16));
        } else if playing && self.anim_bg && shell::pages_bg_moves(self.look()) {
            ctx.request_repaint_after(Duration::from_millis(66));
        } else if playing || self.buffering {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        ctx.data_mut(|d| d.insert_temp(egui::Id::unique("drag-shelves"), self.drag_shelves));
        if !self.onboarding_open {
            self.shortcuts(&ctx);
        }
        let now = ctx.input(|i| i.time);
        let screen = ctx.content_rect();
        if self.np_open {
            nowplaying::cancel_dismissal(&ctx);
        }

        self.sync_look();
        let look = self.look();
        let np = theme::anim_bool(
            &ctx,
            "np-open",
            self.np_open && self.current().is_some(),
            0.42,
        );
        let light = self.light_pages(&ctx) && np < 0.5 && !self.fullscreen;
        theme::set_mode(&ctx, light);
        if self.chrome_applied.as_deref() != Some(look.id.as_str()) {
            if self.chrome_applied.is_none() {
                ctx.add_texture_loader(Arc::new(crate::images::Textures::default()));
            }
            theme::apply_chrome(&ctx, look);
            self.chrome_applied = Some(look.id.clone());
        }
        let accent = self.accent_color();
        ctx.data_mut(|d| d.insert_temp(egui::Id::unique("accent"), accent));
        if self.onboarding_open {
            onboarding::show(self, ui);
            self.draw_dialog(&ctx);
            shell::toast(self, &ctx, now);
            dev_screenshot(&ctx, now);
            return;
        }
        mini::popup(self, &ctx, now);
        let app_style = &look.app;
        titlebar::set_fullscreen(&ctx, self.fullscreen);
        let layout = self.mini.layout(&ctx);
        crate::fullscreen::set_rounded(
            (layout == mini::Layout::Mini)
                .then(|| (theme::thumb_radius() + 1.0) * ctx.pixels_per_point()),
        );
        if layout != mini::Layout::Full {
            shell::background(self, ui, screen, now, None);
            if layout == mini::Layout::Mini {
                mini::strip(self, ui, now);
                titlebar::resize_sides(&ctx);
                shell::toast(self, &ctx, now);
                self.mini.fade_in(&ctx, now, shell::base_color(self));
            }
            dev_screenshot(&ctx, now);
            return;
        }
        shell::background(self, ui, screen, now, None);
        if !self.fullscreen && np <= 0.001 {
            titlebar::drag_area(
                ui,
                egui::Rect::from_min_size(screen.min, egui::vec2(screen.width(), titlebar::HEIGHT)),
                "main",
            );
        }
        if !self.fullscreen {
            use crate::preset::SidebarStyle;
            let side_alpha = app_style.sidebar_alpha.clamp(0.0, 1.0);
            let side_margin = egui::Margin {
                left: 14,
                right: 14,
                top: titlebar::top_margin(16, 32.0),
                bottom: 16,
            };
            let side_frame = match app_style.sidebar {
                SidebarStyle::Glass => egui::Frame::new()
                    .fill(theme::panel(side_alpha))
                    .inner_margin(side_margin),
                SidebarStyle::Transparent => egui::Frame::new().inner_margin(side_margin),
                SidebarStyle::Solid => egui::Frame::new()
                    .fill(look.solid())
                    .inner_margin(side_margin),
                SidebarStyle::Floating => egui::Frame::new()
                    .fill(theme::panel(side_alpha.max(0.3)))
                    .stroke(egui::Stroke::new(1.0, theme::glass(0.08)))
                    .corner_radius(egui::CornerRadius::same(theme::panel_radius().max(12)))
                    .outer_margin(egui::Margin {
                        left: 10,
                        right: 4,
                        top: 10,
                        bottom: 10,
                    })
                    .inner_margin(egui::Margin::symmetric(12, 14)),
            };
            egui::Panel::left("nav")
                .resizable(false)
                .exact_size(
                    shell::SIDEBAR_W
                        - (shell::SIDEBAR_W - shell::RAIL_W) * shell::sidebar_collapse(self, &ctx),
                )
                .frame(side_frame)
                .show_separator_line(false)
                .show(ui, |ui| shell::sidebar(self, ui));
            egui::Panel::top("player")
                .resizable(false)
                .exact_size(titlebar::HEIGHT)
                .frame(egui::Frame::new())
                .show_separator_line(false)
                .show(ui, |ui| shell::player_bar(self, ui, now));
            let q = theme::anim_bool(&ctx, "queue-drawer", self.queue_open && !self.np_open, 0.25);
            if q > 0.01 {
                egui::Panel::right("queue")
                    .resizable(false)
                    .exact_size(340.0 * q)
                    .frame(
                        egui::Frame::new()
                            .fill(theme::panel(0.42))
                            .inner_margin(egui::Margin::symmetric(14, 16)),
                    )
                    .show_separator_line(false)
                    .show(ui, |ui| shell::queue_drawer(self, ui));
            }
            let l = theme::anim_bool(
                &ctx,
                "lyrics-drawer",
                self.lyrics_open && !self.np_open,
                0.25,
            );
            if l > 0.01 {
                egui::Panel::right("lyrics")
                    .resizable(false)
                    .exact_size(380.0 * l)
                    .frame(
                        egui::Frame::new()
                            .fill(theme::panel(0.42))
                            .inner_margin(egui::Margin::symmetric(14, 16)),
                    )
                    .show_separator_line(false)
                    .show(ui, |ui| shell::lyrics_drawer(self, ui, now));
            }
            egui::CentralPanel::default()
                .frame(egui::Frame::new().inner_margin(egui::Margin {
                    left: 28,
                    right: 28,
                    top: 10,
                    bottom: 0,
                }))
                .show(ui, |ui| {
                    self.search_rect = None;
                    pages::page(self, ui, now);
                });
        }
        if np > 0.001 {
            let pages = theme::set_mode(&ctx, false);
            nowplaying::overlay(self, &ctx, now);
            theme::set_mode(&ctx, pages);
        } else {
            nowplaying::reset_swipe(&ctx);
            if matches!(self.video, Some((_, Some(VideoState::Playing { .. })))) {
                self.video = None;
            }
        }
        let focused = ctx.input(|input| {
            input.viewport().focused.unwrap_or(true)
                || input
                    .raw
                    .viewports
                    .values()
                    .any(|viewport| viewport.focused == Some(true))
        });
        let pause_canvas = !self.playing()
            || !focused
            || (self.np_open
                && (self.np_tab != NpTab::Art
                    || egui::Popup::is_any_open(&ctx)
                    || player_output::is_open(&ctx)));
        for view in self.apple_motion.values() {
            view.motion.set_paused(
                pause_canvas || view.used.elapsed() > std::time::Duration::from_millis(250),
            );
        }
        self.draw_dialog(&ctx);
        notes::card(self, &ctx);
        notes::dialog(self, &ctx);
        notes::tab_intro(self, &ctx);
        if let Some(url) = self.share_pending.take() {
            ctx.copy_text(url);
        }
        shell::suggestions(self, &ctx);
        shell::toast(self, &ctx, now);

        if np <= 0.001 {
            titlebar::window_buttons(&ctx);
            titlebar::resize_edges(&ctx);
        }
        self.mini.fade_in(&ctx, now, shell::base_color(self));

        if dev_var("AVEU_THEME_TOUR").is_some() {
            self.theme_tour(&ctx, now);
        } else {
            dev_screenshot(&ctx, now);
        }
    }

    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        if let Some((at, n)) = dev_var("AVEU_FAKE_WHEEL").and_then(|v| {
            let (a, n) = v.split_once(',')?;
            Some((a.parse::<f64>().ok()?, n.parse::<f32>().ok()?))
        }) {
            let fired = egui::Id::unique("dev-wheel-fired");
            let t = raw.time.unwrap_or(0.0);
            if t >= at && !ctx.data(|d| d.get_temp::<bool>(fired).unwrap_or(false)) {
                ctx.data_mut(|d| d.insert_temp(fired, true));
                raw.events.push(egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Line,
                    delta: egui::vec2(0.0, -n),
                    phase: egui::TouchPhase::Move,
                    modifiers: egui::Modifiers::NONE,
                    source: egui::MouseWheelSource::Wheel,
                });
            } else if t < at {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        }
        smooth_wheel(self, ctx, raw);
        if let Some((x, y)) = dev_var("AVEU_FAKE_POINTER").and_then(|v| {
            let (x, y) = v.split_once(',')?;
            Some((x.trim().parse::<f32>().ok()?, y.trim().parse::<f32>().ok()?))
        }) {
            raw.events
                .retain(|e| !matches!(e, egui::Event::PointerMoved(_) | egui::Event::PointerGone));
            raw.events.push(egui::Event::PointerMoved(egui::pos2(x, y)));
        }
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        if std::env::var_os("AVEU_MUTE").is_none() {
            storage.set_string("volume", self.audio.local_volume().to_string());
        }
        let repeat = match self.queue.repeat {
            Repeat::Off => "off",
            Repeat::All => "all",
            Repeat::One => "one",
        };
        storage.set_string("repeat", repeat.into());
        let b = |v: bool| if v { "1" } else { "0" }.to_owned();
        storage.set_string("autoplay", b(self.autoplay));
        storage.set_string(
            "recent_searches",
            serde_json::to_string(&self.recent_searches).unwrap_or_default(),
        );
        storage.set_string("jam_name", self.jam.name.clone());
        storage.set_string("jam_server", self.jam_server.clone());
        storage.set_string(
            "onboarding_complete",
            if self.onboarding_complete { "1" } else { "0" }.to_owned(),
        );
        let cache = self.logged_in.then(|| AccountCache {
            name: self.account_name.clone(),
            avatar: self.account_avatar.clone(),
            playlists: self
                .library
                .as_ref()
                .map(|l| l.playlists.clone())
                .or_else(|| self.sidebar_cache.clone())
                .unwrap_or_default(),
        });
        storage.set_string(
            "account_cache",
            cache
                .and_then(|c| serde_json::to_string(&c).ok())
                .unwrap_or_default(),
        );
        storage.set_string("normalize", b(self.normalize));
        storage.set_string("spatial_audio", b(self.spatial));
        storage.set_string(
            "equalizer",
            serde_json::to_string(&self.eq).unwrap_or_default(),
        );
        storage.set_string("log_volume", b(self.log_volume));
        storage.set_string("high_quality", b(self.high_quality));
        storage.set_string("play_songs", b(self.play_songs));
        storage.set_string("video_height", self.video_height.to_string());
        storage.set_string("show_music_videos", b(self.show_music_videos));
        storage.set_string("load_both", b(self.load_both));
        let folder = crate::downloads::folder();
        storage.set_string(
            "download_dir",
            if folder == crate::downloads::default_folder() {
                String::new()
            } else {
                folder.display().to_string()
            },
        );
        let (device, device_name) = self.output_device.clone().unzip();
        storage.set_string("output_device", device.unwrap_or_default());
        storage.set_string("output_device_name", device_name.unwrap_or_default());
        storage.set_string(
            "show_listen_together",
            if self.show_listen_together { "1" } else { "0" }.into(),
        );
        storage.set_string("show_player_volume", b(self.show_player_volume));
        if self.window_hidden {
            if let Some(w) = &self.good_window {
                storage.set_string("window", w.clone());
            }
        } else {
            self.good_window = storage.get_string("window");
        }
        self.mini.save(storage);
        if let Some(w) = self.mini.full_window() {
            storage.set_string("window", w.clone());
            self.good_window = Some(w);
        }
        storage.set_string("close_to_tray", b(self.close_to_tray));
        storage.set_string("youtube_search_enabled", b(self.youtube_search));
        storage.set_string("hide_radio_tab", b(self.hide_radio));
        storage.set_string("hide_podcasts_tab", b(self.hide_podcasts));
        storage.set_string("podcasts_intro_shown", b(self.podcasts_intro_shown));
        storage.set_string("sidebar_collapsed", b(self.sidebar_collapsed));
        storage.set_string(
            "window_buttons",
            if titlebar::mac() { "mac" } else { "windows" }.to_owned(),
        );
        if let Some(l) = &self.library {
            for c in &l.playlists {
                if let Target::Playlist(id) = &c.target
                    && !self.playlist_order.contains(id)
                {
                    self.playlist_order.push(id.clone());
                }
            }
        }
        storage.set_string("playlist_order", self.playlist_order.join("\n"));
        storage.set_string(
            "hidden_playlists",
            self.hidden_playlists
                .iter()
                .cloned()
                .collect::<Vec<_>>()
                .join("\n"),
        );
        if std::env::var_os("AVEU_UPDATE_AS").is_none() {
            storage.set_string("last_version", crate::update::current_version());
        }
        storage.set_string("discord_enabled", b(self.discord_enabled));
        if dev_var("AVEU_APPEARANCE").is_none() {
            storage.set_string("appearance", self.appearance.key().to_owned());
        }
        if std::env::var_os("AVEU_THEME").is_none() {
            storage.set_string("theme", self.theme_id.clone());
        }
        if dev_var("AVEU_FONT").is_none() {
            storage.set_string("font", theme::font_choice());
        }
        storage.set_string("anim_bg", b(self.anim_bg));
        storage.set_string("anim_canvas", b(self.anim_canvas));
        storage.set_string("live_canvas", b(self.live_canvas));
        storage.set_string("canvas_auto_hide", b(self.canvas_auto_hide));
        storage.set_string("spotify_canvas", b(self.spotify_canvas));
        storage.set_string("prefer_spotify_canvas", b(self.prefer_spotify_canvas));
        storage.set_string("lastfm_now_playing", b(self.lastfm_now_playing));
        storage.set_string("lastfm_primary_only", b(self.lastfm_primary_only));
        storage.set_string("reduce_motion", b(self.reduce_motion));
        storage.set_string("hide_quick_picks", b(self.hide_quick_picks));
        storage.set_string("hide_top_picks", b(self.hide_top_picks));
        storage.set_string("hide_home_moods", b(self.hide_home_moods));
        storage.set_string("drag_shelves", b(self.drag_shelves));
        storage.set_string("hide_home_videos", b(self.hide_home_videos));
        storage.set_string("nightly_updates", b(self.nightly_updates));
        storage.set_string("share_listening_status", b(self.listening_presence.enabled));
        storage.set_string("library_sort", self.library_sort.storage_key().into());
        storage.set_string("local_only_mode", b(self.local_only));
        storage.set_string("offline_only_mode", b(self.offline_only));
        storage.set_string("hide_ai_music", b(self.hide_ai_music));
        storage.set_string("download_listened_songs", b(self.download_listened_songs));
        self.local_library.save(self.backend.data_dir());
        self.replay_stats.flush();
        storage.set_string("reactive_bg", b(self.reactive_bg));
        storage.set_string("signature_api", self.signature_api.clone());
        storage.set_string("hires_source", self.hires_sources.join("\n"));
        storage.set_string("youtube_music_enabled", b(self.youtube_music_enabled));
        storage.set_string("download_quality", self.download_quality.label().to_owned());
        storage.set_string("hires_default_initialized", b(true));
        storage.set_string("hires_addon_pack_v1", b(true));
        storage.set_string("prefer_atmos", b(self.prefer_atmos));
        storage.set_string("sponsorblock", b(self.sponsorblock));
        storage.set_string("crossfade", b(self.crossfade));
        storage.set_string("automix", b(self.automix));
        storage.set_string("crossfade_secs", self.crossfade_secs.to_string());
        storage.set_string("show_roman", b(self.show_roman));
        storage.set_string("show_trans", b(self.show_trans));
        if std::env::var_os("AVEU_BACKGROUND").is_none()
            || std::env::var_os("AVEU_SAVE_SESSION").is_some()
        {
            self.lyric_prefs.save(storage);
        }
        storage.set_string("np_art", b(self.np_tab == NpTab::Art));
        let test_run = std::env::var_os("AVEU_BACKGROUND").is_some()
            && std::env::var_os("AVEU_SAVE_SESSION").is_none();
        if let Some(s) = self.session_json().filter(|_| !test_run) {
            storage.set_string(SESSION_KEY, s);
        }
    }

    fn on_exit(&mut self, gl: Option<&eframe::glow::Context>) {
        if let Some(cast) = self.audio.cast() {
            cast.shutdown();
        }
        if let (Some(bg), Some(gl)) = (&self.bg, gl) {
            bg.destroy(gl);
        }
        let update_ready = self
            .updater
            .as_ref()
            .is_some_and(|u| matches!(u.state(), crate::update::State::Ready { .. }));
        if let Some(u) = &self.updater
            && self.restart_for_update
        {
            u.install(true);
        }
        if self.restart_app && !update_ready {
            relaunch();
        }
    }
}

const SESSION_KEY: &str = "session";

fn relaunch() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    log::info!("restarting");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        let script = format!(
            "ping -n 3 127.0.0.1 >NUL & start \"\" \"{}\"",
            exe.display()
        );
        let _ = std::process::Command::new("cmd")
            .arg("/C")
            .raw_arg(&script)
            .creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS)
            .spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new(exe).spawn();
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct AccountCache {
    name: Option<String>,
    avatar: Option<String>,
    playlists: Vec<Card>,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Session {
    queue: Vec<Track>,
    index: usize,
    position_ms: u64,
    duration_ms: u64,
    #[serde(default)]
    listened_at: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    playing_as: Option<Track>,
}

struct PlayingAs {
    generation: u64,
    listed: String,
    song: Track,
}

fn fit_window_to_monitor(ctx: &egui::Context) {
    let done = egui::Id::unique("fit-window-checked");
    if ctx.data(|d| d.get_temp::<bool>(done).unwrap_or(false)) {
        return;
    }
    if std::env::var_os("AVEU_BACKGROUND").is_some() {
        ctx.data_mut(|d| d.insert_temp(done, true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(
            -4000.0, 0.0,
        )));
        let size = std::env::var("AVEU_SIZE").ok().and_then(|v| {
            let (w, h) = v.split_once('x')?;
            Some(egui::vec2(w.parse().ok()?, h.parse().ok()?))
        });
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(
            size.unwrap_or(egui::vec2(1920.0, 1057.0)),
        ));
        return;
    }
    let (outer, monitor, maximized) = ctx.input(|i| {
        (
            i.viewport().outer_rect,
            i.viewport().monitor_size,
            i.viewport().maximized,
        )
    });
    let (Some(outer), Some(monitor)) = (outer, monitor) else {
        return;
    };
    ctx.data_mut(|d| d.insert_temp(done, true));
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, monitor);
    let min = egui::Vec2::from(crate::MIN_SIZE);
    if maximized != Some(true) && (outer.width() < min.x || outer.height() < min.y) {
        let size = egui::Vec2::from(crate::DEFAULT_SIZE)
            .min(monitor * 0.9)
            .max(min);
        log::info!("window {outer:?} is below the minimum size; resetting to {size:?}");
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
        ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(
            ((monitor - size) / 2.0).max(egui::Vec2::ZERO).to_pos2(),
        ));
        return;
    }
    if maximized != Some(true) && !screen.expand(12.0).contains_rect(outer) {
        log::info!("window {outer:?} exceeds monitor {monitor:?}; maximizing");
        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
    }
}

fn smooth_wheel(app: &mut App, ctx: &egui::Context, raw: &mut egui::RawInput) {
    const NOTCH_PX: f32 = 70.0;
    const GLIDE: f32 = 0.06;
    let viewport_h = raw.screen_rect.map_or(800.0, |r| r.height());
    raw.events.retain(|e| match e {
        egui::Event::MouseWheel {
            unit,
            delta,
            modifiers,
            ..
        } if !modifiers.command && !modifiers.ctrl => {
            let px = match unit {
                egui::MouseWheelUnit::Line => *delta * NOTCH_PX,
                egui::MouseWheelUnit::Page => *delta * viewport_h * 0.8,
                egui::MouseWheelUnit::Point => return true,
            };
            if app.wheel_pending.y * px.y < 0.0 || app.wheel_pending.x * px.x < 0.0 {
                app.wheel_pending = egui::Vec2::ZERO;
            }
            app.wheel_pending += px;
            app.wheel_mods = *modifiers;
            false
        }
        _ => true,
    });
    if app.wheel_pending.length() < 0.5 {
        app.wheel_pending = egui::Vec2::ZERO;
        return;
    }
    let dt = raw.predicted_dt.clamp(0.001, 0.05);
    let step = app.wheel_pending * (1.0 - (-dt / GLIDE).exp());
    app.wheel_pending -= step;
    raw.events.push(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: step,
        phase: egui::TouchPhase::Move,
        modifiers: app.wheel_mods,
        source: egui::MouseWheelSource::Wheel,
    });
    ctx.request_repaint();
}

pub fn shuffle<T>(v: &mut [T]) {
    let mut x = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0x9e37_79b9_7f4a_7c15, |d| d.as_nanos() as u64)
        | 1;
    for i in (1..v.len()).rev() {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        v.swap(i, (x % (i as u64 + 1)) as usize);
    }
}

fn updatable() -> bool {
    static UPDATABLE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *UPDATABLE.get_or_init(|| crate::update::installed() || crate::update::portable_dir().is_some())
}

pub fn fmt_time(secs: u32) -> String {
    format!("{}:{:02}", secs / 60, secs % 60)
}

#[cfg(test)]
mod session_tests {
    use super::*;

    #[test]
    fn sessions_saved_before_song_versions_still_load() {
        let old = r#"{"queue":[{"id":"a","title":"A","artists":[],"album":null,"duration":null,"thumbs":[],"track_nr":null,"plays":null}],"index":0,"position_ms":5000,"duration_ms":0}"#;
        let s: Session = serde_json::from_str(old).unwrap();
        assert!(!s.queue[0].music_video && s.playing_as.is_none());
        let saved = serde_json::to_string(&s).unwrap();
        assert!(
            !saved.contains("music_video") && !saved.contains("playing_as"),
            "{saved}"
        );
        let video = Track {
            music_video: true,
            ..s.queue[0].clone()
        };
        let back: Track = serde_json::from_str(&serde_json::to_string(&video).unwrap()).unwrap();
        assert!(back.music_video);
    }
}
