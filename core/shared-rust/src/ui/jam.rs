use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use egui::{Align2, Color32, Rect, RichText, Sense, Ui, pos2, vec2};

use super::pages::{divider, page_title, section_label, setting_row, settings_card, toggle};
use super::widgets::{icon_at, pill};
use super::{Action, App, Page};
use crate::audio::AudioCmd;
use crate::jam::{Cmd, Event, Jam, Member, RoomState, Tick};
use crate::model::Target;
use crate::theme::{self, icon};

const MAX_DRIFT: Duration = Duration::from_millis(350);
const TICK_EVERY: Duration = Duration::from_secs(15);
const BEFORE: usize = 20;
const AFTER: usize = 100;
const GUEST_WAITING: usize = 5;

#[derive(Default)]
pub struct Session {
    conn: Option<Jam>,
    created: bool,
    welcomed: bool,
    reconnecting: bool,
    you: String,
    host: String,
    control: bool,
    queue: bool,
    members: Vec<Member>,
    pub by: HashMap<String, String>,
    owner: HashMap<String, String>,
    code_input: String,
    pub name: String,
    error: Option<String>,

    sent_sig: u64,
    sent: Option<(Tick, Instant)>,
    sent_from: usize,

    last: Option<(Tick, Instant)>,
    loaded: Option<String>,
    reported: Option<String>,
    load_started: Option<Instant>,
    load_ms: u64,
    script_done: usize,
    publish_initial: bool,
}

impl Session {
    fn accept_remote_state(&mut self) -> bool {
        !std::mem::take(&mut self.publish_initial)
    }
    pub fn active(&self) -> bool {
        self.conn.is_some()
    }

    pub fn is_host(&self) -> bool {
        self.active()
            && if self.welcomed {
                self.you == self.host
            } else {
                self.created
            }
    }

    pub fn guest(&self) -> bool {
        self.active() && !self.is_host()
    }
}

fn my_name(app: &App) -> String {
    [Some(app.jam.name.clone()), app.account_name.clone()]
        .into_iter()
        .flatten()
        .map(|n| n.trim().to_owned())
        .find(|n| !n.is_empty())
        .unwrap_or_else(|| "Guest".to_owned())
}

fn fresh(app: &mut App, created: bool) {
    let code_input = std::mem::take(&mut app.jam.code_input);
    let name = std::mem::take(&mut app.jam.name);
    app.jam = Session {
        created,
        code_input,
        name,
        queue: true,
        load_ms: 800,
        ..Default::default()
    };
}

pub fn start(app: &mut App) {
    start_with(app, String::new());
}

fn start_with(app: &mut App, code: String) {
    leave(app);
    fresh(app, true);
    app.jam.conn = Some(Jam::start(
        &app.backend,
        code,
        true,
        my_name(app),
        app.jam_server.clone(),
    ));
    app.play_listed_upload();
}

pub fn join(app: &mut App, code: &str) {
    let Some(code) = crate::jam::normalize_code(code) else {
        app.jam.error = Some("Codes are 6 letters and numbers".into());
        return;
    };
    if app.jam.conn.as_ref().is_some_and(|c| c.code() == code) {
        return;
    }
    leave(app);
    fresh(app, false);
    app.jam.conn = Some(Jam::start(
        &app.backend,
        code,
        false,
        my_name(app),
        app.jam_server.clone(),
    ));
    app.play_listed_upload();
}

pub fn leave(app: &mut App) {
    if let Some(c) = app.jam.conn.take() {
        c.leave();
    }
    fresh(app, false);
}

pub fn dev_hooks(app: &mut App) {
    if super::dev_var("AVEU_PARTY_HOST").is_some() {
        app.go(Page::Jam);
        start_with(app, String::new());
    } else if let Some(code) = super::dev_var("AVEU_PARTY_JOIN") {
        app.go(Page::Jam);
        join(app, code);
    }
}

