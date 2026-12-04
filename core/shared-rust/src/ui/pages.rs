use std::collections::HashSet;
use std::sync::atomic::Ordering;

use egui::{Align2, Color32, Rect, RichText, Sense, Ui, Vec2, pos2, vec2};

use super::glyphs;
use super::widgets::{
    self, RowOpts, card, chip, h_scroll, named, paint_cover, pill, shelf_header, track_row,
};
use super::{Action, App, LibTab, Page, Selection};
use crate::backend::compact;
use crate::model::{Card, ShelfKind, Target, Track};
use crate::theme::{self, icon};

const CARD: f32 = 180.0;

fn feed_columns(width: f32, square: bool) -> usize {
    let viewport = width + 260.0;
    match square {
        true if viewport < 1260.0 => 4,
        true if viewport < 1580.0 => 5,
        true => 6,
        false if viewport < 1260.0 => 2,
        false if viewport < 1580.0 => 3,
        false => 4,
    }
}

fn feed_tile(ui: &Ui, square: bool) -> f32 {
    let width = ui.available_width();
    let min = if square { 144.0 } else { 270.0 };
    if width < 1024.0 {
        return min;
    }
    let cols = feed_columns(width, square);
    ((width - 20.0 * (cols - 1) as f32) / cols as f32).max(min)
}

pub fn page(app: &mut App, ui: &mut Ui, now: f64) {
    let t = theme::ease_out(((now - app.page_changed) / 0.32) as f32);
    if t < 1.0 {
        ui.ctx().request_repaint();
    }
    ui.set_opacity(0.15 + 0.85 * t);
    let page = app.page.clone();
    match &page {
        Page::Settings => {
            settings(app, ui, Some(super::SettingsPane::Appearance));
            return;
        }
        Page::Setting(pane) => {
            settings(app, ui, Some(*pane));
            return;
        }
        _ => {}
    }
    let mut area = egui::ScrollArea::vertical()
        .id_salt(("page", &page))
        .auto_shrink(false);
    ui.spacing_mut().scroll.bar_outer_margin += super::titlebar::edge_inset();
    if let Some(y) = super::dev_var("AVEU_SCROLL").and_then(|v| v.parse::<f32>().ok()) {
        area = area.vertical_scroll_offset(y);
    }
    let out = area.show(ui, |ui| {
        ui.set_max_width((ui.available_width() - 20.0).max(0.0));
        ui.add_space(18.0 * (1.0 - t));
        match &page {
            Page::Home => home(app, ui, now),
            Page::New => new(app, ui, now),
            Page::Search(q) => search(app, ui, q, now),
            Page::Mood {
                browse_id,
                params,
                title,
            } if app.offline_only && browse_id == crate::ytm::PODCASTS => {
                offline_podcasts(app, ui, now)
            }
            Page::Mood {
                browse_id,
                params,
                title,
            } => mood(app, ui, browse_id, params.as_ref(), title, now),
            Page::Radio => super::radio::page(app, ui, now),
            Page::Album(id) | Page::Playlist(id) => collection(app, ui, id, now),
            Page::Artist(id) => artist(app, ui, id, now),
            Page::Library(tab) => library(app, ui, *tab, now),
            Page::Downloads => downloads(app, ui, now),
            Page::Settings | Page::Setting(_) => unreachable!("settings pages are rendered above"),
            Page::Transfer => super::transfer::page(app, ui, now),
            Page::Jam => super::jam::page(app, ui),
            Page::Replay => replay_page(app, ui),
        }
        ui.add_space(96.0);
    });
    selection_bar(app, ui.ctx(), &page, out.inner_rect);
    if page == Page::Home {
        let remaining =
            out.content_size.y - (out.state.clamped_offset().y + out.inner_rect.height());
        if let Some(h) = &mut app.home {
            if h.loading_more.is_some_and(|t| now - t > 20.0) {
                h.loading_more = None;
            }
            if remaining < 700.0
                && h.loading_more.is_none()
                && let Some(token) = h.continuation.clone()
            {
                h.loading_more = Some(now);
                app.backend.request(crate::backend::Req::HomeMore(token));
            }
        }
    }
}

pub(super) struct Rows {
    current: Option<String>,
    playing: bool,
    accent: Color32,
    now: f64,
}

impl Rows {
    pub(super) fn new(app: &App, now: f64) -> Self {
        Self {
            current: app.current_id().map(str::to_owned),
            playing: app.playing(),
            accent: app.accent_color(),
            now,
        }
    }

    pub(super) fn opts(
        &self,
        liked: &HashSet<String>,
        t: &Track,
        number: Option<usize>,
        show_album: bool,
    ) -> RowOpts {
        RowOpts {
            number,
            show_album,
            current: self.current.as_deref() == Some(t.id.as_str()),
            playing: self.playing,
            accent: self.accent,
            time: self.now,
            liked: liked.contains(&t.id),
            added_by: None,
            pick: false,
            selected: None,
            remove: None,
            local_playlist_id: None,
        }
    }
}

fn placeholder(app: &mut App, ui: &mut Ui, now: f64, rows: usize, card: f32) {
    if app.load_failed {
        ui.add_space(40.0);
        ui.label(RichText::new("Couldn't load this page").color(theme::text_dim()));
        ui.add_space(12.0);
        if pill(ui, "Try again", None, false).clicked() {
            app.refresh();
        }
    } else {
        widgets::skeleton(ui, now, rows, card);
    }
}

enum CircleGlyph {
    Char(char),
    More,
}

fn circle_action(ui: &mut Ui, glyph: CircleGlyph, name: &str, active: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(38.0), Sense::click());
    let resp = named(resp, name)
        .on_hover_text(name)
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&resp));
    let h = theme::anim_bool(ui.ctx(), resp.id.with("h"), resp.hovered() || open, 0.15);
    let press = if resp.is_pointer_button_down_on() {
        18.3
    } else {
        19.0
    };
    ui.painter()
        .circle_filled(rect.center(), press, theme::glass(0.10 + 0.09 * h));
    let color = theme::lerp_color(theme::text_dim(), theme::text(), h.max(active as u8 as f32));
    match glyph {
        CircleGlyph::Char(g) => widgets::icon_at(ui, rect.center(), g, 16.0, color),
        CircleGlyph::More => {
            for i in -1..=1 {
                ui.painter()
                    .circle_filled(rect.center() + vec2(i as f32 * 5.2, 0.0), 1.8, color);
            }
        }
    }
    resp
}

fn play_pill(ui: &mut Ui, acts: &mut Vec<Action>, target: &Target, tracks: &[Track]) {
    let active = widgets::active_state(ui, target);
    let (label, glyph) = if active == Some(true) {
        ("Pause", icon::PAUSE)
    } else {
        ("Play", icon::PLAY)
    };
    if pill(ui, label, Some(glyph), true).clicked() {
        if active.is_some() {
            acts.push(Action::TogglePlay);
        } else if !tracks.is_empty() {
            acts.push(Action::Play(tracks.to_vec(), 0));
        }
    }
}

fn card_row(ui: &mut Ui, id: &str, title: &str, cards: &[Card], acts: &mut Vec<Action>) {
    card_row_liked(ui, id, title, cards, &HashSet::new(), acts);
}

fn card_row_liked(
    ui: &mut Ui,
    id: &str,
    title: &str,
    cards: &[Card],
    liked: &HashSet<String>,
    acts: &mut Vec<Action>,
) -> bool {
    if cards.is_empty() {
        return false;
    }
    let (l, r) = shelf_header(ui, title, None, None, true);
    let nudge = r as i32 - l as i32;
    let tile = feed_tile(ui, true);
    h_scroll(ui, id, nudge, cards.len(), tile, 20.0, |ui| {
        ui.spacing_mut().item_spacing.x = 20.0;
        for c in cards {
            let is_liked = matches!(&c.target, Target::Song(track) if liked.contains(&track.id));
            card(ui, c, tile, is_liked, acts);
        }
    })
    .1
}

fn editorial_row(
    ui: &mut Ui,
    id: &str,
    title: &str,
    strap: Option<&str>,
    thumb: Option<&str>,
    cards: &[Card],
    liked: &HashSet<String>,
    acts: &mut Vec<Action>,
) -> bool {
    if cards.is_empty() {
        return false;
    }
    let (l, r) = shelf_header(ui, title, strap, thumb, true);
    let nudge = r as i32 - l as i32;
    let tile = feed_tile(ui, false).min(360.0).max(270.0);
    h_scroll(ui, id, nudge, cards.len(), tile, 14.0, |ui| {
        ui.spacing_mut().item_spacing.x = 14.0;
        for c in cards {
            let is_liked = matches!(&c.target, Target::Song(track) if liked.contains(&track.id));
            if c.round {
                card(ui, c, tile, is_liked, acts);
            } else {
                widgets::wide_card(ui, c, tile, is_liked, acts);
            }
        }
    })
    .1
}

#[allow(clippy::too_many_arguments)]
fn song_grid(
    ui: &mut Ui,
    rows_ctx: &Rows,
    liked: &HashSet<String>,
    acts: &mut Vec<Action>,
    id: &str,
    title: &str,
    strap: Option<&str>,
    tracks: &[Track],
    rows: usize,
) -> bool {
    let (l, r) = shelf_header(ui, title, strap, None, true);
    let nudge = r as i32 - l as i32;
    let col_w = feed_tile(ui, false);
    let mut picked = None;
    let (_, reached_end) = h_scroll(
        ui,
        id,
        nudge,
        tracks.len().div_ceil(rows.max(1)),
        col_w,
        20.0,
        |ui| {
            ui.spacing_mut().item_spacing.x = 20.0;
            for (c, col) in tracks.chunks(rows.max(1)).enumerate() {
                ui.allocate_ui(vec2(col_w, rows as f32 * 60.0), |ui| {
                    ui.set_width(col_w);
                    ui.vertical(|ui| {
                        for (i, t) in col.iter().enumerate() {
                            let o = rows_ctx.opts(liked, t, None, false);
                            if track_row(ui, t, &o, acts).clicked() {
                                picked = Some(c * rows + i);
                            }
                        }
                    });
                });
            }
        },
    );
    if let Some(i) = picked {
        acts.push(Action::Radio(tracks[i].clone()));
    }
    reached_end
}

struct ListCtx<'a> {
    sel: &'a mut Selection,
    page: &'a Page,
    own: bool,
    local_playlist_id: Option<&'a str>,
    index_map: Option<&'a [usize]>,
}

#[allow(clippy::too_many_arguments)]
fn list(
    ui: &mut Ui,
    rows: &Rows,
    liked: &HashSet<String>,
    tracks: &[Track],
    show_album: bool,
    number: impl Fn(usize, &Track) -> Option<usize>,
    cx: ListCtx,
    acts: &mut Vec<Action>,
) {
    let ListCtx {
        sel,
        page,
        own,
        local_playlist_id,
        index_map,
    } = cx;
    let selecting = sel.on(page);
    let mods = ui.input(|i| i.modifiers);
    let count = index_map.map_or(tracks.len(), <[usize]>::len);
    widgets::visible_rows(ui, count, |ui, i| {
        let index = index_map.and_then(|map| map.get(i)).copied().unwrap_or(i);
        let Some(t) = tracks.get(index) else { return };
        let o = RowOpts {
            selected: selecting.then(|| sel.rows.contains(&index)),
            remove: own.then_some(index),
            local_playlist_id: local_playlist_id.map(str::to_owned),
            ..rows.opts(liked, t, number(i, t), show_album)
        };
        if track_row(ui, t, &o, acts).clicked() {
            if selecting || mods.command || mods.shift {
                sel.pick(page, index, mods.shift);
            } else {
                acts.push(Action::Play(tracks.to_vec(), index));
            }
        }
    });
}

fn select_pill(ui: &mut Ui, sel: &mut Selection, page: &Page) {
    let on = sel.on(page);
    if pill(
        ui,
        if on { "Done" } else { "Select" },
        Some(icon::LIST_CHECKS),
        false,
    )
    .clicked()
    {
        if on { sel.clear() } else { sel.start(page) }
    }
}

fn selectable<'a>(app: &'a App, page: &Page) -> Option<(std::borrow::Cow<'a, [Track]>, bool)> {
    match page {
        Page::Album(id) | Page::Playlist(id) => app.opened(id).map(|o| &o.c).map(|c| {
            (
                std::borrow::Cow::Borrowed(c.tracks.as_slice()),
                (app.logged_in || app.local_playlist(id).is_some()) && c.owned && !c.is_album,
            )
        }),
        Page::Library(LibTab::Overview | LibTab::Songs) => Some((library_liked_tracks(app).into(), false)),
        Page::Library(LibTab::LocalMusic) => app.local_music.as_deref().map(|tracks| (tracks.into(), false)),
        Page::Library(LibTab::History) => app.history.as_deref().map(|tracks| (tracks.into(), false)),
        Page::Library(LibTab::Uploads) => app.uploads.as_deref().map(|tracks| (tracks.into(), false)),
        _ => None,
    }
}

fn selection_bar(app: &mut App, ctx: &egui::Context, page: &Page, area: Rect) {
    if !app.selection.on(page) {
        return;
    }
    let Some((tracks, own)) = selectable(app, page) else {
        return;
    };
    let n = tracks.len();
    let picked: Vec<Track> = app
        .selection
        .rows
        .iter()
        .filter_map(|&i| tracks.get(i).cloned())
        .collect();
    let all = !picked.is_empty() && picked.len() == n;
    let all_liked = !picked.is_empty() && picked.iter().all(|t| app.liked.contains(&t.id));
    let wide = area.width() > 820.0;
    let button = |ui: &mut Ui, label: &str, glyph: char, primary: bool| {
        if wide {
            pill(ui, label, Some(glyph), primary)
        } else {
            widgets::icon_button(ui, glyph, 18.0, label, false)
        }
    };
    let mut acts = Vec::new();
    let mut toggle_all = false;
    let mut done = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    egui::Area::new(egui::Id::unique("selection-bar"))
        .order(egui::Order::Foreground)
        .pivot(Align2::CENTER_BOTTOM)
        .fixed_pos(pos2(area.center().x, area.bottom() - 18.0))
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(theme::menu_fill())
                .corner_radius(14)
                .inner_margin(egui::Margin {
                    left: 20,
                    right: 10,
                    top: 8,
                    bottom: 8,
                })
                .shadow(egui::epaint::Shadow {
                    offset: [0, 8],
                    blur: 24,
                    spread: 0,
                    color: theme::shade(0.45),
                })
                .show(ui, |ui| {
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let count = if picked.is_empty() {
                            "Select songs".to_owned()
                        } else {
                            format!("{} selected", picked.len())
                        };
                        ui.label(
                            RichText::new(count)
                                .font(theme::semibold(14.0))
                                .color(theme::text()),
                        );
                        ui.add_space(10.0);
                        if !picked.is_empty() {
                            if button(ui, "Add to playlist", icon::LIST_PLUS, true).clicked() {
                                acts.push(Action::AddToPlaylist(picked.clone()));
                            }
                            if own
                                && button(ui, "Remove from playlist", icon::LIST_MINUS, false)
                                    .clicked()
                            {
                                acts.push(Action::RemoveFromPlaylist(
                                    app.selection.rows.iter().copied().collect(),
                                ));
                            }
                            if button(
                                ui,
                                if all_liked { "Remove like" } else { "Like" },
                                icon::HEART,
                                false,
                            )
                            .clicked()
                            {
                                acts.push(Action::LikeMany(picked.clone(), !all_liked));
                            }
                            if button(ui, "Add to queue", icon::LIST_MUSIC, false).clicked() {
                                acts.extend(picked.iter().cloned().map(Action::Enqueue));
                            }
                        }
                        toggle_all = button(
                            ui,
                            if all { "Select none" } else { "Select all" },
                            icon::LIST_CHECKS,
                            false,
                        )
                        .clicked();
                        done |= widgets::icon_button(ui, icon::X, 18.0, "Done selecting", false)
                            .clicked();
                    });
                });
        });
    if toggle_all {
        let page = page.clone();
        app.selection.start(&page);
        if !all {
            app.selection.rows = (0..n).collect();
        }
    }
    if done || !acts.is_empty() {
        app.selection.clear();
    }
    app.actions.extend(acts);
}

fn home(app: &mut App, ui: &mut Ui, now: f64) {
    page_title(ui, "Home");
    if !app.hide_top_picks && !app.offline_only {
        super::home_picks::row(app, ui, now);
    }
    if app
        .home
        .as_ref()
        .is_none_or(|h| app.home_loading && h.shelves.is_empty())
    {
        placeholder(app, ui, now, 3, CARD);
        return;
    }
    let rows = Rows::new(app, now);
    let Some(h) = &app.home else { return };
    if h.shelves.is_empty() {
        ui.add_space(40.0);
        ui.label(RichText::new("Nothing here yet").color(theme::text_dim()));
    }
    let mut more_picks = None;
    let mut shelf_requests = Vec::new();
    let no_videos = app.hide_home_videos;
    let is_video = |c: &crate::model::Card| matches!(&c.target, Target::Song(t) if t.music_video);
    let mut moods_inserted = false;
    for (i, s) in h.shelves.iter().enumerate() {
        if app.hide_quick_picks && s.title == "Quick picks" {
            continue;
        }
        let id = format!("home-{i}-{}", s.title);
        let near_end = match &s.kind {
            ShelfKind::Cards(cards) => {
                let (strap, thumb) = if s.title == "Listen again" {
                    (None, None)
                } else {
                    (s.strapline.as_deref(), s.strap_thumb.as_deref())
                };
                {
                    let (l, r) = shelf_header(ui, &s.title, strap, thumb, true);
                    let nudge = r as i32 - l as i32;
                    let tile = feed_tile(ui, true);
                    let acts = &mut app.actions;
                    let liked = &app.liked;
                    let shown = cards.iter().filter(|c| !(no_videos && is_video(c))).count();
                    h_scroll(ui, &id, nudge, shown, tile, 20.0, |ui| {
                        ui.spacing_mut().item_spacing.x = 20.0;
                        for c in cards.iter().filter(|c| !(no_videos && is_video(c))) {
                            let is_liked =
                                matches!(&c.target, Target::Song(t) if liked.contains(&t.id));
                            card(ui, c, tile, is_liked, acts);
                        }
                    })
                    .1
                }
            }
            ShelfKind::Songs { tracks, rows: n } => {
                let kept: Vec<Track>;
                let tracks = if no_videos {
                    kept = tracks.iter().filter(|t| !t.music_video).cloned().collect();
                    &kept
                } else {
                    tracks
                };
                let reached_end = song_grid(
                    ui,
                    &rows,
                    &app.liked,
                    &mut app.actions,
                    &id,
                    &s.title,
                    s.strapline.as_deref(),
                    tracks,
                    *n,
                );
                if s.title == "Quick picks" && reached_end && !h.picks_loading && !h.picks_expanded
                {
                    more_picks = tracks.last().map(|t| t.id.clone());
                }
                reached_end
            }
        };
        app.shelf_loads
            .offer(ui, s.more.as_ref(), near_end, &mut shelf_requests);
        if !moods_inserted && !app.hide_home_moods && !app.offline_only {
            super::home_picks::moods(ui, &mut app.actions, now, !app.reduce_motion);
            moods_inserted = true;
        }
    }
    if !moods_inserted && !app.hide_home_moods && !app.offline_only {
        super::home_picks::moods(ui, &mut app.actions, now, !app.reduce_motion);
    }
    let loading_more = h.loading_more.is_some();
    if let Some(seed) = more_picks
        && let Some(h) = &mut app.home
    {
        h.picks_loading = true;
        app.backend
            .request(crate::backend::Req::MoreQuickPicks(seed));
    }
    if loading_more {
        widgets::skeleton(ui, now, 1, CARD);
    }
    app.load_shelves(shelf_requests);
}

fn new(app: &mut App, ui: &mut Ui, now: f64) {
    page_title(ui, "Explore");
    if app.explore.is_none() {
        placeholder(app, ui, now, 2, CARD);
        return;
    }
    let rows = Rows::new(app, now);
    let mut shelf_requests = Vec::new();
    let Some(e) = &app.explore else { return };
    if !e.fresh_tracks.is_empty() {
        song_grid(
            ui,
            &rows,
            &app.liked,
            &mut app.actions,
            "explore-fresh-songs",
            "Fresh tracks",
            Some("FROM NEW ALBUMS & SINGLES"),
            &e.fresh_tracks,
            3,
        );
    }
    if !e.shelves.is_empty() && !e.top.is_empty() {
        song_grid(
            ui,
            &rows,
            &app.liked,
            &mut app.actions,
            "explore-trending-songs",
            "Trending songs",
            None,
            &e.top,
            4,
        );
    }
    if e.shelves.is_empty() {
        editorial_row(
            ui,
            "ex-new",
            if app.logged_in {
                "New releases for you"
            } else {
                "Popular new releases"
            },
            None,
            None,
            &e.new_albums,
            &app.liked,
            &mut app.actions,
        );
        if !e.top.is_empty() {
            song_grid(
                ui,
                &rows,
                &app.liked,
                &mut app.actions,
                "ex-top",
                "Top songs",
                None,
                &e.top,
                4,
            );
        }
        card_row_liked(
            ui,
            "ex-charts",
            "Charts",
            &e.charts,
            &app.liked,
            &mut app.actions,
        );
    } else {
        let mut featured_cards_inserted = false;
        for (i, shelf) in e.shelves.iter().enumerate() {
            let id = format!("ex-shelf-{i}-{}", shelf.title);
            let near_end = match &shelf.kind {
                ShelfKind::Cards(cards) if !featured_cards_inserted && !cards.is_empty() => {
                    let near_end = editorial_row(
                        ui,
                        &id,
                        &shelf.title,
                        shelf.strapline.as_deref(),
                        shelf.strap_thumb.as_deref(),
                        cards,
                        &app.liked,
                        &mut app.actions,
                    );
                    featured_cards_inserted = true;
                    near_end
                }
                ShelfKind::Cards(cards) => {
                    card_row_liked(ui, &id, &shelf.title, cards, &app.liked, &mut app.actions)
                }
                ShelfKind::Songs {
                    tracks,
                    rows: count,
                } => song_grid(
                    ui,
                    &rows,
                    &app.liked,
                    &mut app.actions,
                    &id,
                    &shelf.title,
                    shelf.strapline.as_deref(),
                    tracks,
                    *count,
                ),
            };
            app.shelf_loads
                .offer(ui, shelf.more.as_ref(), near_end, &mut shelf_requests);
        }
    }
    if !app.offline_only {
        super::home_picks::moods(ui, &mut app.actions, now, !app.reduce_motion);
    }
    if !app.offline_only
        && let Some(sections) = &app.moods
    {
        for (i, section) in sections.iter().enumerate() {
            mood_shelf(
                ui,
                &format!("ex-moods-{i}"),
                &section.title,
                &section.items,
                &mut app.actions,
            );
        }
    }
    app.load_shelves(shelf_requests);
}

fn mood_shelf(
    ui: &mut Ui,
    id: &str,
    title: &str,
    items: &[crate::model::Mood],
    acts: &mut Vec<Action>,
) {
    if items.is_empty() {
        return;
    }
    const TILE: f32 = 220.0;
    const GAP: f32 = 14.0;
    let (l, r) = shelf_header(ui, title, None, None, true);
    let nudge = r as i32 - l as i32;
    h_scroll(ui, id, nudge, items.len(), TILE, GAP, |ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        for mood in items {
            mood_tile(ui, mood, vec2(TILE, TILE / 1.72), acts);
        }
    });
}

fn mood_tiles(ui: &mut Ui, items: &[crate::model::Mood], acts: &mut Vec<Action>) {
    const GAP: f32 = 14.0;
    let w = ui.available_width();
    let cols = ((w + GAP) / 214.0).floor().max(2.0) as usize;
    let tw = (w - GAP * (cols - 1) as f32) / cols as f32;
    for row in items.chunks(cols) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            for m in row {
                mood_tile(ui, m, vec2(tw, 84.0), acts);
            }
        });
        ui.add_space(GAP);
    }
}

