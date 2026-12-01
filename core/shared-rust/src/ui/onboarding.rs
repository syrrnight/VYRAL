use egui::{Align, Layout, Margin, Rect, RichText, Sense, Ui, pos2, vec2};

use super::{App, SettingsPane, glyphs, pages, titlebar, widgets};
use crate::theme;

pub(super) fn show(app: &mut App, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    let screen = ctx.content_rect();
    let background = if theme::light() {
        theme::menu_fill()
    } else {
        theme::bg()
    };
    ui.painter().rect_filled(screen, 0.0, background);
    titlebar::set_fullscreen(&ctx, false);

    if titlebar::custom() {
        let top = Rect::from_min_size(screen.min, vec2(screen.width(), titlebar::HEIGHT));
        titlebar::drag_area(ui, top, "onboarding");
        if titlebar::lights_shown(&ctx) {
            let lights =
                Rect::from_center_size(pos2(top.left() + 43.0, top.center().y), vec2(54.0, 24.0));
            titlebar::traffic_lights(ui, lights);
        }
        ui.add_space(titlebar::HEIGHT);
    }

    let padding = if screen.width() < 720.0 { 20.0 } else { 34.0 };
    let width = (screen.width() - 2.0 * padding).clamp(300.0, 920.0);
    let left = (screen.width() - width).max(0.0) / 2.0;
    egui::Panel::bottom("onboarding-footer")
        .resizable(false)
        .exact_size(66.0)
        .frame(
            egui::Frame::new()
                .fill(background)
                .inner_margin(Margin::symmetric(padding as i8, 10)),
        )
        .show_separator_line(false)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                if app.onboarding_step > 0 && widgets::pill(ui, "Back", None, false).clicked() {
                    app.onboarding_step -= 1;
                }
                ui.label(
                    RichText::new(format!("Step {} of 3", app.onboarding_step + 1))
                        .color(theme::text_dim()),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let last = app.onboarding_step == 2;
                    if widgets::pill(
                        ui,
                        if last { "Start listening" } else { "Continue" },
                        None,
                        true,
                    )
                    .clicked()
                    {
                        if last {
                            finish(app);
                        } else {
                            app.onboarding_step += 1;
                        }
                    }
                    if !last && widgets::pill(ui, "Set up later", None, false).clicked() {
                        finish(app);
                    }
                });
            });
        });

    let step = app.onboarding_step;
    egui::ScrollArea::vertical().id_salt(("onboarding-step", step, app.onboarding_pane)).show(ui, |ui| {
        ui.horizontal_top(|ui| {
            ui.add_space(left);
            ui.vertical(|ui| {
                ui.set_width(width);
                ui.add_space(16.0);
                let (logo, _) = ui.allocate_exact_size(vec2(52.0, 52.0), Sense::hover());
                glyphs::draw(ui, logo.center(), 48.0, glyphs::MARK, theme::text());
                let (title, detail) = match step {
                    0 => ("Welcome to aveu", "Choose the name friends will see in Listen Together."),
                    1 => ("Your preferences", "Set up playback, lyrics and how the app looks and behaves."),
                    _ => ("Connect your accounts", "You can start listening without an account and connect later in Settings."),
                };
                pages::page_title(ui, title);
                ui.label(RichText::new(detail).font(theme::regular(14.0)).color(theme::text_dim()));
                ui.add_space(20.0);

                match step {
                    0 => name_step(app, ui),
                    1 => preferences_step(app, ui),
                    _ => pages::settings_pane(app, ui, SettingsPane::Account),
                }
                ui.add_space(24.0);
            });
        });
    });

    titlebar::window_buttons(&ctx);
    titlebar::resize_edges(&ctx);
}

fn name_step(app: &mut App, ui: &mut Ui) {
    ui.label(
        RichText::new("Name in parties")
            .font(theme::semibold(14.0))
            .color(theme::text()),
    );
    ui.add_space(8.0);
    let name = egui::TextEdit::singleline(&mut app.jam.name)
        .hint_text("Your name")
        .char_limit(32);
    ui.add_sized(vec2(ui.available_width().min(460.0), 38.0), name);
    ui.add_space(6.0);
    ui.label(RichText::new("Optional").color(theme::text_dim()));
}

fn preferences_step(app: &mut App, ui: &mut Ui) {
    ui.horizontal_wrapped(|ui| {
        for (pane, title, description) in pages::PANES {
            if matches!(pane, SettingsPane::Account | SettingsPane::Shortcuts) {
                continue;
            }
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(18.0, 28.0), egui::Sense::hover());
                glyphs::draw(
                    ui,
                    rect.center(),
                    15.0,
                    pages::pane_icon(pane),
                    theme::text_dim(),
                );
                if widgets::chip(ui, title, app.onboarding_pane == pane)
                    .on_hover_text(description)
                    .clicked()
                {
                    app.onboarding_pane = pane;
                }
            });
        }
    });
    pages::settings_pane(app, ui, app.onboarding_pane);
    if app.onboarding_pane != SettingsPane::Miscellaneous {
        pages::settings_updates(app, ui);
    }
}

fn finish(app: &mut App) {
    app.jam.name = app.jam.name.trim().to_owned();
    app.onboarding_complete = true;
    app.onboarding_open = false;
}
