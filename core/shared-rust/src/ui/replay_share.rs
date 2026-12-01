use egui::{Color32, ColorImage, Rect, RichText, Sense, Ui, vec2};

use super::{
    App, glyphs, pages,
    replay::{ReplayStoryPage, ReplaySummary, counted},
    widgets,
};
use crate::theme;

fn id() -> egui::Id {
    egui::Id::unique("replay-share")
}

pub(super) fn is_open(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(id()).unwrap_or(false))
}

pub(super) fn open(ctx: &egui::Context) {
    ctx.data_mut(|d| {
        d.insert_temp(id(), true);
        d.remove::<String>(id().with("result"));
    });
}

pub(super) fn show(
    app: &mut App,
    ctx: &egui::Context,
    summary: &ReplaySummary,
    page: Option<ReplayStoryPage>,
) {
    let mut close = false;
    let mut capture = None;
    let modal = egui::Modal::new(id())
        .frame(super::notes::surface().inner_margin(18))
        .show(ctx, |ui| {
            let max_width = (ctx.content_rect().width() - 80.0).max(480.0);
            let height = (ctx.content_rect().height() - 185.0)
                .min(720.0)
                .min(max_width * 9.0 / 16.0)
                .max(240.0);
            let width = height * 16.0 / 9.0;
            ui.set_width(width + 36.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Share Replay").font(theme::bold(22.0)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    close = widgets::pill(ui, "Back", None, false).clicked();
                });
            });
            ui.add_space(12.0);
            let poster = ui
                .vertical_centered(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
                    paint(app, ui, rect, summary, page);
                    rect
                })
                .inner;
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if widgets::pill(ui, "Save image", Some(theme::icon::DOWNLOAD), true).clicked() {
                    capture = Some((poster, false));
                }
                if widgets::pill(ui, "Copy image", Some(theme::icon::COPY), false).clicked() {
                    capture = Some((poster, true));
                }
                if widgets::pill(ui, "Copy text", None, false).clicked() {
                    ctx.copy_text(summary.share_text(page));
                }
            });
            if let Some(message) = ctx.data(|d| d.get_temp::<String>(id().with("result"))) {
                ui.label(RichText::new(message).color(theme::text_dim()));
            }
        });
    if let Some((rect, clipboard)) = capture {
        let ctx = ctx.clone();
        let scale = ctx.pixels_per_point();
        ctx.clone().request_screenshot(move |image| {
            let Some(poster) = crop_poster(&image, rect, scale) else {
                ctx.data_mut(|d| {
                    d.insert_temp(
                        id().with("result"),
                        "The window changed size. Try again.".to_owned(),
                    )
                });
                ctx.request_repaint();
                return;
            };
            if clipboard {
                ctx.copy_image(poster);
                ctx.data_mut(|d| {
                    d.insert_temp(id().with("result"), "Replay image copied".to_owned())
                });
                ctx.request_repaint();
            } else {
                std::thread::spawn(move || {
                    let Some(path) = rfd::FileDialog::new()
                        .set_title("Save Replay image")
                        .set_file_name("aveu-replay.png")
                        .add_filter("PNG image", &["png"])
                        .save_file()
                    else {
                        return;
                    };
                    let pixels: Vec<u8> = poster
                        .pixels
                        .iter()
                        .flat_map(|pixel| pixel.to_srgba_unmultiplied())
                        .collect();
                    let result = image::save_buffer_with_format(
                        path,
                        &pixels,
                        poster.width() as u32,
                        poster.height() as u32,
                        image::ColorType::Rgba8,
                        image::ImageFormat::Png,
                    );
                    ctx.data_mut(|d| {
                        d.insert_temp(
                            id().with("result"),
                            match result {
                                Ok(()) => "Replay image saved".to_owned(),
                                Err(error) => format!("Could not save Replay: {error}"),
                            },
                        )
                    });
                    ctx.request_repaint();
                });
            }
        });
    }
    if close || modal.should_close() {
        ctx.data_mut(|d| d.remove::<bool>(id()));
    }
}