fn mood_tile(ui: &mut Ui, mood: &crate::model::Mood, size: Vec2, acts: &mut Vec<Action>) {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let resp = widgets::named(resp, &mood.title).on_hover_cursor(egui::CursorIcon::PointingHand);
    let h = theme::anim_bool(ui.ctx(), resp.id.with("h"), resp.hovered(), 0.12);
    let base = mood.color.map_or(theme::glass(0.14), |c| {
        Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
    });
    ui.painter().rect_filled(
        rect,
        12.0,
        theme::lerp_color(base, Color32::WHITE, 0.10 * h),
    );
    if let Some(url) = &mood.thumb {
        let img = Rect::from_min_max(
            pos2(rect.right() - rect.width() * 0.72, rect.top()),
            rect.max,
        );
        let uv = Rect::from_min_max(
            pos2(0.0, 0.0),
            pos2(1.0, (img.height() / img.width()).min(1.0)),
        );
        let round = egui::CornerRadius {
            nw: 0,
            sw: 0,
            ne: 12,
            se: 12,
        };
        egui::Image::new(format!("gray:{url}"))
            .uv(uv)
            .corner_radius(round)
            .tint(base)
            .paint_at(ui, img);
        ui.painter()
            .rect_filled(img, round, theme::with_alpha(base, 0.25));
        let (mid, foot, dark) = (
            rect.top() + rect.height() * 0.45,
            rect.bottom() - 12.0,
            theme::shade(0.28),
        );
        let mut mesh = egui::Mesh::default();
        for (y, c) in [(mid, Color32::TRANSPARENT), (foot, dark)] {
            mesh.colored_vertex(pos2(rect.left(), y), c);
            mesh.colored_vertex(pos2(rect.right(), y), c);
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(1, 3, 2);
        ui.painter().add(mesh);
        let strip = Rect::from_min_max(pos2(rect.left(), foot), rect.max);
        ui.painter().rect_filled(
            strip,
            egui::CornerRadius {
                nw: 0,
                ne: 0,
                sw: 12,
                se: 12,
            },
            dark,
        );
    }
    let light = mood.thumb.is_none()
        && 0.2126 * f32::from(base.r())
            + 0.7152 * f32::from(base.g())
            + 0.0722 * f32::from(base.b())
            > 160.0;
    let ink = if light {
        Color32::from_rgb(18, 18, 18)
    } else {
        Color32::WHITE
    };
    let g = widgets::galley_wrapped(ui, &mood.title, theme::bold(16.0), ink, size.x - 28.0, 2);
    ui.painter().galley(
        pos2(rect.left() + 14.0, rect.bottom() - 12.0 - g.size().y),
        g,
        ink,
    );
    if resp.clicked() {
        acts.push(Action::Go(Page::Mood {
            browse_id: mood.browse_id.clone(),
            params: mood.params.clone(),
            title: mood.title.clone(),
        }));
    }
}

fn mood(
    app: &mut App,
    ui: &mut Ui,
    browse_id: &str,
    params: Option<&String>,
    title: &str,
    now: f64,
) {
    let page = app
        .mood
        .as_ref()
        .filter(|m| m.browse_id == browse_id && m.params.as_ref() == params);
    page_title(ui, page.and_then(|m| m.title.as_deref()).unwrap_or(title));
    let Some(m) = page else {
        placeholder(app, ui, now, 2, CARD);
        return;
    };
    let rows = Rows::new(app, now);
    if m.shelves.is_empty() {
        ui.add_space(18.0);
        ui.label(RichText::new("Nothing here yet").color(theme::text_dim()));
    }
    let mut requests = Vec::new();
    for (i, s) in m.shelves.iter().enumerate() {
        let id = format!("mood-{i}-{}", s.title);
        let near_end = match &s.kind {
            ShelfKind::Cards(cards) => {
                card_row_liked(ui, &id, &s.title, cards, &app.liked, &mut app.actions)
            }
            ShelfKind::Songs { tracks, rows: n } => song_grid(
                ui,
                &rows,
                &app.liked,
                &mut app.actions,
                &id,
                &s.title,
                s.strapline.as_deref(),
                tracks,
                *n,
            ),
        };
        app.shelf_loads
            .offer(ui, s.more.as_ref(), near_end, &mut requests);
    }
    app.load_shelves(requests);
}

fn youtube_results(app: &mut App, ui: &mut Ui, q: &str, pick: bool, now: f64) {
    let q = q.trim();
    let have = app.youtube_results.as_ref().filter(|(k, _)| k == q);
    if have.is_none() && app.youtube_asked != q {
        app.youtube_asked = q.to_owned();
        app.backend
            .request(crate::backend::Req::YoutubeSearch(q.to_owned()));
    }
    ui.add_space(14.0);
    let Some((_, found)) = have else {
        placeholder(app, ui, now, 2, CARD);
        return;
    };
    let tracks = match found {
        Ok(t) if t.is_empty() => {
            ui.label(
                RichText::new("No results")
                    .font(theme::bold(20.0))
                    .color(theme::text()),
            );
            return;
        }
        Ok(t) => t.clone(),
        Err(_) => {
            ui.label(RichText::new("Couldn't search YouTube").color(theme::text_dim()));
            ui.add_space(10.0);
            if widgets::pill(ui, "Retry", None, false).clicked() {
                app.youtube_results = None;
                app.youtube_asked.clear();
            }
            return;
        }
    };
    let rows = Rows::new(app, now);
    let acts = &mut app.actions;
    for (i, t) in tracks.iter().enumerate() {
        let o = RowOpts {
            pick,
            ..rows.opts(&app.liked, t, None, true)
        };
        if track_row(ui, t, &o, acts).clicked() {
            if pick {
                acts.push(Action::TransferPick(t.clone()));
            } else if crate::motion::supported() {
                acts.push(Action::Play(tracks.clone(), i));
            } else {
                widgets::watch_on_youtube(ui, t);
            }
        }
    }
}

pub(super) fn page_title(ui: &mut Ui, title: &str) {
    ui.add_space(18.0);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::hover());
    ui.painter().text(
        pos2(rect.left(), rect.center().y),
        Align2::LEFT_CENTER,
        title,
        theme::bold(34.0),
        theme::text(),
    );
}

fn search(app: &mut App, ui: &mut Ui, q: &str, now: f64) {
    let pick = super::transfer::pick_banner(app, ui);
    page_title(ui, "Search");
    ui.add_space(10.0);
    if app.search_synced != q {
        app.search_synced = q.to_owned();
        app.search_text = q.trim().to_owned();
    }
    super::shell::search_field(app, ui, ui.available_width().min(560.0));
    if app.offline_only {
        let query = app.search_text.trim().to_owned();
        if query.is_empty() {
            ui.add_space(22.0);
            recent_searches(ui, app);
            ui.add_space(18.0);
            ui.label(
                RichText::new("On this device")
                    .font(theme::bold(22.0))
                    .color(theme::text()),
            );
        }
        let tracks = App::offline_tracks(&query);
        offline_track_results(app, ui, &tracks, now, pick);
        return;
    }
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        if widgets::chip(ui, "All", !app.search_addons_only && !app.search_youtube).clicked()
            && (app.search_addons_only || app.search_youtube)
        {
            app.search_addons_only = false;
            app.search_youtube = false;
            if !q.is_empty() && app.search.as_ref().is_none_or(|result| result.query != q) {
                app.backend.request(crate::backend::Req::Search(q.to_owned()));
            }
        }
        if widgets::chip(ui, "Add-ons", app.search_addons_only).clicked() {
            app.search_addons_only = true;
            app.search_youtube = false;
            app.suggestions = Default::default();
            app.suggest_due = None;
        }
        if app.youtube_search && widgets::chip(ui, "YouTube", app.search_youtube).clicked() {
            app.search_addons_only = false;
            app.search_youtube = true;
        }
    });
    if q.trim().is_empty() && app.search_addons_only {
        ui.add_space(18.0);
        ui.label(RichText::new("Search tracks from enabled add-ons.").color(theme::text_dim()));
        return;
    }
    if q.trim().is_empty() {
        ui.add_space(26.0);
        recent_searches(ui, app);
        if let Some(sections) = &app.moods {
            let mut seen = HashSet::new();
            let tiles: Vec<crate::model::Mood> = sections
                .iter()
                .flat_map(|s| &s.items)
                .filter(|m| seen.insert((m.browse_id.clone(), m.params.clone())))
                .cloned()
                .collect();
            ui.add_space(30.0);
            ui.label(
                RichText::new("Browse all")
                    .font(theme::bold(22.0))
                    .color(theme::text()),
            );
            ui.add_space(12.0);
            mood_tiles(ui, &tiles, &mut app.actions);
        }
        return;
    }
    if app.search_youtube {
        return youtube_results(app, ui, q, pick, now);
    }
    if !pick && app.addon_search_asked.as_deref() != Some(q) {
        app.addon_search_asked = Some(q.to_owned());
        app.addon_search_results = None;
        app.backend.request(crate::backend::Req::AddonSearch(q.to_owned()));
    }
    let addons = app.addon_search_results.as_ref().filter(|(query, _)| query == q).map(|(_, tracks)| tracks);
    if app.search_addons_only && !pick {
        match addons {
            Some(Ok(tracks)) if !tracks.is_empty() => search_song_list(app, ui, tracks.clone(), now),
            Some(Ok(_)) => { ui.label("No add-on results"); }
            Some(Err(message)) => { ui.label(message); }
            None => placeholder(app, ui, now, 2, CARD),
        }
        return;
    }
    let has_addons = matches!(addons, Some(Ok(tracks)) if !tracks.is_empty()) && !pick;
    let Some(r) = app.search.as_ref().filter(|result| result.query == q) else {
        if let Some(Ok(tracks)) = addons.filter(|_| has_addons) {
            search_song_list(app, ui, tracks.clone(), now);
        } else {
            ui.add_space(14.0);
            placeholder(app, ui, now, 2, CARD);
        }
        return;
    };
    let tracks = mixed_search_tracks(&r.tracks, match addons {
        Some(Ok(tracks)) if !pick => tracks,
        _ => &[],
    });
    let rows = Rows::new(app, now);
    let acts = &mut app.actions;
    let liked = &app.liked;
    if !pick && addons.is_none() && r.tracks.is_empty() && r.artists.is_empty() && r.albums.is_empty() && r.playlists.is_empty() {
        placeholder(app, ui, now, 2, CARD);
        return;
    }
    if tracks.is_empty() && r.artists.is_empty() && r.albums.is_empty() && r.playlists.is_empty()
    {
        ui.add_space(18.0);
        ui.label(
            RichText::new("No results")
                .font(theme::bold(20.0))
                .color(theme::text()),
        );
        return;
    }
    ui.add_space(14.0);
    ui.horizontal_top(|ui| {
        if let Some(top) = r
            .artists
            .first()
            .filter(|a| a.title.eq_ignore_ascii_case(q.trim()))
        {
            top_result(ui, top, false, acts);
        } else if let Some(t) = tracks.first() {
            let c = Card {
                title: t.title.clone(),
                subtitle: format!("Song • {}", t.artist_line()),
                thumbs: t.thumbs.clone(),
                target: Target::Song(t.clone()),
                round: false,
                links: t.artists.clone(),
            };
            top_result(ui, &c, pick, acts);
        }
        ui.add_space(24.0);
        ui.vertical(|ui| {
            ui.label(RichText::new("Songs").font(theme::bold(24.0)));
            ui.add_space(8.0);
            for (i, t) in tracks.iter().take(4).enumerate() {
                let o = RowOpts {
                    pick,
                    added_by: addon_marker(t),
                    ..rows.opts(liked, t, None, false)
                };
                if track_row(ui, t, &o, acts).clicked() {
                    acts.push(if pick {
                        Action::TransferPick(t.clone())
                    } else {
                        Action::Play(tracks.clone(), i)
                    });
                }
            }
        });
    });
    card_row(ui, "s-artists", "Artists", &r.artists, acts);
    card_row(ui, "s-albums", "Albums", &r.albums, acts);
    if tracks.len() > 4 {
        ui.add_space(26.0);
        ui.label(RichText::new("More songs").font(theme::bold(24.0)));
        ui.add_space(10.0);
        for (i, t) in tracks.iter().enumerate().skip(4) {
            let o = RowOpts {
                pick,
                added_by: addon_marker(t),
                ..rows.opts(liked, t, None, true)
            };
            if track_row(ui, t, &o, acts).clicked() {
                acts.push(if pick {
                    Action::TransferPick(t.clone())
                } else {
                    Action::Play(tracks.clone(), i)
                });
            }
        }
    }
    card_row(ui, "s-pl", "Playlists", &r.playlists, acts);
}

fn addon_marker(track: &Track) -> Option<String> {
    track.id.starts_with("addon:").then(|| "Add-on".to_owned())
}

fn mixed_search_tracks(catalog: &[Track], addons: &[Track]) -> Vec<Track> {
    let key = |track: &Track| (track.title.trim().to_lowercase(), track.artist_line().trim().to_lowercase());
    let mut seen: HashSet<_> = catalog.iter().map(key).collect();
    let mut addons = addons.iter().filter(|track| seen.insert(key(track)));
    let mut mixed = Vec::with_capacity(catalog.len() + addons.size_hint().1.unwrap_or(0));
    for track in catalog {
        mixed.push(track.clone());
        mixed.extend(addons.next().cloned());
    }
    mixed.extend(addons.cloned());
    mixed
}

fn search_song_list(app: &mut App, ui: &mut Ui, tracks: Vec<Track>, now: f64) {
    ui.add_space(12.0);
    let rows = Rows::new(app, now);
    widgets::visible_rows(ui, tracks.len(), |ui, index| {
        let track = &tracks[index];
        let opts = RowOpts { added_by: addon_marker(track), ..rows.opts(&app.liked, track, None, true) };
        if track_row(ui, track, &opts, &mut app.actions).clicked() {
            app.actions.push(Action::Play(tracks.clone(), index));
        }
    });
}

fn offline_podcasts(app: &mut App, ui: &mut Ui, now: f64) {
    page_title(ui, "Podcasts");
    ui.label(
        RichText::new("Saved audio and video files available on this device")
            .font(theme::regular(13.0))
            .color(theme::text_dim()),
    );
    ui.add_space(12.0);
    let tracks = App::offline_tracks("");
    offline_track_results(app, ui, &tracks, now, false);
}

fn offline_track_results(app: &mut App, ui: &mut Ui, tracks: &[Track], now: f64, pick: bool) {
    if tracks.is_empty() {
        ui.add_space(18.0);
        ui.label(RichText::new("No matching media is available offline. Download music or add files to your selected media folder.").color(theme::text_dim()));
        return;
    }
    let rows = Rows::new(app, now);
    let liked = &app.liked;
    let acts = &mut app.actions;
    for (index, track) in tracks.iter().enumerate() {
        let opts = RowOpts {
            pick,
            ..rows.opts(liked, track, None, true)
        };
        if track_row(ui, track, &opts, acts).clicked() {
            acts.push(if pick {
                Action::TransferPick(track.clone())
            } else {
                Action::Play(tracks.to_vec(), index)
            });
        }
    }
}

fn recent_searches(ui: &mut Ui, app: &mut App) {
    if app.recent_searches.is_empty() {
        ui.label(
            RichText::new("Search for artists, songs, albums and playlists.")
                .font(theme::regular(15.0))
                .color(theme::text_dim()),
        );
        return;
    }
    let mut clear = false;
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("Recently Searched")
                .font(theme::bold(22.0))
                .color(theme::text()),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            clear = pill(ui, "Clear recent searches", None, false).clicked();
        });
    });
    if clear {
        app.recent_searches.clear();
        app.suggest_cache.clear();
        app.suggestions = Default::default();
        app.suggest_sel = None;
        return;
    }
    ui.add_space(12.0);
    let w = ui.available_width().min(620.0);
    let recents = app.recent_searches.clone();
    let mut remove = None;
    for (i, r) in recents.iter().enumerate() {
        let (rect, resp) = ui.allocate_exact_size(vec2(w, 64.0), Sense::click());
        let resp = named(resp, &r.title).on_hover_cursor(egui::CursorIcon::PointingHand);
        let h = theme::anim_bool(ui.ctx(), resp.id.with("h"), resp.contains_pointer(), 0.12);
        ui.painter()
            .rect_filled(rect, 10.0, theme::glass(0.05 + 0.06 * h));
        let art = Rect::from_min_size(rect.left_top() + vec2(8.0, 8.0), Vec2::splat(48.0));
        let radius = if r.round { 24.0 } else { 6.0 };
        match r.thumb.as_deref().filter(|u| !u.is_empty()) {
            Some(url) => {
                let thumbs = [crate::model::Thumb {
                    url: url.to_owned(),
                    width: 300,
                    height: 300,
                }];
                paint_cover(ui, art, &thumbs, radius, 1.0);
            }
            None => {
                ui.painter().rect_filled(art, radius, theme::glass(0.1));
            }
        }
        let x = art.right() + 14.0;
        widgets::text_at(
            ui,
            pos2(x, rect.center().y - 17.0),
            &r.title,
            theme::semibold(15.0),
            theme::text(),
            rect.right() - x - 12.0,
        );
        widgets::text_at(
            ui,
            pos2(x, rect.center().y + 4.0),
            &r.subtitle,
            theme::regular(13.0),
            theme::text_dim(),
            rect.right() - x - 12.0,
        );
        egui::Popup::context_menu(&resp).show(|ui| {
            ui.set_min_width(200.0);
            if ui.button("Remove from Recently Searched").clicked() {
                remove = Some(i);
                ui.close();
            }
        });
        if resp.clicked() {
            app.actions.push(match &r.target {
                Some(t) => Action::Open(t.clone()),
                None => Action::Go(Page::Search(r.query.clone())),
            });
        }
        ui.add_space(6.0);
    }
    if let Some(i) = remove {
        app.recent_searches.remove(i);
    }
}

fn top_result(ui: &mut Ui, c: &Card, pick: bool, acts: &mut Vec<Action>) {
    ui.vertical(|ui| {
        ui.label(RichText::new("Top result").font(theme::bold(24.0)));
        ui.add_space(8.0);
        let (rect, resp) = ui.allocate_exact_size(vec2(420.0, 236.0), Sense::click());
        let resp = named(resp, &c.title).on_hover_cursor(egui::CursorIcon::PointingHand);
        let h = theme::anim_bool(ui.ctx(), resp.id.with("h"), resp.contains_pointer(), 0.2);
        ui.painter()
            .rect_filled(rect, 14.0, theme::glass(0.07 + 0.05 * h));
        let img = Rect::from_min_size(rect.min + vec2(20.0, 20.0), Vec2::splat(110.0));
        paint_cover(
            ui,
            img,
            &c.thumbs,
            if c.round { 55.0 } else { theme::card_radius() },
            1.0,
        );
        let x = rect.left() + 20.0;
        widgets::text_at(
            ui,
            pos2(x, img.bottom() + 16.0),
            &c.title,
            theme::bold(26.0),
            theme::text(),
            rect.width() - 40.0,
        );
        widgets::linked_text(
            ui,
            pos2(x, img.bottom() + 52.0),
            &c.subtitle,
            &c.links,
            theme::regular(14.0),
            theme::text_dim(),
            rect.width() - 40.0,
            acts,
        );
        let pc = rect.right_bottom() + vec2(-44.0, -44.0 + 6.0 * (1.0 - h));
        let pr = Rect::from_center_size(pc, Vec2::splat(52.0));
        let active = widgets::active_state(ui, &c.target);
        let playing = active == Some(true);
        let label = format!("{} {}", if playing { "Pause" } else { "Play" }, c.title);
        let p = named(
            ui.interact(pr, resp.id.with("play"), Sense::click()),
            &label,
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand);
        ui.painter()
            .circle_filled(pc, 26.0, theme::with_alpha(Color32::WHITE, 0.4 + 0.6 * h));
        let nudge = if playing { 0.0 } else { 1.5 };
        widgets::play_pause_glyph(
            ui,
            pc + vec2(nudge, 0.0),
            10.0,
            Color32::from_gray(15),
            playing,
        );
        if p.clicked() {
            acts.push(match &c.target {
                _ if active.is_some() => Action::TogglePlay,
                Target::Song(t) => Action::Radio(t.clone()),
                t => Action::PlayCollection(t.clone(), false),
            });
        } else if resp.clicked() {
            acts.push(match &c.target {
                Target::Song(t) if pick => Action::TransferPick(t.clone()),
                t => Action::Open(t.clone()),
            });
        }
    });
}

fn collection(app: &mut App, ui: &mut Ui, id: &str, now: f64) {
    if app.opened(id).is_none() {
        placeholder(app, ui, now, 1, 232.0);
        return;
    }
    let rows = Rows::new(app, now);
    let (release, artist) = match app.opened(id) {
        Some(o) => (
            o.c.title.clone(),
            o.c.artists
                .first()
                .map(|a| a.name.clone())
                .unwrap_or_else(|| o.c.byline()),
        ),
        None => (String::new(), String::new()),
    };
    let px = (232.0 * ui.ctx().pixels_per_point()).round().max(256.0) as u32;
    let sprite = app.album_canvas(ui.ctx(), &release, &artist, px);
    let local_playlist = app.local_playlist(id).is_some();
    let downloaded = crate::downloads::original_collection_id(id).is_some();
    let Some(o) = app.lists.get(id) else { return };
    let (c, more) = (&o.c, app.receiving(id));
    let (account, profile) = app.library_scope();
    let acts = &mut app.actions;
    let tracks = &c.tracks;
    let is_album = c.is_album;
    let filter_on = app.coll_search.as_ref().is_some_and(|(fid, _)| fid == id);
    let selecting = app.selection.on(&app.page);
    let mut toggle_search = false;
    let mut start_select = false;
    let mut stop_select = false;
    ui.add_space(18.0);
    ui.horizontal_top(|ui| {
        let (img, _) = ui.allocate_exact_size(Vec2::splat(232.0), Sense::hover());
        widgets::soft_shadow(ui, img, 10.0, 40.0, 0.5);
        paint_cover(ui, img, &c.thumbs, theme::card_radius() + 2.0, 1.0);
        if let Some(s) = &sprite {
            widgets::paint_motion(ui, img, theme::card_radius() + 2.0, s);
        }
        ui.add_space(26.0);
        ui.vertical(|ui| {
            ui.set_max_width(ui.available_width().min(760.0));
            ui.add_space(24.0);
            ui.label(
                RichText::new(if is_album { "ALBUM" } else { "PLAYLIST" })
                    .font(theme::semibold(12.0))
                    .color(theme::text_dim()),
            );
            ui.label(
                RichText::new(&c.title)
                    .font(theme::bold(40.0))
                    .color(theme::text()),
            );
            ui.add_space(2.0);
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::hover());
            widgets::linked_text(
                ui,
                r.min,
                &c.byline(),
                &c.artists,
                theme::regular(15.0),
                theme::text_dim(),
                r.width(),
                acts,
            );
            let total: u32 = tracks.iter().filter_map(|t| t.duration).sum();
            if total > 0 {
                ui.label(
                    RichText::new(format!("{} songs • {} min", tracks.len(), total / 60))
                        .font(theme::regular(13.5))
                        .color(theme::text_faint()),
                );
            }
            if let Some(d) = c.description.as_deref().filter(|d| !d.trim().is_empty()) {
                ui.add_space(6.0);
                let g = widgets::galley_wrapped(
                    ui,
                    d.trim(),
                    theme::regular(13.5),
                    theme::text_dim(),
                    ui.available_width(),
                    2,
                );
                ui.label(g);
            }
            ui.add_space(16.0);
            let target = if is_album {
                Target::Album(id.to_owned())
            } else {
                Target::Playlist(id.to_owned())
            };
            let auto = matches!(id, "LM" | "SE");
            let remote_saved = app.library.as_ref().is_some_and(|l| {
                let cards = if is_album { &l.albums } else { &l.playlists };
                cards.iter().any(|card| card.target == target)
            });
            let saved = app
                .local_library
                .collection_saved(id, account.as_deref(), profile.as_deref())
                .unwrap_or(remote_saved);
            let save_id = if downloaded {
                None
            } else if is_album {
                c.save_id.clone()
            } else {
                (!c.owned).then(|| id.to_owned())
            };
            let owned = !is_album && c.owned;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(10.0, 0.0);
                play_pill(ui, acts, &target, tracks);
                if circle_action(ui, CircleGlyph::Char(icon::SHUFFLE), "Shuffle", false).clicked()
                    && !tracks.is_empty()
                {
                    let mut t = tracks.clone();
                    super::shuffle(&mut t);
                    acts.push(Action::Play(t, 0));
                }
                if !downloaded && !tracks.is_empty()
                    && circle_action(ui, CircleGlyph::Char(icon::DOWNLOAD), "Download", false)
                        .clicked()
                {
                    let targets = if local_playlist {
                        tracks.iter().cloned().map(Target::Song).collect()
                    } else {
                        vec![target.clone()]
                    };
                    acts.push(Action::DownloadAll(c.title.clone(), targets));
                }
                if circle_action(
                    ui,
                    CircleGlyph::Char(icon::SEARCH),
                    "Search in this list",
                    filter_on,
                )
                .clicked()
                {
                    toggle_search = true;
                }
                let more = circle_action(ui, CircleGlyph::More, "More", false);
                egui::Popup::menu(&more).show(|ui| {
                    ui.set_width(226.0);
                    ui.add_space(3.0);
                    if let Some(first) = tracks.first()
                        && widgets::menu_action(ui, Some(icon::RADIO), "Start radio")
                    {
                        acts.push(Action::Radio(first.clone()));
                    }
                    if let Some(save_id) = save_id.clone()
                        && widgets::menu_action(
                            ui,
                            Some(icon::LIBRARY),
                            if saved {
                                "Remove from library"
                            } else {
                                "Save to library"
                            },
                        )
                    {
                        acts.push(Action::SaveCollection(save_id, !saved));
                    }
                    if (app.logged_in || local_playlist) && !auto && !tracks.is_empty() {
                        if widgets::menu_action(
                            ui,
                            Some(icon::LIST_CHECKS),
                            if selecting {
                                "Done selecting"
                            } else {
                                "Select"
                            },
                        ) {
                            if selecting {
                                stop_select = true
                            } else {
                                start_select = true
                            }
                        }
                    }
                    if app.logged_in && !auto && (save_id.is_some() || owned) {
                        ui.separator();
                    }
                    if owned {
                        if widgets::menu_action(ui, Some(icon::MUSIC), "Edit playlist") {
                            acts.push(Action::EditPlaylist);
                        }
                        if !local_playlist
                            && widgets::menu_action(ui, Some(icon::USERS), "Collaborate")
                        {
                            acts.push(Action::Collaborate);
                        }
                        if widgets::menu_action(ui, Some(icon::TRASH_2), "Delete playlist") {
                            acts.push(Action::DeletePlaylist);
                        }
                    }
                    if app.logged_in && !auto && !owned && save_id.is_none() {
                        ui.separator();
                    }
                    if widgets::menu_action(ui, Some(icon::LINK), "Share") {
                        acts.push(Action::Share(target.clone()));
                    }
                    ui.add_space(3.0);
                });
            });
            if toggle_search {
                let closing = app.coll_search.as_ref().is_some_and(|(fid, _)| fid == id);
                app.coll_search = (!closing).then(|| (id.to_owned(), String::new()));
            }
            if start_select {
                app.selection.start(&app.page);
            }
            if stop_select {
                app.selection.clear();
            }
        });
    });
    let mut dismiss_search = false;
    if let Some((fid, query)) = &mut app.coll_search
        && fid == id
    {
        ui.add_space(14.0);
        let (rect, _) =
            ui.allocate_exact_size(vec2(ui.available_width().min(420.0), 40.0), Sense::hover());
        ui.painter().rect_filled(rect, 20.0, theme::glass(0.09));
        widgets::icon_at(
            ui,
            pos2(rect.left() + 20.0, rect.center().y),
            icon::SEARCH,
            16.0,
            theme::text_dim(),
        );
        let clearable = !query.is_empty();
        let inner = Rect::from_min_max(
            pos2(rect.left() + 40.0, rect.top() + 4.0),
            pos2(
                rect.right() - if clearable { 40.0 } else { 16.0 },
                rect.bottom() - 4.0,
            ),
        );
        let edit = ui.put(
            inner,
            egui::TextEdit::singleline(query)
                .hint_text(egui::RichText::new("Search in this list").color(theme::text_faint()))
                .font(theme::regular(14.0))
                .align(egui::Align2::LEFT_CENTER)
                .frame(egui::Frame::NONE)
                .desired_width(inner.width()),
        );
        if toggle_search {
            edit.request_focus();
        } else if !edit.has_focus() && query.is_empty() {
            dismiss_search = true;
        }
        if clearable {
            let x = Rect::from_center_size(
                pos2(rect.right() - 20.0, rect.center().y),
                Vec2::splat(26.0),
            );
            let resp = named(
                ui.interact(x, ui.scope_id().with("coll-clear"), Sense::click()),
                "Clear search",
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
            widgets::icon_at(ui, x.center(), icon::X, 14.0, theme::text_dim());
            if resp.clicked() {
                query.clear();
            }
        }
        ui.add_space(18.0);
    } else {
        ui.add_space(26.0);
    }
    if dismiss_search {
        app.coll_search = None;
    }
    let needle = app
        .coll_search
        .as_ref()
        .filter(|(fid, _)| fid == id)
        .map(|(_, q)| q.trim().to_lowercase())
        .unwrap_or_default();
    let indices = filtered_track_indices(tracks, &needle);
    let number = |i: usize, t: &Track| is_album.then(|| t.track_nr.map_or(i + 1, |n| n as usize));
    let own = (app.logged_in || local_playlist) && c.owned && !is_album;
    list(
        ui,
        &rows,
        &app.liked,
        tracks,
        !is_album,
        number,
        ListCtx {
            sel: &mut app.selection,
            page: &app.page,
            own,
            local_playlist_id: local_playlist.then_some(id),
            index_map: Some(&indices),
        },
        acts,
    );
    if more {
        widgets::skeleton_rows(ui, now, 3);
    }
}