pub fn dev_script(app: &mut App, ctx: &egui::Context, now: f64) {
    let Some(script) = super::dev_var("AVEU_PARTY_SCRIPT") else {
        return;
    };
    for (i, step) in script.split(',').enumerate() {
        let Some((t, act)) = step.split_once(':') else {
            continue;
        };
        let Ok(t) = t.parse::<f64>() else { continue };
        if i < app.jam.script_done {
            continue;
        }
        if now < t {
            ctx.request_repaint_after(Duration::from_secs_f64(t - now));
            break;
        }
        app.jam.script_done = i + 1;
        log::info!("jam: script {act}");
        match act {
            "skip" => app.next(),
            "prev" => app.prev(),
            "toggle" => app.toggle(),
            "control=on" => set_control(app, true),
            "control=off" => set_control(app, false),
            a if a.starts_with("add=") => {
                let track = crate::model::Track {
                    id: a[4..].to_owned(),
                    title: "Test song".into(),
                    artists: vec![],
                    album: None,
                    duration: None,
                    thumbs: vec![],
                    track_nr: None,
                    plays: None,
                    music_video: false,
                    youtube_video: false,
                };
                app.apply(Action::Enqueue(track));
            }
            a if a.starts_with("seek=") => {
                if let Ok(s) = a[5..].parse() {
                    app.apply(Action::Seek(s));
                }
            }
            _ => {}
        }
    }
}

pub fn open_link(app: &mut App, code: String) {
    app.go(Page::Jam);
    join(app, &code);
}

pub fn tick(app: &mut App) {
    let Some(conn) = &app.jam.conn else { return };
    let mut events = Vec::new();
    while let Some(e) = conn.try_recv() {
        events.push(e);
    }
    for e in events {
        on_event(app, e);
    }
    if !app.jam.welcomed || app.jam.reconnecting {
        return;
    }
    if app.jam.is_host() {
        host_send(app);
    } else {
        guest_follow(app);
    }
}

fn on_event(app: &mut App, e: Event) {
    let s = &mut app.jam;
    match e {
        Event::Welcome {
            you,
            host,
            control,
            queue,
            members,
        } => {
            let rejoin = s.welcomed;
            s.welcomed = true;
            s.reconnecting = false;
            s.error = None;
            s.you = you;
            s.host = host;
            s.control = control;
            s.queue = queue;
            s.members = members;
            s.sent_sig = 0;
            s.publish_initial = !rejoin && s.created && s.you == s.host;
            if !rejoin && s.created {
                app.toast("Party started: share the code or link");
            } else if !rejoin {
                app.toast("Joined the party");
            }
        }
        Event::Members { host, members } => {
            let promoted = s.you != s.host && host == s.you;
            s.host = host;
            s.members = members;
            if promoted {
                s.sent_sig = 0;
                app.toast("You're the host now");
            }
        }
        Event::Control { on, queue } => {
            s.control = on;
            s.queue = queue;
        }
        Event::State(state, at) => {
            if !s.accept_remote_state() {
                return;
            }
            if s.is_host() && app.current_id() == Some(state.vid.as_str()) {
                app.jam.loaded = Some(state.vid.clone());
            }
            apply_state(app, state, at);
        }
        Event::Notice(m) => {
            log::info!("jam: {m}");
            app.toast(m);
        }
        Event::Reconnecting => s.reconnecting = true,
        Event::Closed(msg) => {
            let first = !s.welcomed;
            leave(app);
            if first {
                app.jam.error = Some(msg);
            } else {
                app.toast(msg);
            }
        }
    }
}

fn host_tick(app: &App) -> (std::ops::Range<usize>, Tick, u64) {
    let index = app.queue.index.unwrap_or(0);
    let from = index.saturating_sub(BEFORE);
    let to = (index + AFTER).min(app.queue.tracks.len()).max(from);
    let vid = app.current().map(|t| t.id.clone()).unwrap_or_default();
    let (pos, playing) = match app.resume_at {
        Some(at) => (at, false),
        None => (app.audio.status.position(), app.playing()),
    };
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for t in app.queue.tracks.get(from..to).unwrap_or_default() {
        t.id.hash(&mut h);
    }
    (index - from).hash(&mut h);
    vid.hash(&mut h);
    playing.hash(&mut h);
    app.generation.hash(&mut h);
    (
        from..to,
        Tick {
            vid,
            pos: pos.as_millis() as u64,
            playing,
        },
        h.finish() | 1,
    )
}

fn host_state(app: &App, range: std::ops::Range<usize>, tick: &Tick) -> RoomState {
    let index = app.queue.index.unwrap_or(0) - range.start;
    let queue = app
        .queue
        .tracks
        .get(range)
        .map(<[_]>::to_vec)
        .unwrap_or_default();
    let ids: std::collections::HashSet<&str> = queue.iter().map(|t| t.id.as_str()).collect();
    let pick = |m: &HashMap<String, String>| {
        m.iter()
            .filter(|(id, _)| ids.contains(id.as_str()))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    };
    let (by, owner) = (pick(&app.jam.by), pick(&app.jam.owner));
    RoomState {
        queue,
        index,
        by,
        owner,
        vid: tick.vid.clone(),
        pos: tick.pos,
        playing: tick.playing,
    }
}