fn paint(
    app: &mut App,
    ui: &Ui,
    rect: Rect,
    summary: &ReplaySummary,
    page: Option<ReplayStoryPage>,
) {
    let url = summary
        .cards()
        .into_iter()
        .find(|card| page.is_none() || Some(card.page) == page)
        .and_then(|card| card.artwork_url)
        .unwrap_or_default();
    let texture = pages::replay_texture(app, ui, &url);
    egui::Image::from_texture(&texture).paint_at(ui, rect);
    ui.painter()
        .rect_filled(rect, 20.0, Color32::from_black_alpha(148));
    let k = rect.width() / 1600.0;
    let text = |value: &str, x: f32, y: f32, size: f32, bold: bool, alpha: u8| {
        widgets::text_at(
            ui,
            rect.min + vec2(x, y) * k,
            value,
            if bold {
                theme::bold(size * k)
            } else {
                theme::regular(size * k)
            },
            Color32::from_white_alpha(alpha),
            (1530.0 - x) * k,
        );
    };
    text("aveu Replay", 72.0, 72.0, 62.0, true, 255);
    text(&summary.label, 72.0, 142.0, 34.0, false, 215);
    glyphs::draw_in(
        ui,
        Rect::from_min_size(rect.min + vec2(1450.0, 60.0) * k, vec2(92.0, 70.0) * k),
        glyphs::MARK,
        Color32::WHITE,
    );
    text(
        app.account_name.as_deref().unwrap_or("aveu listener"),
        72.0,
        226.0,
        38.0,
        true,
        255,
    );
    text(
        &format!(
            "{} · {} · {}",
            counted(summary.total_ms / 60_000, "minute"),
            counted(summary.total_plays, "play"),
            counted(summary.distinct_songs as u64, "song")
        ),
        72.0,
        294.0,
        28.0,
        false,
        220,
    );
    ui.painter().line_segment(
        [
            rect.min + vec2(72.0, 342.0) * k,
            rect.min + vec2(1528.0, 342.0) * k,
        ],
        egui::Stroke::new(1.0 * k, Color32::from_white_alpha(90)),
    );
    let groups = sections(summary, page);
    let gap = 24.0;
    let column_width =
        (1456.0 - gap * groups.len().saturating_sub(1) as f32) / groups.len().max(1) as f32;
    for (column, (title, rows)) in groups.iter().enumerate() {
        let left = 72.0 + column as f32 * (column_width + gap);
        let panel = Rect::from_min_size(
            rect.min + vec2(left, 374.0) * k,
            vec2(column_width, 452.0) * k,
        );
        ui.painter()
            .rect_filled(panel, 18.0 * k, Color32::from_black_alpha(70));
        ui.painter().rect_stroke(
            panel,
            18.0 * k,
            egui::Stroke::new(1.0 * k, Color32::from_white_alpha(38)),
            egui::StrokeKind::Inside,
        );
        text(title, left + 24.0, 422.0, 33.0, true, 255);
        let mut y = 484.0;
        for (index, (name, detail)) in rows.iter().enumerate() {
            let row_left = left + 24.0;
            text(&format!("{:02}", index + 1), row_left, y, 22.0, false, 165);
            text(name, row_left + 48.0, y - 2.0, 26.0, true, 255);
            text(detail, row_left + 48.0, y + 32.0, 19.0, false, 205);
            y += 76.0;
        }
    }
    text("Your listening, over time.", 72.0, 866.0, 20.0, true, 235);
    text(
        "aveu.syrrnight.workers.dev",
        1295.0,
        866.0,
        17.0,
        false,
        185,
    );
}

