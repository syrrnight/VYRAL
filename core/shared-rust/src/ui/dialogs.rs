use egui::{Color32, Ui};

use crate::backend::Req;
use crate::model::Target;
use crate::theme;

use super::{Action, App, Dialog, notes, pages, widgets};

impl App {
    pub(super) fn draw_dialog(&mut self, ctx: &egui::Context) {
        if let Some(Dialog::ConfirmDelete { id, title }) = &self.dialog {
            let (id, title) = (id.clone(), title.clone());
            match confirm_delete(
                ctx,
                &title,
                self.local_playlist(&id).is_some(),
                self.accent_color(),
            ) {
                Some(true) => {
                    if !self.delete_local_playlist(&id) {
                        self.backend.request(Req::DeletePlaylist(id));
                    }
                    self.dialog = None;
                }
                Some(false) => self.dialog = None,
                None => {}
            }
            return;
        }
        let Some(mut dialog) = self.dialog.take() else {
            return;
        };
        let accent = self.accent_color();
        let mut done = false;
        let heading = match &dialog {
            Dialog::PickPlaylist(_) => "Add to playlist",
            Dialog::NewPlaylist { .. } => "New playlist",
            Dialog::EditPlaylist { .. } => "Edit playlist",
            Dialog::EditLocalTrack { .. } => "Edit song",
            Dialog::ConfirmDelete { .. } => "Delete playlist",
            Dialog::Collaborate { .. } => "Collaborate",
        };
        let modal = egui::Modal::new(egui::Id::unique("playlist-dialog"))
            .frame(notes::surface())
            .backdrop_color(theme::shade(0.55))
            .show(ctx, |ui| {
                ui.set_width(440.0_f32.min(ctx.content_rect().width() - 48.0));
                egui::Frame::new()
                    .inner_margin(egui::Margin {
                        left: 26,
                        right: 26,
                        top: 24,
                        bottom: 22,
                    })
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                        ui.label(
                            egui::RichText::new(heading)
                                .font(theme::bold(22.0))
                                .color(theme::text()),
                        );
                        ui.add_space(18.0);
                        match &mut dialog {
                            Dialog::PickPlaylist(tracks) => {
                                if dialog_row(
                                    ui,
                                    None,
                                    Some(theme::icon::LIST_PLUS),
                                    "New playlist",
                                ) {
                                    self.actions.push(Action::NewPlaylist(tracks.clone()));
                                    done = true;
                                }
                                ui.add_space(6.0);
                                pages::divider(ui);
                                ui.add_space(6.0);
                                let mut cards = self.local_playlist_cards(false);
                                let remote = self
                                    .library
                                    .as_ref()
                                    .map(|l| l.playlists.clone())
                                    .unwrap_or_default();
                                if self.logged_in && !self.library_writes_deferred() {
                                    cards.extend(remote.into_iter().filter(|c| !cards.iter().any(|existing| existing.target == c.target)).collect::<Vec<_>>());
                                }
                                egui::ScrollArea::vertical()
                                    .max_height(340.0)
                                    .auto_shrink([false, true])
                                    .show(ui, |ui| {
                                        for card in cards {
                                            if let Target::Playlist(id) = card.target {
                                                let local = self.local_playlist(&id).is_some();
                                                if !local && !id.starts_with("PL") {
                                                    continue;
                                                }
                                                if dialog_row(
                                                    ui,
                                                    Some(&card.thumbs),
                                                    None,
                                                    &card.title,
                                                ) {
                                                    if local { self.add_to_local_playlist(&id, tracks); }
                                                    else { let video_ids = tracks
                                                        .iter()
                                                        .map(|t| t.id.clone())
                                                        .collect();
                                                    self.backend.request(Req::AddToPlaylist {
                                                        playlist_id: id,
                                                        video_ids,
                                                    });
                                                    }
                                                    done = true;
                                                }
                                            }
                                        }
                                    });
                            }
                            Dialog::NewPlaylist { title, tracks } => {
                                let name = text_field(ui, "Name", title, false, "My playlist");
                                if ui.memory(|m| m.focused().is_none()) {
                                    name.request_focus();
                                }
                                ui.add_space(8.0);
                                ui.label(
                                    egui::RichText::new(if self.library_writes_deferred() || !self.logged_in { "Saved on this device · syncs when connected to YouTube Music" } else { "Private · only you can see it" })
                                        .font(theme::regular(12.5))
                                        .color(theme::text_faint()),
                                );
                                ui.add_space(24.0);
                                let enter = name.lost_focus()
                                    && ui.input(|i| i.key_pressed(egui::Key::Enter));
                                let (ok, cancel) =
                                    dialog_buttons(ui, "Create", !title.trim().is_empty(), accent);
                                if (ok || enter) && !title.trim().is_empty() {
                                    if self.library_writes_deferred() || !self.logged_in { self.create_local_playlist(title.trim().to_owned(), tracks.clone()); }
                                    else { self.backend.request(Req::CreatePlaylist {
                                        title: title.trim().to_owned(),
                                        video_ids: tracks.iter().map(|t| t.id.clone()).collect(),
                                    }); }
                                    done = true;
                                }
                                done |= cancel;
                            }
                            Dialog::EditPlaylist {
                                id,
                                title,
                                description,
                                privacy,
                            } => {
                                text_field(ui, "Name", title, false, "Playlist name");
                                ui.add_space(16.0);
                                text_field(
                                    ui,
                                    "Description",
                                    description,
                                    true,
                                    "Add an optional description",
                                );
                                if self.local_playlist(id).is_some() {
                                    ui.add_space(12.0);
                                    if ui.button("Choose cover from this device…").clicked()
                                        && let Some(path) = rfd::FileDialog::new()
                                            .add_filter("Image files", &["png", "jpg", "jpeg", "webp"])
                                            .pick_file()
                                    {
                                        self.set_local_playlist_artwork(
                                            id,
                                            path.to_string_lossy().into_owned(),
                                        );
                                    }
                                }
                                ui.add_space(16.0);
                                if self.local_playlist(id).is_none() {
                                    field_label(ui, "Visibility");
                                    privacy_picker(ui, privacy);
                                }
                                ui.add_space(26.0);
                                let (ok, cancel) =
                                    dialog_buttons(ui, "Save", !title.trim().is_empty(), accent);
                                if ok {
                                    if !self.edit_local_playlist(id, title.trim().to_owned(), description.clone()) { self.backend.request(Req::EditPlaylist {
                                        id: id.clone(),
                                        title: title.trim().to_owned(),
                                        description: description.clone(),
                                        privacy: privacy.clone(),
                                    }); }
                                    done = true;
                                }
                                done |= cancel;
                            }
                            Dialog::EditLocalTrack {
                                playlist_id,
                                index,
                                track,
                                title,
                                artwork_path,
                            } => {
                                text_field(ui, "Name", title, false, "Song title");
                                ui.add_space(12.0);
                                if let Some(path) = artwork_path.as_deref() {
                                    ui.label(std::path::Path::new(path).file_name().and_then(|n| n.to_str()).unwrap_or("Selected cover"));
                                }
                                if ui.button("Choose cover from this device…").clicked()
                                    && let Some(path) = rfd::FileDialog::new()
                                        .add_filter("Image files", &["png", "jpg", "jpeg", "webp"])
                                        .pick_file()
                                {
                                    *artwork_path = Some(path.to_string_lossy().into_owned());
                                }
                                ui.add_space(20.0);
                                let (ok, cancel) = dialog_buttons(ui, "Save", !title.trim().is_empty(), accent);
                                if ok {
                                    self.edit_local_track(playlist_id, *index, track, title.trim().to_owned(), artwork_path.clone());
                                    done = true;
                                }
                                done |= cancel;
                            }
                            Dialog::Collaborate {
                                info,
                                busy,
                                confirm_off,
                                ..
                            } => {
                                done = self.collaborate_dialog(ui, info, busy, confirm_off, accent)
                            }
                            Dialog::ConfirmDelete { .. } => unreachable!("drawn by confirm_delete"),
                        }
                    });
            });
        let dismissed = modal.should_close() || ctx.input(|i| i.key_pressed(egui::Key::Escape));
        if !done && !dismissed {
            self.dialog = Some(dialog);
        }
    }

    fn collaborate_dialog(
        &mut self,
        ui: &mut Ui,
        info: &mut Option<crate::ytm::Collaboration>,
        busy: &mut bool,
        confirm_off: &mut bool,
        accent: Color32,
    ) -> bool {
        use crate::ytm::CollabChange;
        let Some(c) = info.clone() else {
            ui.label(
                egui::RichText::new("Loading…")
                    .font(theme::regular(14.0))
                    .color(theme::text_dim()),
            );
            ui.add_space(24.0);
            return done_button(ui);
        };
        let mut change = None;
        if *confirm_off {
            ui.label(
                egui::RichText::new("Turn off collaboration?")
                    .font(theme::semibold(15.0))
                    .color(theme::text()),
            );
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new(
                    "Collaborators will be removed from the playlist. Songs they added stay.",
                )
                .font(theme::regular(13.0))
                .color(theme::text_dim()),
            );
            ui.add_space(24.0);
            let (ok, cancel) = dialog_buttons(ui, "Turn off", !*busy, accent);
            if ok {
                change = Some(CollabChange::Collaborate(false));
            }
            if ok || cancel {
                *confirm_off = false;
            }
        } else {
            ui.add_enabled_ui(!*busy, |ui| {
                let desc = if c.private && !c.on {
                    "Collaborators can add songs. Makes this private playlist unlisted."
                } else {
                    "Collaborators can add songs."
                };
                pages::setting_row(ui, "Collaborate", Some(desc), |ui| {
                    let mut on = c.on;
                    if pages::toggle(ui, &mut on, "Collaborate").changed() {
                        if on {
                            change = Some(CollabChange::Collaborate(true))
                        } else {
                            *confirm_off = true
                        }
                    }
                });
                if c.on {
                    pages::setting_row(
                        ui,
                        "Allow new collaborators",
                        Some("Turn off to stop new people joining with the link."),
                        |ui| {
                            let mut on = c.allow_new;
                            if pages::toggle(ui, &mut on, "Allow new collaborators").changed() {
                                change = Some(CollabChange::AllowNew(on));
                            }
                        },
                    );
                }
            });
            if c.on {
                ui.add_space(10.0);
                if let Some(link) = c.invite_link.as_deref().filter(|_| c.allow_new) {
                    if widgets::pill(ui, "Copy invite link", Some(theme::icon::LINK), true)
                        .clicked()
                    {
                        ui.ctx().copy_text(link.to_owned());
                        self.toast("Invite link copied. Whoever opens it can add songs.");
                    }
                    ui.add_space(8.0);
                    ui.label(egui::RichText::new("Send the link to the people you want to add. They join from YouTube Music.").font(theme::regular(12.5)).color(theme::text_faint()));
                } else {
                    ui.label(egui::RichText::new("New collaborators can't join. Turn on Allow new collaborators for an invite link.").font(theme::regular(12.5)).color(theme::text_faint()));
                }
                ui.add_space(16.0);
                field_label(ui, "Collaborators");
                if c.collaborators.is_empty() {
                    ui.label(
                        egui::RichText::new("No one has joined yet.")
                            .font(theme::regular(13.5))
                            .color(theme::text_dim()),
                    );
                }
                for name in &c.collaborators {
                    ui.label(
                        egui::RichText::new(name)
                            .font(theme::regular(14.0))
                            .color(theme::text()),
                    );
                    ui.add_space(4.0);
                }
            }
            ui.add_space(24.0);
            if done_button(ui) {
                return true;
            }
        }
        if let Some(change) = change {
            *busy = true;
            self.backend
                .request(Req::SetCollaboration { info: c, change });
        }
        false
    }
}