fn wordmark(ui: &Ui, base: egui::Pos2, logo: &crate::apple::LogoSrc, max_w: f32) -> bool {
    let aspect = logo.w.max(1) as f32 / logo.h.max(1) as f32;
    let mut size = vec2(72.0 * aspect, 72.0);
    if size.x > max_w {
        size = vec2(max_w, max_w / aspect);
    }
    let url = logo.at_height((size.y * 2.0) as u32);
    let ready = matches!(
        egui::Image::new(url.as_str()).load_for_size(ui.ctx(), size),
        Ok(egui::load::TexturePoll::Ready { .. })
    );
    if ready {
        let rect = Rect::from_min_size(pos2(base.x, base.y - 40.0 - size.y), size);
        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        widgets::paint_remote(ui, &url, rect, 0.0, uv, Color32::WHITE);
    }
    ready
}

fn artist(app: &mut App, ui: &mut Ui, id: &str, now: f64) {
    if app.artist.as_ref().is_none_or(|a| a.id != id) {
        placeholder(app, ui, now, 2, CARD);
        return;
    }
    let rows = Rows::new(app, now);
    let accent = app.accent_color();
    let apple = app.apple_artists.get(id).and_then(|o| o.clone());
    let name = apple.as_ref().map(|x| x.name.clone()).unwrap_or_else(|| {
        app.artist
            .as_ref()
            .map(|a| a.name.clone())
            .unwrap_or_default()
    });
    if apple.is_none() {
        let key = format!("artist:{id}");
        let cooling = app
            .apple_missed
            .get(&key)
            .is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(120));
        if !cooling && app.apple_waiting.insert(key) {
            app.backend.request(crate::backend::Req::AppleArtist {
                id: id.to_owned(),
                name: name.clone(),
            });
        }
    }
    let signature = app.signature_texture(ui.ctx(), &name);
    let Some(a) = &app.artist else { return };
    let (account, profile) = app.library_scope();
    let local_followed =
        app.local_library
            .artist_followed(id, account.as_deref(), profile.as_deref());
    let can_follow = app.logged_in || app.library_writes_deferred();
    let acts = &mut app.actions;
    let top = &a.top;
    let w = ui.available_width();
    let hero_h = (w * 0.34).clamp(240.0, 380.0);
    let (hero, _) = ui.allocate_exact_size(vec2(w, hero_h), Sense::hover());
    if let Some(t) = a.banner.iter().max_by_key(|t| t.width) {
        let img_ratio = if t.height > 0 {
            t.width as f32 / t.height as f32
        } else {
            16.0 / 9.0
        };
        let vis_h = (img_ratio / (w / hero_h)).min(1.0);
        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, vis_h));
        ui.painter().rect_filled(hero, 14.0, theme::glass(0.07));
        widgets::paint_remote(ui, &t.url, hero, 14.0, uv, Color32::WHITE);
    } else {
        ui.painter()
            .rect_filled(hero, 14.0, theme::with_alpha(accent, 0.25));
    }
    super::shell::vgradient(
        ui.painter(),
        Rect::from_min_max(pos2(hero.left(), hero.center().y - 40.0), hero.max),
        Color32::TRANSPARENT,
        theme::shade(0.85),
    );
    let base = hero.left_bottom() + vec2(28.0, -30.0);
    let drawn = apple
        .as_ref()
        .and_then(|x| x.logo.as_ref())
        .is_some_and(|logo| wordmark(ui, base, logo, w * 0.62));
    if !drawn {
        match &signature {
            Some(tex) => {
                let tex_size = tex.size_vec2();
                let aspect = tex_size.x / tex_size.y.max(1.0);
                let mut size = vec2(96.0 * aspect, 96.0);
                let max_w = (w * 0.42).min(340.0);
                if size.x > max_w {
                    size = vec2(max_w, max_w / aspect);
                }
                let rect = Rect::from_min_size(pos2(base.x, base.y - 40.0 - size.y), size);
                ui.painter().text(
                    pos2(base.x, rect.top() - 8.0),
                    Align2::LEFT_BOTTOM,
                    format!("Signed by {name}"),
                    theme::regular(12.0),
                    Color32::from_white_alpha(199),
                );
                let tex = egui::load::SizedTexture::from_handle(tex);
                egui::Image::from_texture(tex)
                    .uv(Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)))
                    .paint_at(ui, rect);
            }
            None => {
                ui.painter().text(
                    base - vec2(0.0, 44.0),
                    Align2::LEFT_BOTTOM,
                    &name,
                    theme::bold(58.0),
                    Color32::WHITE,
                );
            }
        }
    }
    if let Some(s) = a.subscribers {
        ui.painter().text(
            base - vec2(0.0, 18.0),
            Align2::LEFT_BOTTOM,
            format!("{} subscribers", compact(s)),
            theme::regular(14.0),
            theme::text_dim(),
        );
    }
    ui.add_space(18.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        play_pill(ui, acts, &Target::Artist(id.to_owned()), top);
        if pill(ui, "Shuffle", Some(icon::SHUFFLE), false).clicked() && !top.is_empty() {
            let mut t = top.clone();
            super::shuffle(&mut t);
            acts.push(Action::Play(t, 0));
        }
        if let Some(first) = top.first()
            && pill(ui, "Radio", Some(icon::RADIO), false).clicked()
        {
            acts.push(Action::Radio(first.clone()));
        }
        let channel_id = a
            .subscription
            .as_ref()
            .map(|subscription| subscription.channel_id.clone())
            .or_else(|| id.starts_with("UC").then(|| id.to_owned()));
        if can_follow && let Some(channel_id) = channel_id {
            let followed = local_followed
                .or_else(|| {
                    a.subscription
                        .as_ref()
                        .map(|subscription| subscription.subscribed)
                })
                .unwrap_or(false);
            if pill(
                ui,
                if followed { "Following" } else { "Follow" },
                Some(icon::USERS),
                followed,
            )
            .clicked()
            {
                acts.push(Action::FollowArtist {
                    browse_id: id.to_owned(),
                    channel_id,
                    card: Card {
                        title: a.name.clone(),
                        subtitle: a
                            .subscribers
                            .map(|count| format!("{} subscribers", compact(count)))
                            .unwrap_or_default(),
                        thumbs: a.banner.clone(),
                        target: Target::Artist(id.to_owned()),
                        round: true,
                        links: vec![crate::model::Link {
                            name: a.name.clone(),
                            id: Some(id.to_owned()),
                        }],
                    },
                    followed: !followed,
                });
            }
        }
        let mut releases: Vec<Target> = a
            .albums
            .iter()
            .map(|c| c.target.clone())
            .filter(|t| matches!(t, Target::Album(_)))
            .collect();
        if releases.is_empty() {
            releases.extend(a.top_playlist.clone().map(Target::Playlist));
        }
        if !releases.is_empty() && pill(ui, "Download", Some(icon::DOWNLOAD), false).clicked() {
            acts.push(Action::DownloadAll(a.name.clone(), releases));
        }
    });
    if !top.is_empty() {
        ui.add_space(26.0);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Top songs")
                    .font(theme::bold(24.0))
                    .color(theme::text()),
            );
            if let Some(pl) = &a.top_playlist {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if pill(ui, "Show all", None, false).clicked() {
                        acts.push(Action::Open(Target::Playlist(pl.clone())));
                    }
                });
            }
        });
        ui.add_space(12.0);
        for (i, t) in top.iter().enumerate().take(5) {
            let o = rows.opts(&app.liked, t, None, true);
            if track_row(ui, t, &o, acts).clicked() {
                acts.push(Action::Play(top.clone(), i));
            }
        }
    }
    card_row(ui, "a-albums", "Albums & singles", &a.albums, acts);
    card_row(ui, "a-pl", "Featured on", &a.playlists, acts);
    card_row(ui, "a-sim", "Fans might also like", &a.similar, acts);
    if let Some(d) = a.description.as_deref().filter(|d| !d.trim().is_empty()) {
        shelf_header(ui, "About", None, None, false);
        let full = ui.available_width().min(820.0);
        let beside = drawn.then_some(signature.as_ref()).flatten();
        if let Some(tex) = beside {
            ui.horizontal_top(|ui| {
                let sig_w = (full * 0.28).clamp(120.0, 210.0);
                let text_w = (full - sig_w - 32.0).max(220.0);
                let g = widgets::galley_wrapped(
                    ui,
                    d.trim(),
                    theme::regular(14.5),
                    theme::text_dim(),
                    text_w,
                    8,
                );
                ui.label(g);
                ui.add_space(32.0);
                let tex_size = tex.size_vec2();
                let aspect = tex_size.x / tex_size.y.max(1.0);
                let mut size = vec2(sig_w, sig_w / aspect);
                if size.y > 140.0 {
                    size = vec2(140.0 * aspect, 140.0);
                }
                let (rect, _) = ui.allocate_exact_size(vec2(size.x, size.y + 22.0), Sense::hover());
                ui.painter().text(
                    rect.left_top(),
                    Align2::LEFT_TOP,
                    format!("Signed by {name}"),
                    theme::regular(12.0),
                    Color32::from_white_alpha(199),
                );
                let img = Rect::from_min_size(pos2(rect.left(), rect.top() + 22.0), size);
                let tex = egui::load::SizedTexture::from_handle(tex);
                egui::Image::from_texture(tex)
                    .uv(Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)))
                    .paint_at(ui, img);
            });
        } else {
            let g = widgets::galley_wrapped(
                ui,
                d.trim(),
                theme::regular(14.5),
                theme::text_dim(),
                full,
                8,
            );
            ui.label(g);
        }
    }
}

const LIBRARY_PREVIEW_CARDS: usize = 5;
const LIBRARY_CARD_WIDTH: f32 = 150.0;
const LIBRARY_CARD_GAP: f32 = 16.0;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum LibrarySort {
    #[default]
    Default,
    TitleAsc,
    TitleDesc,
}

impl LibrarySort {
    pub(super) fn from_storage(value: Option<&str>) -> Self {
        match value {
            Some("title-asc") => Self::TitleAsc,
            Some("title-desc") => Self::TitleDesc,
            _ => Self::Default,
        }
    }

    pub(super) fn storage_key(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::TitleAsc => "title-asc",
            Self::TitleDesc => "title-desc",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Default => "Default",
            Self::TitleAsc => "Title A–Z",
            Self::TitleDesc => "Title Z–A",
        }
    }

    fn apply(self, cards: &mut [Card]) {
        match self {
            Self::Default => {}
            Self::TitleAsc => cards.sort_by_cached_key(|card| card.title.to_lowercase()),
            Self::TitleDesc => {
                cards.sort_by_cached_key(|card| std::cmp::Reverse(card.title.to_lowercase()))
            }
        }
    }
}

fn library_title(tab: LibTab) -> &'static str {
    match tab {
        LibTab::Overview => "Library",
        LibTab::OnDevice => "On this device",
        LibTab::LocalMusic => "Local Music",
        LibTab::Playlists => "Playlists",
        LibTab::Songs => "Liked songs",
        LibTab::Albums => "Albums",
        LibTab::Artists => "Artists",
        LibTab::History => "Listening history",
        LibTab::Uploads => "Uploads",
    }
}

fn library_search_field(app: &mut App, ui: &mut Ui) {
    ui.horizontal(|ui| {
        let clear = !app.library_search.is_empty();
        let width = (ui.available_width() - if clear { 76.0 } else { 0.0 }).clamp(80.0, 400.0);
        ui.add_sized(
            vec2(width, 35.0),
            egui::TextEdit::singleline(&mut app.library_search)
                .hint_text("Search your library")
                .margin(vec2(12.0, 8.0)),
        );
        if clear && pill(ui, "Clear", Some(icon::X), false).clicked() {
            app.library_search.clear();
        }
    });
}

fn library_folder(app: &mut App, ui: &mut Ui, title: &str, icon: glyphs::Glyph, page: Page) {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 48.0), Sense::click());
    let response = named(response, title).on_hover_cursor(egui::CursorIcon::PointingHand);
    if response.hovered() || response.has_focus() {
        ui.painter().rect_filled(rect, 8.0, theme::glass(0.08));
    }
    let y = rect.center().y;
    glyphs::draw(ui, pos2(rect.left() + 18.0, y), 22.0, icon, theme::text());
    ui.painter().text(
        pos2(rect.left() + 44.0, y),
        Align2::LEFT_CENTER,
        title,
        theme::semibold(15.0),
        theme::text(),
    );
    widgets::icon_at(
        ui,
        pos2(rect.right() - 15.0, y),
        icon::CHEVRON_RIGHT,
        16.0,
        theme::text_dim(),
    );
    ui.painter().hline(
        rect.left() + 44.0..=rect.right() - 10.0,
        rect.bottom(),
        egui::Stroke::new(1.0, theme::glass(0.09)),
    );
    if response.clicked() {
        app.go(page);
    }
}

fn library_cards(app: &App, tab: LibTab) -> Vec<Card> {
    let (account, profile) = app.library_scope();
    let account = account.as_deref();
    let profile = profile.as_deref();
    let lib = app.library.as_ref();
    match tab {
        LibTab::OnDevice => {
            let mut cards = app.downloaded_library_cards.clone();
            cards.extend(app.local_playlist_cards(true));
            cards
        }
        LibTab::Playlists => {
            let mut cards = app.local_playlist_cards(false);
            let saved = app.local_library.saved_collections(
                lib.map(|lib| lib.playlists.as_slice()).unwrap_or_default(),
                false,
                account,
                profile,
            );
            let synced: HashSet<_> = app
                .local_library
                .playlists
                .iter()
                .filter_map(|playlist| playlist.remote_id.as_deref())
                .collect();
            let mut seen: HashSet<_> = cards
                .iter()
                .filter_map(|card| match &card.target {
                    Target::Playlist(id) => Some(id.clone()),
                    _ => None,
                })
                .collect();
            cards.extend(saved.into_iter().filter(|card| match &card.target {
                Target::Playlist(id) => {
                    id != super::LIKED_MUSIC
                        && !synced.contains(id.as_str())
                        && seen.insert(id.clone())
                }
                _ => true,
            }));
            cards
        }
        LibTab::Albums => app.local_library.saved_collections(
            lib.map(|lib| lib.albums.as_slice()).unwrap_or_default(),
            true,
            account,
            profile,
        ),
        LibTab::Artists => app.local_library.followed_artists(
            lib.map(|lib| lib.artists.as_slice()).unwrap_or_default(),
            account,
            profile,
        ),
        _ => Vec::new(),
    }
}

fn library_tile(ui: &mut Ui, width: f32, title: &str, subtitle: &str, icon: char) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(width, width + 58.0), Sense::click());
    let response = named(response, title).on_hover_cursor(egui::CursorIcon::PointingHand);
    let art = Rect::from_min_size(rect.min, Vec2::splat(width));
    let fill = if response.hovered() || response.has_focus() {
        0.14
    } else {
        0.08
    };
    ui.painter()
        .rect_filled(art, theme::card_radius(), theme::glass(fill));
    widgets::icon_at(ui, art.center(), icon, 35.0, theme::text_dim());
    widgets::text_at(
        ui,
        pos2(rect.left(), art.bottom() + 10.0),
        title,
        theme::semibold(14.5),
        theme::text(),
        width,
    );
    widgets::text_at(
        ui,
        pos2(rect.left(), art.bottom() + 32.0),
        subtitle,
        theme::regular(13.0),
        theme::text_dim(),
        width,
    );
    response.clicked()
}

fn playlist_tiles(app: &mut App, ui: &mut Ui, width: f32) {
    let local = app.library_writes_deferred() || !app.logged_in;
    if library_tile(
        ui,
        width,
        "New playlist",
        if local {
            "On this device"
        } else {
            "YouTube Music"
        },
        icon::LIST_PLUS,
    ) {
        app.actions.push(Action::NewPlaylist(Vec::new()));
    }
    if app.logged_in
        && !app.offline_only
        && library_tile(
            ui,
            width,
            "Import Spotify",
            "Transfer a playlist",
            icon::DOWNLOAD,
        )
    {
        app.go(Page::Transfer);
    }
}

fn library_shelf(app: &mut App, ui: &mut Ui, tab: LibTab, cards: &[Card], show_tiles: bool) {
    let playlists = tab == LibTab::Playlists && show_tiles;
    let controls = if playlists {
        2 + usize::from(app.logged_in && !app.offline_only)
    } else {
        0
    };
    let preview = &cards[..cards.len().min(LIBRARY_PREVIEW_CARDS - controls)];
    let count = preview.len() + controls;
    if count == 0 {
        return;
    }

    let title = library_title(tab);
    let has_arrows = count as f32 * (LIBRARY_CARD_WIDTH + LIBRARY_CARD_GAP) - LIBRARY_CARD_GAP
        > ui.available_width();
    let mut nudge = 0;
    ui.add_space(20.0);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(title)
                .font(theme::bold(21.0))
                .color(theme::text()),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if has_arrows {
                if widgets::icon_button(
                    ui,
                    icon::CHEVRON_RIGHT,
                    17.0,
                    &format!("Scroll {title} right"),
                    false,
                )
                .clicked()
                {
                    nudge += 1;
                }
                if widgets::icon_button(
                    ui,
                    icon::CHEVRON_LEFT,
                    17.0,
                    &format!("Scroll {title} left"),
                    false,
                )
                .clicked()
                {
                    nudge -= 1;
                }
            }
            if cards.len() > preview.len()
                && pill(ui, &format!("Show all {title}"), None, false).clicked()
            {
                app.go(Page::Library(tab));
            }
        });
    });
    ui.add_space(8.0);
    h_scroll(
        ui,
        title,
        nudge,
        count,
        LIBRARY_CARD_WIDTH,
        LIBRARY_CARD_GAP,
        |ui| {
            ui.spacing_mut().item_spacing.x = LIBRARY_CARD_GAP;
            if playlists
                && library_tile(
                    ui,
                    LIBRARY_CARD_WIDTH,
                    "Liked songs",
                    "Songs you’ve liked",
                    icon::MUSIC,
                )
            {
                app.go(Page::Library(LibTab::Songs));
            }
            for card_data in preview {
                card(ui, card_data, LIBRARY_CARD_WIDTH, false, &mut app.actions);
            }
            if playlists {
                playlist_tiles(app, ui, LIBRARY_CARD_WIDTH);
            }
        },
    );
}

fn library_overview(app: &mut App, ui: &mut Ui, now: f64) {
    page_title(ui, "Library");
    let replay = app
        .replay_stats
        .summary(super::replay::ReplayPeriod::AllTime);
    if !replay.is_empty() {
        replay_entry(app, ui, &replay);
    }
    ui.spacing_mut().item_spacing.y = 0.0;
    ui.add_space(10.0);
    library_folder(app, ui, "Downloads", glyphs::DOWNLOAD, Page::Downloads);
    library_folder(
        app,
        ui,
        "Local Music",
        glyphs::LIBRARY,
        Page::Library(LibTab::LocalMusic),
    );
    if app.logged_in && !app.offline_only {
        library_folder(
            app,
            ui,
            "Listening history",
            glyphs::HISTORY,
            Page::Library(LibTab::History),
        );
        library_folder(
            app,
            ui,
            "Uploads",
            glyphs::MUSIC_NOTE,
            Page::Library(LibTab::Uploads),
        );
    }
    if replay.is_empty() {
        library_folder(app, ui, "Replay", glyphs::SPARKLES, Page::Replay);
    }
    ui.add_space(16.0);
    library_search_field(app, ui);
    let needle = app.library_search.trim().to_lowercase();

    let mut found = false;
    for tab in [
        LibTab::OnDevice,
        LibTab::Playlists,
        LibTab::Albums,
        LibTab::Artists,
    ] {
        let cards = filtered_cards(&library_cards(app, tab), &needle);
        found |= !cards.is_empty();
        library_shelf(app, ui, tab, &cards, needle.is_empty());
    }
    if !needle.is_empty() {
        let liked = library_liked_tracks(app);
        let indices = filtered_track_indices(&liked, &needle);
        if !indices.is_empty() {
            let rows = Rows::new(app, now);
            ui.add_space(18.0);
            ui.label(
                RichText::new("Liked songs")
                    .font(theme::bold(21.0))
                    .color(theme::text()),
            );
            list(
                ui,
                &rows,
                &app.liked,
                &liked,
                true,
                |_, _| None,
                ListCtx {
                    sel: &mut app.selection,
                    page: &app.page,
                    own: false,
                    local_playlist_id: None,
                    index_map: Some(&indices),
                },
                &mut app.actions,
            );
        } else if !found {
            ui.add_space(14.0);
            ui.label(RichText::new("No matches in your library.").color(theme::text_dim()));
        }
    }
    if app.loading && app.library.is_none() && app.logged_in && !app.offline_only {
        placeholder(app, ui, now, 1, LIBRARY_CARD_WIDTH);
    }
}

