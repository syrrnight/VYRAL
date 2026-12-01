use std::f32::consts::{PI, TAU};

use super::{Action, App, glyphs, widgets};
use crate::{
    theme,
    top_picks::{Art, Destination, Mood, Pick},
};
use egui::{Color32, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2, pos2, vec2};

pub(super) fn row(app: &mut App, ui: &mut Ui, now: f64) {
    let fallback;
    let picks = if app.home_picks.is_empty() {
        fallback = crate::top_picks::from_shelves(
            &app.home
                .as_ref()
                .map(|home| home.shelves.as_slice())
                .unwrap_or_default(),
        );
        &fallback
    } else {
        &app.home_picks
    };
    let (left, right) = widgets::shelf_header(ui, "Top Picks for You", None, None, true);
    let width = (ui.available_width() * 0.6).min(280.0);
    let near_end = widgets::h_scroll(
        ui,
        "home-top-picks",
        right as i32 - left as i32,
        picks.len(),
        width,
        14.0,
        |ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            for pick in picks {
                portrait(
                    ui,
                    pick,
                    width,
                    now,
                    !app.reduce_motion,
                    app.account_name.as_deref(),
                    &mut app.actions,
                );
            }
        },
    )
    .1;
    if app.home_picks_more_pending {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label("Loading recommendations…");
        });
    } else if widgets::pill(ui, "Load more recommendations", None, false).clicked()
        || (near_end && !app.home_picks_more_failed && !app.home_picks.is_empty())
    {
        let mut seeds: Vec<_> = app
            .home_picks
            .iter()
            .filter_map(Pick::seed)
            .cloned()
            .collect();
        seeds.extend(app.home.iter().flat_map(|h| &h.shelves).flat_map(|s| {
            match &s.kind {
                crate::model::ShelfKind::Songs { tracks, .. } => tracks.clone(),
                crate::model::ShelfKind::Cards(cards) => cards
                    .iter()
                    .filter_map(|c| {
                        if let crate::model::Target::Song(t) = &c.target {
                            Some(t.clone())
                        } else {
                            None
                        }
                    })
                    .collect(),
            }
        }));
        seeds.extend(
            app.replay_stats
                .summary(super::replay::ReplayPeriod::ThisMonth)
                .songs
                .into_iter()
                .map(|s| s.track),
        );
        let exclude = app.home_picks.iter().filter_map(Pick::key).collect();
        app.home_picks_more_pending = true;
        app.home_picks_more_failed = false;
        app.backend.request(crate::backend::Req::HomePicksMore {
            seeds,
            exclude,
            used: app.home_picks_seeds.iter().cloned().collect(),
        });
    }
}

pub(super) fn moods(ui: &mut Ui, acts: &mut Vec<Action>, now: f64, animated: bool) {
    let (left, right) = widgets::shelf_header(ui, "Find your mood", None, None, true);
    const SIDE: f32 = 158.0;
    widgets::h_scroll_repeating(
        ui,
        "home-find-mood",
        right as i32 - left as i32,
        Mood::ALL.len(),
        SIDE,
        14.0,
        |ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            for mood in Mood::ALL.into_iter().cycle().take(Mood::ALL.len() * 5) {
                let (rect, response) =
                    ui.allocate_exact_size(vec2(SIDE, SIDE + 28.0), Sense::click());
                let response = widgets::named(response, &format!("Play {} station", mood.title()))
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                if ui.is_rect_visible(rect) {
                    let art = Rect::from_min_size(rect.min, Vec2::splat(SIDE));
                    let phase = if animated {
                        loop_phase(now as f32, mood)
                    } else {
                        0.0
                    };
                    mood_art(ui, art, mood, phase, true);
                    if animated {
                        ui.ctx()
                            .request_repaint_after(std::time::Duration::from_millis(33));
                    }
                    let text = widgets::galley(
                        ui,
                        mood.title(),
                        theme::semibold(14.0),
                        theme::text(),
                        SIDE,
                    );
                    ui.painter()
                        .galley(pos2(rect.left(), art.bottom() + 7.0), text, theme::text());
                }
                if response.clicked() {
                    acts.push(Action::HomeStation(Destination::Mood(mood)));
                }
            }
        },
    );
}