fn host_send(app: &mut App) {
    if app.buffering {
        return;
    }
    let (range, tick, sig) = host_tick(app);
    let now = Instant::now();
    if app.jam.conn.is_none() {
        return;
    }
    let state = (sig != app.jam.sent_sig).then(|| host_state(app, range, &tick));
    let s = &mut app.jam;
    let Some(conn) = &s.conn else { return };
    if let Some(state) = state {
        log::info!(
            "jam: sending state ({} songs, {} at {} ms, playing {})",
            state.queue.len(),
            state.vid,
            state.pos,
            state.playing
        );
        conn.send_state(&state);
        s.sent_sig = sig;
        s.sent_from = app.queue.index.unwrap_or(0).saturating_sub(BEFORE);
        s.sent = Some((tick, now));
        return;
    }
    let Some((sent, at)) = &s.sent else { return };
    let expected = sent.position_at(*at).as_millis() as i64;
    let jumped = (expected - tick.pos as i64).abs() > 1500;
    if jumped || (tick.playing && at.elapsed() >= TICK_EVERY) {
        log::debug!("jam: sending tick at {} ms", tick.pos);
        conn.send_tick(&tick);
        s.sent = Some((tick, now));
    }
}

fn waiting(app: &App, member: &str) -> usize {
    let start = app.queue.index.map_or(0, |i| i + 1);
    app.queue
        .tracks
        .get(start..)
        .unwrap_or_default()
        .iter()
        .filter(|t| app.jam.owner.get(&t.id).is_some_and(|m| m == member))
        .count()
}

fn set_control(app: &mut App, on: bool) {
    app.jam.control = on;
    app.jam.queue = on;
    if let Some(c) = &app.jam.conn {
        c.set_control(on);
    }
}

fn apply_state(app: &mut App, state: RoomState, at: Instant) {
    let tick = Tick {
        vid: state.vid.clone(),
        pos: state.pos,
        playing: state.playing,
    };
    app.jam.by = state.by;
    app.jam.owner = state.owner;
    app.queue_source = None;
    app.queue.fill = None;
    app.play_pending = None;
    if state.queue.is_empty() {
        app.queue.tracks.clear();
        app.queue.index = None;
        app.jam.loaded = None;
        app.audio.send(AudioCmd::Stop);
        app.jam.last = None;
        return;
    }
    app.queue.index = Some(state.index.min(state.queue.len() - 1));
    app.queue.tracks = state.queue;
    app.jam.last = Some((tick, at));
    sync(app);
}

fn sync(app: &mut App) {
    let Some((tick, at)) = app.jam.last.clone() else {
        return;
    };
    if tick.vid.is_empty() {
        return;
    }
    if app.current_id() != Some(tick.vid.as_str()) {
        match app.queue.tracks.iter().position(|t| t.id == tick.vid) {
            Some(i) => app.queue.index = Some(i),
            None => return,
        }
    }
    let target = tick.position_at(at);
    if app.jam.loaded.as_deref() != Some(tick.vid.as_str()) || app.resume_at.is_some() {
        if tick.playing {
            let ahead = Duration::from_millis(app.jam.load_ms);
            let report = app.jam.reported.as_deref() != Some(tick.vid.as_str());
            app.jam.reported = Some(tick.vid.clone());
            app.jam.loaded = Some(tick.vid.clone());
            app.jam.load_started = Some(Instant::now());
            app.play_current_at(target + ahead, report);
        } else if app.jam.loaded.as_deref() != Some(tick.vid.as_str())
            || app.resume_at != Some(target)
        {
            app.audio.send(AudioCmd::Stop);
            app.jam.loaded = None;
            app.resume_at = Some(target);
            app.audio
                .status
                .position_ms
                .store(target.as_millis() as u64, Ordering::Relaxed);
            app.audio.status.duration_ms.store(
                app.current()
                    .and_then(|t| t.duration)
                    .map_or(0, |d| d as u64 * 1000),
                Ordering::Relaxed,
            );
            app.request_art();
        }
        return;
    }
    if app.buffering {
        return;
    }
    if tick.playing != app.playing() {
        app.audio.send(if tick.playing {
            AudioCmd::Resume
        } else {
            AudioCmd::Pause
        });
    }
    let pos = app.audio.status.position_smooth();
    let off = pos.as_millis() as i64 - target.as_millis() as i64;
    log::debug!(
        "jam: {off:+} ms from the host (at {} ms, host {} ms)",
        pos.as_millis(),
        target.as_millis()
    );
    if off.unsigned_abs() > MAX_DRIFT.as_millis() as u64 {
        log::info!("jam: {off:+} ms from the host, seeking");
        app.audio.send(if tick.playing {
            AudioCmd::SeekLive {
                pos: target,
                at: Instant::now(),
            }
        } else {
            AudioCmd::Seek(target)
        });
    }
}

