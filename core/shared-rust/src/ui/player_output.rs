use egui::{Align2, RichText, Sense, Ui, vec2};

use super::{App, glyphs, jam, pages, widgets};
use crate::theme;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Sheet {
    Output,
    Together,
}

fn id() -> egui::Id {
    egui::Id::unique("player-output-sheet")
}

pub(super) fn is_open(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<Sheet>(id()).is_some())
}

pub(super) fn close(ctx: &egui::Context) {
    ctx.data_mut(|d| d.remove::<Sheet>(id()));
}

fn open(ctx: &egui::Context, sheet: Sheet) {
    ctx.data_mut(|d| d.insert_temp(id(), sheet));
}

pub(super) fn menu(app: &App, ui: &mut Ui) {
    if widgets::menu_glyph_action(ui, glyphs::AIRPLAY, "Audio output / Cast") {
        open(ui.ctx(), Sheet::Output);
    }
    if (app.show_listen_together || app.jam.active())
        && widgets::menu_glyph_action(ui, glyphs::PERSON, "Listen Together")
    {
        open(ui.ctx(), Sheet::Together);
    }
}

pub(super) fn overlay(app: &mut App, ctx: &egui::Context) {
    if !app.np_open {
        close(ctx);
        return;
    }
    let Some(sheet) = ctx.data(|d| d.get_temp::<Sheet>(id())) else {
        return;
    };
    let mut dismiss = false;
    let modal = egui::Modal::new(id())
        .frame(super::notes::surface().inner_margin(22))
        .backdrop_color(theme::shade(0.50))
        .show(ctx, |ui| {
            ui.set_width(
                (if sheet == Sheet::Output {
                    420.0_f32
                } else {
                    650.0
                })
                .min(ctx.content_rect().width() - 64.0),
            );
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(if sheet == Sheet::Output {
                        "Audio output"
                    } else {
                        "Listen Together"
                    })
                    .font(theme::bold(23.0)),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    dismiss =
                        widgets::icon_button(ui, theme::icon::X, 18.0, "Close player sheet", false)
                            .clicked();
                });
            });
            ui.add_space(14.0);
            egui::ScrollArea::vertical()
                .max_height((ctx.content_rect().height() - 180.0).max(200.0))
                .show(ui, |ui| match sheet {
                    Sheet::Output => outputs(app, ui),
                    Sheet::Together => jam::contents(app, ui),
                });
        });
    if dismiss || modal.should_close() {
        close(ctx);
    }
}

fn outputs(app: &mut App, ui: &mut Ui) {
    let now = ui.input(|i| i.time);
    let last = ui.ctx().data(|d| d.get_temp::<f64>(id().with("refreshed")));
    if last.is_none_or(|last| now - last >= 2.0) {
        app.output_devices = crate::audio::output_devices();
        ui.ctx()
            .data_mut(|d| d.insert_temp(id().with("refreshed"), now));
    }
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_secs(2));
    let mut picked = None;
    let casting = app.audio.cast().is_some_and(|cast| cast.active());
    if output_row(
        ui,
        pages::SYSTEM_DEFAULT,
        !casting && app.output_device.is_none(),
    ) {
        picked = Some(None);
    }
    for device in &app.output_devices {
        if output_row(
            ui,
            &device.name,
            !casting
                && app
                    .output_device
                    .as_ref()
                    .is_some_and(|(id, _)| id == &device.id),
        ) {
            picked = Some(Some((device.id.clone(), device.name.clone())));
        }
    }
    if let Some(device) = picked {
        pages::select_output_device(app, device);
    }
    if app.output_devices.is_empty() {
        ui.label(
            RichText::new(
                "Connect a speaker or headphones. aveu will retry the system output automatically.",
            )
            .color(theme::text_dim()),
        );
    }
    super::cast::outputs(app, ui);
    ui.add_space(18.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new("Volume").font(theme::semibold(14.0)));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(format!("{:.0}%", app.audio.volume() * 100.0));
        });
    });
    let (slider, _) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::hover());
    super::shell::volume_slider(
        app,
        ui,
        slider.shrink2(vec2(5.0, 0.0)),
        "player-output-volume",
    );
}

pub(super) fn output_row(ui: &mut Ui, label: &str, selected: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 48.0), Sense::click());
    let response = widgets::named(response, label).on_hover_cursor(egui::CursorIcon::PointingHand);
    ui.painter().rect_filled(
        rect.shrink(2.0),
        12.0,
        theme::glass(if selected {
            0.13
        } else if response.hovered() {
            0.10
        } else {
            0.05
        }),
    );
    widgets::text_at(
        ui,
        rect.left_center() + vec2(14.0, -9.0),
        label,
        theme::regular(14.0),
        theme::text(),
        rect.width() - 54.0,
    );
    if selected {
        ui.painter().text(
            rect.right_center() - vec2(20.0, 0.0),
            Align2::CENTER_CENTER,
            theme::icon::CHECK,
            theme::icon_font(17.0),
            theme::text(),
        );
    }
    response.clicked()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn player_sheets_switch_and_close_without_leaving_the_player() {
        let ctx = egui::Context::default();
        assert!(!is_open(&ctx));
        open(&ctx, Sheet::Output);
        assert_eq!(ctx.data(|d| d.get_temp::<Sheet>(id())), Some(Sheet::Output));
        open(&ctx, Sheet::Together);
        assert_eq!(
            ctx.data(|d| d.get_temp::<Sheet>(id())),
            Some(Sheet::Together)
        );
        close(&ctx);
        assert!(!is_open(&ctx));
    }
}