fn portrait(
    ui: &mut Ui,
    pick: &Pick,
    width: f32,
    now: f64,
    animated: bool,
    name: Option<&str>,
    acts: &mut Vec<Action>,
) {
    let (rect, response) = ui.allocate_exact_size(vec2(width, width / 0.75), Sense::click());
    let personal_name = match pick.art {
        Art::Personal => name
            .and_then(|n| n.split_whitespace().next())
            .map(|n| format!("{n}'s Station")),
        _ => None,
    };
    let title = personal_name.as_deref().unwrap_or(&pick.title);
    let response = widgets::named(response, title).on_hover_cursor(egui::CursorIcon::PointingHand);
    if ui.is_rect_visible(rect) {
        let phase = if animated { now as f32 } else { 0.0 };
        match pick.art {
            Art::Mood(mood) => mood_art(ui, rect, mood, loop_phase(phase, mood), false),
            Art::Personal | Art::Discovery => {
                station_art(ui, rect, matches!(pick.art, Art::Discovery), phase)
            }
            Art::Release => {
                ui.painter()
                    .rect_filled(rect, 12.0, Color32::from_rgb(28, 24, 30));
                if let Some(thumb) = crate::model::pick_thumb(&pick.thumbs, 200) {
                    let uv = thumb.square_uv();
                    let footer =
                        Rect::from_min_max(pos2(rect.left(), rect.top() + width - 12.0), rect.max);
                    let edge = Rect::from_min_max(
                        pos2(uv.left(), uv.bottom() - uv.height() * 0.05),
                        uv.max,
                    );
                    widgets::paint_remote(
                        ui,
                        &crate::model::sized(&thumb.url, 32),
                        footer,
                        12.0,
                        edge,
                        Color32::WHITE,
                    );
                }
                let cover = Rect::from_min_size(rect.min, Vec2::splat(width));
                widgets::paint_cover(ui, cover, &pick.thumbs, 12.0, 1.0);
                shade(ui, rect, 0.6, 0.9);
            }
            Art::Artist => {
                if let Some(thumb) = crate::model::pick_thumb(&pick.thumbs, width as u32) {
                    let aspect = thumb.width as f32 / thumb.height.max(1) as f32;
                    let size = if aspect > 0.75 {
                        vec2(0.75 / aspect, 1.0)
                    } else {
                        vec2(1.0, aspect / 0.75)
                    };
                    let uv = Rect::from_center_size(pos2(0.5, 0.5), size);
                    widgets::paint_remote(ui, &thumb.url, rect, 12.0, uv, Color32::WHITE);
                }
                shade(ui, rect, 0.35, 0.88);
            }
        }
        if animated && matches!(pick.art, Art::Mood(_) | Art::Personal | Art::Discovery) {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(33));
        }
        if response.is_pointer_button_down_on() {
            ui.painter()
                .rect_filled(rect, 12.0, Color32::from_black_alpha(28));
        }
        if matches!(pick.art, Art::Mood(_) | Art::Personal | Art::Discovery) {
            glyphs::draw(
                ui,
                rect.right_top() + vec2(-20.0, 20.0),
                15.0,
                glyphs::MARK,
                Color32::WHITE,
            );
        }
        let color = Color32::WHITE;
        let max_width = width - 32.0;
        let title = widgets::galley_wrapped(ui, title, theme::semibold(18.0), color, max_width, 2);
        let subtitle = widgets::galley_wrapped(
            ui,
            &pick.subtitle,
            theme::regular(13.0),
            color.gamma_multiply(0.86),
            max_width,
            2,
        );
        let eyebrow = widgets::galley(
            ui,
            &pick.eyebrow,
            theme::regular(13.0),
            color.gamma_multiply(0.8),
            max_width,
        );
        let caption_height = eyebrow.size().y
            + title.size().y
            + if pick.subtitle.is_empty() {
                0.0
            } else {
                subtitle.size().y + 3.0
            };
        let mut at = pos2(rect.left() + 16.0, rect.bottom() - 16.0 - caption_height);
        ui.painter().galley(at, eyebrow.clone(), color);
        at.y += eyebrow.size().y;
        ui.painter().galley(at, title.clone(), color);
        at.y += title.size().y + 3.0;
        if !pick.subtitle.is_empty() {
            ui.painter().galley(at, subtitle, color);
        }
    }
    if response.clicked() {
        acts.push(match &pick.destination {
            Destination::Release(target) => Action::Open(target.clone()),
            destination => Action::HomeStation(destination.clone()),
        });
    }
}

fn loop_phase(seconds: f32, mood: Mood) -> f32 {
    let period = match mood {
        Mood::Energy => 3.0,
        Mood::Relax => 5.6,
        Mood::FeelingBlue => 3.7,
        Mood::FeelGood => 4.0,
        Mood::Focus => 3.6,
        Mood::Heartbreak => 2.7,
        Mood::Love => 1.7,
    };
    (seconds / period).fract()
}