fn guest_follow(app: &mut App) {
    if let Some(t) = app.jam.load_started
        && !app.buffering
        && app.playing()
    {
        app.jam.load_started = None;
        let took = t.elapsed().as_millis() as u64;
        app.jam.load_ms = ((app.jam.load_ms + took.min(8000)) / 2).max(200);
        if let Some((tick, at)) = &app.jam.last {
            let off = app.audio.status.position().as_millis() as i64
                - tick.position_at(*at).as_millis() as i64;
            log::info!("jam: song started after {took} ms, {off:+} ms from the host");
        }
        sync(app);
    }
}

pub fn request(app: &mut App, cmd: Cmd) {
    if cmd.is_control() && !app.jam.control {
        app.toast("Only the host can control playback");
        return;
    }
    if !cmd.is_control() && !app.jam.queue {
        app.toast("The host turned off adding songs");
        return;
    }
    if !cmd.is_control() && waiting(app, &app.jam.you) >= GUEST_WAITING {
        log::info!("jam: {GUEST_WAITING} songs already waiting");
        app.toast(format!(
            "You have {GUEST_WAITING} songs waiting. Add more once one plays"
        ));
        return;
    }
    match &cmd {
        Cmd::Add { .. } => app.toast("Added to the party"),
        Cmd::Next { .. } => app.toast("Playing next in the party"),
        _ => {}
    }
    if let Some(c) = &app.jam.conn {
        c.request(cmd);
    }
}

pub fn guest_action(app: &mut App, a: Action) -> Option<Action> {
    match a {
        Action::Play(tracks, i) => {
            if let Some(t) = tracks.into_iter().nth(i) {
                if app.current_id() == Some(t.id.as_str()) {
                    request(app, Cmd::Toggle);
                } else {
                    request(app, Cmd::Add { track: t });
                }
            }
        }
        Action::Open(Target::Song(t)) | Action::Radio(t) | Action::Enqueue(t) => {
            request(app, Cmd::Add { track: t })
        }
        Action::PlayNext(t) => request(app, Cmd::Next { track: t }),
        Action::PlayCollection(..) | Action::HomeStation(_) => {
            app.toast("In a party, add songs one at a time")
        }
        Action::QueueJump(i) => request(app, Cmd::Jump { index: i }),
        Action::QueueRemove(_) => app.toast("Only the host can remove songs"),
        Action::Seek(secs) => request(
            app,
            Cmd::Seek {
                pos: (secs.max(0.0) * 1000.0) as u64,
            },
        ),
        Action::TogglePlay => request(app, Cmd::Toggle),
        a => return Some(a),
    }
    None
}

pub fn page(app: &mut App, ui: &mut Ui) {
    let avail = ui.available_width();
    let w = avail.min(720.0);
    ui.horizontal(|ui| {
        ui.add_space(((avail - w) / 2.0).max(0.0));
        ui.vertical(|ui| {
            ui.set_width(w);
            page_title(ui, "Listen together");
            contents(app, ui);
        });
    });
}

pub(super) fn contents(app: &mut App, ui: &mut Ui) {
    if app.jam.active() {
        room(app, ui);
    } else {
        lobby(app, ui);
    }
}

fn dim(ui: &mut Ui, text: &str) {
    ui.label(
        RichText::new(text)
            .font(theme::regular(13.5))
            .color(theme::text_dim()),
    );
}

