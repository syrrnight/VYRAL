use std::collections::HashSet;

use super::{App, widgets};
use crate::{
    backend::Req,
    model::{Card, Shelf, ShelfBatch, ShelfKind, ShelfPage, Target},
};
use egui::Ui;

#[derive(Default)]
pub(super) struct State {
    pending: HashSet<ShelfPage>,
    failed: HashSet<ShelfPage>,
    completed: HashSet<ShelfPage>,
}

impl State {
    pub fn offer(
        &self,
        ui: &mut Ui,
        source: Option<&ShelfPage>,
        near_end: bool,
        requests: &mut Vec<ShelfPage>,
    ) {
        let Some(source) = source else { return };
        if self.pending.contains(source) {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Loading more…");
            });
        } else if self.failed.contains(source) {
            if widgets::pill(ui, "Retry loading more", None, false).clicked() {
                requests.push(source.clone());
            }
        } else if near_end && !self.completed.contains(source) {
            requests.push(source.clone());
        }
    }
}

impl App {
    pub(super) fn load_shelves(&mut self, sources: Vec<ShelfPage>) {
        for source in sources {
            if self.shelf_loads.pending.insert(source.clone()) {
                self.shelf_loads.failed.remove(&source);
                self.backend.request(Req::ShelfMore(source));
            }
        }
    }

    pub(super) fn on_shelf_more(&mut self, source: ShelfPage, result: Result<ShelfBatch, String>) {
        self.shelf_loads.pending.remove(&source);
        let mut batch = match result {
            Ok(batch) => batch,
            Err(error) => {
                self.shelf_loads.failed.insert(source);
                self.toast(format!("Couldn't load more items: {error}"));
                return;
            }
        };
        self.shelf_loads.completed.insert(source.clone());
        if batch
            .next
            .as_ref()
            .is_some_and(|next| self.shelf_loads.completed.contains(next))
        {
            batch.next = None;
        }
        let shelves = self
            .home
            .iter_mut()
            .flat_map(|h| &mut h.shelves)
            .chain(self.mood.iter_mut().flat_map(|m| &mut m.shelves));
        for shelf in shelves {
            merge(shelf, &source, &batch);
        }
        if let Some(explore) = &mut self.explore {
            for shelf in &mut explore.shelves { merge(shelf, &source, &batch); }
            explore.keep_distinct_tracks();
        }
    }
}

fn key(target: &Target) -> (u8, &str) {
    match target {
        Target::Song(t) => (0, &t.id),
        Target::Album(id) => (1, id),
        Target::Playlist(id) => (2, id),
        Target::Artist(id) => (3, id),
    }
}

fn merge(shelf: &mut Shelf, source: &ShelfPage, batch: &ShelfBatch) {
    if shelf.more.as_ref() != Some(source) {
        return;
    }
    match &mut shelf.kind {
        ShelfKind::Cards(cards) => {
            let incoming = batch
                .cards
                .clone()
                .into_iter()
                .chain(batch.tracks.iter().map(|t| Card {
                    title: t.title.clone(),
                    subtitle: t.artist_line(),
                    thumbs: t.thumbs.clone(),
                    target: Target::Song(t.clone()),
                    round: false,
                    links: t.artists.clone(),
                }));
            let mut seen: HashSet<_> = cards
                .iter()
                .map(|c| {
                    let (kind, id) = key(&c.target);
                    (kind, id.to_owned())
                })
                .collect();
            cards.extend(incoming.filter(|c| {
                let (kind, id) = key(&c.target);
                seen.insert((kind, id.to_owned()))
            }));
        }
        ShelfKind::Songs { tracks, .. } => {
            let mut seen: HashSet<_> = tracks.iter().map(|t| t.id.clone()).collect();
            let incoming = batch
                .tracks
                .clone()
                .into_iter()
                .chain(batch.cards.iter().filter_map(|c| {
                    if let Target::Song(t) = &c.target {
                        Some(t.clone())
                    } else {
                        None
                    }
                }));
            tracks.extend(incoming.filter(|t| seen.insert(t.id.clone())));
        }
    }
    shelf.more = batch.next.clone();
}

#[cfg(test)]
mod tests {
    use super::*;
    fn card(id: &str) -> Card {
        Card {
            title: id.into(),
            subtitle: String::new(),
            thumbs: vec![],
            target: Target::Album(id.into()),
            round: false,
            links: vec![],
        }
    }
    #[test]
    fn pages_append_unique_cards_and_do_not_touch_other_shelves() {
        let source = ShelfPage::Continuation("first".into());
        let next = ShelfPage::Continuation("second".into());
        let mut shelf = Shelf {
            title: "Albums".into(),
            strapline: None,
            strap_thumb: None,
            kind: ShelfKind::Cards(vec![card("a")]),
            more: Some(source.clone()),
        };
        let batch = ShelfBatch {
            cards: vec![card("a"), card("b"), card("b")],
            tracks: vec![],
            next: Some(next.clone()),
        };
        merge(&mut shelf, &source, &batch);
        let ShelfKind::Cards(cards) = &shelf.kind else {
            panic!()
        };
        assert_eq!(
            cards.iter().map(|c| c.title.as_str()).collect::<Vec<_>>(),
            ["a", "b"]
        );
        assert_eq!(shelf.more, Some(next));
        merge(&mut shelf, &source, &batch);
        let ShelfKind::Cards(cards) = &shelf.kind else {
            panic!()
        };
        assert_eq!(cards.len(), 2);
    }
}