fn sections(
    summary: &ReplaySummary,
    page: Option<ReplayStoryPage>,
) -> Vec<(&'static str, Vec<(String, String)>)> {
    use ReplayStoryPage::*;
    let all = page.is_none();
    let limit = if all { 3 } else { 5 };
    let mut groups = Vec::new();
    if all || matches!(page, Some(Songs | Minutes)) {
        groups.push((
            "Top songs",
            summary
                .songs
                .iter()
                .take(limit)
                .map(|song| {
                    (
                        song.track.title.clone(),
                        format!(
                            "{} · {}",
                            song.track.artist_line(),
                            counted(u64::from(song.plays), "play")
                        ),
                    )
                })
                .collect(),
        ));
    }
    if all || page == Some(Artists) {
        groups.push((
            "Top artists",
            summary
                .artists
                .iter()
                .take(limit)
                .map(|artist| {
                    (
                        artist.name.clone(),
                        format!(
                            "{} · {}",
                            counted(artist.listened_ms / 60_000, "minute"),
                            counted(u64::from(artist.plays), "play")
                        ),
                    )
                })
                .collect(),
        ));
    }
    if all || page == Some(Albums) {
        groups.push((
            "Top albums",
            summary
                .albums
                .iter()
                .take(limit)
                .map(|album| (album.name.clone(), album.artist.clone()))
                .collect(),
        ));
    }
    if page == Some(Habits) {
        let mut rows = Vec::new();
        if let Some(day) = &summary.busiest_day {
            rows.push((
                day.clone(),
                format!("Busiest day · {} minutes", summary.busiest_day_ms / 60_000),
            ));
        }
        if let Some((hour, _)) = summary
            .hours
            .iter()
            .enumerate()
            .filter(|(_, value)| **value > 0)
            .max_by_key(|(_, value)| **value)
        {
            rows.push((
                format!("{hour:02}:00"),
                "Your favourite listening hour".to_owned(),
            ));
        }
        groups.push(("Listening habits", rows));
    }
    groups
}

fn crop_poster(image: &ColorImage, rect: Rect, scale: f32) -> Option<ColorImage> {
    if !scale.is_finite()
        || scale <= 0.0
        || !rect.is_finite()
        || !rect.is_positive()
        || rect.min.x < 0.0
        || rect.min.y < 0.0
        || rect.max.x * scale > image.width() as f32
        || rect.max.y * scale > image.height() as f32
    {
        return None;
    }
    let poster = image.region(&rect, Some(scale));
    (!poster.pixels.is_empty()).then_some(poster)
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::pos2;

    #[test]
    fn export_contains_only_the_poster_at_the_native_pixel_scale() {
        let image = ColorImage::new([12, 12], (0..144).map(|n| Color32::from_gray(n)).collect());
        let rect = Rect::from_min_size(pos2(1.0, 2.0), vec2(3.0, 2.0));
        let poster = crop_poster(&image, rect, 2.0).unwrap();
        assert_eq!(poster.size, [6, 4]);
        assert_eq!(poster.pixels[0], image.pixels[4 * 12 + 2]);
        assert_eq!(poster.pixels.last(), Some(&image.pixels[7 * 12 + 7]));
        assert!(
            crop_poster(
                &image,
                Rect::from_min_size(pos2(20.0, 20.0), vec2(3.0, 2.0)),
                1.0
            )
            .is_none()
        );
        assert!(crop_poster(&image, rect, f32::NAN).is_none());
        assert!(crop_poster(&image, rect, 0.0).is_none());
    }

    #[test]
    fn a_shared_card_contains_its_chart_and_the_summary_contains_all_three() {
        let summary = ReplaySummary {
            label: "This year".into(),
            total_ms: 3_600_000,
            total_plays: 20,
            songs: vec![],
            albums: vec![],
            artists: (0..8)
                .map(|i| super::super::replay::RankedArtist {
                    name: format!("Artist {i}"),
                    id: None,
                    artwork_url: None,
                    listened_ms: 60_000,
                    plays: 2,
                })
                .collect(),
            hours: [0; 24],
            busiest_day: None,
            busiest_day_ms: 0,
            distinct_songs: 0,
            distinct_artists: 8,
            distinct_albums: 0,
            since: None,
        };
        let card = sections(&summary, Some(ReplayStoryPage::Artists));
        assert_eq!(card.len(), 1);
        assert_eq!(card[0].0, "Top artists");
        assert_eq!(card[0].1.len(), 5);
        assert_eq!(card[0].1[0].0, "Artist 0");
        let all = sections(&summary, None);
        assert_eq!(
            all.iter().map(|(title, _)| *title).collect::<Vec<_>>(),
            ["Top songs", "Top artists", "Top albums"]
        );
        assert_eq!(all[1].1.len(), 3);
    }
}