fn lobby(app: &mut App, ui: &mut Ui) {
    dim(
        ui,
        "Start a party and friends hear what you play, at the same moment. Everyone listens on their own aveu, and anyone can add songs.",
    );
    section_label(ui, "Start a party", None);
    settings_card(ui, |ui| {
        let hint = app
            .account_name
            .clone()
            .unwrap_or_else(|| "Guest".to_owned());
        setting_row(
            ui,
            "Your name",
            Some("What others in the party see."),
            |ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(200.0, 36.0), Sense::hover());
                ui.painter().rect_filled(rect, 10.0, theme::glass(0.08));
                let inner = rect.shrink2(vec2(12.0, 4.0));
                ui.put(
                    inner,
                    egui::TextEdit::singleline(&mut app.jam.name)
                        .hint_text(RichText::new(hint).color(theme::text_faint()))
                        .font(theme::regular(14.0))
                        .char_limit(32)
                        .frame(egui::Frame::NONE)
                        .align(egui::Align2::LEFT_CENTER)
                        .desired_width(inner.width()),
                );
            },
        );
        divider(ui);
        setting_row(
            ui,
            "Party server",
            Some("Leave this as aveu.syrrnight.workers.dev to use the default server."),
            |ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(220.0, 36.0), Sense::hover());
                ui.painter().rect_filled(rect, 10.0, theme::glass(0.08));
                let inner = rect.shrink2(vec2(12.0, 4.0));
                ui.put(
                    inner,
                    egui::TextEdit::singleline(&mut app.jam_server)
                        .hint_text(
                            RichText::new("aveu.syrrnight.workers.dev").color(theme::text_faint()),
                        )
                        .font(theme::regular(14.0))
                        .char_limit(160)
                        .frame(egui::Frame::NONE)
                        .align(egui::Align2::LEFT_CENTER)
                        .desired_width(inner.width()),
                );
            },
        );
        divider(ui);
        setting_row(
            ui,
            "Host a party",
            Some("You get a code and a link to share. You control playback."),
            |ui| {
                if pill(ui, "Start", Some(icon::USERS), true).clicked() {
                    start(app);
                }
            },
        );
    });
    section_label(ui, "Join a party", None);
    settings_card(ui, |ui| {
        ui.add_space(12.0);
        dim(
            ui,
            "Type the code from the host, or open the link they shared.",
        );
        ui.add_space(10.0);
        let mut join_now = false;
        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), 42.0),
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                join_now |= pill(ui, "Join", None, true).clicked();
                ui.add_space(10.0);
                let (rect, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::hover());
                ui.painter().rect_filled(rect, 10.0, theme::glass(0.08));
                let inner = rect.shrink2(vec2(14.0, 4.0));
                let edit = ui.put(
                    inner,
                    egui::TextEdit::singleline(&mut app.jam.code_input)
                        .hint_text(RichText::new("ABC234").color(theme::text_faint()))
                        .font(theme::semibold(16.0))
                        .char_limit(8)
                        .frame(egui::Frame::NONE)
                        .align(egui::Align2::LEFT_CENTER)
                        .desired_width(inner.width()),
                );
                if edit.changed() {
                    app.jam.error = None;
                }
                join_now |= edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            },
        );
        if join_now {
            let code = app.jam.code_input.clone();
            join(app, &code);
        }
        if let Some(e) = &app.jam.error {
            ui.add_space(8.0);
            ui.label(
                RichText::new(e)
                    .font(theme::regular(13.0))
                    .color(theme::RED),
            );
        }
        ui.add_space(14.0);
    });
}