fn field_label(ui: &mut Ui, label: &str) {
    ui.label(
        egui::RichText::new(label)
            .font(theme::semibold(13.0))
            .color(theme::text_dim()),
    );
    ui.add_space(8.0);
}

pub(super) fn text_field(
    ui: &mut Ui,
    label: &str,
    text: &mut String,
    multiline: bool,
    hint: &str,
) -> egui::Response {
    use egui::{Sense, vec2};
    if !label.is_empty() {
        field_label(ui, label);
    }
    let (rect, _) = ui.allocate_exact_size(
        vec2(ui.available_width(), if multiline { 96.0 } else { 42.0 }),
        Sense::hover(),
    );
    let bg = ui.painter().add(egui::Shape::Noop);
    let inner = rect.shrink2(vec2(14.0, if multiline { 10.0 } else { 4.0 }));
    let edit = if multiline {
        egui::TextEdit::multiline(text).desired_rows(4)
    } else {
        egui::TextEdit::singleline(text).align(egui::Align2::LEFT_CENTER)
    };
    let resp = ui.put(
        inner,
        edit.hint_text(egui::RichText::new(hint).color(theme::text_faint()))
            .font(theme::regular(14.0))
            .frame(egui::Frame::NONE)
            .desired_width(inner.width()),
    );
    let focus = theme::anim_bool(ui.ctx(), resp.id.with("focus"), resp.has_focus(), 0.15);
    ui.painter().set(
        bg,
        egui::Shape::Vec(vec![
            egui::Shape::rect_filled(rect, 10.0, theme::glass(0.08 + 0.03 * focus)),
            egui::Shape::rect_stroke(
                rect,
                10.0,
                egui::Stroke::new(1.0, theme::glass(0.06 + 0.18 * focus)),
                egui::StrokeKind::Inside,
            ),
        ]),
    );
    resp
}