fn library_liked_tracks(app: &App) -> Vec<Track> {
    let remote = app
        .lists
        .get(super::LIKED_MUSIC)
        .map(|opened| opened.c.tracks.as_slice())
        .unwrap_or_default();
    let (account, profile) = app.library_scope();
    app.local_library
        .liked_tracks(remote, account.as_deref(), profile.as_deref())
}

fn library_grid(app: &mut App, ui: &mut Ui, tab: LibTab, needle: &str, now: f64) {
    let mut cards = filtered_cards(&library_cards(app, tab), needle);
    let playlists = tab == LibTab::Playlists && needle.is_empty();
    if cards.is_empty() && !playlists {
        if app.loading && app.library.is_none() && tab != LibTab::OnDevice {
            placeholder(app, ui, now, 1, LIBRARY_CARD_WIDTH);
        } else {
            let text = if needle.is_empty() {
                "Nothing saved here yet."
            } else {
                "No matching collections."
            };
            ui.label(RichText::new(text).color(theme::text_dim()));
        }
        return;
    }

    egui::ComboBox::from_label("Sort")
        .selected_text(app.library_sort.label())
        .show_ui(ui, |ui| {
            for option in [
                LibrarySort::Default,
                LibrarySort::TitleAsc,
                LibrarySort::TitleDesc,
            ] {
                ui.selectable_value(&mut app.library_sort, option, option.label());
            }
        });
    app.library_sort.apply(&mut cards);
    ui.add_space(14.0);
    let available = ui.available_width();
    let columns = ((available + LIBRARY_CARD_GAP) / (LIBRARY_CARD_WIDTH + LIBRARY_CARD_GAP))
        .floor()
        .max(1.0);
    let width = (((available + LIBRARY_CARD_GAP) / columns) - LIBRARY_CARD_GAP).min(240.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(LIBRARY_CARD_GAP, 20.0);
        if playlists {
            if library_tile(ui, width, "Liked songs", "Songs you’ve liked", icon::MUSIC) {
                app.go(Page::Library(LibTab::Songs));
            }
            playlist_tiles(app, ui, width);
        }
        for card_data in &cards {
            card(ui, card_data, width, false, &mut app.actions);
        }
    });
}

fn library(app: &mut App, ui: &mut Ui, tab: LibTab, now: f64) {
    if tab == LibTab::Overview {
        library_overview(app, ui, now);
        return;
    }

    if pill(ui, "Library", Some(icon::CHEVRON_LEFT), false).clicked() {
        if matches!(app.back.last(), Some(Page::Library(LibTab::Overview))) {
            app.nav_back();
        } else {
            app.go(Page::Library(LibTab::Overview));
        }
        return;
    }
    page_title(ui, library_title(tab));
    library_search_field(app, ui);
    let needle = app.library_search.trim().to_lowercase();
    ui.add_space(14.0);
    let rows = Rows::new(app, now);
    let plain = |_: usize, _: &Track| None;
    match tab {
        LibTab::History => {
            if !app.logged_in {
                ui.label(
                    RichText::new("Sign in to see listening history.").color(theme::text_dim()),
                );
                return;
            }
            if app.history.is_none() {
                placeholder(app, ui, now, 1, 48.0);
                return;
            }
            let Some(h) = &app.history else { return };
            let indices = filtered_track_indices(h, &needle);
            if !needle.is_empty() && indices.is_empty() {
                ui.label(
                    RichText::new("No matches in your listening history.").color(theme::text_dim()),
                );
                return;
            }
            list(
                ui,
                &rows,
                &app.liked,
                h,
                true,
                plain,
                ListCtx {
                    sel: &mut app.selection,
                    page: &app.page,
                    own: false,
                    local_playlist_id: None,
                    index_map: Some(&indices),
                },
                &mut app.actions,
            );
        }
        LibTab::Uploads => {
            if !app.logged_in {
                ui.label(RichText::new("Sign in to access uploads.").color(theme::text_dim()));
                return;
            }
            ui.horizontal(|ui| {
                if pill(ui, "Upload music", Some(icon::UPLOAD), true).clicked() {
                    app.pick_uploads(ui.ctx());
                }
            });
            ui.add_space(6.0);
            ui.label(
                RichText::new(
                    "Or drop audio files anywhere on the window. MP3, M4A, FLAC, OGG and WMA.",
                )
                .font(theme::regular(13.0))
                .color(theme::text_dim()),
            );
            ui.add_space(12.0);
            if app.uploads.is_none() {
                placeholder(app, ui, now, 1, 48.0);
                return;
            }
            let Some(up) = &app.uploads else { return };
            let indices = filtered_track_indices(up, &needle);
            let visible: Vec<_> = indices.iter().filter_map(|&i| up.get(i).cloned()).collect();
            if !needle.is_empty() && visible.is_empty() {
                ui.label(RichText::new("No matches in your uploads.").color(theme::text_dim()));
                return;
            }
            if up.is_empty() {
                ui.add_space(20.0);
                ui.label(RichText::new("No uploads yet").color(theme::text_dim()));
            }
            if !visible.is_empty()
                && pill(ui, "Shuffle results", Some(icon::SHUFFLE), false).clicked()
            {
                let mut tracks = visible.clone();
                super::shuffle(&mut tracks);
                app.actions.push(Action::Play(tracks, 0));
            }
            list(
                ui,
                &rows,
                &app.liked,
                up,
                true,
                plain,
                ListCtx {
                    sel: &mut app.selection,
                    page: &app.page,
                    own: false,
                    local_playlist_id: None,
                    index_map: Some(&indices),
                },
                &mut app.actions,
            );
        }
        LibTab::Songs => {
            let liked = library_liked_tracks(app);
            let indices = filtered_track_indices(&liked, &needle);
            let visible: Vec<_> = indices
                .iter()
                .filter_map(|&i| liked.get(i).cloned())
                .collect();
            if liked.is_empty() && app.opened(super::LIKED_MUSIC).is_none() && app.logged_in {
                placeholder(app, ui, now, 1, 48.0);
                return;
            }
            if !needle.is_empty() && visible.is_empty() {
                ui.label(RichText::new("No matches in liked songs.").color(theme::text_dim()));
                return;
            }
            let more = app.receiving(super::LIKED_MUSIC);
            if !visible.is_empty() {
                ui.horizontal(|ui| {
                    if pill(ui, "Play", Some(icon::PLAY), true).clicked() {
                        app.actions.push(Action::Play(visible.clone(), 0));
                    }
                    if pill(ui, "Shuffle", Some(icon::SHUFFLE), false).clicked() {
                        let mut t = visible.clone();
                        super::shuffle(&mut t);
                        app.actions.push(Action::Play(t, 0));
                    }
                    select_pill(ui, &mut app.selection, &app.page);
                });
                ui.add_space(10.0);
            } else if app.library_writes_deferred() {
                ui.add_space(20.0);
                ui.label(RichText::new("Liked songs will appear here.").color(theme::text_dim()));
            }
            list(
                ui,
                &rows,
                &app.liked,
                &liked,
                true,
                plain,
                ListCtx {
                    sel: &mut app.selection,
                    page: &app.page,
                    own: false,
                    local_playlist_id: None,
                    index_map: Some(&indices),
                },
                &mut app.actions,
            );
            if more {
                widgets::skeleton_rows(ui, now, 3);
            }
        }
        LibTab::LocalMusic => {
            let folder = crate::downloads::folder();
            if app.local_music_folder.as_ref() != Some(&folder) {
                app.refresh();
            }
            ui.horizontal_wrapped(|ui| {
                if pill(ui, "Choose folder", Some(icon::FOLDER_OPEN), false).clicked() {
                    crate::downloads::pick_folder(ui.ctx());
                }
                if pill(ui, "Refresh", None, false).clicked() {
                    app.refresh();
                }
            });
            ui.add_space(8.0);
            ui.label(
                RichText::new(folder.display().to_string())
                    .font(theme::regular(13.0))
                    .color(theme::text_dim()),
            );
            let Some(tracks) = &app.local_music else {
                placeholder(app, ui, now, 1, 48.0);
                return;
            };
            let indices = filtered_track_indices(tracks, &needle);
            if indices.is_empty() {
                let message = if needle.is_empty() {
                    "No media files in the selected folder."
                } else {
                    "No matching files in Local Music."
                };
                ui.label(RichText::new(message).color(theme::text_dim()));
                return;
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if pill(ui, "Play", Some(icon::PLAY), true).clicked() {
                    app.actions.push(Action::Play(
                        indices.iter().map(|&i| tracks[i].clone()).collect(),
                        0,
                    ));
                }
                if pill(ui, "Shuffle", Some(icon::SHUFFLE), false).clicked() {
                    let mut queue = indices
                        .iter()
                        .map(|&i| tracks[i].clone())
                        .collect::<Vec<_>>();
                    super::shuffle(&mut queue);
                    app.actions.push(Action::Play(queue, 0));
                }
                select_pill(ui, &mut app.selection, &app.page);
            });
            ui.add_space(10.0);
            list(
                ui,
                &rows,
                &app.liked,
                tracks,
                true,
                plain,
                ListCtx {
                    sel: &mut app.selection,
                    page: &app.page,
                    own: false,
                    local_playlist_id: None,
                    index_map: Some(&indices),
                },
                &mut app.actions,
            );
        }
        _ => library_grid(app, ui, tab, &needle, now),
    }
}

fn replay_entry(app: &mut App, ui: &mut Ui, summary: &super::replay::ReplaySummary) {
    let cards = summary.cards();
    if cards.is_empty() {
        return;
    }
    let (left, right) = shelf_header(
        ui,
        "Your Replay",
        Some("YOUR LISTENING, OVER TIME"),
        None,
        true,
    );
    h_scroll(
        ui,
        "library-replay-cards",
        right as i32 - left as i32,
        cards.len(),
        300.0,
        14.0,
        |ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            for card in cards {
                let play_track = (card.page == super::replay::ReplayStoryPage::Songs)
                    .then(|| summary.songs.first().map(|song| &song.track))
                    .flatten();
                let (response, played) = replay_hero_card(app, ui, &card, play_track);
                if !played && response.clicked() {
                    app.replay_period = super::replay::ReplayPeriod::AllTime;
                    app.replay_story = Some(card.page);
                    app.go(Page::Replay);
                }
            }
        },
    );
}

fn replay_hero_card(
    app: &mut App,
    ui: &mut Ui,
    card: &super::replay::HeroCard,
    play_track: Option<&Track>,
) -> (egui::Response, bool) {
    let size = vec2(300.0, 184.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let radius = 14.0;
    let url = card.artwork_url.as_deref().unwrap_or("");
    let texture = replay_texture(app, ui, url);
    egui::Image::from_texture(&texture)
        .corner_radius(radius)
        .paint_at(ui, rect);
    let painter = ui.painter().with_clip_rect(rect.shrink(10.0));
    let accent = Color32::from_white_alpha(184);
    painter.text(
        rect.left_top() + vec2(16.0, 13.0),
        Align2::LEFT_TOP,
        "YOUR LISTENING, OVER TIME",
        theme::semibold(9.0),
        accent,
    );
    glyphs::draw_in(
        ui,
        Rect::from_center_size(rect.right_top() + vec2(-30.0, 25.0), vec2(34.0, 22.0)),
        glyphs::MARK,
        Color32::WHITE,
    );
    let text_width = (rect.width() - if play_track.is_some() { 76.0 } else { 32.0 }).max(10.0);
    let value = widgets::galley_wrapped(
        ui,
        &card.value,
        theme::bold(22.0),
        Color32::WHITE,
        text_width,
        2,
    );
    let value_top = rect.top() + 53.0;
    let label_top = value_top + value.size().y + 4.0;
    painter.galley(pos2(rect.left() + 16.0, value_top), value, Color32::WHITE);
    let label = widgets::galley_wrapped(
        ui,
        &card.label.to_uppercase(),
        theme::semibold(9.5),
        Color32::from_white_alpha(170),
        text_width,
        1,
    );
    painter.galley(
        pos2(rect.left() + 16.0, label_top),
        label,
        Color32::from_white_alpha(170),
    );
    let holder = widgets::galley_wrapped(
        ui,
        &app.account_name
            .as_deref()
            .unwrap_or("aveu listener")
            .to_uppercase(),
        theme::semibold(11.0),
        Color32::WHITE,
        text_width,
        1,
    );
    painter.galley(
        pos2(rect.left() + 16.0, rect.bottom() - 42.0),
        holder,
        Color32::WHITE,
    );
    let detail = widgets::galley_wrapped(
        ui,
        &card.detail,
        theme::regular(12.0),
        Color32::from_white_alpha(208),
        text_width,
        1,
    );
    painter.galley(
        pos2(rect.left() + 16.0, rect.bottom() - 24.0),
        detail,
        Color32::from_white_alpha(208),
    );
    let played = if let Some(track) = play_track {
        let button =
            Rect::from_center_size(rect.right_bottom() - vec2(30.0, 28.0), Vec2::splat(36.0));
        let response = ui.interact(
            button,
            response.id.with("play-most-listened"),
            Sense::click(),
        );
        ui.painter()
            .circle_filled(button.center(), 18.0, Color32::WHITE);
        widgets::icon_at(
            ui,
            button.center(),
            icon::PLAY,
            15.0,
            Color32::from_gray(20),
        );
        if response.clicked() {
            replay_play_action(app, track);
        }
        response.clicked()
    } else {
        false
    };
    if response.hovered() {
        painter.rect_stroke(
            rect,
            radius,
            egui::Stroke::new(1.0, Color32::from_white_alpha(70)),
            egui::StrokeKind::Inside,
        );
    }
    (
        named(response, &format!("Open Replay: {}", card.label))
            .on_hover_cursor(egui::CursorIcon::PointingHand),
        played,
    )
}

fn replay_play_action(app: &mut App, track: &Track) {
    app.actions.push(if app.offline_only {
        Action::Play(vec![track.clone()], 0)
    } else {
        Action::Radio(track.clone())
    });
}

pub(super) fn replay_texture(app: &mut App, ui: &Ui, url: &str) -> egui::TextureHandle {
    if !url.is_empty() && !app.replay_art.contains_key(url) {
        app.replay_art.insert(url.to_owned(), None);
        app.backend.request(crate::backend::Req::Art {
            key: format!("replay-mesh:{url}"),
            url: url.to_owned(),
        });
    }
    let art = app.replay_art.get(url).and_then(Option::as_ref);
    let key = egui::Id::unique(("replay-mesh", url, art.is_some()));
    ui.ctx()
        .data(|d| d.get_temp::<egui::TextureHandle>(key))
        .unwrap_or_else(|| {
            let texture = ui.ctx().load_texture(
                "replay-gradient",
                replay_mesh(art),
                egui::TextureOptions::LINEAR,
            );
            ui.ctx().data_mut(|d| d.insert_temp(key, texture.clone()));
            texture
        })
}

fn replay_mesh(art: Option<&crate::art::Art>) -> egui::ColorImage {
    let mut grid = image::RgbaImage::new(6, 6);
    for y in 0..6 {
        for x in 0..6 {
            let color = art
                .map(|art| {
                    let sx = (5 - y) * (crate::art::SIZE - 1) / 5;
                    let sy = ((x + y) % 6) * (crate::art::SIZE - 1) / 5;
                    let index = ((sy * crate::art::SIZE + sx) * 4) as usize;
                    [
                        art.rgba[index],
                        art.rgba[index + 1],
                        art.rgba[index + 2],
                        255,
                    ]
                })
                .unwrap_or([65 + x as u8 * 9, 51 + y as u8 * 5, 102 + x as u8 * 7, 255]);
            grid.put_pixel(x, y, image::Rgba(color));
        }
    }
    let mut mesh = image::imageops::blur(
        &image::imageops::resize(&grid, 96, 60, image::imageops::FilterType::Triangle),
        12.0,
    );
    for (.., pixel) in mesh.enumerate_pixels_mut() {
        for channel in &mut pixel.0[..3] {
            *channel = (*channel as f32 * 0.65) as u8;
        }
    }
    egui::ColorImage::from_rgba_unmultiplied([96, 60], mesh.as_raw())
}

fn replay_page(app: &mut App, ui: &mut Ui) {
    use super::replay::ReplayPeriod;

    let summary = app.replay_stats.summary(app.replay_period);
    if super::replay_share::is_open(ui.ctx()) {
        let page = app.replay_story;
        super::replay_share::show(app, ui.ctx(), &summary, page);
        return;
    }
    if let Some(page) = app.replay_story {
        replay_story_screen(app, ui, &summary, page);
        return;
    }
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        if pill(ui, "Back", None, false).clicked() {
            if app.back.is_empty() {
                app.go(Page::Library(LibTab::Overview));
            } else {
                app.nav_back();
            }
        }
        ui.vertical(|ui| {
            ui.label(
                RichText::new("Replay")
                    .font(theme::bold(32.0))
                    .color(theme::text()),
            );
            ui.label(
                RichText::new(&summary.label)
                    .font(theme::regular(13.0))
                    .color(theme::text_dim()),
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if pill(ui, "Share", Some(icon::COPY), false).clicked() {
                app.replay_story = None;
                super::replay_share::open(ui.ctx());
            }
        });
    });
    ui.add_space(14.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        for period in ReplayPeriod::ALL {
            if chip(
                ui,
                &period.label(crate::ui::replay::local_now()),
                app.replay_period == period,
            )
            .clicked()
            {
                app.replay_period = period;
                app.replay_story = None;
            }
        }
    });
    ui.add_space(16.0);
    if summary.is_empty() {
        ui.add_space(32.0);
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new("Your Replay is taking shape")
                    .font(theme::semibold(21.0))
                    .color(theme::text()),
            );
            ui.add_space(8.0);
            ui.label(
                RichText::new(
                    "Listen to music in aveu and your listening history will appear here.",
                )
                .font(theme::regular(13.0))
                .color(theme::text_dim()),
            );
        });
    } else {
        replay_featured_song(app, ui, &summary);
        ui.add_space(24.0);
        let cards = summary.cards();
        let (left, right) = shelf_header(
            ui,
            "Your Replay",
            Some("YOUR LISTENING, OVER TIME"),
            None,
            true,
        );
        h_scroll(
            ui,
            "replay-page-cards",
            right as i32 - left as i32,
            cards.len(),
            300.0,
            14.0,
            |ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                for card in &cards {
                    let play_track = (card.page == super::replay::ReplayStoryPage::Songs)
                        .then(|| summary.songs.first().map(|song| &song.track))
                        .flatten();
                    let (response, played) = replay_hero_card(app, ui, card, play_track);
                    if !played && response.clicked() {
                        app.replay_story = Some(card.page);
                    }
                }
            },
        );
        ui.add_space(8.0);
        let _ = replay_story_content(app, ui, &summary, None);
    }
}

fn replay_story_screen(
    app: &mut App,
    ui: &mut Ui,
    summary: &super::replay::ReplaySummary,
    page: super::replay::ReplayStoryPage,
) {
    use super::replay::ReplayStoryPage;

    let title = match page {
        ReplayStoryPage::Minutes => "Your listening",
        ReplayStoryPage::Songs => "Your top song",
        ReplayStoryPage::Artists => "Your top artist",
        ReplayStoryPage::Albums => "Your top album",
        ReplayStoryPage::Habits => "Your listening habits",
    };
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        if pill(ui, "Back to Replay", None, false).clicked() {
            app.replay_story = None;
        }
        ui.vertical(|ui| {
            ui.label(
                RichText::new(title)
                    .font(theme::bold(28.0))
                    .color(theme::text()),
            );
            ui.label(
                RichText::new(&summary.label)
                    .font(theme::regular(13.0))
                    .color(theme::text_dim()),
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if pill(ui, "Share", Some(icon::COPY), false).clicked() {
                super::replay_share::open(ui.ctx());
            }
        });
    });
    ui.add_space(12.0);

    let cards = summary.cards();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        for card in &cards {
            if chip(ui, card.label, card.page == page).clicked() {
                app.replay_story = Some(card.page);
            }
        }
    });
    ui.add_space(14.0);

    let lead_song = summary.songs.first();
    let card = cards.iter().find(|card| card.page == page);
    let artwork_url = match page {
        ReplayStoryPage::Artists => summary
            .artists
            .first()
            .and_then(|artist| artist.artwork_url.as_deref()),
        ReplayStoryPage::Albums => summary
            .albums
            .first()
            .and_then(|album| album.artwork_url.as_deref()),
        _ => lead_song
            .and_then(|song| song.track.thumbs.first())
            .map(|thumb| thumb.url.as_str()),
    }
    .unwrap_or_default();
    let backdrop = replay_texture(app, ui, artwork_url);
    let width = ui.available_width().min(1240.0).max(320.0);
    egui::Frame::new()
        .fill(theme::glass(0.04))
        .stroke(egui::Stroke::new(1.0, theme::glass(0.12)))
        .corner_radius(20)
        .inner_margin(18)
        .show(ui, |ui| {
            ui.set_width(width - 36.0);
            let bounds = ui.max_rect();
            egui::Image::from_texture(&backdrop)
                .corner_radius(20.0)
                .tint(Color32::from_white_alpha(145))
                .paint_at(ui, bounds);
            ui.painter()
                .rect_filled(bounds, 20.0, Color32::from_black_alpha(108));

            let cover_size = if ui.available_width() >= 720.0 {
                252.0
            } else {
                176.0
            };
            ui.horizontal(|ui| {
                let (cover, _) = ui.allocate_exact_size(Vec2::splat(cover_size), Sense::hover());
                if matches!(page, ReplayStoryPage::Artists | ReplayStoryPage::Albums) {
                    egui::Image::from_texture(&backdrop)
                        .corner_radius(16.0)
                        .paint_at(ui, cover);
                } else if let Some(song) = lead_song {
                    widgets::paint_cover(ui, cover, &song.track.thumbs, 16.0, 1.0);
                } else {
                    ui.painter()
                        .rect_filled(cover, 16.0, Color32::from_white_alpha(28));
                }
                ui.add_space(22.0);
                ui.vertical(|ui| {
                    replay_story_details(app, ui, summary, page, card, lead_song);
                });
            });
        });

    ui.add_space(22.0);
    match page {
        ReplayStoryPage::Songs => {
            let _ = replay_song_chart(app, ui, &summary.songs, false);
        }
        ReplayStoryPage::Artists => {
            let _ = replay_artist_chart(app, ui, &summary.artists, false);
        }
        ReplayStoryPage::Albums => {
            let _ = replay_album_chart(app, ui, &summary.albums, false);
        }
        ReplayStoryPage::Minutes => {
            let _ = replay_hours(ui, &summary.hours, false);
            ui.add_space(12.0);
            let _ = replay_song_chart(app, ui, &summary.songs, false);
        }
        ReplayStoryPage::Habits => {
            let _ = replay_hours(ui, &summary.hours, false);
            if let Some(day) = &summary.busiest_day {
                ui.label(
                    RichText::new(format!(
                        "Your busiest day was {day} · {} minutes",
                        summary.busiest_day_ms / 60_000
                    ))
                    .font(theme::regular(13.0))
                    .color(theme::text_dim()),
                );
            }
        }
    }
}

