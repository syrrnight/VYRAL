use std::collections::HashSet;

use egui::{Color32, RichText, Sense, Ui, Vec2, pos2, vec2};

use super::{Action, App, pages, widgets};
use crate::backend::Req;
use crate::model::{Card, ShelfKind, Target, Track};
use crate::theme::{self, icon};

#[derive(Default)]
pub(super) struct Search {
    input: String,
    submitted: String,
    results: Option<Result<Vec<Track>, String>>,
    stations: Vec<Track>,
    public_seeds: Option<Result<Vec<Track>, String>>,
    seeds_asked: bool,
    next_refresh: f64,
    dirty: bool,
}

impl Search {
    pub(super) fn invalidate(&mut self) {
        self.dirty = true;
    }

    pub(super) fn reset_catalog(&mut self) -> Option<String> {
        self.results = None;
        self.stations.clear();
        self.public_seeds = None;
        self.seeds_asked = false;
        self.dirty = true;
        (!self.submitted.is_empty()).then(|| self.submitted.clone())
    }
    pub(super) fn receive(&mut self, query: String, tracks: Result<Vec<Track>, String>) {
        if query == self.submitted {
            self.results = Some(tracks);
        }
    }
    pub(super) fn receive_seeds(&mut self, tracks: Result<Vec<Track>, String>) {
        self.public_seeds = Some(tracks);
        self.dirty = true;
    }
}

pub(super) fn page(app: &mut App, ui: &mut Ui, now: f64) {
    pages::page_title(ui, "Radio");
    if !app.offline_only && !app.radio_search.seeds_asked {
        app.radio_search.seeds_asked = true;
        app.backend.request(Req::RadioSeeds);
    }
    if now >= app.radio_search.next_refresh {
        if app.radio_search.next_refresh > 0.0 && !app.offline_only {
            app.backend.request(Req::Home(None));
            if app.logged_in {
                app.backend.request(Req::History);
                app.backend.request(Req::Mixes);
            }
        }
        app.radio_search.next_refresh = now + 60.0;
        app.radio_search.dirty = true;
    }
    if app.radio_search.dirty {
        let candidates = if app.offline_only {
            App::offline_tracks("")
        } else {
            let mut tracks = app.history.clone().unwrap_or_default();
            tracks.extend(suggested_tracks(app));
            tracks.extend(
                app.replay_stats
                    .summary(super::replay::ReplayPeriod::ThisMonth)
                    .songs
                    .into_iter()
                    .map(|s| s.track),
            );
            tracks.extend(
                app.radio_search
                    .public_seeds
                    .as_ref()
                    .and_then(|result| result.as_ref().ok())
                    .into_iter()
                    .flatten()
                    .cloned(),
            );
            tracks.retain(|track| !crate::ytm::hide_ai_music_track(track));
            tracks
        };
        app.radio_search.stations = rotate_stations(candidates, &app.radio_search.stations);
        app.radio_search.dirty = false;
    }
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_secs_f64(
            (app.radio_search.next_refresh - now).clamp(0.1, 60.0),
        ));
    let refresh_label = if app.offline_only {
        "Stations use music available on this device"
    } else {
        "Station suggestions refresh every minute"
    };
    ui.label(
        RichText::new(refresh_label)
            .font(theme::regular(12.0))
            .color(theme::text_dim()),
    );
    if widgets::pill(ui, "Randomize stations", Some(icon::SHUFFLE), false).clicked() {
        app.radio_search.dirty = true;
        app.radio_search.next_refresh = now;
        ui.ctx().request_repaint();
    }

    if let Some(track) = app.current().filter(|track| !track.youtube_video) {
        let label = format!("Start radio from {}", track.title);
        if widgets::pill(ui, &label, None, true).clicked() {
            app.actions.push(Action::Radio(track.clone()));
        }
        ui.add_space(14.0);
    }

    if !app.radio_search.stations.is_empty() {
        station_grid(
            ui,
            "Suggested stations",
            &app.radio_search.stations,
            &mut app.actions,
        );
    } else if app.radio_search.seeds_asked && app.radio_search.public_seeds.is_none() {
        ui.add_space(20.0);
        ui.spinner();
    } else if app.radio_search.public_seeds.as_ref().is_some_and(Result::is_err) {
        ui.label(RichText::new("Radio stations couldn't load.").color(theme::text_dim()));
        if widgets::pill(ui, "Try again", None, false).clicked() {
            app.radio_search.public_seeds = None;
            app.backend.request(Req::RadioSeeds);
        }
    } else {
        ui.label(
            RichText::new(if app.offline_only {
                "No downloaded music is available for radio."
            } else {
                "No stations are available yet. Search for a song or start radio from the player."
            })
                .color(theme::text_dim()),
        );
    }

    if app.offline_only {
        ui.add_space(8.0);
        ui.label(RichText::new("Your offline stations use downloaded music and files in your selected media folder.").color(theme::text_dim()));
    } else if !app.logged_in {
        ui.add_space(8.0);
        ui.label(RichText::new("Sign in to see your personalized mixes.").color(theme::text_dim()));
    } else {
        match app.mixes.as_ref() {
            Some(Ok(mixes)) if !mixes.is_empty() => {
                card_row(ui, "radio-mixes", "Your mixes", mixes, &mut app.actions)
            }
            Some(Ok(_)) => {}
            Some(Err(_)) => {
                ui.add_space(14.0);
                ui.label(RichText::new("Couldn't load your mixes.").color(theme::text_dim()));
                if widgets::pill(ui, "Try again", None, false).clicked() {
                    app.mixes = None;
                    app.mixes_asked = true;
                    app.backend.request(Req::Mixes);
                }
            }
            None if !app.mixes_asked => {
                if widgets::pill(ui, "Load your mixes", None, false).clicked() {
                    app.mixes_asked = true;
                    app.backend.request(Req::Mixes);
                }
            }
            None => {
                ui.add_space(18.0);
                ui.spinner();
            }
        }
    }

    ui.add_space(18.0);
    ui.label(
        RichText::new(if app.offline_only {
            "Find music on this device"
        } else {
            "Find a song for your mix"
        })
        .font(theme::bold(20.0))
        .color(theme::text()),
    );
    ui.add_space(8.0);
    let search = &mut app.radio_search;
    let mut submitted = false;
    ui.horizontal(|ui| {
        let field = egui::TextEdit::singleline(&mut search.input)
            .hint_text(if app.offline_only {
                "Search local music"
            } else {
                "Find a song for your mix"
            })
            .desired_width((ui.available_width() - 110.0).clamp(100.0, 380.0));
        let input = ui.add(field);
        submitted = widgets::pill(ui, "Search", None, false).clicked()
            || (input.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)));
        if !search.submitted.is_empty() && widgets::pill(ui, "Clear", None, false).clicked() {
            *search = Search::default();
        }
    });
    if submitted && !search.input.trim().is_empty() {
        search.submitted = search.input.trim().to_owned();
        search.results = None;
        if app.offline_only {
            search.results = Some(Ok(App::offline_tracks(&search.submitted)));
        } else {
            app.backend
                .request(Req::RadioSearch(search.submitted.clone()));
        }
    }

    if search.submitted.is_empty() {
        return;
    }
    let tracks = match &search.results {
        None => {
            ui.spinner();
            return;
        }
        Some(Err(_)) => {
            ui.label("YouTube Music search failed. Try again.");
            return;
        }
        Some(Ok(tracks)) if tracks.is_empty() => {
            ui.label("No songs found.");
            return;
        }
        Some(Ok(tracks)) => tracks,
    };
    if tracks.is_empty() {
        return;
    }
    station_grid(ui, "Search results", tracks, &mut app.actions);
}