fn privacy_picker(ui: &mut Ui, privacy: &mut Option<String>) {
    use egui::{Sense, vec2};
    let (track, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::hover());
    ui.painter().rect_filled(track, 10.0, theme::glass(0.08));
    let options = [
        ("PRIVATE", "Private"),
        ("UNLISTED", "Unlisted"),
        ("PUBLIC", "Public"),
    ];
    let w = (track.width() - 6.0) / options.len() as f32;
    for (i, (value, label)) in options.into_iter().enumerate() {
        let r = egui::Rect::from_min_size(
            track.min + vec2(3.0 + w * i as f32, 3.0),
            vec2(w, track.height() - 6.0),
        );
        let resp = widgets::named(
            ui.interact(r, ui.scope_id().with(("privacy", value)), Sense::click()),
            label,
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand);
        let on = privacy.as_deref() == Some(value);
        let s = theme::anim_bool(ui.ctx(), resp.id.with("s"), on, 0.15);
        let h = theme::anim_bool(ui.ctx(), resp.id.with("h"), resp.hovered(), 0.12);
        let fill = theme::lerp_color(theme::glass(0.06 * h), theme::text(), s);
        if fill.a() > 0 {
            ui.painter().rect_filled(r, 8.0, fill);
        }
        let color = theme::lerp_color(
            theme::with_alpha(theme::text(), 0.7 + 0.3 * h),
            theme::on_text(),
            s,
        );
        ui.painter().text(
            r.center(),
            egui::Align2::CENTER_CENTER,
            label,
            theme::semibold(13.0),
            color,
        );
        if resp.clicked() {
            *privacy = if on { None } else { Some(value.to_owned()) };
        }
    }
    if privacy.is_none() {
        ui.add_space(8.0);
        ui.label(
            egui::RichText::new("Unchanged. Pick one to change who can see it.")
                .font(theme::regular(12.5))
                .color(theme::text_faint()),
        );
    }
}