fn room(app: &mut App, ui: &mut Ui) {
    let code = app.jam.conn.as_ref().map(Jam::code).unwrap_or_default();
    let host = app.jam.is_host();
    let status = if !app.jam.welcomed {
        Some("Connecting…")
    } else if app.jam.reconnecting {
        Some("Connection lost, reconnecting…")
    } else {
        None
    };
    settings_card(ui, |ui| {
        ui.add_space(16.0);
        dim(
            ui,
            if host {
                "Share this code or link with friends"
            } else {
                "You're in the party"
            },
        );
        ui.add_space(6.0);
        if let Some(s) = status {
            ui.horizontal(|ui| {
                ui.spinner();
                dim(ui, s);
            });
        }
        if code.is_empty() {
            return;
        }
        ui.add_space(10.0);
        let link = crate::jam::share_link(&app.jam_server, &code);
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                let spaced: String = code
                    .chars()
                    .map(|c| c.to_string())
                    .collect::<Vec<_>>()
                    .join(" ");
                ui.label(
                    RichText::new(spaced)
                        .font(theme::bold(36.0))
                        .color(theme::text()),
                );
                ui.add_sized(
                    vec2(ui.available_width().min(300.0), 24.0),
                    egui::Label::new(
                        RichText::new(&link)
                            .font(theme::regular(12.0))
                            .color(theme::text_dim()),
                    )
                    .truncate(),
                );
                ui.add_space(8.0);
                if pill(ui, "Copy link", Some(icon::LINK), true).clicked() {
                    app.share_pending = Some(link.clone());
                    app.toast("Link copied");
                }
                ui.add_space(8.0);
                if pill(ui, "Copy code", Some(icon::COPY), false).clicked() {
                    app.share_pending = Some(code.clone());
                    app.toast("Code copied");
                }
            });
            ui.add_space(20.0);
            invite_qr(ui, &link);
        });
        ui.add_space(16.0);
    });

    section_label(ui, "Playback", None);
    settings_card(ui, |ui| {
        if host {
            let mut on = app.jam.control;
            setting_row(
                ui,
                "Everyone can control the music",
                Some(
                    "Guests can add songs, play and pause, skip, seek, and jump to a song in the queue. Off: only you can.",
                ),
                |ui| {
                    if toggle(ui, &mut on, "Everyone can control the music").changed() {
                        set_control(app, on);
                    }
                },
            );
        } else {
            let desc = match (app.jam.queue, app.jam.control) {
                (true, true) => "You can add songs and control playback.",
                (true, false) => {
                    "Songs you play are added to the queue. The host controls playback."
                }
                (false, true) => "You can control playback. The host turned off adding songs.",
                (false, false) => "The host controls the queue and playback.",
            };
            setting_row(ui, "Following the host", Some(desc), |_| {});
        }
        divider(ui);
        let (title, desc, label) = if host {
            (
                "Leave the party",
                "The party goes on with the next host; your music keeps playing.",
                "Leave",
            )
        } else {
            (
                "Leave the party",
                "The music keeps playing here, on your own.",
                "Leave",
            )
        };
        setting_row(ui, title, Some(desc), |ui| {
            if pill(ui, label, Some(icon::LOG_OUT), false).clicked() {
                leave(app);
            }
        });
    });

    let n = app.jam.members.len();
    section_label(ui, "People", Some(&format!("{n} listening")));
    settings_card(ui, |ui| {
        ui.add_space(6.0);
        for m in &app.jam.members {
            let (rect, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
            let is_host = m.id == app.jam.host;
            icon_at(
                ui,
                pos2(rect.left() + 12.0, rect.center().y),
                if is_host {
                    icon::CROWN
                } else {
                    icon::HEADPHONES
                },
                17.0,
                if is_host {
                    app.accent
                } else {
                    theme::text_dim()
                },
            );
            let you = if m.id == app.jam.you { " (you)" } else { "" };
            ui.painter().text(
                pos2(rect.left() + 34.0, rect.center().y),
                Align2::LEFT_CENTER,
                format!("{}{you}", m.name),
                theme::semibold(14.5),
                theme::text(),
            );
            if is_host {
                ui.painter().text(
                    pos2(rect.right() - 4.0, rect.center().y),
                    Align2::RIGHT_CENTER,
                    "Host",
                    theme::regular(12.5),
                    theme::text_dim(),
                );
            }
        }
        ui.add_space(6.0);
    });
}

fn invite_qr(ui: &mut Ui, link: &str) {
    let side = 148.0;
    let (rect, _) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
    ui.painter().rect_filled(rect, 12.0, Color32::WHITE);
    let Ok(code) = qrcode::QrCode::with_error_correction_level(link.as_bytes(), qrcode::EcLevel::M)
    else {
        return;
    };
    let width = code.width();
    let cell = (side - 20.0) / (width + 8) as f32;
    let dot = cell * 0.86;
    let inset = (cell - dot) / 2.0;
    for y in 0..width {
        for x in 0..width {
            if code[(x, y)] == qrcode::Color::Dark {
                ui.painter().rect_filled(
                    Rect::from_min_size(
                        pos2(
                            rect.left() + 10.0 + (x + 4) as f32 * cell + inset,
                            rect.top() + 10.0 + (y + 4) as f32 * cell + inset,
                        ),
                        vec2(dot, dot),
                    ),
                    dot * 0.28,
                    Color32::BLACK,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn starting_a_party_keeps_the_hosts_queue_until_it_has_been_published() {
        let mut host = Session {
            publish_initial: true,
            ..Default::default()
        };
        assert!(
            !host.accept_remote_state(),
            "the empty welcome state must not erase the local queue"
        );
        assert!(
            host.accept_remote_state(),
            "later guest changes must still reach the host"
        );
        assert!(
            Session::default().accept_remote_state(),
            "guests must adopt the room's queue"
        );
    }
}