fn shade(ui: &Ui, rect: Rect, start: f32, opacity: f32) {
    let mut mesh = egui::Mesh::default();
    for (y, color) in [
        (rect.top() + rect.height() * start, Color32::TRANSPARENT),
        (
            rect.bottom() - 12.0,
            Color32::from_black_alpha((opacity * 255.0) as u8),
        ),
    ] {
        mesh.colored_vertex(pos2(rect.left() + 1.0, y), color);
        mesh.colored_vertex(pos2(rect.right() - 1.0, y), color);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 3, 2);
    ui.painter().add(mesh);
    ui.painter().rect_filled(
        Rect::from_min_max(pos2(rect.left(), rect.bottom() - 13.0), rect.max),
        egui::CornerRadius {
            nw: 0,
            ne: 0,
            sw: 12,
            se: 12,
        },
        Color32::from_black_alpha((opacity * 255.0) as u8),
    );
}

fn palette(mood: Mood) -> (Color32, Color32) {
    let (bg, fg) = match mood {
        Mood::Energy => (0x1ebd38, 0xe2f6a2),
        Mood::Relax => (0x31aff3, 0xb4e9ff),
        Mood::FeelingBlue => (0x253ab2, 0x6cc4ff),
        Mood::FeelGood => (0xf2a900, 0xffe8a0),
        Mood::Focus => (0xf28400, 0xffd6a4),
        Mood::Heartbreak => (0xea3520, 0xffa690),
        Mood::Love => (0xf34ca0, 0xffb8dc),
    };
    let rgb = |c| Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8);
    (rgb(bg), rgb(fg))
}

fn mood_art(ui: &Ui, rect: Rect, mood: Mood, phase: f32, square: bool) {
    let (bg, fg) = palette(mood);
    ui.painter().rect_filled(rect, 12.0, bg);
    let side = if square {
        rect.width() * 0.70
    } else {
        (rect.width() * 0.84).min(rect.height() * 0.62)
    };
    let center = pos2(
        rect.center().x,
        if square {
            rect.center().y
        } else {
            rect.top() + rect.height() * 0.37
        },
    );
    let at = |x: f32, y: f32| center + vec2(x - 0.5, y - 0.5) * side;
    let stroke = Stroke::new(if square { 2.0 } else { 2.5 }, fg);
    let p = ui.painter();
    match mood {
        Mood::Energy => {
            let points = [
                (0.486, 0.123),
                (0.886, 0.123),
                (0.532, 0.509),
                (0.877, 0.509),
                (0.114, 0.895),
                (0.409, 0.614),
                (0.105, 0.614),
            ];
            let flash = ((phase - 0.28) / 0.26 * PI).sin().max(0.0);
            for shift in [-0.05 * flash, 0.07 * flash, 0.0] {
                p.add(Shape::closed_line(
                    points.iter().map(|&(x, y)| at(x + shift, y)).collect(),
                    Stroke::new(
                        stroke.width,
                        if shift == 0.0 {
                            fg
                        } else {
                            fg.gamma_multiply(flash * 0.4)
                        },
                    ),
                ));
            }
        }
        Mood::Relax => {
            for (i, (cy, w, h)) in [(0.17, 0.44, 0.18), (0.38, 0.68, 0.28), (0.66, 0.84, 0.36)]
                .into_iter()
                .enumerate()
            {
                let sway = (TAU * (phase + i as f32 * 0.22)).sin();
                let c = at(0.5 + 0.015 * sway, cy);
                let angle = 4.0f32.to_radians() * sway;
                p.add(Shape::closed_line(
                    (0..72)
                        .map(|k| {
                            let a = k as f32 / 72.0 * TAU;
                            let (x, y) = (side * w * 0.5 * a.cos(), side * h * 0.5 * a.sin());
                            c + vec2(
                                x * angle.cos() - y * angle.sin(),
                                x * angle.sin() + y * angle.cos(),
                            )
                        })
                        .collect(),
                    stroke,
                ));
            }
        }
        Mood::FeelingBlue => {
            let from = if phase < 0.35 {
                0.0
            } else if phase < 0.8 {
                (phase - 0.35) / 0.45
            } else {
                0.0
            };
            let to = if phase < 0.8 {
                1.0
            } else {
                (phase - 0.8) / 0.2
            };
            let points = (0..=320)
                .filter_map(|k| {
                    let t = k as f32 / 320.0;
                    let angle = PI + t * 5.5 * TAU;
                    (t >= from && t <= to).then(|| {
                        at(
                            0.5 + 0.38 * (1.0 - 0.72 * t) * angle.cos(),
                            0.10 + 0.78 * t + 0.075 * (1.0 - 0.55 * t) * angle.sin(),
                        )
                    })
                })
                .collect();
            p.add(Shape::line(points, stroke));
        }
        Mood::FeelGood => {
            let pulse = 0.95 + 0.05 * (TAU * phase).cos();
            let angle = 8.0f32.to_radians() * (TAU * phase).sin();
            let transform = |v: Pos2| {
                let v = v - center;
                center
                    + vec2(
                        v.x * angle.cos() - v.y * angle.sin(),
                        v.x * angle.sin() + v.y * angle.cos(),
                    ) * pulse
            };
            let vertices = [
                (0.5, 0.06),
                (0.94, 0.5),
                (0.5, 0.94),
                (0.06, 0.5),
                (0.5, 0.06),
            ];
            let controls = [(0.56, 0.44), (0.56, 0.56), (0.44, 0.56), (0.44, 0.44)];
            let mut points = Vec::new();
            for i in 0..4 {
                let (a, b, c) = (
                    at(vertices[i].0, vertices[i].1),
                    at(controls[i].0, controls[i].1),
                    at(vertices[i + 1].0, vertices[i + 1].1),
                );
                for k in 0..24 {
                    let t = k as f32 / 24.0;
                    points.push(transform(pos2(
                        (1.0 - t).powi(2) * a.x + 2.0 * (1.0 - t) * t * b.x + t * t * c.x,
                        (1.0 - t).powi(2) * a.y + 2.0 * (1.0 - t) * t * b.y + t * t * c.y,
                    )));
                }
            }
            p.add(Shape::closed_line(points, stroke));
        }
        Mood::Focus => {
            for i in 0..4 {
                let share = (i as f32 + 1.0 - phase) / 4.0;
                let alpha = (share * 5.0).min(1.0) * ((1.0 - share) * 5.0).min(1.0);
                p.circle_stroke(
                    center,
                    side * 0.5 * share,
                    Stroke::new(stroke.width, fg.gamma_multiply(alpha)),
                );
            }
        }
        Mood::Love | Mood::Heartbreak => {
            let bump = |at: f32| (-((phase - at) / 0.06).powi(2)).exp();
            let beat = if mood == Mood::Love {
                1.0 + 0.07 * (bump(0.15) + 0.7 * bump(0.38))
            } else {
                1.0
            };
            let points: Vec<_> = (0..=160)
                .map(|k| {
                    let t = k as f32 / 160.0 * TAU;
                    at(
                        0.5 + 16.0 * t.sin().powi(3) / 36.0 * beat,
                        0.47 - (13.0 * t.cos()
                            - 5.0 * (2.0 * t).cos()
                            - 2.0 * (3.0 * t).cos()
                            - (4.0 * t).cos())
                            / 36.0
                            * beat,
                    )
                })
                .collect();
            if mood == Mood::Love {
                p.add(Shape::closed_line(points, stroke));
            } else {
                for (i, pair) in points.windows(2).enumerate() {
                    if (i + (phase * 20.0) as usize) % 10 < 6 {
                        p.line_segment([pair[0], pair[1]], stroke);
                    }
                }
            }
        }
    }
}