fn replay_story_details(
    app: &mut App,
    ui: &mut Ui,
    summary: &super::replay::ReplaySummary,
    page: super::replay::ReplayStoryPage,
    card: Option<&super::replay::HeroCard>,
    lead_song: Option<&super::replay::RankedSong>,
) {
    use super::replay::ReplayStoryPage;

    let (eyebrow, headline, detail) = match page {
        ReplayStoryPage::Minutes => (
            "YOUR LISTENING",
            format!("{} minutes", summary.total_ms / 60_000),
            format!("{} across {}", summary.total_plays, summary.label),
        ),
        ReplayStoryPage::Songs => lead_song.map_or_else(
            || ("TOP SONG", "No top song yet".to_owned(), String::new()),
            |song| {
                (
                    "MOST-LISTENED SONG",
                    song.track.title.clone(),
                    song.track.artist_line(),
                )
            },
        ),
        ReplayStoryPage::Artists => summary.artists.first().map_or_else(
            || ("TOP ARTIST", "No top artist yet".to_owned(), String::new()),
            |artist| {
                (
                    "MOST-LISTENED ARTIST",
                    artist.name.clone(),
                    format!(
                        "{} · {} plays",
                        replay_duration(artist.listened_ms),
                        artist.plays
                    ),
                )
            },
        ),
        ReplayStoryPage::Albums => summary.albums.first().map_or_else(
            || ("TOP ALBUM", "No top album yet".to_owned(), String::new()),
            |album| {
                (
                    "MOST-LISTENED ALBUM",
                    album.name.clone(),
                    format!("{} · {}", album.artist, replay_duration(album.listened_ms)),
                )
            },
        ),
        ReplayStoryPage::Habits => (
            "LISTENING HABITS",
            summary
                .busiest_day
                .as_deref()
                .unwrap_or("Your listening rhythm")
                .to_owned(),
            format!("{} total listening time", replay_duration(summary.total_ms)),
        ),
    };
    ui.label(
        RichText::new(eyebrow)
            .font(theme::semibold(11.0))
            .color(Color32::from_white_alpha(190)),
    );
    ui.add_space(9.0);
    ui.label(
        RichText::new(headline)
            .font(theme::bold(30.0))
            .color(Color32::WHITE),
    );
    if !detail.is_empty() {
        ui.label(
            RichText::new(detail)
                .font(theme::regular(15.0))
                .color(Color32::from_white_alpha(220)),
        );
    }
    if page == ReplayStoryPage::Minutes
        && let Some(card) = card
    {
        ui.add_space(10.0);
        ui.label(
            RichText::new(&card.detail)
                .font(theme::regular(13.0))
                .color(Color32::from_white_alpha(190)),
        );
    }
    ui.add_space(18.0);
    ui.horizontal_wrapped(|ui| match page {
        ReplayStoryPage::Songs => {
            if let Some(song) = lead_song {
                replay_stat_card(ui, &replay_duration(song.listened_ms), "listened");
                replay_stat_card(ui, &song.plays.to_string(), "plays");
            }
            replay_stat_card(ui, &summary.distinct_songs.to_string(), "songs in Replay");
        }
        ReplayStoryPage::Artists => {
            if let Some(artist) = summary.artists.first() {
                replay_stat_card(ui, &replay_duration(artist.listened_ms), "listened");
                replay_stat_card(ui, &artist.plays.to_string(), "plays");
            }
            replay_stat_card(
                ui,
                &summary.distinct_artists.to_string(),
                "artists in Replay",
            );
        }
        ReplayStoryPage::Albums => {
            if let Some(album) = summary.albums.first() {
                replay_stat_card(ui, &replay_duration(album.listened_ms), "listened");
                replay_stat_card(ui, &album.plays.to_string(), "plays");
            }
            replay_stat_card(ui, &summary.distinct_albums.to_string(), "albums in Replay");
        }
        ReplayStoryPage::Minutes | ReplayStoryPage::Habits => {
            replay_stat_card(ui, &replay_duration(summary.total_ms), "listened");
            replay_stat_card(ui, &summary.total_plays.to_string(), "plays");
            replay_stat_card(ui, &summary.distinct_songs.to_string(), "songs");
        }
    });
    if page == ReplayStoryPage::Songs
        && let Some(song) = lead_song
    {
        ui.add_space(18.0);
        if pill(ui, "Play most-listened song", Some(icon::PLAY), true).clicked() {
            replay_play_action(app, &song.track);
        }
    }
}

fn replay_stat_card(ui: &mut Ui, value: &str, label: &str) {
    egui::Frame::new()
        .fill(Color32::from_white_alpha(22))
        .corner_radius(12)
        .inner_margin(egui::Margin::symmetric(13, 9))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new(value)
                        .font(theme::semibold(16.0))
                        .color(Color32::WHITE),
                );
                ui.label(
                    RichText::new(label)
                        .font(theme::regular(11.0))
                        .color(Color32::from_white_alpha(180)),
                );
            });
        });
}

fn replay_featured_song(app: &mut App, ui: &mut Ui, summary: &super::replay::ReplaySummary) {
    let Some(song) = summary.songs.first() else {
        return;
    };
    let width = ui.available_width().min(1160.0).max(320.0);
    let artwork_url = song
        .track
        .thumbs
        .first()
        .map(|thumb| thumb.url.as_str())
        .unwrap_or_default();
    let backdrop = replay_texture(app, ui, artwork_url);
    egui::Frame::new()
        .fill(theme::glass(0.04))
        .stroke(egui::Stroke::new(1.0, theme::glass(0.12)))
        .corner_radius(18)
        .inner_margin(18)
        .show(ui, |ui| {
            ui.set_width(width - 36.0);
            let bounds = ui.max_rect();
            egui::Image::from_texture(&backdrop)
                .corner_radius(18.0)
                .tint(Color32::from_white_alpha(128))
                .paint_at(ui, bounds);
            ui.painter()
                .rect_filled(bounds, 18.0, Color32::from_black_alpha(92));
            if width >= 760.0 {
                ui.horizontal(|ui| {
                    let side = 204.0;
                    let (cover, _) = ui.allocate_exact_size(Vec2::splat(side), Sense::hover());
                    widgets::paint_cover(ui, cover, &song.track.thumbs, 14.0, 1.0);
                    ui.add_space(20.0);
                    ui.vertical(|ui| replay_featured_details(app, ui, song));
                });
            } else {
                ui.vertical(|ui| {
                    let side = (width - 36.0).clamp(160.0, 280.0).min(ui.available_width());
                    let (cover, _) = ui.allocate_exact_size(Vec2::splat(side), Sense::hover());
                    widgets::paint_cover(ui, cover, &song.track.thumbs, 14.0, 1.0);
                    ui.add_space(16.0);
                    replay_featured_details(app, ui, song);
                });
            }
        });
}

fn replay_featured_details(app: &mut App, ui: &mut Ui, song: &super::replay::RankedSong) {
    ui.label(
        RichText::new("MOST LISTENED SONG")
            .font(theme::semibold(11.0))
            .color(theme::text_dim()),
    );
    ui.add_space(7.0);
    ui.label(
        RichText::new(&song.track.title)
            .font(theme::bold(25.0))
            .color(theme::text()),
    );
    ui.label(
        RichText::new(song.track.artist_line())
            .font(theme::regular(14.0))
            .color(theme::text_dim()),
    );
    ui.add_space(9.0);
    ui.label(
        RichText::new(format!(
            "{} listened · {} plays",
            replay_duration(song.listened_ms),
            song.plays
        ))
        .font(theme::regular(12.5))
        .color(theme::text_dim()),
    );
    ui.add_space(14.0);
    if pill(ui, "Play most listened song", Some(icon::PLAY), true).clicked() {
        replay_play_action(app, &song.track);
    }
}

fn replay_story_content(
    app: &mut App,
    ui: &mut Ui,
    summary: &super::replay::ReplaySummary,
    scroll_target: Option<super::replay::ReplayStoryPage>,
) -> bool {
    use super::replay::ReplayStoryPage;

    let target_summary = scroll_target == Some(ReplayStoryPage::Minutes);
    replay_section_header(ui, "Your listening", target_summary);
    ui.horizontal_wrapped(|ui| {
        for (value, label) in [
            (format!("{}", summary.total_ms / 60_000), "minutes listened"),
            (summary.total_plays.to_string(), "plays"),
            (summary.distinct_songs.to_string(), "songs"),
            (summary.distinct_artists.to_string(), "artists"),
            (summary.distinct_albums.to_string(), "albums"),
        ] {
            egui::Frame::new()
                .fill(theme::glass(0.07))
                .corner_radius(12)
                .inner_margin(egui::Margin::same(14))
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(value)
                                .font(theme::bold(24.0))
                                .color(theme::text()),
                        );
                        ui.label(
                            RichText::new(label)
                                .font(theme::regular(12.0))
                                .color(theme::text_dim()),
                        );
                    });
                });
        }
    });
    ui.add_space(14.0);
    let mut landed = target_summary;
    landed |= replay_hours(
        ui,
        &summary.hours,
        scroll_target == Some(ReplayStoryPage::Habits),
    );
    if let Some(day) = &summary.busiest_day {
        ui.label(
            RichText::new(format!(
                "Your busiest day was {day} · {} minutes",
                summary.busiest_day_ms / 60_000
            ))
            .font(theme::regular(12.5))
            .color(theme::text_dim()),
        );
        ui.add_space(12.0);
    }
    landed |= replay_song_chart(
        app,
        ui,
        &summary.songs,
        scroll_target == Some(ReplayStoryPage::Songs),
    );
    landed |= replay_artist_chart(
        app,
        ui,
        &summary.artists,
        scroll_target == Some(ReplayStoryPage::Artists),
    );
    landed |= replay_album_chart(
        app,
        ui,
        &summary.albums,
        scroll_target == Some(ReplayStoryPage::Albums),
    );
    landed
}

fn replay_section_header(ui: &mut Ui, title: &str, scroll_to: bool) -> egui::Response {
    ui.add_space(34.0);
    let response = ui.label(
        RichText::new(title)
            .font(theme::bold(21.0))
            .color(theme::text()),
    );
    ui.add_space(14.0);
    if scroll_to {
        response.scroll_to_me(Some(egui::Align::Min));
    }
    response
}

fn replay_hours(ui: &mut Ui, hours: &[u64; 24], scroll_to: bool) -> bool {
    let header = replay_section_header(ui, "When you listen", scroll_to);
    let max = *hours.iter().max().unwrap_or(&0);
    let width = ui.available_width().min(720.0);
    let (rect, _) = ui.allocate_exact_size(vec2(width, 82.0), Sense::hover());
    for (index, value) in hours.iter().enumerate() {
        let gap = 3.0;
        let bar_width = (rect.width() - gap * 23.0) / 24.0;
        let height = if max == 0 {
            3.0
        } else {
            6.0 + 58.0 * (*value as f32 / max as f32)
        };
        let bar = Rect::from_min_size(
            pos2(
                rect.left() + index as f32 * (bar_width + gap),
                rect.bottom() - height - 15.0,
            ),
            vec2(bar_width.max(1.0), height),
        );
        ui.painter().rect_filled(
            bar,
            3.0,
            theme::lerp_color(
                theme::glass(0.18),
                theme::text(),
                if max == 0 { 0.25 } else { 0.72 },
            ),
        );
    }
    ui.painter().text(
        rect.left_bottom(),
        Align2::LEFT_BOTTOM,
        "12 AM",
        theme::regular(10.5),
        theme::text_dim(),
    );
    ui.painter().text(
        rect.right_bottom(),
        Align2::RIGHT_BOTTOM,
        "11 PM",
        theme::regular(10.5),
        theme::text_dim(),
    );
    scroll_to && header.rect.is_positive()
}

fn replay_song_chart(
    app: &mut App,
    ui: &mut Ui,
    songs: &[super::replay::RankedSong],
    scroll_to: bool,
) -> bool {
    let header = replay_section_header(ui, "Top songs", scroll_to);
    for (index, song) in songs.iter().take(10).enumerate() {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("{:02}", index + 1))
                    .font(theme::semibold(12.0))
                    .color(theme::text_dim()),
            );
            if ui
                .selectable_label(
                    false,
                    format!("{}\n{}", song.track.title, song.track.artist_line()),
                )
                .clicked()
            {
                replay_play_action(app, &song.track);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(format!(
                        "{} · {} plays",
                        replay_duration(song.listened_ms),
                        song.plays
                    ))
                    .font(theme::regular(11.5))
                    .color(theme::text_dim()),
                );
            });
        });
    }
    scroll_to && header.rect.is_positive()
}

fn replay_artist_chart(
    app: &mut App,
    ui: &mut Ui,
    artists: &[super::replay::RankedArtist],
    scroll_to: bool,
) -> bool {
    if artists.is_empty() {
        return false;
    }
    let header = replay_section_header(ui, "Top artists", scroll_to);
    for (index, artist) in artists.iter().take(10).enumerate() {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("{:02}", index + 1))
                    .font(theme::semibold(12.0))
                    .color(theme::text_dim()),
            );
            if ui.selectable_label(false, &artist.name).clicked() {
                app.actions.push(Action::Go(
                    artist
                        .id
                        .clone()
                        .map_or_else(|| Page::Search(artist.name.clone()), Page::Artist),
                ));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(format!(
                        "{} · {} plays",
                        replay_duration(artist.listened_ms),
                        artist.plays
                    ))
                    .font(theme::regular(11.5))
                    .color(theme::text_dim()),
                );
            });
        });
    }
    scroll_to && header.rect.is_positive()
}

fn replay_album_chart(
    app: &mut App,
    ui: &mut Ui,
    albums: &[super::replay::RankedAlbum],
    scroll_to: bool,
) -> bool {
    if albums.is_empty() {
        return false;
    }
    let header = replay_section_header(ui, "Top albums", scroll_to);
    for (index, album) in albums.iter().take(10).enumerate() {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("{:02}", index + 1))
                    .font(theme::semibold(12.0))
                    .color(theme::text_dim()),
            );
            if ui
                .selectable_label(false, format!("{}\n{}", album.name, album.artist))
                .clicked()
                && let Some(id) = album.id.clone()
            {
                app.actions.push(Action::Go(Page::Album(id)));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(format!(
                        "{} · {} plays",
                        replay_duration(album.listened_ms),
                        album.plays
                    ))
                    .font(theme::regular(11.5))
                    .color(theme::text_dim()),
                );
            });
        });
    }
    scroll_to && header.rect.is_positive()
}

fn replay_duration(ms: u64) -> String {
    let minutes = ms / 60_000;
    if minutes < 60 {
        format!("{minutes} min")
    } else {
        format!("{} hr {} min", minutes / 60, minutes % 60)
    }
}

fn matches_track_search(track: &Track, query: &str) -> bool {
    let query = query.trim().to_lowercase();
    query.is_empty()
        || track.title.to_lowercase().contains(&query)
        || track.artist_line().to_lowercase().contains(&query)
        || track
            .album
            .as_ref()
            .is_some_and(|album| album.name.to_lowercase().contains(&query))
}

fn matches_card_search(card: &Card, query: &str) -> bool {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return true;
    }
    let target = match &card.target {
        Target::Artist(id) | Target::Album(id) | Target::Playlist(id) => id,
        Target::Song(track) => &track.id,
    };
    card.title.to_lowercase().contains(&query)
        || card.subtitle.to_lowercase().contains(&query)
        || target.to_lowercase().contains(&query)
}

fn filtered_track_indices(tracks: &[Track], query: &str) -> Vec<usize> {
    tracks
        .iter()
        .enumerate()
        .filter_map(|(index, track)| matches_track_search(track, query).then_some(index))
        .collect()
}

fn filtered_cards(cards: &[Card], query: &str) -> Vec<Card> {
    cards
        .iter()
        .filter(|card| matches_card_search(card, query))
        .cloned()
        .collect()
}

fn downloads(app: &mut App, ui: &mut Ui, now: f64) {
    page_title(ui, "Downloads");
    let songs = crate::downloads::list();
    ui.add_space(4.0);
    ui.label(
        RichText::new(format!(
            "{} songs \u{2022} {}",
            songs.len(),
            crate::downloads::folder().display()
        ))
        .font(theme::regular(13.0))
        .color(theme::text_dim()),
    );
    ui.add_space(12.0);
    if songs.is_empty() {
        ui.label(
            RichText::new("No downloads yet")
                .font(theme::semibold(16.0))
                .color(theme::text()),
        );
        ui.add_space(4.0);
        ui.label(
            RichText::new("Right-click a song and choose Download to keep it on this computer, playable offline.")
                .font(theme::regular(13.0))
                .color(theme::text_dim()),
        );
        ui.add_space(10.0);
        if pill(ui, "Open folder", Some(icon::FOLDER_OPEN), false).clicked() {
            crate::downloads::open_folder();
        }
        return;
    }
    ui.horizontal(|ui| {
        if pill(ui, "Play", Some(icon::PLAY), true).clicked() {
            app.actions.push(Action::Play(songs.clone(), 0));
        }
        if pill(ui, "Shuffle", Some(icon::SHUFFLE), false).clicked() {
            let mut t = songs.clone();
            super::shuffle(&mut t);
            app.actions.push(Action::Play(t, 0));
        }
        if pill(ui, "Open folder", Some(icon::FOLDER_OPEN), false).clicked() {
            crate::downloads::open_folder();
        }
    });
    ui.add_space(12.0);
    let rows = Rows::new(app, now);
    list(
        ui,
        &rows,
        &app.liked,
        &songs,
        true,
        |_, _| None,
        ListCtx {
            sel: &mut app.selection,
            page: &app.page,
            own: false,
            local_playlist_id: None,
            index_map: None,
        },
        &mut app.actions,
    );
}

const SETTINGS_RAIL_WIDTH: f32 = 220.0;
const SETTINGS_RAIL_GAP: f32 = 24.0;
const SETTINGS_SIDE_BY_SIDE_MIN: f32 = 820.0;
const SETTINGS_PLAYER_CLEARANCE: f32 = 96.0;
const SETTINGS_ROW_MIN_HEIGHT: f32 = 18.0;

fn settings(app: &mut App, ui: &mut Ui, pane: Option<super::SettingsPane>) {
    let full = ui.available_rect_before_wrap();
    let w = full.width().min(1120.0);
    let left = full.left() + ((full.width() - w) / 2.0).max(0.0);
    let rect = Rect::from_min_size(pos2(left, full.top()), vec2(w, full.height()));
    let mut root = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    let mut selected_pane = pane.unwrap_or(super::SettingsPane::Appearance);

    page_title(&mut root, "Settings");
    root.add_space(12.0);
    egui::Frame::new()
        .fill(theme::glass(0.07))
        .corner_radius(8.0)
        .inner_margin(egui::Margin::symmetric(12, 5))
        .show(&mut root, |ui| {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(20.0, 28.0), Sense::hover());
                glyphs::draw(ui, r.center(), 16.0, glyphs::SEARCH, theme::text_dim());
                ui.add_sized(
                    vec2((ui.available_width() - 4.0).max(100.0), 28.0),
                    egui::TextEdit::singleline(&mut app.settings_search)
                        .frame(egui::Frame::NONE)
                        .hint_text("Search settings…"),
                );
            });
        });
    root.add_space(12.0);

    let rail_height = rect.bottom() - SETTINGS_PLAYER_CLEARANCE - root.cursor().top();
    let side_by_side = w >= SETTINGS_SIDE_BY_SIDE_MIN
        && rail_height >= SETTINGS_ROW_MIN_HEIGHT * PANES.len() as f32;
    if !side_by_side {
        if let Some(next) = settings_pane_picker(&mut root, selected_pane, true) {
            settings_select(app, next);
            selected_pane = next;
        }
        root.add_space(10.0);
    }

    let body = root
        .available_rect_before_wrap()
        .with_max_y(rect.bottom() - SETTINGS_PLAYER_CLEARANCE);
    if body.height() > 0.0 {
        if side_by_side {
            let rail_rect = Rect::from_min_max(
                body.min,
                pos2(body.left() + SETTINGS_RAIL_WIDTH, body.bottom()),
            );
            let mut rail = root.new_child(
                egui::UiBuilder::new()
                    .max_rect(rail_rect)
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            rail.set_width(SETTINGS_RAIL_WIDTH);
            rail.spacing_mut().item_spacing.y = 0.0;
            let row_height = (body.height() / PANES.len() as f32).min(40.0);
            let mut next = None;
            for (candidate, _, _) in PANES {
                if settings_category_row_sized(
                    &mut rail,
                    candidate,
                    selected_pane == candidate,
                    row_height,
                )
                .clicked()
                {
                    next = Some(candidate);
                }
            }
            if let Some(next) = next {
                settings_select(app, next);
                selected_pane = next;
            }

            let content_rect = Rect::from_min_max(
                pos2(
                    body.left() + SETTINGS_RAIL_WIDTH + SETTINGS_RAIL_GAP,
                    body.top(),
                ),
                body.max,
            );
            let mut content = root.new_child(
                egui::UiBuilder::new()
                    .max_rect(content_rect)
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            show_settings_content(app, &mut content, selected_pane);
        } else {
            show_settings_content(app, &mut root, selected_pane);
        }
    }
    ui.advance_cursor_after_rect(rect);
}

fn pane_title(pane: super::SettingsPane) -> &'static str {
    PANES
        .iter()
        .find(|(candidate, _, _)| *candidate == pane)
        .map_or("Appearance", |(_, title, _)| *title)
}

fn settings_select(app: &mut App, pane: super::SettingsPane) {
    if app.page != Page::Setting(pane) {
        app.page = Page::Setting(pane);
        app.page_loaded();
    }
}

fn settings_category_row_sized(
    ui: &mut Ui,
    pane: super::SettingsPane,
    selected: bool,
    height: f32,
) -> egui::Response {
    let (_, title, description) = PANES
        .iter()
        .find(|(candidate, _, _)| *candidate == pane)
        .expect("every settings pane has a navigation label");
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
    let response = widgets::named(response, *title)
        .on_hover_text(*description)
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let hovered = theme::anim_bool(
        ui.ctx(),
        response.id.with("hover"),
        response.hovered(),
        0.14,
    );
    if selected || hovered > 0.0 {
        ui.painter().rect_filled(
            rect,
            9.0,
            theme::glass(0.10 * selected as u8 as f32 + 0.06 * hovered),
        );
    }
    let ink = theme::lerp_color(
        theme::text_dim(),
        theme::text(),
        hovered.max(selected as u8 as f32),
    );
    glyphs::draw(
        ui,
        pos2(rect.left() + 17.0, rect.center().y),
        (height * 0.42).clamp(12.0, 15.0),
        pane_icon(pane),
        ink,
    );
    widgets::text_at(
        ui,
        pos2(rect.left() + 36.0, rect.center().y - height * 0.22),
        title,
        if selected {
            theme::semibold((height * 0.38).clamp(11.5, 13.5))
        } else {
            theme::regular((height * 0.38).clamp(11.5, 13.5))
        },
        ink,
        rect.width() - 46.0,
    );
    response
}

pub(super) fn settings_pane_picker(
    ui: &mut Ui,
    selected_pane: super::SettingsPane,
    include_account: bool,
) -> Option<super::SettingsPane> {
    let width = ui.available_width();
    let button = dropdown_button(ui, pane_title(selected_pane), width, "Settings category");
    let mut next = None;
    egui::Popup::menu(&button).show(|menu| {
        menu.set_min_width(width);
        menu.spacing_mut().item_spacing = vec2(0.0, 2.0);
        let includes = |pane| {
            include_account
                || !matches!(pane, super::SettingsPane::Account | super::SettingsPane::Shortcuts)
        };
        let count = PANES.iter().filter(|(pane, _, _)| includes(*pane)).count() as f32;
        let max_height = (ui.ctx().content_rect().height() - 120.0).clamp(180.0, 420.0);
        let row_height = ((max_height - 2.0 * (count - 1.0)) / count).clamp(24.0, 40.0);
        egui::ScrollArea::vertical()
            .id_salt("settings-category-picker")
            .max_height(max_height)
            .show(menu, |menu| {
                for (candidate, _, _) in PANES {
                    if includes(candidate)
                        && settings_category_row_sized(menu, candidate, selected_pane == candidate, row_height)
                            .clicked()
                    {
                        next = Some(candidate);
                        menu.close();
                    }
                }
            });
    });
    next
}

fn show_settings_content(app: &mut App, ui: &mut Ui, pane: super::SettingsPane) {
    let query = app.settings_search.trim().to_lowercase();
    ui.ctx().data_mut(|d| {
        d.insert_temp(egui::Id::unique("settings-search-query"), query.clone());
        d.insert_temp(egui::Id::unique("settings-search-matches"), 0usize);
        d.insert_temp(egui::Id::unique("settings-view"), true);
    });
    egui::ScrollArea::vertical()
        .id_salt(("settings-pane", pane))
        .auto_shrink(false)
        .show(ui, |ui| {
            settings_pane(app, ui, pane);
            let matches = ui.ctx().data(|d| {
                d.get_temp::<usize>(egui::Id::unique("settings-search-matches"))
                    .unwrap_or(0)
            });
            if !query.is_empty() && matches == 0 {
                ui.add_space(12.0);
                ui.label(
                    RichText::new(
                        "No matching settings in this section. Choose another section or clear the search.",
                    )
                    .color(theme::text_dim()),
                );
            }
            ui.add_space(36.0);
            let (rect, _) = ui.allocate_exact_size(
                vec2(ui.available_width(), 16.0),
                Sense::hover(),
            );
            let line = format!("aveu {} maintained by night", env!("CARGO_PKG_VERSION"));
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                line,
                theme::regular(11.5),
                theme::text_dim(),
            );
            ui.add_space(12.0);
            ui.vertical_centered(|ui| {
                if pill(ui, "GitHub", None, false)
                    .on_hover_text("Open the source code")
                    .clicked()
                {
                    ui.ctx()
                        .open_url(egui::OpenUrl::new_tab(env!("CARGO_PKG_REPOSITORY")));
                }
            });
            ui.add_space(40.0);
        });
    ui.ctx()
        .data_mut(|d| d.insert_temp(egui::Id::unique("settings-view"), false));
}

pub(super) const PANES: [(super::SettingsPane, &str, &str); 11] = {
    use super::SettingsPane::*;
    [
        (
            Appearance,
            "Appearance",
            "Theme, font, animation, artwork and interface choices",
        ),
        (
            Playback,
            "Playback",
            "Queue, autoplay, volume, output device, crossfade, Hi-Res and Atmos",
        ),
        (
            Lyrics,
            "Lyrics",
            "Lyrics providers, timing, translation and romanization",
        ),
        (Equalizer, "Equalizer", "Tone, seven bands and balance"),
        (
            Downloads,
            "Downloads",
            "Download location and library behavior",
        ),
        (
            Account,
            "Account & integrations",
            "YouTube Music, Spotify, Discord and Last.fm",
        ),
        (
            Window,
            "Window",
            "Window materials, controls, sidebar and renderer",
        ),
        (Network, "Network", "Proxy and connection test"),
        (Artists, "Artists", "Artist signatures"),
        (
            Shortcuts,
            "Keyboard shortcuts",
            "Every key the app answers to",
        ),
        (
            Miscellaneous,
            "Miscellaneous",
            "Update channel and offline mode preferences",
        ),
    ]
};