fn dialog_buttons(ui: &mut Ui, primary: &str, enabled: bool, accent: Color32) -> (bool, bool) {
    use egui::{Sense, vec2};
    let (mut ok, mut cancel) = (false, false);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let fg = if accent.r() as u32 + accent.g() as u32 + accent.b() as u32 > 480 {
            Color32::from_gray(15)
        } else {
            Color32::WHITE
        };
        let g = ui
            .painter()
            .layout_no_wrap(primary.to_owned(), theme::semibold(14.0), fg);
        let (rect, resp) = ui.allocate_exact_size(
            vec2(g.size().x + 40.0, 38.0),
            if enabled {
                Sense::click()
            } else {
                Sense::hover()
            },
        );
        let resp = widgets::named(resp, primary);
        let resp = if enabled {
            resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        } else {
            resp
        };
        let h = theme::anim_bool(ui.ctx(), resp.id.with("h"), resp.hovered() && enabled, 0.15);
        let fill = theme::lerp_color(accent, Color32::WHITE, 0.12 * h);
        ui.painter().rect_filled(
            rect,
            19.0,
            theme::with_alpha(fill, if enabled { 1.0 } else { 0.35 }),
        );
        ui.painter().galley_with_override_text_color(
            rect.center() - g.size() / 2.0,
            g,
            theme::with_alpha(fg, if enabled { 1.0 } else { 0.6 }),
        );
        ok = resp.clicked();
        cancel = widgets::pill(ui, "Cancel", None, false).clicked();
    });
    (ok, cancel)
}