fn station_art(ui: &Ui, rect: Rect, discovery: bool, seconds: f32) {
    let bg = if discovery {
        Color32::from_rgb(36, 12, 77)
    } else {
        Color32::from_rgb(152, 23, 60)
    };
    ui.painter().rect_filled(rect, 12.0, bg);
    let p = ui
        .painter()
        .with_clip_rect(rect.shrink(10.0).intersect(ui.clip_rect()));
    let center = pos2(rect.center().x, rect.top() + rect.height() * 0.36);
    if discovery {
        for i in 0..22 {
            let angle = -PI * 0.90 + i as f32 * 0.105 + 0.07 * (seconds * 0.45).sin();
            let radius = rect.width() * (0.40 + 0.035 * (i as f32 * 1.2).sin());
            let tip = center + vec2(angle.cos(), angle.sin()) * radius;
            let next = center + vec2((angle + 0.07).cos(), (angle + 0.07).sin()) * radius;
            p.add(Shape::convex_polygon(
                vec![center, tip, next],
                Color32::from_rgb(110 + (i * 5) as u8, 73 + (i * 4) as u8, 225),
                Stroke::NONE,
            ));
        }
    } else {
        for i in -3..=4 {
            let y = center.y + i as f32 * rect.width() * 0.19 + 8.0 * (seconds * 0.6).sin();
            let left = pos2(center.x - rect.width() * 0.46, y - rect.width() * 0.12);
            let middle = pos2(center.x, y + rect.width() * 0.12);
            let right = pos2(center.x + rect.width() * 0.46, left.y);
            p.add(Shape::line(
                vec![left, middle, right],
                Stroke::new(
                    rect.width() * 0.09,
                    Color32::from_rgb(249, 92 + ((i + 3) * 12) as u8, 132),
                ),
            ));
        }
    }
    shade(ui, rect, 0.6, 0.45);
}