fn suggested_tracks(app: &App) -> Vec<Track> {
    let mut seen = HashSet::new();
    app.home
        .iter()
        .flat_map(|home| &home.shelves)
        .flat_map(|shelf| match &shelf.kind {
            ShelfKind::Songs { tracks, .. } => tracks.iter().collect::<Vec<_>>(),
            ShelfKind::Cards(cards) => cards
                .iter()
                .filter_map(|card| match &card.target {
                    Target::Song(track) => Some(track),
                    _ => None,
                })
                .collect(),
        })
        .filter(|track| !track.youtube_video && seen.insert(track.id.as_str()))
        .take(80)
        .cloned()
        .collect()
}

fn rotate_stations(candidates: Vec<Track>, previous: &[Track]) -> Vec<Track> {
    let mut seen = HashSet::new();
    let mut candidates: Vec<_> = candidates
        .into_iter()
        .filter(|t| !t.youtube_video && seen.insert(t.id.clone()))
        .collect();
    super::shuffle(&mut candidates);
    let old: HashSet<_> = previous.iter().map(|t| &t.id).collect();
    candidates.sort_by_key(|t| old.contains(&t.id));
    candidates.truncate(12);
    if candidates.len() > 1 && candidates.first().map(|t| &t.id) == previous.first().map(|t| &t.id)
    {
        candidates.rotate_left(1);
    }
    candidates
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn refreshed_stations_prioritize_unseen_songs_without_duplicates() {
        let track = |id: &str| Track {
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
        };
        let previous = (0..12).map(|i| track(&i.to_string())).collect::<Vec<_>>();
        let mut candidates = previous.clone();
        candidates.extend((12..24).map(|i| track(&i.to_string())));
        candidates.push(track("12"));
        let refreshed = rotate_stations(candidates, &previous);
        assert_eq!(refreshed.len(), 12);
        assert!(refreshed.iter().all(|t| t.id.parse::<u32>().unwrap() >= 12));
        assert_eq!(
            refreshed
                .iter()
                .map(|t| &t.id)
                .collect::<HashSet<_>>()
                .len(),
            12
        );
        let tiny = rotate_stations(vec![track("a"), track("b")], &[track("a"), track("b")]);
        assert_eq!(tiny[0].id, "b");
    }
}

