use std::collections::HashSet;

use egui::{RichText, Ui};

use super::{Action, App, pages, widgets};
use crate::backend::Req;
use crate::model::{ShelfKind, Target, Track};
use crate::theme;

#[derive(Default)]
pub(super) struct Search {
    input: String,
    submitted: String,
    results: Option<Result<Vec<Track>, String>>,
}

impl Search {
    pub(super) fn receive(&mut self, query: String, tracks: Result<Vec<Track>, String>) {
        if query == self.submitted {
            self.results = Some(tracks);
        }
    }
}

pub(super) fn page(app: &mut App, ui: &mut Ui, _now: f64) {
    pages::page_title(ui, "Radio");
    ui.label(RichText::new("Choose a song to start a mix from YouTube Music.").color(theme::text_dim()));
    ui.add_space(14.0);

    if let Some(track) = app.current().filter(|track| !track.youtube_video) {
        let label = format!("Start radio from {}", track.title);
        if widgets::pill(ui, &label, None, true).clicked() {
            app.actions.push(Action::Radio(track.clone()));
        }
        ui.add_space(14.0);
    }

    let search = &mut app.radio_search;
    let mut submitted = false;
    ui.horizontal(|ui| {
        let field = egui::TextEdit::singleline(&mut search.input)
            .hint_text("Find a song for your mix")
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
        app.backend.request(Req::RadioSearch(search.submitted.clone()));
    }

    ui.add_space(20.0);
    let suggestions;
    let (heading, tracks) = if search.submitted.is_empty() {
        let mut seen = HashSet::new();
        suggestions = app.home.iter().flat_map(|home| &home.shelves).flat_map(|shelf| match &shelf.kind {
            ShelfKind::Songs { tracks, .. } => tracks.iter().collect::<Vec<_>>(),
            ShelfKind::Cards(cards) => cards.iter().filter_map(|card| match &card.target {
                Target::Song(track) => Some(track),
                _ => None,
            }).collect(),
        }).filter(|track| !track.youtube_video && seen.insert(track.id.as_str())).take(12).cloned().collect::<Vec<_>>();
        ("Suggested starting points", &suggestions)
    } else {
        match &search.results {
            None => { ui.spinner(); return; }
            Some(Err(_)) => { ui.label("YouTube Music search failed. Try again."); return; }
            Some(Ok(tracks)) if tracks.is_empty() => { ui.label("No songs found."); return; }
            Some(Ok(tracks)) => ("Search results", tracks),
        }
    };
    if tracks.is_empty() {
        return;
    }

    ui.label(RichText::new(heading).font(theme::bold(20.0)).color(theme::text()));
    ui.add_space(8.0);
    for track in tracks {
        pages::setting_glyph_row(ui, Some(super::glyphs::RADIO), &track.title, Some(&track.artist_line()), |ui| {
            if widgets::pill(ui, "Start radio", None, false).clicked() {
                app.actions.push(Action::Radio(track.clone()));
            }
        });
    }
}