fn done_button(ui: &mut Ui) -> bool {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        widgets::pill(ui, "Done", None, true).clicked()
    })
    .inner
}

fn dialog_row(
    ui: &mut Ui,
    thumbs: Option<&[crate::model::Thumb]>,
    glyph: Option<char>,
    label: &str,
) -> bool {
    use egui::{Sense, pos2, vec2};
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::click());
    let resp = widgets::named(resp, label).on_hover_cursor(egui::CursorIcon::PointingHand);
    let h = theme::anim_bool(ui.ctx(), resp.id.with("h"), resp.hovered(), 0.12);
    if h > 0.0 {
        ui.painter().rect_filled(rect, 10.0, theme::glass(0.08 * h));
    }
    let art =
        egui::Rect::from_center_size(pos2(rect.left() + 28.0, rect.center().y), vec2(40.0, 40.0));
    match (thumbs, glyph) {
        (Some(t), _) => widgets::paint_cover(ui, art, t, 6.0, 1.0),
        (None, Some(g)) => {
            ui.painter().rect_filled(art, 6.0, theme::glass(0.1));
            widgets::icon_at(ui, art.center(), g, 18.0, theme::text());
        }
        _ => {}
    }
    let x = art.right() + 14.0;
    widgets::text_at(
        ui,
        pos2(x, rect.center().y - 9.0),
        label,
        theme::semibold(14.0),
        theme::text(),
        rect.right() - x - 10.0,
    );
    resp.clicked()
}

fn confirm_delete(ctx: &egui::Context, title: &str, local: bool, _accent: Color32) -> Option<bool> {
    let mut answer = None;
    let modal = egui::Modal::new(egui::Id::unique("confirm-delete")).frame(notes::surface()).backdrop_color(theme::shade(0.55)).show(ctx, |ui| {
        ui.set_width(400.0_f32.min(ctx.content_rect().width() - 48.0));
        egui::Frame::new().inner_margin(egui::Margin { left: 26, right: 26, top: 24, bottom: 22 }).show(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
            ui.label(egui::RichText::new("Delete playlist?").font(theme::bold(22.0)).color(theme::text()));
            ui.add_space(10.0);
            let body = if local { format!("\u{201c}{title}\u{201d} will be deleted from this device and, if synced, YouTube Music. This can't be undone.") }
                else { format!("\u{201c}{title}\u{201d} will be removed from your YouTube Music library. This can't be undone.") };
            ui.add(egui::Label::new(egui::RichText::new(body).font(theme::regular(14.0)).color(theme::text_dim())).wrap());
            ui.add_space(22.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let label = "Delete";
                let g = ui.painter().layout_no_wrap(label.to_owned(), theme::semibold(14.0), Color32::WHITE);
                let (rect, resp) = ui.allocate_exact_size(egui::vec2(g.size().x + 40.0, 38.0), egui::Sense::click());
                let resp = widgets::named(resp, "Delete playlist").on_hover_cursor(egui::CursorIcon::PointingHand);
                let h = theme::anim_bool(ui.ctx(), resp.id.with("h"), resp.hovered(), 0.15);
                ui.painter().rect_filled(rect, 19.0, theme::lerp_color(Color32::from_rgb(214, 40, 57), Color32::from_rgb(236, 56, 72), h));
                ui.painter().galley(rect.center() - g.size() / 2.0, g, Color32::WHITE);
                if resp.clicked() {
                    answer = Some(true);
                }
                if widgets::pill(ui, "Cancel", None, false).clicked() {
                    answer = Some(false);
                }
            });
        });
    });
    if answer.is_none() && (modal.should_close() || ctx.input(|i| i.key_pressed(egui::Key::Escape)))
    {
        answer = Some(false);
    }
    answer
}