fn station_grid(ui: &mut Ui, title: &str, tracks: &[Track], acts: &mut Vec<Action>) {
    if tracks.is_empty() {
        return;
    }
    ui.add_space(16.0);
    ui.label(
        RichText::new(title)
            .font(theme::bold(22.0))
            .color(theme::text()),
    );
    ui.add_space(10.0);
    const GAP: f32 = 14.0;
    const TARGET: f32 = 220.0;
    let available = ui.available_width();
    let columns = (((available + GAP) / (TARGET + GAP)).floor() as usize).clamp(2, 5);
    let width = ((available - GAP * (columns - 1) as f32) / columns as f32).max(160.0);
    for row in tracks.chunks(columns) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            for track in row {
                station_card(ui, track, width, acts);
            }
            for _ in 0..columns - row.len() {
                ui.allocate_exact_size(vec2(width, width), Sense::hover());
            }
        });
        ui.add_space(GAP);
    }
}

fn station_card(ui: &mut Ui, track: &Track, side: f32, acts: &mut Vec<Action>) {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(side), Sense::click());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let response = widgets::named(response, &format!("Start radio from {}", track.title))
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let hover = theme::anim_bool(
        ui.ctx(),
        response.id.with("hover"),
        response.hovered(),
        0.18,
    );
    let radius = theme::card_radius().min(side * 0.18);
    widgets::paint_cover(
        ui,
        rect,
        &track.thumbs,
        radius,
        1.0 + 0.045 * hover * theme::hover_k(),
    );
    ui.painter().rect_filled(rect, radius, theme::shade(0.56));
    let badge = 36.0;
    let badge_rect =
        egui::Rect::from_min_size(rect.left_top() + vec2(10.0, 10.0), Vec2::splat(badge));
    ui.painter()
        .circle_filled(badge_rect.center(), badge / 2.0, theme::glass(0.42));
    widgets::icon_at(ui, badge_rect.center(), icon::RADIO, 17.0, Color32::WHITE);
    let play_center = rect.right_bottom() - vec2(26.0, 26.0);
    ui.painter()
        .circle_filled(play_center, 20.0 + 2.0 * hover, Color32::WHITE);
    widgets::icon_at(ui, play_center, icon::PLAY, 14.0, Color32::from_gray(18));
    let artist = track.artist_line();
    let title = widgets::galley_wrapped(
        ui,
        &format!(
            "Radio for {}",
            if artist.is_empty() {
                &track.title
            } else {
                &artist
            }
        ),
        theme::semibold(14.0),
        Color32::WHITE,
        side - 24.0,
        2,
    );
    let title_y = rect.bottom() - 14.0 - title.size().y;
    ui.painter()
        .galley(pos2(rect.left() + 12.0, title_y), title, Color32::WHITE);
    let subtitle = widgets::galley_wrapped(
        ui,
        &track.title,
        theme::regular(12.5),
        theme::with_alpha(Color32::WHITE, 0.78),
        side - 24.0,
        1,
    );
    ui.painter().galley(
        pos2(rect.left() + 12.0, title_y - subtitle.size().y - 2.0),
        subtitle,
        theme::with_alpha(Color32::WHITE, 0.78),
    );
    if response.clicked() {
        acts.push(Action::Radio(track.clone()));
    }
}

fn card_row(ui: &mut Ui, id: &str, title: &str, cards: &[Card], acts: &mut Vec<Action>) {
    if cards.is_empty() {
        return;
    }
    let (left, right) = widgets::shelf_header(ui, title, None, None, true);
    let nudge = right as i32 - left as i32;
    let tile = 180.0;
    widgets::h_scroll(ui, id, nudge, cards.len(), tile, 18.0, |ui| {
        ui.spacing_mut().item_spacing.x = 18.0;
        for card in cards {
            widgets::card(ui, card, tile, false, acts);
        }
    });
}