pub(super) fn pane_icon(pane: super::SettingsPane) -> glyphs::Glyph {
    use super::SettingsPane::*;
    match pane {
        Account => glyphs::PERSON,
        Playback => glyphs::PLAY,
        Equalizer => glyphs::MUSIC_NOTE,
        Downloads => glyphs::DOWNLOAD,
        Lyrics => glyphs::LYRICS,
        Artists => glyphs::PERSON_CIRCLE,
        Appearance => glyphs::SETTINGS,
        Window => glyphs::MAXIMIZE_2,
        Network => glyphs::AIRPLAY,
        Shortcuts => glyphs::QUEUE,
        Miscellaneous => glyphs::SPARKLES,
    }
}

pub(super) fn settings_pane(app: &mut App, ui: &mut Ui, pane: super::SettingsPane) {
    use super::SettingsPane::*;
    match pane {
        Account => settings_account(app, ui),
        Playback => settings_playback(app, ui),
        Equalizer => settings_equalizer(app, ui),
        Downloads => settings_downloads(app, ui),
        Lyrics => settings_lyrics(app, ui),
        Artists => settings_artists(app, ui),
        Appearance => {
            settings_appearance(app, ui);
            section_label(ui, "Search", None);
            settings_card(ui, |ui| {
                setting_row(
                    ui,
                    "Enable YouTube Search",
                    Some("A YouTube switch over the results, for videos beyond YouTube Music's."),
                    |ui| {
                        if toggle(ui, &mut app.youtube_search, "Enable YouTube Search").changed()
                            && !app.youtube_search
                        {
                            app.search_youtube = false;
                        }
                    },
                );
            });
            section_label(ui, "Tabs", None);
            settings_card(ui, |ui| {
                setting_row(
                    ui,
                    "Hide Radio tab",
                    Some("Hide YouTube Music Radio in the sidebar."),
                    |ui| {
                        toggle(ui, &mut app.hide_radio, "Hide Radio tab");
                    },
                );
                divider(ui);
                setting_row(
                    ui,
                    "Hide Podcasts tab",
                    Some("Removes podcasts from the sidebar."),
                    |ui| {
                        toggle(ui, &mut app.hide_podcasts, "Hide Podcasts tab");
                    },
                );
                divider(ui);
                setting_row(
                    ui,
                    "Hide Quick picks",
                    Some("Removes the Quick picks shelf from Home."),
                    |ui| {
                        toggle(ui, &mut app.hide_quick_picks, "Hide Quick picks");
                    },
                );
                divider(ui);
                setting_row(
                    ui,
                    "Drag shelves with mouse",
                    Some(
                        "Grab a shelf with the left mouse button and drag to swipe through its cards.",
                    ),
                    |ui| {
                        toggle(ui, &mut app.drag_shelves, "Drag shelves with mouse");
                    },
                );
                divider(ui);
                setting_row(
                    ui,
                    "Hide Top Picks for You",
                    Some("Removes the portrait recommendations from Home."),
                    |ui| {
                        toggle(ui, &mut app.hide_top_picks, "Hide Top Picks for You");
                    },
                );
                divider(ui);
                setting_row(
                    ui,
                    "Hide Find your mood",
                    Some("Removes the mood station tiles from Home."),
                    |ui| {
                        toggle(ui, &mut app.hide_home_moods, "Hide Find your mood");
                    },
                );
                divider(ui);
                setting_row(
                    ui,
                    "Hide videos from Home",
                    Some("Leaves music videos out of Home's shelves."),
                    |ui| {
                        toggle(ui, &mut app.hide_home_videos, "Hide videos from Home");
                    },
                );
            });
        }
        Window => settings_window(app, ui),
        Network => {
            section_label(ui, "Network", None);
            settings_card(ui, |ui| network(app, ui));
        }
        Miscellaneous => settings_updates(app, ui),
        Shortcuts => settings_shortcuts(ui),
    }
}

pub(super) fn settings_updates(app: &mut App, ui: &mut Ui) {
    section_label(ui, "Content", None);
    settings_card(ui, |ui| {
        setting_row(
            ui,
            "Hide AI-generated music",
            Some("Hide tracks labeled as AI-generated and known AI music channels."),
            |ui| {
                if toggle(ui, &mut app.hide_ai_music, "Hide AI-generated music").changed() {
                    crate::ytm::set_hide_ai_music(app.hide_ai_music);
                    if !app.offline_only {
                        app.home = None;
                        app.explore = None;
                    }
                    app.search = None;
                    app.youtube_results = None;
                    app.youtube_asked.clear();
                    app.mood = None;
                    if !app.offline_only && let Some(query) = app.radio_search.reset_catalog() {
                        app.backend.request(crate::backend::Req::RadioSearch(query));
                    }
                }
            },
        );
    });
    section_label(ui, "Privacy", None);
    settings_card(ui, |ui| {
        setting_row(
            ui,
            "Share listening status",
            Some("Include this player in aveu’s public Listening now count while music is playing."),
            |ui| { toggle(ui, &mut app.listening_presence.enabled, "Share listening status"); },
        );
    });
    section_label(ui, "Software updates", None);
    settings_card(ui, |ui| {
        setting_row(
            ui,
            "Nightly updates",
            Some("Get the latest nightly builds. Turn this off to receive stable releases only."),
            |ui| {
                if toggle(ui, &mut app.nightly_updates, "Nightly updates").changed() {
                    app.update_checked = None;
                    app.update_announced = false;
                }
            },
        );
    });
    section_label(ui, "Playback & network", None);
    settings_card(ui, |ui| {
        setting_row(
            ui,
            "Offline Only",
            Some(
                "Block network requests, play downloads and media in your selected folder, and keep library changes on this device until you turn it off.",
            ),
            |ui| {
                let was = app.offline_only;
                if toggle(ui, &mut app.offline_only, "Offline Only").changed() {
                    app.backend.set_offline_only(app.offline_only);
                    app.suggestions = Default::default();
                    app.suggest_due = None;
                    app.radio_search.invalidate();
                    if app.offline_only {
                        app.load_offline_pages();
                    } else {
                        app.home = None;
                        app.explore = None;
                        app.home_loading = false;
                    }
                    if was && !app.offline_only {
                        app.local_sync_retry_at = 0.0;
                        app.refresh();
                    }
                }
            },
        );
    });
}

fn settings_account(app: &mut App, ui: &mut Ui) {
    let busy = app.signing_in.load(Ordering::Relaxed);
    let (mut sign_in, mut sign_out) = (false, false);
    let now = ui.input(|i| i.time);
    if app.logged_in && app.channels_asked.is_none_or(|at| now - at > 60.0) {
        app.channels_asked = Some(now);
        app.backend.request(crate::backend::Req::Channels);
    }
    settings_card(ui, |ui| {
        if app.logged_in {
            let name = app
                .account_name
                .clone()
                .unwrap_or_else(|| "YouTube Music".to_owned());
            setting_glyph_row(
                ui,
                Some(glyphs::YOUTUBE_MUSIC),
                &name,
                Some("YouTube Music account. Saved encrypted in Windows Credential Manager."),
                |ui| {
                    sign_out = pill(ui, "Sign out", Some(icon::LOG_OUT), false).clicked();
                },
            );
            if app
                .channels
                .as_ref()
                .is_some_and(|c| c.list.len() > 1 || !c.list.iter().any(|l| l.page_id == c.current))
            {
                divider(ui);
                setting_glyph_row(
                    ui,
                    Some(glyphs::PERSON_CIRCLE),
                    "Listen as",
                    Some(
                        "A Google account can have Personal and Brand profiles. Each has its own library, likes and history.",
                    ),
                    |ui| {
                        channel_picker(app, ui);
                    },
                );
            }
        } else {
            setting_glyph_row(
                ui,
                Some(glyphs::YOUTUBE_MUSIC),
                "Not signed in",
                Some("Sign in with Google to get your YouTube Music home feed, library and likes."),
                |ui| {
                    if busy {
                        ui.spinner();
                    } else {
                        sign_in = pill(ui, "Sign in with Google", Some(icon::CIRCLE_USER), true)
                            .clicked();
                    }
                },
            );
        }
    });
    if busy {
        ui.add_space(6.0);
        ui.label(
            RichText::new("Finish signing in in the window that opened.")
                .font(theme::regular(12.5))
                .color(theme::text_dim()),
        );
    }
    if sign_in {
        app.start_sign_in(ui.ctx());
    }
    if sign_out {
        app.backend.request(crate::backend::Req::Logout);
    }
    super::transfer::spotify_section(app, ui);
    settings_integrations(app, ui);
}

fn channel_picker(app: &mut App, ui: &mut Ui) {
    let Some(crate::backend::Channels {
        list,
        current,
        epoch,
    }) = &app.channels
    else {
        return;
    };
    let label = |c: &crate::ytm::Channel| match (&c.handle, c.has_channel) {
        (Some(h), _) => format!("{} ({h})", c.name),
        (None, false) => format!("{} (No channel)", c.name),
        (None, true) => c.name.clone(),
    };
    let shown = match list.iter().find(|c| c.page_id == *current) {
        Some(c) => c.handle.clone().unwrap_or_else(|| label(c)),
        None => "Another channel".to_owned(),
    };
    if app.transfer.running() {
        ui.label(
            RichText::new("Not while a transfer runs")
                .font(theme::regular(13.0))
                .color(theme::text_dim()),
        );
        return;
    }
    let switching = app.switching_to.is_some();
    let btn = dropdown_button(
        ui,
        if switching { "Switching…" } else { &shown },
        220.0,
        "Channel",
    );
    let mut pick = None;
    egui::Popup::menu(&btn).show(|ui| {
        ui.set_width(300.0);
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        egui::ScrollArea::vertical()
            .max_height(320.0)
            .show(ui, |ui| {
                ui.add_space(4.0);
                for c in list {
                    if option_row(ui, &label(c), c.page_id == *current).clicked() {
                        pick = Some(c.clone());
                        ui.close();
                    }
                }
                ui.add_space(4.0);
            });
    });
    if let Some(c) = pick.filter(|c| c.page_id != *current && !switching) {
        app.switching_to = Some(label(&c));
        app.backend.request(crate::backend::Req::SwitchChannel {
            page_id: c.page_id,
            epoch: *epoch,
        });
    }
}

fn settings_playback(app: &mut App, ui: &mut Ui) {
    section_label(ui, "Playback", None);
    settings_card(ui, |ui| {
        setting_row(
            ui,
            "Autoplay",
            Some("Keep playing similar songs when the queue ends."),
            |ui| {
                toggle(ui, &mut app.autoplay, "Autoplay");
            },
        );
        divider(ui);
        setting_row(
            ui,
            "Volume normalization",
            Some("Turn loud songs down to the same level, like YouTube Music does."),
            |ui| {
                if toggle(ui, &mut app.normalize, "Volume normalization").changed() {
                    app.audio.set_normalize(app.normalize);
                }
            },
        );
        divider(ui);
        setting_row(
            ui,
            "Spatial audio",
            Some("Widens stereo songs for a more immersive feel."),
            |ui| {
                if toggle(ui, &mut app.spatial, "Spatial audio").changed() {
                    app.audio.set_spatial(app.spatial);
                }
            },
        );
        divider(ui);
        setting_row(
            ui,
            "Logarithmic volume",
            Some(
                "Space the volume slider out the way ears hear loudness, so quiet levels aren't squeezed into its first few pixels.",
            ),
            |ui| {
                if toggle(ui, &mut app.log_volume, "Logarithmic volume").changed() {
                    app.audio.set_log_volume(app.log_volume);
                }
            },
        );
        divider(ui);
        setting_row(
            ui,
            "Play songs, not music videos",
            Some(
                "An official music video plays as its song, the album recording, when YouTube Music has one: no intros, skits or video-only edits. Lists still show what they hold.",
            ),
            |ui| {
                toggle(ui, &mut app.play_songs, "Play songs, not music videos");
            },
        );
        divider(ui);
        setting_row(
            ui,
            "Load songs and videos together",
            Some(
                "As a song starts, its music video loads too (and a video's song), so switching between them is instant. Uses the data of both.",
            ),
            |ui| {
                toggle(ui, &mut app.load_both, "Load songs and videos together");
            },
        );
        if crate::motion::supported() {
            divider(ui);
            setting_row(
                ui,
                "Show music videos",
                Some("Show video in the expanded player when a music video is playing."),
                |ui| {
                    if toggle(ui, &mut app.show_music_videos, "Show music videos").changed()
                        && !app.show_music_videos
                    {
                        app.video = None;
                    }
                },
            );
            divider(ui);
            setting_row(
                ui,
                "Music video quality",
                Some("How sharp a music video's picture is in Now playing. Higher uses more data."),
                |ui| {
                    let btn = dropdown_button(
                        ui,
                        &format!("{}p", app.video_height),
                        210.0,
                        "Music video quality",
                    );
                    let mut pick = None;
                    egui::Popup::menu(&btn).show(|ui| {
                        ui.set_width(210.0);
                        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                        ui.add_space(4.0);
                        for q in [1080, 720, 480, 360] {
                            if option_row(ui, &format!("{q}p"), app.video_height == q).clicked() {
                                pick = Some(q);
                                ui.close();
                            }
                        }
                        ui.add_space(4.0);
                    });
                    if let Some(q) = pick {
                        app.set_video_height(q);
                    }
                },
            );
        }
        divider(ui);
        setting_row(
            ui,
            "Output device",
            Some(
                "Where the music plays. A disconnected device falls back to the system default until it returns.",
            ),
            |ui| {
                output_device_picker(app, ui);
            },
        );
        divider(ui);
        super::cast::outputs(app, ui);
        divider(ui);
        setting_row(
            ui,
            "Listen Together button",
            Some(
                "Show Listen Together beside audio output in the expanded player. It stays visible while you are in a party.",
            ),
            |ui| {
                toggle(ui, &mut app.show_listen_together, "Listen Together button");
            },
        );
        divider(ui);
        setting_row(
            ui,
            "Automix",
            Some(
                "Slide between songs on the beat. On first use, aveu downloads its Beat This! and Open-Unmix models into this desktop app's own data folder. They run locally and guide the downbeat and vocal overlap; the live tempo detector remains as a fallback.",
            ),
            |ui| {
                if toggle(ui, &mut app.automix, "Automix").changed() {
                    app.set_crossfade();
                }
            },
        );
        if !app.automix {
            divider(ui);
            setting_row(
                ui,
                "Crossfade songs",
                Some("Blend the end of each song into the start of the next."),
                |ui| {
                    if toggle(ui, &mut app.crossfade, "Crossfade songs").changed() {
                        app.set_crossfade();
                    }
                },
            );
            if app.crossfade {
                divider(ui);
                setting_row(ui, "Crossfade length", None, |ui| {
                    if seconds_slider(
                        ui,
                        &mut app.crossfade_secs,
                        1..=super::CROSSFADE_MAX,
                        "Crossfade length",
                    )
                    .changed()
                    {
                        app.set_crossfade();
                    }
                });
            }
        }
        divider(ui);
        setting_row(
            ui,
            "Skip non-music parts",
            Some(
                "Jump over talking, skits and sponsor breaks in music videos, as marked by the SponsorBlock community. Album songs don't have any.",
            ),
            |ui| {
                if toggle(ui, &mut app.sponsorblock, "Skip non-music parts").changed() {
                    app.request_segments();
                }
            },
        );
        divider(ui);
        setting_row(
            ui,
            "Sources",
            Some(
                "Play from YouTube Music or enable compatible audio add-ons.",
            ),
            |_| {},
        );
        divider(ui);
        setting_row(
            ui,
            "YouTube Music",
            Some("Use YouTube Music for audio. Home, Radio, and Search can still use its catalogue."),
            |ui| {
                if toggle(ui, &mut app.youtube_music_enabled, "YouTube Music").changed() {
                    app.backend.set_youtube_music_enabled(app.youtube_music_enabled);
                }
            },
        );
        ui.add_space(12.0);
        hires_sources_editor(app, ui);
        ui.add_space(10.0);
        divider(ui);
        setting_row(
            ui,
            "Prefer Dolby Atmos",
            Some(
                "Ask the hi-res sources for a Dolby Atmos copy when they offer one. Falls back to the best stereo copy when the stream's codec can't be decoded.",
            ),
            |ui| {
                if toggle(ui, &mut app.prefer_atmos, "Prefer Dolby Atmos").changed() {
                    app.backend.set_prefer_atmos(app.prefer_atmos);
                }
            },
        );
    });
}

fn settings_equalizer(app: &mut App, ui: &mut Ui) {
    let before = app.eq;
    section_label(ui, "Equalizer", None);
    settings_card(ui, |ui| {
        setting_row(
            ui,
            "Equalizer",
            Some("Shapes the sound inside aveu, before it reaches the system."),
            |ui| {
                toggle(ui, &mut app.eq.on, "Equalizer");
            },
        );
    });
    let eq = &mut app.eq;
    ui.add_enabled_ui(eq.on, |ui| {
        ui.add_space(18.0);
        ui.horizontal(|ui| {
            for (manual, label) in [(false, "Dynamic"), (true, "Manual")] {
                if widgets::chip(ui, label, eq.manual == manual).clicked() {
                    eq.manual = manual;
                }
            }
        });
        if !eq.manual {
            section_label(ui, "Tone", None);
            tone_pad(ui, &mut eq.tilt, &mut eq.contour);
            let sign = |v: i32| if v > 0 { format!("+{v}") } else { v.to_string() };
            let readout = format!("Tilt {}      Contour {}", sign(eq.tilt), sign(eq.contour));
            let (rect, _) = ui.allocate_exact_size(vec2(pad_width(ui), 28.0), Sense::hover());
            ui.painter().text(rect.center(), Align2::CENTER_CENTER, readout, theme::semibold(13.5), theme::text());
            for (focused, label) in [(false, "Broad"), (true, "Focused")] {
                if option_row(ui, label, eq.focused == focused).clicked() {
                    eq.focused = focused;
                }
            }
            eq_footer(
                ui,
                if eq.focused {
                    "Drag left for a warmer sound and right for a brighter one; down scoops the middle, up brings it forward. Focused works on narrower stretches, so it changes less around what it moves."
                } else {
                    "Drag left for a warmer sound and right for a brighter one; down scoops the middle, up brings it forward. Broad moves wide stretches of the spectrum at once."
                },
            );
        } else {
            section_label(ui, "Preset", None);
            let current = crate::eq::preset_of(&eq.bands);
            let btn = dropdown_button(ui, current.map_or("Custom", |i| crate::eq::PRESETS[i].0), 220.0, "Preset");
            egui::Popup::menu(&btn).show(|ui| {
                ui.set_width(240.0);
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                egui::ScrollArea::vertical().max_height(340.0).show(ui, |ui| {
                    ui.add_space(4.0);
                    for (i, (name, bands)) in crate::eq::PRESETS.iter().enumerate() {
                        if option_row(ui, name, current == Some(i)).clicked() {
                            eq.bands = *bands;
                            ui.close();
                        }
                    }
                    ui.add_space(4.0);
                });
            });
            section_label(ui, "Bands", None);
            band_faders(ui, &mut eq.bands);
            let (rect, resp) = ui.allocate_exact_size(vec2(130.0, 30.0), Sense::click());
            let resp = widgets::named(resp, "Reset all bands").on_hover_cursor(egui::CursorIcon::PointingHand);
            ui.painter().text(rect.left_center(), Align2::LEFT_CENTER, "Reset all bands", theme::semibold(13.5), theme::RED);
            if resp.clicked() {
                eq.bands = [0.0; 7];
            }
            eq_footer(ui, "Moving a band leaves the preset behind and the curve becomes your own.");
        }
        section_label(ui, "Balance", None);
        balance_slider(ui, &mut eq.balance);
        eq_footer(ui, "Shifts the sound towards one ear by quietening the other.");
    });
    if app.eq != before {
        app.audio.set_eq(app.eq.tuning());
    }
}

fn eq_footer(ui: &mut Ui, text: &str) {
    ui.add_space(4.0);
    ui.add(
        egui::Label::new(
            RichText::new(text)
                .font(theme::regular(11.5))
                .color(theme::text_dim()),
        )
        .wrap(),
    );
}

fn pad_width(ui: &Ui) -> f32 {
    ui.available_width().min(420.0)
}

fn eq_accent(ui: &Ui) -> Color32 {
    ui.ctx()
        .data(|d| d.get_temp::<Color32>(egui::Id::unique("accent")))
        .unwrap_or(theme::RED)
}

fn eq_knob(ui: &Ui, c: egui::Pos2, r: f32) {
    ui.painter()
        .circle_filled(c + vec2(0.0, 1.5), r + 1.5, theme::shade(0.18));
    ui.painter().circle_filled(c, r, Color32::WHITE);
}

fn tone_pad(ui: &mut Ui, x: &mut i32, y: &mut i32) {
    const PUCK: f32 = 19.0;
    let steps = crate::eq::TONE_STEPS;
    let (rect, resp) = ui.allocate_exact_size(vec2(pad_width(ui), 230.0), Sense::click_and_drag());
    let resp = widgets::named(resp, "Tone").on_hover_cursor(egui::CursorIcon::Crosshair);
    let usable = rect.shrink(PUCK);
    if let Some(p) = resp.interact_pointer_pos()
        && (resp.dragged() || resp.clicked() || resp.is_pointer_button_down_on())
    {
        let fx = ((p.x - usable.left()) / usable.width()).clamp(0.0, 1.0);
        let fy = ((p.y - usable.top()) / usable.height()).clamp(0.0, 1.0);
        *x = (fx * (steps * 2) as f32).round() as i32 - steps;
        *y = steps - (fy * (steps * 2) as f32).round() as i32;
    }
    let cols = (steps * 2) as f32;
    let at = |cx: f32, cy: f32| {
        pos2(
            usable.left() + usable.width() * cx / cols,
            usable.top() + usable.height() * cy / cols,
        )
    };
    for c in 0..=steps * 2 {
        for r in 0..=steps * 2 {
            let axis = c == steps || r == steps;
            ui.painter().circle_filled(
                at(c as f32, r as f32),
                2.5,
                theme::with_alpha(theme::text_dim(), if axis { 0.55 } else { 0.3 }),
            );
        }
    }
    let ax = ui
        .ctx()
        .animate_value_with_time(resp.id.with("x"), *x as f32, 0.12);
    let ay = ui
        .ctx()
        .animate_value_with_time(resp.id.with("y"), *y as f32, 0.12);
    let puck = at(ax + steps as f32, steps as f32 - ay);
    for ring in [3.0f32, 2.0, 1.0] {
        ui.painter().circle_filled(
            puck + vec2(0.0, ring),
            PUCK + ring * 2.0,
            theme::shade(0.16 / ring),
        );
    }
    ui.painter().circle_filled(puck, PUCK, Color32::WHITE);
}

fn band_faders(ui: &mut Ui, bands: &mut [f32; 7]) {
    const KNOB: f32 = 10.0;
    let range = crate::eq::BAND_RANGE_DB;
    let (area, _) = ui.allocate_exact_size(vec2(pad_width(ui), 200.0), Sense::hover());
    let col_w = area.width() / 7.0;
    let accent = eq_accent(ui);
    for (i, hz) in crate::eq::BANDS_HZ.iter().enumerate() {
        let col = Rect::from_min_size(
            pos2(area.left() + col_w * i as f32, area.top()),
            vec2(col_w, area.height()),
        );
        let label = if *hz < 1000.0 {
            format!("{hz}")
        } else if hz % 1000.0 == 0.0 {
            format!("{}k", hz / 1000.0)
        } else {
            format!("{:.1}k", hz / 1000.0)
        };
        let fader = Rect::from_center_size(col.center(), vec2(34.0, 150.0));
        let resp = ui.interact(
            fader,
            ui.scope_id().with(("band", i)),
            Sense::click_and_drag(),
        );
        let resp = widgets::named(resp, &format!("{label} Hz"))
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let usable = fader.shrink2(vec2(0.0, KNOB));
        if let Some(p) = resp.interact_pointer_pos()
            && (resp.dragged() || resp.clicked() || resp.is_pointer_button_down_on())
        {
            let f = ((p.y - usable.top()) / usable.height()).clamp(0.0, 1.0);
            let raw = (1.0 - f * 2.0) * range;
            bands[i] = if raw.abs() < 0.6 {
                0.0
            } else {
                ((raw * 2.0).round() / 2.0).clamp(-range, range)
            };
        }
        let v = bands[i];
        let flat = v.abs() < 0.05;
        let gain = if flat {
            "0".to_owned()
        } else if v.fract().abs() < 0.05 {
            format!("{:+}", v.round() as i32)
        } else {
            format!("{v:+.1}")
        };
        ui.painter().text(
            pos2(col.center().x, fader.top() - 12.0),
            Align2::CENTER_CENTER,
            gain,
            theme::semibold(11.5),
            if flat { theme::text_dim() } else { accent },
        );
        ui.painter().text(
            pos2(col.center().x, fader.bottom() + 12.0),
            Align2::CENTER_CENTER,
            label,
            theme::regular(11.5),
            theme::text_dim(),
        );
        let track = Rect::from_center_size(usable.center(), vec2(5.0, usable.height()));
        let knob_y = usable.top() + usable.height() * (1.0 - (v / range + 1.0) / 2.0);
        ui.painter().rect_filled(track, 2.5, theme::glass(0.18));
        if !flat {
            let (a, b) = (track.center().y.min(knob_y), track.center().y.max(knob_y));
            ui.painter()
                .rect_filled(Rect::from_x_y_ranges(track.x_range(), a..=b), 2.5, accent);
        }
        ui.painter().line_segment(
            [
                pos2(track.left() - 2.5, track.center().y),
                pos2(track.right() + 2.5, track.center().y),
            ],
            egui::Stroke::new(1.0, theme::glass(0.4)),
        );
        eq_knob(ui, pos2(track.center().x, knob_y), KNOB);
    }
}

fn balance_slider(ui: &mut Ui, balance: &mut f32) {
    const KNOB: f32 = 10.0;
    let w = pad_width(ui);
    let (head, _) = ui.allocate_exact_size(vec2(w, 22.0), Sense::hover());
    ui.painter().text(
        head.left_center(),
        Align2::LEFT_CENTER,
        "L",
        theme::regular(14.0),
        theme::text(),
    );
    ui.painter().text(
        head.center(),
        Align2::CENTER_CENTER,
        format!("{balance:.2}"),
        theme::regular(14.0),
        theme::text_dim(),
    );
    ui.painter().text(
        head.right_center(),
        Align2::RIGHT_CENTER,
        "R",
        theme::regular(14.0),
        theme::text(),
    );
    let (rect, resp) = ui.allocate_exact_size(vec2(w, KNOB * 2.0 + 8.0), Sense::click_and_drag());
    let resp = widgets::named(resp, "Balance").on_hover_cursor(egui::CursorIcon::PointingHand);
    let usable = rect.shrink2(vec2(KNOB, 0.0));
    if let Some(p) = resp.interact_pointer_pos()
        && (resp.dragged() || resp.clicked() || resp.is_pointer_button_down_on())
    {
        let raw = ((p.x - usable.left()) / usable.width()).clamp(0.0, 1.0) * 2.0 - 1.0;
        *balance = if raw.abs() < 0.04 { 0.0 } else { raw };
    }
    let track = Rect::from_center_size(usable.center(), vec2(usable.width(), 5.0));
    let knob_x = usable.left() + usable.width() * (*balance + 1.0) / 2.0;
    ui.painter().rect_filled(track, 2.5, theme::glass(0.18));
    if balance.abs() > 0.004 {
        let (a, b) = (track.center().x.min(knob_x), track.center().x.max(knob_x));
        ui.painter().rect_filled(
            Rect::from_x_y_ranges(a..=b, track.y_range()),
            2.5,
            eq_accent(ui),
        );
    }
    eq_knob(ui, pos2(knob_x, track.center().y), KNOB);
}

fn hires_sources_editor(app: &mut App, ui: &mut Ui) {
    let mut edited = false;
    let mut remove = None;
    for i in 0..app.hires_sources.len() {
        ui.horizontal(|ui| {
            let field_w = (ui.available_width() - 34.0).max(120.0);
            ui.allocate_ui_with_layout(
                vec2(field_w, 42.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(field_w);
                    if super::text_field(
                        ui,
                        "",
                        &mut app.hires_sources[i],
                        false,
                        "https://your-addon.example",
                    )
                    .changed()
                    {
                        edited = true;
                    }
                },
            );
            if widgets::icon_button(ui, icon::X, 14.0, "Remove source", false).clicked() {
                remove = Some(i);
            }
        });
        ui.add_space(6.0);
    }
    if let Some(i) = remove {
        app.hires_sources.remove(i);
        edited = true;
    }
    if edited {
        app.backend.set_hires_source(&live_sources(app));
        app.addon_search_asked = None;
        app.addon_search_results = None;
    }
    if app.hires_adding {
        let resp = super::text_field(
            ui,
            "",
            &mut app.hires_draft,
            false,
            "https://your-addon.example",
        );
        if app.hires_focus {
            resp.request_focus();
            app.hires_focus = false;
        }
        if resp.lost_focus() {
            let link = app.hires_draft.trim().to_owned();
            if !link.is_empty() && !app.hires_sources.iter().any(|s| s.trim() == link) {
                app.hires_sources.push(link);
                app.backend.set_hires_source(&live_sources(app));
                app.addon_search_asked = None;
                app.addon_search_results = None;
            }
            app.hires_draft.clear();
            app.hires_adding = false;
        }
        ui.add_space(6.0);
    } else if pill(ui, "+  Add a source", None, false).clicked() {
        app.hires_adding = true;
        app.hires_focus = true;
        app.hires_draft.clear();
    }
}

fn live_sources(app: &App) -> String {
    app.hires_sources
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

fn settings_downloads(app: &mut App, ui: &mut Ui) {
    section_label(ui, "Downloads", None);
    ui.label(
        RichText::new("Download songs from their menu and play the saved files offline.")
            .font(theme::regular(13.0))
            .color(theme::text_dim()),
    );
    ui.add_space(12.0);
    settings_card(ui, |ui| {
        use crate::backend::DownloadQuality;
        setting_row(
            ui,
            "Download quality",
            Some("Standard uses up to 128 kbps. High saves lossy audio. Lossless requires a lossless source."),
            |ui| {
                let button = dropdown_button(ui, app.download_quality.label(), 110.0, "Download quality");
                egui::Popup::menu(&button).show(|ui| {
                    for quality in [DownloadQuality::Standard, DownloadQuality::High, DownloadQuality::Lossless] {
                        if option_row(ui, quality.label(), app.download_quality == quality).clicked() {
                            app.download_quality = quality;
                            app.backend.set_download_quality(quality);
                            ui.close();
                        }
                    }
                });
            },
        );
        divider(ui);
        setting_row(
            ui,
            "Automatically download listened songs",
            Some("Save each song after a qualifying listen. Older songs remain available to download from Listening History."),
            |ui| {
                toggle(ui, &mut app.download_listened_songs, "Automatically download listened songs");
            },
        );
        divider(ui);
        let folder = crate::downloads::folder().display().to_string();
        setting_row(ui, "Download folder", Some(&folder), |ui| {
            if pill(ui, "Change", None, false).clicked() {
                crate::downloads::pick_folder(ui.ctx());
            }
            ui.add_space(6.0);
            if pill(ui, "Open", Some(icon::FOLDER_OPEN), false).clicked() {
                crate::downloads::open_folder();
            }
        });
    });
}

fn settings_lyrics(app: &mut App, ui: &mut Ui) {
    section_label(ui, "Lyrics", None);
    settings_card(ui, |ui| {
        setting_row(
            ui,
            "Romanization",
            Some(
                "Japanese, Korean, Chinese, Cyrillic and other scripts in Latin letters. Timed with the lyrics when the source has it.",
            ),
            |ui| {
                toggle(ui, &mut app.show_roman, "Romanization");
            },
        );
        divider(ui);
        setting_row(
            ui,
            "Translation",
            Some(
                "Translated by Unison, or Google when it can't. Lyrics that ship their own translation use it.",
            ),
            |ui| {
                toggle(ui, &mut app.show_trans, "Translation");
            },
        );
        divider(ui);
        setting_row(ui, "Translate into", None, |ui| {
            let current = super::lyric_prefs::LANGUAGES
                .iter()
                .find(|(c, _)| *c == app.lyric_prefs.target)
                .map_or(app.lyric_prefs.target.as_str(), |(_, n)| n);
            let btn = dropdown_button(ui, current, 200.0, "Translate into");
            let just_opened = btn.clicked();
            egui::Popup::menu(&btn).show(|ui| {
                ui.set_width(200.0);
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                egui::ScrollArea::vertical()
                    .max_height(320.0)
                    .show(ui, |ui| {
                        ui.add_space(4.0);
                        for (code, name) in super::lyric_prefs::LANGUAGES {
                            let on = app.lyric_prefs.target == *code;
                            let row = option_row(ui, name, on);
                            if on && just_opened {
                                row.scroll_to_me(Some(egui::Align::Center));
                            }
                            if row.clicked() {
                                app.lyric_prefs.target = (*code).to_owned();
                                ui.close();
                            }
                        }
                        ui.add_space(4.0);
                    });
            });
        });
        divider(ui);
        setting_row(
            ui,
            "Text size",
            Some("Make the lyrics larger or smaller. Works on top of the theme's own size."),
            |ui| {
                let (min, max, step) = super::lyric_prefs::TEXT_SCALE;
                let v = &mut app.lyric_prefs.text_scale;
                if ui
                    .add_enabled(
                        *v < max - 0.01,
                        egui::Button::new("+").min_size(vec2(28.0, 26.0)),
                    )
                    .on_hover_text("Larger")
                    .clicked()
                {
                    *v = ((*v + step) * 10.0).round() / 10.0;
                }
                ui.label(
                    egui::RichText::new(format!("{:.0}%", *v * 100.0)).font(theme::semibold(13.0)),
                );
                if ui
                    .add_enabled(
                        *v > min + 0.01,
                        egui::Button::new("−").min_size(vec2(28.0, 26.0)),
                    )
                    .on_hover_text("Smaller")
                    .clicked()
                {
                    *v = ((*v - step) * 10.0).round() / 10.0;
                }
            },
        );
        divider(ui);
        for (title, desc, which) in [
            (
                "Timing offset",
                "Shift all lyrics later (+) or earlier (−).",
                0,
            ),
            (
                "Word-synced trim",
                "Extra shift for syllable and word-synced lyrics.",
                1,
            ),
            ("Line-synced trim", "Extra shift for line-synced lyrics.", 2),
        ] {
            setting_row(ui, title, Some(desc), |ui| {
                let v = match which {
                    0 => &mut app.lyric_prefs.global_offset,
                    1 => &mut app.lyric_prefs.word_trim,
                    _ => &mut app.lyric_prefs.line_trim,
                };
                if ui
                    .add(egui::Button::new("+").min_size(vec2(28.0, 26.0)))
                    .on_hover_text("Later")
                    .clicked()
                {
                    *v = ((*v + 0.1) * 10.0).round() / 10.0;
                }
                ui.label(
                    egui::RichText::new(format!("{:+.1} s", *v).replace("+0.0", "0.0"))
                        .font(theme::semibold(13.0)),
                );
                if ui
                    .add(egui::Button::new("−").min_size(vec2(28.0, 26.0)))
                    .on_hover_text("Earlier")
                    .clicked()
                {
                    *v = ((*v - 0.1) * 10.0).round() / 10.0;
                }
            });
            divider(ui);
        }
        setting_row(
            ui,
            "Lyrics sources",
            Some(
                "Tried in this order. Switch one off to skip it; the toolbar under the lyrics picks a different one for a single song.",
            ),
            |_| {},
        );
        let n = app.lyric_prefs.order.len();
        let mut swap: Option<(usize, usize)> = None;
        for i in 0..n {
            let (p, on) = app.lyric_prefs.order[i];
            let (rect, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
            let mut row = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(rect)
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
            );
            let mut enabled = on;
            if toggle(&mut row, &mut enabled, p.name()).changed() {
                app.lyric_prefs.order[i].1 = enabled;
            }
            row.add_space(10.0);
            let kind = match p.sync() {
                crate::lyrics::SyncKind::Syllable => "syllable",
                crate::lyrics::SyncKind::Word => "word",
                crate::lyrics::SyncKind::Line => "line",
                crate::lyrics::SyncKind::Unsynced => "plain",
            };
            row.label(
                egui::RichText::new(p.name())
                    .font(theme::semibold(13.5))
                    .color(if on { theme::text() } else { theme::text_dim() }),
            );
            row.label(
                egui::RichText::new(kind)
                    .font(theme::regular(12.0))
                    .color(theme::text_dim()),
            );
            row.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add_enabled(i + 1 < n, egui::Button::new("↓").min_size(vec2(28.0, 24.0)))
                    .on_hover_text("Lower")
                    .clicked()
                {
                    swap = Some((i, i + 1));
                }
                if ui
                    .add_enabled(i > 0, egui::Button::new("↑").min_size(vec2(28.0, 24.0)))
                    .on_hover_text("Higher")
                    .clicked()
                {
                    swap = Some((i, i - 1));
                }
            });
        }
        if let Some((a, b)) = swap {
            app.lyric_prefs.order.swap(a, b);
        }
        ui.add_space(6.0);
    });
}

fn settings_artists(app: &mut App, ui: &mut Ui) {
    section_label(ui, "Artist pages", None);
    settings_card(ui, |ui| {
        setting_row(
            ui,
            "Signature service",
            Some(
                "Aveu’s artist signature service is used by default. You can replace it with another compatible endpoint.",
            ),
            |_| {},
        );
        divider(ui);
        ui.add_space(12.0);
        if super::text_field(
            ui,
            "Link",
            &mut app.signature_api,
            false,
            crate::artist_signature::DEFAULT_ENDPOINT,
        )
        .changed()
        {
            app.signature_reset();
        }
        ui.add_space(12.0);
    });
}

fn settings_appearance(app: &mut App, ui: &mut Ui) {
    section_label(ui, "Appearance", None);
    settings_card(ui, |ui| {
        let desc = if cfg!(windows) {
            "Light or dark pages. System follows Windows' app mode. Now playing stays dark, over the album art."
        } else {
            "Light or dark pages. System follows your system's setting. Now playing stays dark, over the album art."
        };
        let mut pick = None;
        setting_row(ui, "Mode", Some(desc), |ui| {
            let btn = dropdown_button(ui, app.appearance.label(), 160.0, "Mode");
            egui::Popup::menu(&btn).show(|ui| {
                ui.set_width(160.0);
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                ui.add_space(4.0);
                for a in theme::Appearance::ALL {
                    if option_row(ui, a.label(), a == app.appearance).clicked() {
                        pick = Some(a);
                        ui.close();
                    }
                }
                ui.add_space(4.0);
            });
        });
        if let Some(a) = pick {
            app.appearance = a;
        }
        divider(ui);
        let mut icon_pick = None;
        let selected_icon = crate::appicon::get(app.app_icon);
        setting_row(
            ui,
            "App icon",
            Some("Choose a monochrome aveu icon. Black on white is the default."),
            |ui| {
                let btn = dropdown_button(ui, selected_icon.label, 160.0, "App icon");
                egui::Popup::menu(&btn).show(|ui| {
                    ui.set_width(160.0);
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                    ui.add_space(4.0);
                    for variant in crate::appicon::ALL {
                        if option_row(ui, variant.label, variant.id == selected_icon.id).clicked() {
                            icon_pick = Some(variant.id);
                            ui.close();
                        }
                    }
                    ui.add_space(4.0);
                });
            },
        );
        if let Some(id) = icon_pick {
            let selected = crate::appicon::save(id, app.backend.data_dir());
            app.app_icon = selected.id;
            crate::appicon::set_window_icon(selected);
            if let Some(icon) = selected.icon_data() {
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::Icon(Some(icon.into())));
            }
            crate::appicon::sync_shortcuts(selected.id, app.backend.data_dir());
        }
        divider(ui);
        setting_row(
            ui,
            "Expanded player volume bar",
            Some("Show a volume slider beneath the playback buttons in the expanded player."),
            |ui| {
                toggle(
                    ui,
                    &mut app.show_player_volume,
                    "Expanded player volume bar",
                );
            },
        );
        divider(ui);
        setting_row(
            ui,
            "Live canvas player",
            Some(
                "Play available canvas clips across the expanded player, with a glass control panel.",
            ),
            |ui| {
                toggle(ui, &mut app.live_canvas, "Live canvas player");
            },
        );
        divider(ui);
        setting_row(
            ui,
            "Auto-hide player controls",
            Some(
                "Hide expanded-player controls after five seconds while playing. Move the mouse or click the artwork to show them.",
            ),
            |ui| {
                toggle(ui, &mut app.canvas_auto_hide, "Auto-hide player controls");
            },
        );
        divider(ui);
        setting_row(
            ui,
            "Animated background",
            Some("The album art slowly drifts behind everything."),
            |ui| {
                toggle(ui, &mut app.anim_bg, "Animated background");
            },
        );
        if crate::motion::supported() {
            divider(ui);
            setting_row(
                ui,
                "Animated artwork",
                Some(
                    "Animate available covers and canvas clips in the expanded player, mini player and album pages.",
                ),
                |ui| {
                    toggle(ui, &mut app.anim_canvas, "Animated artwork");
                },
            );
        }
        divider(ui);
        setting_row(
            ui,
            "Reduce animation",
            Some("Panels, menus and pages change at once instead of sliding and fading."),
            |ui| {
                if toggle(ui, &mut app.reduce_motion, "Reduce animation").changed() {
                    theme::set_reduce_motion(app.reduce_motion);
                }
            },
        );
        divider(ui);
        setting_row(
            ui,
            "Pulse with the music",
            Some("The background swells with the beat."),
            |ui| {
                toggle(ui, &mut app.reactive_bg, "Pulse with the music");
            },
        );
        divider(ui);
        setting_row(
            ui,
            "Font",
            Some(
                "For the whole app and the lyrics. Any font installed on this PC works, e.g. one made for your language.",
            ),
            |ui| {
                if let Some(name) = font_picker(ui) {
                    theme::set_font_choice(&name);
                    app.chrome_applied = None;
                }
            },
        );
        divider(ui);
        let hidden = app.hidden_playlists.len();
        let desc = match hidden {
            0 => "Nothing hidden. Right-click a playlist in the sidebar to hide it from there.".to_owned(),
            1 => "1 playlist is hidden from the sidebar. Right-click a playlist there to hide or show it.".to_owned(),
            n => format!("{} playlists are hidden from the sidebar. Right-click a playlist there to hide or show it.", thousands(n as u64)),
        };
        setting_row(ui, "Hidden playlists", Some(&desc), |ui| {
            if hidden > 0 && pill(ui, "Show all", None, false).clicked() {
                app.hidden_playlists.clear();
            }
        });
    });
}

fn settings_window(app: &mut App, ui: &mut Ui) {
    section_label(ui, "Window", None);
    settings_card(ui, |ui| {
        setting_row(
            ui,
            "Close to tray",
            Some(
                "Clicking × hides the window and keeps the music playing. Click the tray icon to bring it back, or right-click it to quit. If the icon never shows up, launching aveu again brings the window back; --no-tray starts a session where × quits for real.",
            ),
            |ui| {
                toggle(ui, &mut app.close_to_tray, "Close to tray");
            },
        );
        divider(ui);
        setting_row(
            ui,
            "Collapse sidebar",
            Some(
                "Show only icons in the sidebar, for narrow windows. The menu button at its top does the same.",
            ),
            |ui| {
                toggle(ui, &mut app.sidebar_collapsed, "Collapse sidebar");
            },
        );
        divider(ui);
        let api = crate::renderer::api_name();
        let title = format!("Draw with {api}");
        let desc = format!(
            "Use {api} (wgpu) instead of OpenGL. It isn't faster for this app and takes about three times the memory; try it if OpenGL draws wrong on this PC. If {api} won't start, the app goes back to OpenGL."
        );
        setting_row(ui, &title, Some(&desc), |ui| {
            if toggle(ui, &mut app.wgpu_renderer, &title).changed() {
                use crate::renderer::Renderer;
                let r = if app.wgpu_renderer {
                    Renderer::Wgpu
                } else {
                    Renderer::OpenGl
                };
                if let Err(e) = crate::renderer::save(app.backend.data_dir(), r) {
                    log::warn!("renderer: couldn't save the setting: {e}");
                }
            }
        });
        if crate::material::SUPPORTED {
            divider(ui);
            use crate::material::Material;
            let desc = if cfg!(windows) {
                "None keeps the window opaque. Mica and Acrylic use Windows 11's desktop material. Dynamic tints the background from the current cover and can pulse with playback."
            } else if cfg!(target_os = "macos") {
                "None keeps the window opaque. Window and Sidebar use macOS vibrancy. Dynamic tints the background from the current cover and can pulse with playback."
            } else {
                "None keeps the window opaque. Tinted and Translucent let your desktop show through; your compositor decides the blur. Dynamic tints the background from the current cover and can pulse with playback."
            };
            setting_row(ui, "Window material", Some(desc), |ui| {
                let active = crate::material::active();
                let button = dropdown_button(ui, active.name(), 160.0, "Window material");
                egui::Popup::menu(&button).show(|ui| {
                    ui.set_width(160.0);
                    for material in Material::ALL {
                        if option_row(ui, material.name(), active == material).clicked() {
                            if active != material {
                                crate::material::set(material);
                                if let Err(error) =
                                    crate::material::save(app.backend.data_dir(), material)
                                {
                                    log::warn!("material: couldn't save the setting: {error}");
                                }
                            }
                            ui.close();
                        }
                    }
                });
            });
        }
        if super::titlebar::custom() {
            divider(ui);
            setting_row(
                ui,
                "macOS window controls",
                Some(
                    "Show the close, minimize and maximize lights at the top left. Turn this off to use the Windows-style controls at the top right.",
                ),
                |ui| {
                    let mut enabled = super::titlebar::mac();
                    if toggle(ui, &mut enabled, "macOS window controls").changed() {
                        super::titlebar::set_mac(enabled);
                    }
                },
            );
        }
        if app.wgpu_renderer != (crate::renderer::active() == crate::renderer::Renderer::Wgpu) {
            divider(ui);
            let mut restart = false;
            setting_row(
                ui,
                "Restart to apply",
                Some("The window changes from the next start."),
                |ui| {
                    restart = pill(ui, "Restart now", None, true).clicked();
                },
            );
            if restart {
                app.restart(ui.ctx());
            }
        }
    });
}

fn settings_integrations(app: &mut App, ui: &mut Ui) {
    section_label(ui, "Rich presence", None);
    settings_card(ui, |ui| {
        discord_connection(app, ui);
    });
    section_label(ui, "Scrobbling", None);
    settings_card(ui, |ui| {
        let busy = app.lastfm_busy.load(Ordering::Relaxed);
        let desc = match &app.lastfm_user {
            Some(name) => format!("Scrobbling what you play to {name}'s profile."),
            None if busy => {
                "Allow aveu on the Last.fm page that opened in your browser.".to_owned()
            }
            None => "Scrobble what you play to your Last.fm profile.".to_owned(),
        };
        let (mut connect, mut disconnect) = (false, false);
        setting_glyph_row(ui, Some(glyphs::HISTORY), "Last.fm", Some(&desc), |ui| {
            if app.lastfm_user.is_some() {
                disconnect = pill(ui, "Disconnect", None, false).clicked();
            } else if busy {
                ui.spinner();
            } else {
                connect = pill(ui, "Connect", None, false).clicked();
            }
        });
        if connect {
            app.lastfm_sign_in();
        }
        if disconnect {
            app.lastfm_sign_out();
        }
        if app.lastfm_user.is_some() {
            divider(ui);
            setting_row(
                ui,
                "Send now playing",
                Some("Your Last.fm profile shows the song as it starts, before it's scrobbled."),
                |ui| {
                    toggle(ui, &mut app.lastfm_now_playing, "Send now playing");
                },
            );
            divider(ui);
            setting_row(
                ui,
                "Primary artist only",
                Some("Scrobble a song under its first artist, not everyone credited on it."),
                |ui| {
                    toggle(ui, &mut app.lastfm_primary_only, "Primary artist only");
                },
            );
        }
    });
}

fn discord_connection(app: &mut App, ui: &mut Ui) {
    let connected = app
        .discord
        .as_ref()
        .is_some_and(crate::discord::Discord::connected);
    let desc = if connected {
        "Connected to the Discord desktop app. Listening activity can appear on your profile."
    } else {
        "Sign in in the Discord desktop app to share your listening activity."
    };
    let mut enabled = app.discord_enabled;
    let mut open = false;
    setting_glyph_row(ui, Some(glyphs::DISCORD), "Discord", Some(desc), |ui| {
        if connected {
            toggle(ui, &mut enabled, "Discord rich presence");
        } else {
            open = pill(ui, "Open Discord", None, false).clicked();
        }
    });
    if open {
        enabled = true;
        ui.ctx()
            .open_url(egui::OpenUrl::new_tab("discord://-/channels/@me"));
    }
    if enabled != app.discord_enabled {
        app.set_discord_enabled(enabled);
    }
    if enabled && !connected {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs(1));
        setting_row(
            ui,
            "Discord rich presence",
            Some("Connect automatically when the Discord desktop app is open."),
            |ui| {
                toggle(ui, &mut enabled, "Discord rich presence");
            },
        );
        if enabled != app.discord_enabled {
            app.set_discord_enabled(enabled);
        }
    }
}

fn settings_shortcuts(ui: &mut Ui) {
    section_label(ui, "Keyboard shortcuts", None);
    settings_card(ui, |ui| {
        let keys: &[(&str, &[&str])] = &[
            ("Play / pause", &["Space"]),
            ("Next / previous song", &["Ctrl", "→ / ←"]),
            ("Volume up / down", &["Ctrl", "↑ / ↓"]),
            ("Search", &["Ctrl", "F"]),
            ("Lyrics", &["L"]),
            ("Queue", &["Q"]),
            ("Full-screen lyrics (in now playing)", &["F"]),
            ("Back / forward", &["Alt", "← / →"]),
            ("Close now playing", &["Esc"]),
        ];
        for (i, (what, combo)) in keys.iter().enumerate() {
            if i > 0 {
                divider(ui);
            }
            let (rect, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
            ui.painter().text(
                pos2(rect.left(), rect.center().y),
                Align2::LEFT_CENTER,
                *what,
                theme::regular(14.0),
                theme::text(),
            );
            let mut x = rect.right();
            for (j, k) in combo.iter().enumerate().rev() {
                x = keycap(ui, pos2(x, rect.center().y), k) - 6.0;
                if j > 0 {
                    let plus = ui.painter().text(
                        pos2(x, rect.center().y),
                        Align2::RIGHT_CENTER,
                        "+",
                        theme::regular(13.0),
                        theme::text_dim(),
                    );
                    x = plus.left() - 6.0;
                }
            }
        }
    });
}

fn network(app: &mut App, ui: &mut Ui) {
    use crate::proxy::{self, Setting};
    let same = |a: &Setting, b: &Setting| std::mem::discriminant(a) == std::mem::discriminant(b);
    let mut pick = None;
    setting_row(
        ui,
        "Proxy",
        Some(
            "Send everything aveu fetches through a proxy: songs, lyrics, sign-in and Listen together.",
        ),
        |ui| {
            let btn = dropdown_button(ui, app.proxy_mode.label(), 220.0, "Proxy");
            egui::Popup::menu(&btn).show(|ui| {
                ui.set_width(220.0);
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                ui.add_space(4.0);
                for s in [
                    Setting::System,
                    Setting::Off,
                    Setting::Custom(String::new()),
                ] {
                    if option_row(ui, s.label(), same(&s, &app.proxy_mode)).clicked() {
                        pick = Some(s);
                        ui.close();
                    }
                }
                ui.add_space(4.0);
            });
        },
    );
    if let Some(s) = pick {
        app.proxy_error = None;
        *app.proxy_test.lock().unwrap() = None;
        app.proxy_mode = s.clone();
        if !matches!(s, Setting::Custom(_)) {
            match proxy::save(app.backend.data_dir(), &s) {
                Ok(()) => app.proxy_saved = s,
                Err(e) => app.proxy_error = Some(format!("{e:#}")),
            }
        }
    }
    match &app.proxy_mode {
        Setting::System => {
            divider(ui);
            let desc = match proxy::system() {
                Some(p) => format!("Windows is set to use {}.", proxy::redact(&p)),
                None => "Windows isn't set to use a proxy, so aveu connects directly.".to_owned(),
            };
            setting_row(ui, "Windows proxy", Some(&desc), |_| {});
        }
        Setting::Custom(_) => {
            divider(ui);
            ui.add_space(12.0);
            super::text_field(
                ui,
                "Address",
                &mut app.proxy_url,
                false,
                "http://127.0.0.1:8080 or socks5://user:pass@host:1080",
            );
            ui.add_space(10.0);
            let custom = Setting::Custom(app.proxy_url.trim().to_owned());
            let saved = app.proxy_saved == custom;
            let mut save = false;
            ui.horizontal(|ui| {
                save = pill(ui, if saved { "Saved" } else { "Save" }, None, !saved).clicked()
                    && !saved;
                ui.add_space(8.0);
                ui.label(
                    RichText::new(
                        "A password in the address is kept in Windows Credential Manager.",
                    )
                    .font(theme::regular(12.5))
                    .color(theme::text_dim()),
                );
            });
            if save {
                match proxy::save(app.backend.data_dir(), &custom) {
                    Ok(()) => {
                        app.proxy_saved = custom;
                        app.proxy_error = None;
                    }
                    Err(e) => app.proxy_error = Some(format!("{e:#}")),
                }
            }
            ui.add_space(12.0);
        }
        Setting::Off => {}
    }
    if let Some(e) = &app.proxy_error {
        ui.label(
            RichText::new(e)
                .font(theme::regular(12.5))
                .color(theme::RED),
        );
        ui.add_space(8.0);
    }
    divider(ui);
    let result = app.proxy_test.lock().unwrap().clone();
    let desc = match &result {
        Some(Some((_, msg))) => msg.clone(),
        Some(None) => "Checking…".to_owned(),
        None => "Checks that YouTube Music answers through this setting.".to_owned(),
    };
    setting_row(ui, "Test connection", Some(&desc), |ui| {
        if matches!(result, Some(None)) {
            ui.spinner();
        } else if pill(ui, "Test", None, false).clicked() {
            let s = match &app.proxy_mode {
                Setting::Custom(_) => Setting::Custom(app.proxy_url.trim().to_owned()),
                other => other.clone(),
            };
            let (slot, b) = (app.proxy_test.clone(), app.backend.clone());
            *slot.lock().unwrap() = Some(None);
            app.backend.spawn(async move {
                let out = match proxy::test(&s).await {
                    Ok(t) => (
                        true,
                        format!("Working: YouTube Music answered in {} ms.", t.as_millis()),
                    ),
                    Err(e) => (false, format!("Didn't connect: {e:#}")),
                };
                *slot.lock().unwrap() = Some(Some(out));
                b.wake();
            });
        }
    });
    if app.proxy_saved != *proxy::active() {
        divider(ui);
        let mut restart = false;
        setting_row(
            ui,
            "Restart to apply",
            Some("The new proxy setting is used from the next start."),
            |ui| {
                restart = pill(ui, "Restart now", None, true).clicked();
            },
        );
        if restart {
            app.restart(ui.ctx());
        }
    }
}

fn font_picker(ui: &mut Ui) -> Option<String> {
    let current = theme::font_choice();
    let btn = dropdown_button(
        ui,
        if current.is_empty() {
            "Theme's font"
        } else {
            &current
        },
        220.0,
        "Font",
    );
    let just_opened = btn.clicked();
    let mut picked = None;
    egui::Popup::menu(&btn).show(|ui| {
        ui.set_width(220.0);
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        egui::ScrollArea::vertical()
            .max_height(360.0)
            .show(ui, |ui| {
                ui.add_space(4.0);
                let mut row = |ui: &mut Ui, label: &str, value: &str| {
                    let on = current.eq_ignore_ascii_case(value);
                    let r = option_row(ui, label, on);
                    if on && just_opened {
                        r.scroll_to_me(Some(egui::Align::Center));
                    }
                    if r.clicked() {
                        picked = Some(value.to_owned());
                        ui.close();
                    }
                };
                row(ui, "Theme's font", "");
                for name in theme::BUNDLED_FONTS {
                    row(ui, name, name);
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.add_space(12.0);
                    ui.label(
                        RichText::new("Installed on this PC")
                            .font(theme::semibold(12.0))
                            .color(theme::text_faint()),
                    );
                });
                ui.add_space(4.0);
                let ctx = ui.ctx().clone();
                match theme::installed_fonts(move || ctx.request_repaint()) {
                    Some(fonts) => {
                        for f in fonts {
                            row(ui, &f.name, &f.name);
                        }
                    }
                    None => {
                        ui.horizontal(|ui| {
                            ui.add_space(12.0);
                            ui.label(
                                RichText::new("Looking for fonts…")
                                    .font(theme::regular(13.0))
                                    .color(theme::text_dim()),
                            );
                        });
                    }
                }
                ui.add_space(4.0);
            });
    });
    picked.filter(|p| *p != current)
}

pub(super) const SYSTEM_DEFAULT: &str = "System default";

pub(super) fn output_device_name(app: &App) -> String {
    if let Some(device) = app.audio.cast().and_then(|cast| cast.state().connected) {
        return device.name;
    }
    match &app.output_device {
        None => SYSTEM_DEFAULT.to_owned(),
        Some((id, name)) => match app.output_devices.iter().find(|d| d.id == *id) {
            Some(d) => d.name.clone(),
            None if app.output_devices.is_empty() => name.clone(),
            None => format!("{name} (not connected)"),
        },
    }
}

fn output_device_picker(app: &mut App, ui: &mut Ui) {
    let current = output_device_name(app);
    let casting = app.audio.cast().is_some_and(|cast| cast.active());
    let btn = dropdown_button(ui, &current, 210.0, "Output device");
    if btn.clicked() || app.output_devices.is_empty() {
        app.output_devices = crate::audio::output_devices();
    }
    let mut pick: Option<Option<(String, String)>> = None;
    egui::Popup::menu(&btn).show(|ui| {
        ui.set_width(340.0);
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        egui::ScrollArea::vertical()
            .max_height(320.0)
            .show(ui, |ui| {
                ui.add_space(4.0);
                if option_row(ui, SYSTEM_DEFAULT, !casting && app.output_device.is_none()).clicked()
                {
                    pick = Some(None);
                    ui.close();
                }
                for d in &app.output_devices {
                    if option_row(
                        ui,
                        &d.name,
                        !casting
                            && app
                                .output_device
                                .as_ref()
                                .is_some_and(|(id, _)| *id == d.id),
                    )
                    .clicked()
                    {
                        pick = Some(Some((d.id.clone(), d.name.clone())));
                        ui.close();
                    }
                }
                ui.add_space(4.0);
            });
    });
    if let Some(pick) = pick {
        select_output_device(app, pick);
    }
}

pub(super) fn select_output_device(app: &mut App, pick: Option<(String, String)>) {
    if let Some(cast) = app.audio.cast().filter(|cast| cast.active()) {
        cast.disconnect(true);
    }
    app.audio.send(crate::audio::AudioCmd::SetDevice(
        pick.as_ref().map(|(id, _)| id.clone()),
    ));
    app.output_device = pick;
}

fn dropdown_button(ui: &mut Ui, value: &str, width: f32, name: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 36.0), Sense::click());
    let resp = widgets::named(resp, name).on_hover_cursor(egui::CursorIcon::PointingHand);
    let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&resp));
    let h = theme::anim_bool(ui.ctx(), resp.id.with("h"), resp.hovered() || open, 0.12);
    ui.painter()
        .rect_filled(rect, 10.0, theme::glass(0.08 + 0.05 * h));
    widgets::text_at(
        ui,
        pos2(rect.left() + 14.0, rect.center().y - 9.0),
        value,
        theme::regular(14.0),
        theme::text(),
        rect.width() - 44.0,
    );
    let glyph = if open {
        theme::icon::CHEVRON_UP
    } else {
        theme::icon::CHEVRON_DOWN
    };
    widgets::icon_at(
        ui,
        pos2(rect.right() - 18.0, rect.center().y),
        glyph,
        15.0,
        theme::lerp_color(theme::text_dim(), theme::text(), h),
    );
    resp
}

fn option_row(ui: &mut Ui, label: &str, selected: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::click());
    let resp = widgets::named(resp, label).on_hover_cursor(egui::CursorIcon::PointingHand);
    let h = theme::anim_bool(ui.ctx(), resp.id.with("h"), resp.hovered(), 0.12);
    if h > 0.0 || selected {
        ui.painter().rect_filled(
            rect,
            8.0,
            theme::glass(0.05 * selected as u8 as f32 + 0.08 * h),
        );
    }
    let font = if selected {
        theme::semibold(14.0)
    } else {
        theme::regular(14.0)
    };
    widgets::text_at(
        ui,
        pos2(rect.left() + 12.0, rect.center().y - 9.0),
        label,
        font,
        theme::text(),
        rect.width() - 44.0,
    );
    if selected {
        widgets::icon_at(
            ui,
            pos2(rect.right() - 16.0, rect.center().y),
            theme::icon::CHECK,
            15.0,
            theme::text(),
        );
    }
    resp
}

pub(super) fn thousands(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

pub(super) fn section_label(ui: &mut Ui, title: &str, value: Option<&str>) {
    ui.add_space(26.0);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 16.0), Sense::hover());
    ui.painter().text(
        pos2(rect.left(), rect.center().y),
        Align2::LEFT_CENTER,
        title.to_uppercase(),
        theme::bold(11.0),
        theme::text_dim(),
    );
    if let Some(v) = value {
        ui.painter().text(
            pos2(rect.right(), rect.center().y),
            Align2::RIGHT_CENTER,
            v,
            theme::semibold(11.5),
            theme::text_dim(),
        );
    }
    ui.add_space(2.0);
}

pub(super) fn settings_card(ui: &mut Ui, body: impl FnOnce(&mut Ui)) {
    egui::Frame::new().show(ui, |ui| {
        ui.set_width(ui.available_width());
        body(ui);
    });
}

pub(super) fn setting_row(
    ui: &mut Ui,
    title: &str,
    desc: Option<&str>,
    control: impl FnOnce(&mut Ui),
) {
    if !setting_matches(ui, title, desc) {
        return;
    }
    glyph_row(ui, None, title, desc, control);
}

pub(super) fn setting_glyph_row(
    ui: &mut Ui,
    glyph: Option<glyphs::Glyph>,
    title: &str,
    desc: Option<&str>,
    control: impl FnOnce(&mut Ui),
) {
    if !setting_matches(ui, title, desc) {
        return;
    }
    glyph_row(ui, glyph, title, desc, control);
}

fn setting_matches(ui: &Ui, title: &str, desc: Option<&str>) -> bool {
    let in_settings = ui.ctx().data(|d| {
        d.get_temp::<bool>(egui::Id::unique("settings-view"))
            .unwrap_or(false)
    });
    let query = if in_settings {
        ui.ctx().data(|d| {
            d.get_temp::<String>(egui::Id::unique("settings-search-query"))
                .unwrap_or_default()
        })
    } else {
        String::new()
    };
    let matches = query.is_empty()
        || title.to_lowercase().contains(&query)
        || desc.is_some_and(|text| text.to_lowercase().contains(&query));
    if matches && in_settings {
        ui.ctx().data_mut(|d| {
            let id = egui::Id::unique("settings-search-matches");
            let n = d.get_temp::<usize>(id).unwrap_or(0);
            d.insert_temp(id, n + 1);
        });
    }
    matches
}

pub(super) fn glyph_row(
    ui: &mut Ui,
    glyph: Option<glyphs::Glyph>,
    title: &str,
    desc: Option<&str>,
    control: impl FnOnce(&mut Ui),
) {
    let w = ui.available_width();
    let indent = if glyph.is_some() { 36.0 } else { 0.0 };
    let text_w = (w - 230.0 - indent).max(200.0);
    let title_g = widgets::galley(ui, title, theme::semibold(13.5), theme::text(), text_w);
    let desc_g = desc.map(|d| {
        widgets::galley_wrapped(ui, d, theme::regular(11.5), theme::text_dim(), text_w, 3)
    });
    let text_h = title_g.size().y + desc_g.as_ref().map_or(0.0, |g| g.size().y + 2.0);
    let h = (text_h + 18.0).max(46.0);
    let (rect, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    let fade = if ui.is_enabled() { 1.0 } else { 0.45 };
    let top = rect.center().y - text_h / 2.0;
    if let Some(g) = glyph {
        glyphs::draw(
            ui,
            pos2(rect.left() + 11.0, rect.center().y),
            20.0,
            g,
            theme::with_alpha(theme::text(), fade),
        );
    }
    let x = rect.left() + indent;
    ui.painter().galley(
        pos2(x, top),
        title_g.clone(),
        theme::with_alpha(theme::text(), fade),
    );
    if let Some(g) = desc_g {
        ui.painter().galley(
            pos2(x, top + title_g.size().y + 2.0),
            g,
            theme::with_alpha(theme::text_dim(), fade),
        );
    }
    let ctl = Rect::from_min_max(pos2(x + text_w + 20.0, rect.top()), rect.max);
    let mut cui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(ctl)
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    control(&mut cui);
}

pub(super) fn divider(_ui: &mut Ui) {}

pub(super) fn toggle(ui: &mut Ui, on: &mut bool, name: &str) -> egui::Response {
    let (rect, mut resp) = ui.allocate_exact_size(vec2(40.0, 24.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let value = *on;
    resp.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::CheckBox, ui.is_enabled(), value, name)
    });
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let t = theme::anim_bool(ui.ctx(), resp.id.with("t"), value, 0.16);
    let h = theme::anim_bool(ui.ctx(), resp.id.with("h"), resp.hovered(), 0.12);
    let fade = if ui.is_enabled() { 1.0 } else { 0.4 };
    let off = theme::glass(0.16 + 0.06 * h);
    ui.painter().rect_filled(
        rect,
        12.0,
        theme::with_alpha(theme::lerp_color(off, theme::text(), t), fade),
    );
    let knob = pos2(
        egui::lerp(rect.left() + 12.0..=rect.right() - 12.0, t),
        rect.center().y,
    );
    let knob_c = theme::lerp_color(
        theme::text(),
        theme::lerp_color(theme::text(), Color32::BLACK, 0.92),
        t,
    );
    ui.painter()
        .circle_filled(knob + vec2(0.0, 1.0), 9.0, theme::shade(0.2 * fade));
    ui.painter()
        .circle_filled(knob, 9.0, theme::with_alpha(knob_c, fade));
    resp
}

fn seconds_slider(
    ui: &mut Ui,
    v: &mut u32,
    range: std::ops::RangeInclusive<u32>,
    name: &str,
) -> egui::Response {
    let (lo, hi) = (*range.start(), *range.end());
    let label = |ui: &mut Ui, text: String, w: f32, font: egui::FontId, color: Color32| {
        let (rect, _) = ui.allocate_exact_size(vec2(w, 26.0), Sense::hover());
        let g = widgets::galley(ui, &text, font, color, w);
        ui.painter().galley(
            pos2(
                rect.right() - g.size().x,
                rect.center().y - g.size().y / 2.0,
            ),
            g,
            color,
        );
    };
    label(
        ui,
        format!("{v} s"),
        34.0,
        theme::semibold(13.0),
        theme::text(),
    );
    ui.add_space(6.0);
    label(
        ui,
        format!("{hi} s"),
        26.0,
        theme::regular(12.0),
        theme::text_dim(),
    );
    let (rect, mut resp) = ui.allocate_exact_size(vec2(170.0, 26.0), Sense::click_and_drag());
    label(
        ui,
        format!("{lo} s"),
        22.0,
        theme::regular(12.0),
        theme::text_dim(),
    );
    let track = Rect::from_center_size(rect.center(), vec2(rect.width() - 16.0, 4.0));
    let old = *v;
    if let Some(p) = resp.interact_pointer_pos()
        && (resp.dragged() || resp.clicked())
    {
        let t = ((p.x - track.left()) / track.width()).clamp(0.0, 1.0);
        *v = (lo as f32 + t * (hi - lo) as f32).round() as u32;
    }
    if *v != old {
        resp.mark_changed();
    }
    let value = *v;
    resp.widget_info(|| egui::WidgetInfo::slider(ui.is_enabled(), value as f64, name));
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let h = theme::anim_bool(
        ui.ctx(),
        resp.id.with("h"),
        resp.hovered() || resp.dragged(),
        0.12,
    );
    let accent = ui
        .ctx()
        .data(|d| d.get_temp::<Color32>(egui::Id::unique("accent")))
        .unwrap_or(theme::RED);
    let t = (value - lo) as f32 / (hi - lo) as f32;
    let knob = pos2(
        egui::lerp(track.left()..=track.right(), t),
        track.center().y,
    );
    ui.painter().rect_filled(track, 2.0, theme::glass(0.15));
    ui.painter().rect_filled(
        Rect::from_min_max(track.min, pos2(knob.x, track.max.y)),
        2.0,
        accent,
    );
    ui.painter()
        .circle_filled(knob + vec2(0.0, 1.0), 7.0 + h, theme::shade(0.25));
    ui.painter().circle_filled(knob, 7.0 + h, Color32::WHITE);
    resp
}

fn keycap(ui: &Ui, right: egui::Pos2, key: &str) -> f32 {
    let g = widgets::galley(ui, key, theme::semibold(12.5), theme::text(), 200.0);
    let size = vec2((g.size().x + 18.0).max(30.0), 26.0);
    let rect = Rect::from_min_size(pos2(right.x - size.x, right.y - size.y / 2.0), size);
    ui.painter().rect_filled(rect, 7.0, theme::glass(0.08));
    ui.painter().rect_stroke(
        rect,
        7.0,
        egui::Stroke::new(1.0, theme::glass(0.12)),
        egui::StrokeKind::Inside,
    );
    ui.painter().rect_filled(
        Rect::from_min_max(
            pos2(rect.left() + 2.0, rect.bottom() - 2.0),
            pos2(rect.right() - 2.0, rect.bottom()),
        ),
        2.0,
        theme::shade(0.25),
    );
    ui.painter()
        .galley(rect.center() - g.size() / 2.0, g, theme::text());
    rect.left()
}

#[cfg(test)]
mod settings_picker_tests {
    use super::*;
    use crate::ui::SettingsPane;

    #[test]
    fn compact_settings_and_onboarding_can_select_miscellaneous_without_scrolling() {
        for include_account in [true, false] {
            let ctx = egui::Context::default();
            theme::install_style(&ctx);
            theme::install_fonts(&ctx, "inter");
            let screen = Rect::from_min_size(egui::Pos2::ZERO, vec2(760.0, 480.0));
            let mut selected = SettingsPane::Appearance;
            let mut frame = |events| {
                let mut frame = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(screen),
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        ui.add_space(200.0);
                        ui.set_max_width(480.0);
                        if let Some(pane) = settings_pane_picker(ui, selected, include_account) {
                            selected = pane;
                        }
                    },
                );
                frame.textures_delta.clear();
                frame
            };
            let click = |position, pressed| egui::Event::PointerButton {
                pos: position,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            frame(vec![]);
            let picker = pos2(100.0, 218.0);
            frame(vec![egui::Event::PointerMoved(picker), click(picker, true)]);
            frame(vec![click(picker, false)]);
            let menu = frame(vec![]);
            let miscellaneous = menu.shapes.iter().find_map(|paint| {
                let egui::Shape::Text(text) = &paint.shape else { return None };
                let bounds = text.galley.rect.translate(text.pos.to_vec2());
                (text.galley.text() == "Miscellaneous" && paint.clip_rect.contains_rect(bounds))
                    .then_some(bounds.center())
            }).expect("the whole Miscellaneous menu item is visible at the minimum window size");
            frame(vec![egui::Event::PointerMoved(miscellaneous), click(miscellaneous, true)]);
            frame(vec![click(miscellaneous, false)]);
            assert_eq!(selected, SettingsPane::Miscellaneous);
        }
    }
}

#[cfg(test)]
mod library_search_tests {
    use super::*;

    fn track() -> Track {
        Track {
            id: "track-1".into(),
            title: "Night Drive".into(),
            artists: vec![crate::model::Link {
                name: "The Midnight".into(),
                id: None,
            }],
            album: Some(crate::model::Link {
                name: "Endless Summer".into(),
                id: None,
            }),
            duration: None,
            thumbs: vec![],
            track_nr: None,
            plays: None,
            music_video: false,
            youtube_video: false,
        }
    }

    #[test]
    fn library_track_search_matches_title_artist_and_album_case_insensitively() {
        let song = track();
        assert!(matches_track_search(&song, "night drive"));
        assert!(matches_track_search(&song, "THE MIDNIGHT"));
        assert!(matches_track_search(&song, "endless summer"));
        assert!(!matches_track_search(&song, "paper planes"));
    }

    #[test]
    fn library_grid_can_sort_titles_in_either_direction() {
        let mut cards = ["Zoo", "alpha", "Blue"].map(|title| Card {
            title: title.into(),
            subtitle: String::new(),
            thumbs: Vec::new(),
            target: Target::Playlist(title.into()),
            round: false,
            links: Vec::new(),
        });
        LibrarySort::Default.apply(&mut cards);
        assert_eq!(cards.clone().map(|card| card.title), ["Zoo", "alpha", "Blue"]);
        LibrarySort::TitleAsc.apply(&mut cards);
        assert_eq!(cards.clone().map(|card| card.title), ["alpha", "Blue", "Zoo"]);
        LibrarySort::TitleDesc.apply(&mut cards);
        assert_eq!(cards.map(|card| card.title), ["Zoo", "Blue", "alpha"]);
    }

    #[test]
    fn library_card_search_matches_collection_name_and_subtitle() {
        let collection = Card {
            title: "After Hours".into(),
            subtitle: "The Weeknd · 2020".into(),
            thumbs: vec![],
            target: Target::Album("album-1".into()),
            round: false,
            links: vec![],
        };
        assert!(matches_card_search(&collection, "after hours"));
        assert!(matches_card_search(&collection, "WEEKND"));
        assert!(!matches_card_search(&collection, "evermore"));
    }
}
