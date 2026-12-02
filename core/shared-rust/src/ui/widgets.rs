use egui::{Align2, Color32, CornerRadius, Pos2, Rect, Response, Sense, Ui, Vec2, pos2, vec2};

use super::Action;
use crate::model::{Card, Link, Target, Thumb, Track, pick_thumb, sized};
use crate::theme::{self, icon};

pub fn named(resp: Response, name: &str) -> Response {
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    resp
}

pub fn galley(
    ui: &Ui,
    text: &str,
    font: egui::FontId,
    color: Color32,
    width: f32,
) -> std::sync::Arc<egui::Galley> {
    let width = width.max(10.0);
    let mut job = if !crate::bidi::has_rtl(text) {
        egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color)
    } else if crate::bidi::rtl_base(text) {
        crate::bidi::job(&rtl_fit(ui, text, &font, width), font, color)
    } else {
        crate::bidi::job(text, font, color)
    };
    job.wrap = egui::text::TextWrapping::truncate_at_width(width);
    ui.fonts_mut(|f| f.layout_job(job))
}

fn rtl_fit(ui: &Ui, text: &str, font: &egui::FontId, width: f32) -> String {
    let fits = |s: &str| {
        ui.fonts_mut(|f| {
            f.layout_job(crate::bidi::job(s, font.clone(), Color32::WHITE))
                .size()
                .x
        }) <= width
    };
    if fits(text) {
        return text.to_owned();
    }
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let cut = |n: usize| {
        format!(
            "{}…",
            text[..chars.get(n).map_or(text.len(), |c| c.0)].trim_end()
        )
    };
    let (mut lo, mut hi) = (0, chars.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if fits(&cut(mid)) {
            lo = mid
        } else {
            hi = mid - 1
        }
    }
    cut(lo)
}

pub fn galley_wrapped(
    ui: &Ui,
    text: &str,
    font: egui::FontId,
    color: Color32,
    width: f32,
    rows: usize,
) -> std::sync::Arc<egui::Galley> {
    let mut job =
        egui::text::LayoutJob::simple(text.to_owned(), font.clone(), color, width.max(10.0));
    job.wrap.max_rows = rows;
    job.wrap.break_anywhere = false;
    job.wrap.overflow_character = Some('…');
    let g = ui.fonts_mut(|f| f.layout_job(job.clone()));
    if !crate::bidi::has_rtl(text) {
        return g;
    }
    let mut rows_text = Vec::with_capacity(g.rows.len());
    let mut chars = text.chars();
    for (i, row) in g.rows.iter().enumerate() {
        let mut s: String = chars
            .by_ref()
            .take(row.char_count_including_newline().0)
            .collect();
        if s.ends_with('\n') {
            s.pop();
        }
        if i + 1 == g.rows.len() && g.elided {
            s = format!("{}…", s.trim_end());
        }
        rows_text.push(s.trim_end().to_owned());
    }
    let mut job = crate::bidi::job(&rows_text.join("\n"), font, color);
    job.halign = g.job.halign;
    ui.fonts_mut(|f| f.layout_job(job))
}

pub fn text_at(
    ui: &Ui,
    pos: Pos2,
    text: &str,
    font: egui::FontId,
    color: Color32,
    width: f32,
) -> Rect {
    let g = galley(ui, text, font, color, width);
    let rect = Rect::from_min_size(pos, g.size());
    ui.painter().galley(pos, g, color);
    rect
}

#[allow(clippy::too_many_arguments)]
pub fn linked_text(
    ui: &Ui,
    pos: Pos2,
    text: &str,
    links: &[Link],
    font: egui::FontId,
    color: Color32,
    width: f32,
    acts: &mut Vec<Action>,
) -> Rect {
    let g = galley(ui, text, font, color, width);
    let rect = Rect::from_min_size(pos, g.size());
    let shown = g.job.text.clone();
    let rtl = crate::bidi::has_rtl(text);
    let mut search_from = 0;
    for (i, l) in links.iter().enumerate() {
        let Some(id) = &l.id else { continue };
        let name = crate::bidi::visual(&l.name);
        let from = if rtl { 0 } else { search_from };
        let Some(off) = shown[from..].find(name.as_ref()) else {
            continue;
        };
        let start = from + off;
        let end = start + name.len();
        search_from = end;
        let c0 = shown[..start].chars().count();
        let c1 = shown[..end].chars().count();
        let x0 = g.pos_from_cursor(egui::text::CCursor::new(c0)).min.x;
        let x1 = g.pos_from_cursor(egui::text::CCursor::new(c1)).min.x;
        if x1 - x0 < 2.0 {
            continue;
        }
        let r = Rect::from_min_max(
            pos2(pos.x + x0, rect.top()),
            pos2(pos.x + x1, rect.bottom()),
        );
        let resp = ui.interact(
            r,
            ui.scope_id()
                .with(("artist-link", text, i, pos.x as i32, pos.y as i32)),
            Sense::click(),
        );
        let resp = named(resp, &l.name).on_hover_cursor(egui::CursorIcon::PointingHand);
        if resp.hovered() {
            ui.painter()
                .hline(r.x_range(), r.bottom() - 1.0, egui::Stroke::new(1.0, color));
        }
        if resp.clicked() {
            acts.push(Action::Open(Target::Artist(id.clone())));
        }
    }
    ui.painter().galley(pos, g, color);
    rect
}

pub fn icon_at(ui: &Ui, center: Pos2, glyph: char, size: f32, color: Color32) {
    let g = ui
        .painter()
        .layout_no_wrap(glyph.to_string(), theme::icon_font(size), color);
    let ink = g.mesh_bounds;
    let pos = if ink.is_positive() {
        center - ink.center().to_vec2()
    } else {
        center - g.size() / 2.0
    };
    ui.painter().galley(pos, g, color);
}

pub fn heart(ui: &Ui, center: Pos2, size: f32, fill: f32, outline: Color32, fill_color: Color32) {
    use std::f32::consts::TAU;
    static UNIT: std::sync::OnceLock<Vec<Vec2>> = std::sync::OnceLock::new();
    let unit = UNIT.get_or_init(|| {
        (0..64)
            .map(|i| {
                let t = i as f32 / 64.0 * TAU;
                let x = 16.0 * t.sin().powi(3);
                let y = 13.0 * t.cos()
                    - 5.0 * (2.0 * t).cos()
                    - 2.0 * (3.0 * t).cos()
                    - (4.0 * t).cos();
                vec2(x, -y - 2.5)
            })
            .collect()
    });
    let s = size / 34.0;
    let pts: Vec<Pos2> = unit.iter().map(|v| center + *v * s).collect();
    if fill > 0.0 {
        let mut mesh = egui::Mesh::default();
        let c = theme::with_alpha(fill_color, fill * fill_color.a() as f32 / 255.0);
        mesh.colored_vertex(center + vec2(0.0, 1.0 * s), c);
        for p in &pts {
            mesh.colored_vertex(*p, c);
        }
        let n = pts.len() as u32;
        for i in 0..n {
            mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
        }
        ui.painter().add(egui::Shape::mesh(mesh));
    }
    let w = 1.7;
    for (i, p) in pts.iter().enumerate() {
        let q = pts[(i + 1) % pts.len()];
        ui.painter()
            .line_segment([*p, q], egui::Stroke::new(w, outline));
        ui.painter().circle_filled(*p, w / 2.0, outline);
    }
}

pub fn icon_button(ui: &mut Ui, glyph: char, size: f32, name: &str, active: bool) -> Response {
    let d = size + 16.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(d), Sense::click());
    let resp = named(resp, name)
        .on_hover_text(name)
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let h = theme::anim_bool(ui.ctx(), resp.id.with("h"), resp.hovered(), 0.15);
    if h > 0.0 {
        ui.painter()
            .circle_filled(rect.center(), d / 2.0, theme::glass(0.10 * h));
    }
    let color = if active {
        theme::text()
    } else {
        theme::lerp_color(theme::text_dim(), theme::text(), h)
    };
    let press = if resp.is_pointer_button_down_on() {
        0.9
    } else {
        1.0
    };
    icon_at(ui, rect.center(), glyph, size * press, color);
    resp
}

pub fn pill(ui: &mut Ui, label: &str, glyph: Option<char>, primary: bool) -> Response {
    let text = ui.painter().layout_no_wrap(
        label.to_owned(),
        theme::semibold(14.0),
        Color32::PLACEHOLDER,
    );
    let icon_w = if glyph.is_some() { 24.0 } else { 0.0 };
    let (rect, resp) =
        ui.allocate_exact_size(vec2(text.size().x + icon_w + 36.0, 38.0), Sense::click());
    let resp = named(resp, label).on_hover_cursor(egui::CursorIcon::PointingHand);
    let h = theme::anim_bool(ui.ctx(), resp.id.with("h"), resp.hovered(), 0.15);
    let (fill, fg) = if primary {
        if theme::light() {
            (
                theme::lerp_color(theme::text(), Color32::BLACK, h),
                Color32::WHITE,
            )
        } else {
            (
                theme::lerp_color(Color32::from_gray(240), Color32::WHITE, h),
                Color32::from_gray(12),
            )
        }
    } else {
        (theme::glass(0.10 + 0.08 * h), theme::text())
    };
    let r = rect.shrink(if resp.is_pointer_button_down_on() {
        1.0
    } else {
        0.0
    });
    ui.painter().rect_filled(r, 19.0, fill);
    let mut x = r.left() + 18.0;
    if let Some(g) = glyph {
        icon_at(ui, pos2(x + 8.0, r.center().y), g, 17.0, fg);
        x += icon_w;
    }
    ui.painter()
        .galley(pos2(x, r.center().y - text.size().y / 2.0), text, fg);
    resp
}

pub fn chip(ui: &mut Ui, label: &str, selected: bool) -> Response {
    let text = ui.painter().layout_no_wrap(
        label.to_owned(),
        theme::semibold(13.5),
        Color32::PLACEHOLDER,
    );
    let (rect, resp) = ui.allocate_exact_size(vec2(text.size().x + 28.0, 34.0), Sense::click());
    let resp = named(resp, label).on_hover_cursor(egui::CursorIcon::PointingHand);
    let h = theme::anim_bool(ui.ctx(), resp.id.with("h"), resp.hovered(), 0.15);
    let s = theme::anim_bool(ui.ctx(), resp.id.with("s"), selected, 0.2);
    use crate::preset::ChipStyle;
    let style = crate::preset::active().app.chip;
    let radius = (crate::preset::active().chrome.radius * 0.55).clamp(4.0, 17.0);
    let (on_fill, on_fg) = match style {
        ChipStyle::Accent => {
            let a = ui
                .ctx()
                .data(|d| d.get_temp::<Color32>(egui::Id::unique("accent")))
                .unwrap_or(theme::RED);
            (
                a,
                if a.r() as u32 + a.g() as u32 + a.b() as u32 > 480 {
                    Color32::from_gray(15)
                } else {
                    Color32::WHITE
                },
            )
        }
        _ => (theme::text(), theme::on_text()),
    };
    let off_fill = if style == ChipStyle::Outline {
        theme::glass(0.04 * h)
    } else {
        theme::glass(0.09 + 0.06 * h)
    };
    let fill = theme::lerp_color(off_fill, on_fill, s);
    ui.painter().rect_filled(rect, radius, fill);
    if style == ChipStyle::Outline {
        ui.painter().rect_stroke(
            rect,
            radius,
            egui::Stroke::new(1.0, theme::glass(0.3 * (1.0 - s))),
            egui::StrokeKind::Inside,
        );
    }
    let fg = theme::lerp_color(theme::text(), on_fg, s);
    ui.painter()
        .galley(rect.center() - text.size() / 2.0, text, fg);
    resp
}

fn fetch_px(px: u32) -> u32 {
    const STEPS: [u32; 9] = [60, 120, 180, 240, 360, 544, 720, 960, 1200];
    STEPS.into_iter().find(|&s| s >= px).unwrap_or(1200)
}

fn steady_url(ctx: &egui::Context, base: &str, px: u32) -> String {
    let want = sized(base, px);
    let id = egui::Id::unique(("cover-shown", base));
    let ready = matches!(
        egui::Image::new(want.as_str()).load_for_size(ctx, Vec2::splat(px as f32)),
        Ok(egui::load::TexturePoll::Ready { .. })
    );
    if ready {
        ctx.data_mut(|d| d.insert_temp(id, px));
        return want;
    }
    match ctx.data(|d| d.get_temp::<u32>(id)) {
        Some(shown) if shown != px => sized(base, shown),
        _ => want,
    }
}

pub fn paint_cover(ui: &Ui, rect: Rect, thumbs: &[Thumb], radius: f32, zoom: f32) {
    let px = (rect.width() * ui.ctx().pixels_per_point()) as u32;
    paint_cover_px(ui, rect, thumbs, radius, zoom, px);
}

pub fn paint_cover_xfade(
    ui: &Ui,
    site: egui::Id,
    rect: Rect,
    thumbs: &[Thumb],
    radius: f32,
    zoom: f32,
) {
    let px = (rect.width() * ui.ctx().pixels_per_point()) as u32;
    paint_cover_xfade_px(ui, site, rect, thumbs, radius, zoom, px);
}

pub fn paint_cover_xfade_px(
    ui: &Ui,
    site: egui::Id,
    rect: Rect,
    thumbs: &[Thumb],
    radius: f32,
    zoom: f32,
    px: u32,
) {
    if !ui.is_rect_visible(rect) {
        return;
    }
    let px = fetch_px(px);
    ui.painter().rect_filled(rect, radius, theme::glass(0.07));
    let Some(t) = pick_thumb(thumbs, px.min(544)) else {
        icon_at(
            ui,
            rect.center(),
            icon::MUSIC,
            rect.width() * 0.3,
            theme::text_faint(),
        );
        return;
    };
    let mut uv = t.square_uv();
    if zoom > 1.0 {
        let c = uv.center();
        let half = uv.size() / (2.0 * zoom);
        uv = Rect::from_center_size(c, half * 2.0);
    }
    let url = steady_url(ui.ctx(), &t.url, px);
    cover_xfade(ui, site, rect, radius, &url, uv, Color32::WHITE);
}

pub fn paint_cover_px(ui: &Ui, rect: Rect, thumbs: &[Thumb], radius: f32, zoom: f32, px: u32) {
    if !ui.is_rect_visible(rect) {
        return;
    }
    let px = fetch_px(px);
    ui.painter().rect_filled(rect, radius, theme::glass(0.07));
    let Some(t) = pick_thumb(thumbs, px.min(544)) else {
        icon_at(
            ui,
            rect.center(),
            icon::MUSIC,
            rect.width() * 0.3,
            theme::text_faint(),
        );
        return;
    };
    let mut uv = t.square_uv();
    if zoom > 1.0 {
        let c = uv.center();
        let half = uv.size() / (2.0 * zoom);
        uv = Rect::from_center_size(c, half * 2.0);
    }
    let url = steady_url(ui.ctx(), &t.url, px);
    paint_remote(ui, &url, rect, radius, uv, Color32::WHITE);
}

pub fn paint_cover_fill(ui: &Ui, rect: Rect, thumbs: &[Thumb], tint: Color32) {
    let ppp = ui.ctx().pixels_per_point();
    let px = fetch_px((rect.width().max(rect.height()) * ppp) as u32).clamp(200, 1200);
    let Some(t) = pick_thumb(thumbs, px) else {
        return;
    };
    let uv = t.square_uv();
    let aspect = rect.width() / rect.height().max(1.0);
    let size = if aspect >= 1.0 {
        vec2(uv.width(), uv.height() / aspect)
    } else {
        vec2(uv.width() * aspect, uv.height())
    };
    let url = steady_url(ui.ctx(), &t.url, px);
    paint_remote(
        ui,
        &url,
        rect,
        0.0,
        Rect::from_center_size(uv.center(), size),
        tint,
    );
}

pub fn preload_cover(ctx: &egui::Context, thumbs: &[Thumb], px: u32) {
    let px = fetch_px(px);
    if let Some(t) = pick_thumb(thumbs, px.min(544)) {
        let _ = egui::Image::new(sized(&t.url, px)).load_for_size(ctx, Vec2::splat(px as f32));
    }
}

#[allow(clippy::too_many_arguments)]
pub fn paint_disc(
    ui: &Ui,
    site: egui::Id,
    center: Pos2,
    r: f32,
    thumbs: &[Thumb],
    angle: f32,
    tint: Color32,
    px: u32,
) {
    ui.painter().circle_filled(center, r, theme::glass(0.07));
    let px = fetch_px(px);
    let Some(t) = pick_thumb(thumbs, px.min(544)) else {
        return;
    };
    let url = steady_url(ui.ctx(), &t.url, px);
    let ready = matches!(
        egui::Image::new(&url).load_for_size(ui.ctx(), Vec2::splat(r * 2.0)),
        Ok(egui::load::TexturePoll::Ready { .. })
    );
    let uv = t.square_uv();
    dissolve(ui, site, &url, uv, ready, &mut |u, uv, a| {
        disc_at(ui, center, r, u, uv, angle, tint.gamma_multiply(a));
    });
}

fn disc_at(ui: &Ui, center: Pos2, r: f32, url: &str, uv: Rect, angle: f32, tint: Color32) -> bool {
    let Ok(egui::load::TexturePoll::Ready { texture }) =
        egui::Image::new(url).load_for_size(ui.ctx(), Vec2::splat(r * 2.0))
    else {
        return false;
    };
    let (uc, uh) = (uv.center(), uv.width() / 2.0);
    let mut mesh = egui::Mesh::with_texture(texture.id);
    mesh.colored_vertex(center, tint);
    mesh.vertices[0].uv = uc;
    let n = 96;
    for i in 0..=n {
        let a = i as f32 / n as f32 * std::f32::consts::TAU;
        let (s, c) = a.sin_cos();
        let (sr, cr) = (a - angle).sin_cos();
        mesh.vertices.push(egui::epaint::Vertex {
            pos: center + vec2(c, s) * r,
            uv: uc + vec2(cr * uh, sr * uv.height() / 2.0),
            color: tint,
        });
        if i > 0 {
            mesh.add_triangle(0, i, i + 1);
        }
    }
    ui.painter().add(egui::Shape::mesh(mesh));
    true
}

const COVER_XFADE: f64 = 0.45;

#[derive(Clone)]
struct Shown {
    url: String,
    uv: Rect,
    to: Option<String>,
    swap_at: f64,
    fade_from: Option<f64>,
}

fn dissolve(
    ui: &Ui,
    site: egui::Id,
    url: &str,
    uv: Rect,
    ready: bool,
    paint: &mut dyn FnMut(&str, Rect, f32),
) {
    let ctx = ui.ctx();
    let now = ctx.input(|i| i.time);
    let key = site.with("cover-shown");
    let Some(mut s) = ctx.data(|d| d.get_temp::<Shown>(key)) else {
        paint(url, uv, 1.0);
        ctx.data_mut(|d| {
            d.insert_temp(
                key,
                Shown {
                    url: url.to_owned(),
                    uv,
                    to: None,
                    swap_at: now,
                    fade_from: None,
                },
            )
        });
        return;
    };
    if s.url == url {
        paint(url, uv, 1.0);
        if s.to.is_some() {
            ctx.data_mut(|d| {
                d.insert_temp(
                    key,
                    Shown {
                        url: url.to_owned(),
                        uv,
                        to: None,
                        swap_at: now,
                        fade_from: None,
                    },
                )
            });
        }
        return;
    }
    if s.to.as_deref() != Some(url) {
        s.to = Some(url.to_owned());
        s.swap_at = now;
        s.fade_from = None;
    }
    if !ready {
        if now - s.swap_at < 3.0 {
            paint(&s.url, s.uv, 1.0);
            ctx.data_mut(|d| d.insert_temp(key, s));
            ctx.request_repaint();
            return;
        }
        paint(url, uv, 1.0);
        ctx.data_mut(|d| {
            d.insert_temp(
                key,
                Shown {
                    url: url.to_owned(),
                    uv,
                    to: None,
                    swap_at: now,
                    fade_from: None,
                },
            )
        });
        return;
    }
    let from = *s.fade_from.get_or_insert(now);
    let p = (((now - from) / COVER_XFADE) as f32).clamp(0.0, 1.0);
    let e = theme::ease_in_out(p);
    paint(&s.url, s.uv, 1.0 - e);
    paint(url, uv, e);
    if p >= 1.0 {
        s = Shown {
            url: url.to_owned(),
            uv,
            to: None,
            swap_at: now,
            fade_from: None,
        };
    } else {
        ctx.request_repaint();
    }
    ctx.data_mut(|d| d.insert_temp(key, s));
}

fn cover_xfade(
    ui: &Ui,
    site: egui::Id,
    rect: Rect,
    radius: f32,
    url: &str,
    uv: Rect,
    tint: Color32,
) {
    let ready = matches!(
        egui::Image::new(url).load_for_size(ui.ctx(), rect.size()),
        Ok(egui::load::TexturePoll::Ready { .. })
    );
    dissolve(ui, site, url, uv, ready, &mut |u, uv, a| {
        paint_remote(ui, u, rect, radius, uv, tint.gamma_multiply(a))
    });
}

pub fn card(ui: &mut Ui, c: &Card, width: f32, liked: bool, acts: &mut Vec<Action>) {
    let aspect = if matches!(&c.target, Target::Song(t) if t.music_video || t.youtube_video) {
        16.0 / 9.0
    } else {
        1.0
    };
    card_with_aspect(ui, c, width, aspect, liked, acts);
}

pub fn wide_card(ui: &mut Ui, c: &Card, width: f32, liked: bool, acts: &mut Vec<Action>) {
    let aspect = if matches!(&c.target, Target::Song(t) if t.music_video || t.youtube_video) {
        16.0 / 9.0
    } else {
        1.5
    };
    card_with_aspect(ui, c, width, aspect, liked, acts);
}

fn card_with_aspect(
    ui: &mut Ui,
    c: &Card,
    width: f32,
    aspect: f32,
    liked: bool,
    acts: &mut Vec<Action>,
) {
    let image_height = width / aspect;
    let height = image_height + 58.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let resp = named(resp, &c.title).on_hover_cursor(egui::CursorIcon::PointingHand);
    let h = theme::anim_bool(ui.ctx(), resp.id.with("h"), resp.contains_pointer(), 0.22);
    let img = Rect::from_min_size(rect.min, vec2(width, image_height));
    let radius = if c.round {
        width / 2.0
    } else {
        theme::card_radius().min(width / 2.0)
    };
    paint_cover(
        ui,
        img,
        &c.thumbs,
        radius,
        1.0 + 0.06 * h * theme::hover_k(),
    );
    if h > 0.0 && !c.round {
        ui.painter()
            .rect_filled(img, radius, theme::shade(0.28 * h));
    }
    let active = active_state(ui, &c.target);
    let h = if active.is_some() { 1.0 } else { h };
    let mut play_hit = false;
    if h > 0.01 {
        let center = img.right_bottom() + vec2(-30.0, -30.0 + 8.0 * (1.0 - h));
        let prect = Rect::from_center_size(center, Vec2::splat(44.0));
        let p = ui.interact(prect, resp.id.with("play"), Sense::click());
        let playing = active == Some(true);
        let p = named(
            p,
            &format!("{} {}", if playing { "Pause" } else { "Play" }, c.title),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand);
        let ph = theme::anim_bool(ui.ctx(), p.id.with("h"), p.hovered(), 0.12);
        ui.painter()
            .circle_filled(center, 22.0 + 2.0 * ph, theme::shade(0.62 * h));
        play_pause_glyph(
            ui,
            center,
            10.0,
            theme::with_alpha(Color32::WHITE, h),
            playing,
        );
        play_hit = p.clicked();
    }
    let tcolor = theme::text();
    let title = galley_wrapped(ui, &c.title, theme::semibold(14.5), tcolor, width, 2);
    let title_h = title.size().y;
    ui.painter()
        .galley(pos2(rect.left(), img.bottom() + 10.0), title, tcolor);
    let sub_y = img.bottom() + 14.0 + title_h;
    linked_text(
        ui,
        pos2(rect.left(), sub_y),
        &c.subtitle,
        &c.links,
        theme::regular(13.0),
        theme::text_dim(),
        width - 36.0,
        acts,
    );
    let more_rect =
        Rect::from_center_size(pos2(rect.right() - 16.0, sub_y + 8.0), Vec2::splat(30.0));
    let more = more_button(ui, more_rect, resp.id.with("more"), "Options");
    egui::Popup::menu(&more).show(|ui| card_menu_contents(ui, c, liked, acts));
    egui::Popup::context_menu(&resp).show(|ui| card_menu_contents(ui, c, liked, acts));

    if play_hit {
        match &c.target {
            _ if active.is_some() => acts.push(Action::TogglePlay),
            Target::Song(t) => acts.push(Action::Radio(t.clone())),
            t => acts.push(Action::PlayCollection(t.clone(), false)),
        }
    } else if resp.clicked() && !more.clicked() {
        acts.push(Action::Open(c.target.clone()));
    }
}

fn card_menu_contents(ui: &mut Ui, c: &Card, liked: bool, acts: &mut Vec<Action>) {
    match &c.target {
        Target::Song(t) => song_menu(ui, t, liked, None, None, acts),
        t => {
            ui.set_width(226.0);
            ui.add_space(3.0);
            if menu_action(ui, Some(icon::PLAY), "Play") {
                acts.push(Action::PlayCollection(t.clone(), false));
            }
            if menu_action(ui, Some(icon::SHUFFLE), "Shuffle play") {
                acts.push(Action::PlayCollection(t.clone(), true));
            }
            if menu_action(ui, None, "Open") {
                acts.push(Action::Open(t.clone()));
            }
            ui.separator();
            if menu_action(ui, None, "Copy link") {
                acts.push(Action::Share(t.clone()));
            }
            ui.add_space(3.0);
        }
    }
}

fn more_button(ui: &mut Ui, rect: Rect, id: egui::Id, label: &str) -> Response {
    let response = named(ui.interact(rect, id, Sense::click()), label)
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if response.hovered()
        || egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&response))
    {
        ui.painter().rect_filled(rect, 7.0, theme::glass(0.16));
    }
    let color = if response.hovered() {
        theme::text()
    } else {
        theme::text_dim()
    };
    icon_at(ui, rect.center(), icon::ELLIPSIS_VERTICAL, 18.0, color);
    response
}

fn menu_row(ui: &mut Ui, label: &str, draw: impl FnOnce(&Ui, Pos2, Color32)) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::click());
    let response = named(response, label).on_hover_cursor(egui::CursorIcon::PointingHand);
    if response.hovered() {
        ui.painter().rect_filled(rect, 7.0, theme::glass(0.12));
    }
    let color = if response.hovered() {
        theme::text()
    } else {
        theme::text_dim()
    };
    draw(ui, pos2(rect.right() - 19.0, rect.center().y), color);
    ui.painter().text(
        pos2(rect.left() + 12.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        theme::regular(14.0),
        theme::text(),
    );
    if response.clicked() {
        ui.close();
    }
    response.clicked()
}

pub fn menu_action(ui: &mut Ui, glyph: Option<char>, label: &str) -> bool {
    menu_row(ui, label, |ui, at, color| match glyph {
        Some(glyph) => icon_at(ui, at, glyph, 16.0, color),
        None => {
            ui.painter()
                .text(at, Align2::CENTER_CENTER, "↗", theme::semibold(17.0), color);
        }
    })
}

pub fn menu_choice(ui: &mut Ui, picked: bool, label: &str) -> bool {
    menu_row(ui, label, |ui, at, color| {
        if picked {
            icon_at(ui, at, icon::CHECK, 16.0, color);
        }
    })
}

pub fn menu_glyph_action(ui: &mut Ui, glyph: super::glyphs::Glyph, label: &str) -> bool {
    menu_row(ui, label, |ui, at, color| {
        super::glyphs::draw(ui, at, 16.0, glyph, color)
    })
}

fn menu_action_star(ui: &mut Ui, liked: bool, label: &str) -> bool {
    menu_glyph_action(
        ui,
        if liked {
            super::glyphs::STAR_FILLED
        } else {
            super::glyphs::STAR
        },
        label,
    )
}

pub fn song_menu(
    ui: &mut Ui,
    t: &Track,
    liked: bool,
    remove: Option<usize>,
    local_playlist_id: Option<&str>,
    acts: &mut Vec<Action>,
) {
    ui.set_width(226.0);
    ui.add_space(3.0);
    song_actions(ui, t, liked, remove, acts);
    if let (Some(playlist_id), Some(index)) = (local_playlist_id, remove)
        && menu_action(ui, None, "Edit song")
    {
        acts.push(Action::EditLocalTrack {
            playlist_id: playlist_id.to_owned(),
            index,
            track: t.clone(),
        });
    }
    ui.separator();
    if menu_action(ui, Some(icon::LIST_PLUS), "Play next") {
        acts.push(Action::PlayNext(t.clone()));
    }
    if menu_action(ui, Some(icon::LIST_MUSIC), "Add to queue") {
        acts.push(Action::Enqueue(t.clone()));
    }
    if menu_action(ui, Some(icon::LIST_MUSIC), "View queue") {
        acts.push(Action::ViewQueue);
    }
    if t.youtube_video {
        if menu_action(ui, Some(icon::PLAY), "Watch on YouTube") {
            watch_on_youtube(ui, t);
        }
    } else if menu_action(ui, Some(icon::RADIO), "Start radio") {
        acts.push(Action::Radio(t.clone()));
    }
    ui.add_space(3.0);
}

pub(super) fn watch_on_youtube(ui: &Ui, track: &Track) {
    let mut url = url::Url::parse("https://www.youtube.com/watch").expect("valid YouTube URL");
    url.query_pairs_mut().append_pair("v", &track.id);
    ui.ctx().open_url(egui::OpenUrl::new_tab(url));
}

pub fn song_actions(
    ui: &mut Ui,
    t: &Track,
    liked: bool,
    remove: Option<usize>,
    acts: &mut Vec<Action>,
) {
    if menu_action_star(ui, liked, if liked { "Remove like" } else { "Like song" }) {
        acts.push(Action::Like(t.clone(), !liked));
    }
    if menu_action(ui, Some(icon::THUMBS_DOWN), "Dislike") {
        acts.push(Action::Dislike(t.clone()));
    }
    ui.separator();
    if menu_action(ui, Some(icon::LIST_PLUS), "Add to playlist") {
        acts.push(Action::AddToPlaylist(vec![t.clone()]));
    }
    if let Some(i) = remove
        && menu_action(ui, Some(icon::LIST_MINUS), "Remove from playlist")
    {
        acts.push(Action::RemoveFromPlaylist(vec![i]));
    }
    match crate::downloads::path(&t.id) {
        Some(path) => {
            if menu_action(ui, Some(icon::FOLDER_OPEN), "Show in folder") {
                crate::downloads::show_file(&path);
            }
        }
        None => {
            if menu_action(ui, Some(icon::DOWNLOAD), "Download") {
                acts.push(Action::Download(t.clone()));
            }
        }
    }
}

pub fn soft_shadow(ui: &Ui, rect: Rect, radius: f32, blur: f32, alpha: f32) {
    let s = egui::epaint::Shadow {
        offset: [0, (blur * 0.35) as i8],
        blur: blur as u8,
        spread: 0,
        color: theme::shade(alpha),
    };
    ui.painter()
        .add(s.as_shape(rect, CornerRadius::same(radius as u8)));
}

#[derive(Clone, Default)]
pub struct NowPlaying {
    pub song: Option<String>,
    pub source: Option<Target>,
    pub playing: bool,
}

impl NowPlaying {
    pub fn id() -> egui::Id {
        egui::Id::unique("now-playing")
    }
}

pub fn active_state(ui: &Ui, target: &Target) -> Option<bool> {
    let np = ui
        .ctx()
        .data(|d| d.get_temp::<NowPlaying>(NowPlaying::id()))?;
    let hit = match target {
        Target::Song(t) => np.song.as_deref() == Some(t.id.as_str()),
        t => np.source.as_ref() == Some(t),
    };
    hit.then_some(np.playing)
}

pub fn play_pause_glyph(ui: &Ui, center: Pos2, r: f32, color: Color32, playing: bool) {
    if playing {
        for dx in [-0.45, 0.45] {
            let bar = Rect::from_center_size(center + vec2(dx * r, 0.0), vec2(r * 0.42, r * 1.7));
            ui.painter().rect_filled(bar, r * 0.1, color);
        }
    } else {
        play_triangle(ui, center, r, color);
    }
}

pub fn play_triangle(ui: &Ui, center: Pos2, r: f32, color: Color32) {
    let pts = vec![
        center + vec2(-r * 0.6, -r),
        center + vec2(r * 1.0, 0.0),
        center + vec2(-r * 0.6, r),
    ];
    ui.painter()
        .add(egui::Shape::convex_polygon(pts, color, egui::Stroke::NONE));
}

pub fn equalizer(ui: &Ui, rect: Rect, time: f64, playing: bool, color: Color32) {
    let ctx = ui.ctx();
    let on = theme::anim_bool(ctx, ui.scope_id().with("eq"), playing, 0.35);
    if on > 0.0 {
        let frame = ctx.cumulative_frame_nr();
        ctx.data_mut(|d| d.insert_temp(equalizer_id(), frame));
    }
    let px = ctx.pixels_per_point();
    let snap = |v: f32| (v * px).round() / px;
    let bar_w = snap((rect.width() * 0.22).max(2.0));
    let gap = snap(bar_w * 0.75);
    let total = bar_w * 3.0 + gap * 2.0;
    let left = snap(rect.center().x - total / 2.0);
    let t = time as f32;
    const WAVES: [(f32, f32, f32); 3] = [(4.1, 2.3, 0.0), (3.3, 5.2, 1.9), (4.7, 2.9, 3.7)];
    for (i, (a, b, off)) in WAVES.into_iter().enumerate() {
        let wave = 0.5 + 0.3 * (t * a + off).sin() + 0.2 * (t * b + off * 1.7).sin();
        let rest = [0.35, 0.6, 0.45][i];
        let amp = rest + (0.3 + 0.7 * wave.clamp(0.0, 1.0) - rest) * on;
        let h = (rect.height() * amp).max(bar_w);
        let x = left + i as f32 * (bar_w + gap);
        let bar = Rect::from_min_max(
            pos2(x, snap(rect.bottom()) - h),
            pos2(x + bar_w, snap(rect.bottom())),
        );
        ui.painter().add(
            egui::epaint::RectShape::filled(bar, bar_w / 2.0, color).with_round_to_pixels(false),
        );
    }
}

pub fn equalizer_id() -> egui::Id {
    egui::Id::unique("equalizer_frame")
}

pub fn equalizer_shown(ctx: &egui::Context) -> bool {
    let now = ctx.cumulative_frame_nr();
    ctx.data(|d| d.get_temp::<u64>(equalizer_id()))
        .is_some_and(|f| f + 1 >= now)
}

pub struct RowOpts {
    pub number: Option<usize>,
    pub show_album: bool,
    pub current: bool,
    pub playing: bool,
    pub accent: Color32,
    pub time: f64,
    pub liked: bool,
    pub added_by: Option<String>,
    pub pick: bool,
    pub selected: Option<bool>,
    pub remove: Option<usize>,
    pub local_playlist_id: Option<String>,
}

const ROW_H: f32 = 56.0;

pub fn visible_rows(ui: &mut Ui, n: usize, mut row: impl FnMut(&mut Ui, usize)) {
    let h = ROW_H + ui.spacing().item_spacing.y;
    let top = ui.cursor().top();
    let clip = ui.clip_rect();
    let first = (((clip.top() - top) / h).floor().max(0.0) as usize).min(n);
    let last = ((((clip.bottom() - top) / h).ceil().max(0.0)) as usize + 1).clamp(first, n);
    ui.add_space(first as f32 * h);
    for i in first..last {
        ui.push_id(i, |ui| row(ui, i));
    }
    ui.add_space((n - last) as f32 * h);
}

pub fn track_row(ui: &mut Ui, t: &Track, o: &RowOpts, acts: &mut Vec<Action>) -> Response {
    let (rect, base) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return base;
    }
    let hit_left = if o.pick && o.number.is_none() {
        rect.left() + 54.0
    } else {
        rect.left()
    };
    let hit_rect = Rect::from_min_max(
        pos2(hit_left, rect.top()),
        pos2(rect.right() - 42.0, rect.bottom()),
    );
    let resp = named(
        ui.interact(hit_rect, base.id.with("play"), Sense::click()),
        &t.title,
    )
    .on_hover_cursor(egui::CursorIcon::PointingHand);
    let h = theme::anim_bool(ui.ctx(), base.id.with("h"), base.contains_pointer(), 0.15);
    if h > 0.0 || o.current {
        let a = if o.current { 0.07 + 0.05 * h } else { 0.07 * h };
        ui.painter().rect_filled(rect, 8.0, theme::glass(a));
    }
    let h = if o.selected.is_some() { 0.0 } else { h };
    if o.selected == Some(true) {
        ui.painter()
            .rect_filled(rect, 8.0, theme::with_alpha(o.accent, 0.14));
    }
    if o.pick {
        let p = theme::anim_bool(ui.ctx(), base.id.with("p"), resp.hovered(), 0.12);
        if p > 0.0 {
            ui.painter().rect_stroke(
                rect,
                8.0,
                egui::Stroke::new(1.5, theme::with_alpha(o.accent, p)),
                egui::StrokeKind::Inside,
            );
        }
    }
    let mut x = rect.left() + 10.0;
    let cy = rect.center().y;
    if let Some(on) = o.selected {
        checkbox(ui, pos2(x + 9.0, cy), on);
        x += 30.0;
    }
    if let Some(n) = o.number {
        let slot = Rect::from_center_size(pos2(x + 12.0, cy), vec2(24.0, 24.0));
        if o.current {
            equalizer(ui, slot.shrink(4.0), o.time, o.playing, o.accent);
        } else if h > 0.5 {
            play_triangle(ui, slot.center(), 6.0, theme::text());
        } else {
            ui.painter().text(
                slot.center(),
                Align2::CENTER_CENTER,
                n.to_string(),
                theme::regular(14.0),
                theme::text_dim(),
            );
        }
        x += 36.0;
    } else {
        let img = Rect::from_min_size(pos2(x, cy - 20.0), Vec2::splat(40.0));
        let tr = theme::thumb_radius();
        paint_cover(ui, img, &t.thumbs, tr, 1.0);
        if o.pick {
            let play = named(
                ui.interact(img, base.id.with("cover"), Sense::click()),
                "Play",
            )
            .on_hover_text("Play")
            .on_hover_cursor(egui::CursorIcon::PointingHand);
            if play.clicked() {
                acts.push(Action::Play(vec![t.clone()], 0));
            }
        }
        if o.current {
            ui.painter().rect_filled(img, tr, theme::shade(0.45));
            equalizer(ui, img.shrink(10.0), o.time, o.playing, Color32::WHITE);
        } else if h > 0.0 {
            ui.painter().rect_filled(img, tr, theme::shade(0.5 * h));
            play_triangle(ui, img.center(), 7.0, theme::with_alpha(Color32::WHITE, h));
        }
        x += 54.0;
    }
    let right = rect.right() - 51.0;
    let dur_w = 52.0;
    let avail = right - dur_w - x;
    let wide = avail > 520.0;
    let album_row = o.number.is_some();
    let (title_w, plays_x, album_x) = match (wide, o.show_album, t.plays) {
        (true, true, Some(_)) => (avail * 0.45, Some(x + avail * 0.82), Some(x + avail * 0.5)),
        (true, true, None) => (avail * 0.55, None, Some(x + avail * 0.6)),
        (true, false, Some(_)) => (avail * 0.78, Some(x + avail * 0.82), None),
        _ => (avail, None, None),
    };
    let plays = t
        .plays
        .map(|n| format!("{} plays", crate::backend::compact(n)));
    let title_col = if o.current { o.accent } else { theme::text() };
    let sub = match (album_row, &plays, plays_x) {
        (true, Some(p), None) => Some(p.clone()),
        (true, _, _) => None,
        (false, Some(p), None) => Some(format!("{} \u{2022} {p}", t.artist_line())),
        (false, _, _) => Some(t.artist_line()),
    };
    let sub = match (sub, &o.added_by) {
        (Some(s), Some(by)) if !s.is_empty() => Some(format!("{s} \u{2022} Added by {by}")),
        (_, Some(by)) => Some(format!("Added by {by}")),
        (sub, _) => sub,
    };
    let title_y = if sub.is_some() { cy - 18.0 } else { cy - 9.0 };
    text_at(
        ui,
        pos2(x, title_y),
        &t.title,
        theme::semibold(14.5),
        title_col,
        title_w,
    );
    if let Some(sub) = &sub {
        linked_text(
            ui,
            pos2(x, cy + 2.0),
            sub,
            &t.artists,
            theme::regular(13.0),
            theme::text_dim(),
            title_w,
            acts,
        );
    }
    if let (Some(px), Some(p)) = (plays_x, &plays) {
        ui.painter().text(
            pos2(px, cy),
            Align2::LEFT_CENTER,
            p,
            theme::regular(13.5),
            theme::text_dim(),
        );
    }
    if let (Some(ax), Some(album)) = (album_x, &t.album) {
        let w = plays_x.unwrap_or(right - dur_w) - ax - 10.0;
        let g = galley(ui, &album.name, theme::regular(13.5), theme::text_dim(), w);
        let ar = Rect::from_min_size(pos2(ax, cy - 9.0), g.size());
        ui.painter().galley(ar.min, g, theme::text_dim());
        if let Some(id) = &album.id {
            let r = named(
                ui.interact(ar, resp.id.with("album"), Sense::click()),
                &album.name,
            );
            let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
            if r.hovered() {
                ui.painter().hline(
                    ar.x_range(),
                    ar.bottom() - 1.0,
                    egui::Stroke::new(1.0, theme::text_dim()),
                );
            }
            if r.clicked() {
                acts.push(Action::Open(Target::Album(id.clone())));
            }
        }
    }
    if let Some(d) = t.duration {
        ui.painter().text(
            pos2(right, cy),
            Align2::RIGHT_CENTER,
            super::fmt_time(d),
            theme::regular(13.0),
            theme::text_dim(),
        );
    }
    let more_rect = Rect::from_center_size(pos2(rect.right() - 20.0, cy), Vec2::splat(30.0));
    let more = more_button(ui, more_rect, base.id.with("more"), "Song options");
    egui::Popup::menu(&more).show(|ui| {
        song_menu(ui, t, o.liked, o.remove, o.local_playlist_id.as_deref(), acts)
    });
    egui::Popup::context_menu(&resp).show(|ui| {
        song_menu(ui, t, o.liked, o.remove, o.local_playlist_id.as_deref(), acts)
    });
    resp
}

fn checkbox(ui: &Ui, c: Pos2, on: bool) {
    let r = Rect::from_center_size(c, Vec2::splat(18.0));
    if on {
        ui.painter().rect_filled(r, 5.0, theme::text());
        icon_at(ui, c, icon::CHECK, 13.0, theme::on_text());
    } else {
        ui.painter().rect_stroke(
            r,
            5.0,
            egui::Stroke::new(1.5, theme::text_dim()),
            egui::StrokeKind::Inside,
        );
    }
}

pub fn shelf_header(
    ui: &mut Ui,
    title: &str,
    strap: Option<&str>,
    strap_thumb: Option<&str>,
    arrows: bool,
) -> (bool, bool) {
    let mut res = (false, false);
    ui.add_space(34.0);
    ui.horizontal(|ui| {
        if let Some(url) = strap_thumb {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::hover());
            ui.painter()
                .circle_filled(r.center(), 20.0, theme::glass(0.1));
            paint_remote(
                ui,
                url,
                r,
                20.0,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
            ui.add_space(4.0);
        }
        ui.vertical(|ui| {
            if let Some(s) = strap {
                ui.label(
                    egui::RichText::new(s.to_uppercase())
                        .font(theme::semibold(11.5))
                        .color(theme::text_dim()),
                );
            }
            ui.label(
                egui::RichText::new(title)
                    .font(theme::bold(21.0))
                    .color(theme::text()),
            );
        });
        if arrows {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                res.1 = icon_button(
                    ui,
                    icon::CHEVRON_RIGHT,
                    18.0,
                    &format!("Scroll {title} right"),
                    false,
                )
                .clicked();
                res.0 = icon_button(
                    ui,
                    icon::CHEVRON_LEFT,
                    18.0,
                    &format!("Scroll {title} left"),
                    false,
                )
                .clicked();
            });
        }
    });
    ui.add_space(14.0);
    res
}

fn shelf_page_starts(count: usize, visible: usize) -> Vec<usize> {
    let visible = visible.max(1);
    let last = count.saturating_sub(visible);
    let mut starts = vec![0];
    let mut next = visible;
    while next < last {
        starts.push(next);
        next += visible;
    }
    if last > *starts.last().unwrap() {
        starts.push(last);
    }
    starts
}

fn shelf_page_target(starts: &[usize], step: f32, from: f32, nudge: i32) -> f32 {
    let next = if nudge > 0 {
        starts
            .iter()
            .copied()
            .find(|&start| start as f32 * step > from + 0.5)
            .unwrap_or(*starts.last().unwrap())
    } else {
        starts
            .iter()
            .copied()
            .rev()
            .find(|&start| (start as f32 * step) < from - 0.5)
            .unwrap_or(starts[0])
    };
    next as f32 * step
}

pub fn h_scroll<R>(
    ui: &mut Ui,
    id: &str,
    nudge: i32,
    count: usize,
    item_width: f32,
    gap: f32,
    add: impl FnOnce(&mut Ui) -> R,
) -> (R, bool) {
    horizontal_shelf(ui, id, nudge, count, item_width, gap, None, add)
}

pub fn h_scroll_repeating<R>(
    ui: &mut Ui,
    id: &str,
    nudge: i32,
    count: usize,
    item_width: f32,
    gap: f32,
    add: impl FnOnce(&mut Ui) -> R,
) -> (R, bool) {
    horizontal_shelf(
        ui,
        id,
        nudge,
        count.saturating_mul(5),
        item_width,
        gap,
        Some(count),
        add,
    )
}

fn repeat_offset(offset: f32, cycle: f32) -> f32 {
    if cycle > 0.0 && (offset < cycle || offset >= 3.0 * cycle) {
        2.0 * cycle + offset.rem_euclid(cycle)
    } else {
        offset
    }
}

#[allow(clippy::too_many_arguments)]
fn horizontal_shelf<R>(
    ui: &mut Ui,
    id: &str,
    nudge: i32,
    count: usize,
    item_width: f32,
    gap: f32,
    cycle_count: Option<usize>,
    add: impl FnOnce(&mut Ui) -> R,
) -> (R, bool) {
    let sid = egui::Id::unique((
        if cycle_count.is_some() {
            "hscroll-loop"
        } else {
            "hscroll"
        },
        id,
    ));
    let anim_id = sid.with("anim");
    let state_id = ui.make_persistent_id(egui::IdSalt::new(sid));
    let mut current =
        egui::scroll_area::State::load(ui.ctx(), state_id).map_or(0.0, |s| s.clamped_offset().x);
    let target_id = sid.with("target");
    let viewport_id = sid.with("viewport");
    let viewport = ui
        .ctx()
        .data(|d| d.get_temp::<f32>(viewport_id))
        .unwrap_or_else(|| ui.available_width());
    let step = item_width + gap;
    let visible = ((viewport + gap) / step).floor().max(1.0) as usize;
    let starts = shelf_page_starts(count, visible);
    let last_start = *starts.last().unwrap();
    let mut reached_end = false;
    let mut target: Option<f32> = ui.ctx().data(|d| d.get_temp(target_id));
    let mut rebased = false;
    if let Some(cycle) = cycle_count.map(|n| n as f32 * step) {
        let shifted = repeat_offset(current, cycle);
        if shifted != current {
            target = target.map(|t| t + shifted - current);
            current = shifted;
            rebased = true;
            ui.ctx().animate_value_with_time(anim_id, current, 0.0);
            ui.ctx().data_mut(|d| {
                if let Some(t) = target {
                    d.insert_temp(target_id, t);
                }
            });
        }
    }
    if nudge != 0 {
        let t = if cycle_count.is_some() {
            target.unwrap_or(current) + nudge as f32 * visible as f32 * step
        } else {
            shelf_page_target(&starts, step, target.unwrap_or(current), nudge)
        };
        reached_end = nudge > 0 && count > visible && (t - last_start as f32 * step).abs() < 0.5;
        ui.ctx().animate_value_with_time(anim_id, current, 0.0);
        target = Some(t);
        ui.ctx().data_mut(|d| d.insert_temp(target_id, t));
    }
    let mut area = egui::ScrollArea::horizontal()
        .id_salt(sid)
        .scroll_source(egui::scroll_area::ScrollSource {
            drag: if ui
                .ctx()
                .data(|d| d.get_temp::<bool>(egui::Id::unique("drag-shelves")))
                .unwrap_or(true)
            {
                egui::scroll_area::DragScroll::Always
            } else {
                egui::scroll_area::DragScroll::OnTouch
            },
            ..Default::default()
        })
        .on_hover_cursor(egui::CursorIcon::Grab)
        .on_drag_cursor(egui::CursorIcon::Grabbing)
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
    if rebased {
        area = area.horizontal_scroll_offset(current);
    }
    if let Some(t) = target {
        let v = ui
            .ctx()
            .animate_value_with_time(anim_id, t, 0.35 * theme::speed());
        area = area.horizontal_scroll_offset(v);
        if (v - t).abs() < 0.5 {
            ui.ctx().data_mut(|d| d.remove::<f32>(target_id));
        }
    }
    let content_width = (last_start as f32 * step + viewport).max(count as f32 * step - gap);
    let out = area.show(ui, |ui| {
        ui.horizontal_top(|ui| {
            ui.set_min_width(content_width);
            add(ui)
        })
        .inner
    });
    ui.ctx()
        .data_mut(|d| d.insert_temp(viewport_id, out.inner_rect.width()));
    let near_end = count > 0
        && out.state.clamped_offset().x + out.inner_rect.width() >= out.content_size.x - 2.0 * step;
    (
        out.inner,
        cycle_count.is_none() && ui.is_rect_visible(out.inner_rect) && (reached_end || near_end),
    )
}

pub fn shimmer_band(ui: &Ui, r: Rect, radius: f32, time: f64) {
    shimmer_band_alpha(ui, r, radius, time, 0.04);
}

pub fn loading_glow(ui: &Ui, r: Rect, time: f64, color: Color32) {
    let p = (time * 0.7).rem_euclid(2.0) as f32;
    let t = if p > 1.0 { 2.0 - p } else { p };
    let t = t * t * (3.0 - 2.0 * t);
    let len = r.width() * 0.22;
    let x = r.left() + (r.width() - len) * t;
    let steps = 12;
    for i in 0..steps {
        let f = (i as f32 + 0.5) / steps as f32;
        let a = 1.0 - (f * 2.0 - 1.0).abs();
        let seg = Rect::from_min_max(
            pos2(x + len * i as f32 / steps as f32, r.top()),
            pos2(x + len * (i + 1) as f32 / steps as f32, r.bottom()),
        );
        ui.painter()
            .rect_filled(seg, 0.0, color.gamma_multiply(a * a));
    }
    ui.ctx().request_repaint();
}

fn shimmer_band_alpha(ui: &Ui, r: Rect, radius: f32, time: f64, alpha: f32) {
    let phase = ((time * 0.8) % 1.6) as f32 - 0.3;
    let x = r.left() + (r.width() + 400.0) * phase - 200.0;
    let band = Rect::from_min_max(
        pos2((x - 120.0).max(r.left()), r.top()),
        pos2((x + 120.0).min(r.right()), r.bottom()),
    );
    if band.width() > 0.0 {
        ui.painter().rect_filled(band, radius, theme::glass(alpha));
    }
}

pub fn paint_remote(ui: &Ui, url: &str, rect: Rect, radius: f32, uv: Rect, tint: Color32) {
    const FADE: f64 = 0.22;
    let ctx = ui.ctx();
    let now = ctx.input(|i| i.time);
    let id = egui::Id::unique(("img-fade", url));
    match egui::Image::new(url).load_for_size(ctx, rect.size()) {
        Ok(egui::load::TexturePoll::Ready { texture }) => {
            let a = match ctx.data(|d| d.get_temp::<Option<f64>>(id)) {
                Some(Some(t0)) if now - t0 < FADE => ((now - t0) / FADE) as f32,
                Some(None) => {
                    ctx.data_mut(|d| d.insert_temp(id, Some(now)));
                    0.0
                }
                _ => 1.0,
            };
            if a < 1.0 {
                ctx.request_repaint();
            }
            egui::Image::from_texture(texture)
                .uv(uv)
                .corner_radius(CornerRadius::same(radius as u8))
                .tint(tint.gamma_multiply(theme::ease_out(a)))
                .paint_at(ui, rect);
        }
        Ok(egui::load::TexturePoll::Pending { .. }) => {
            ctx.data_mut(|d| d.insert_temp::<Option<f64>>(id, None));
            shimmer_band(ui, rect, radius, now);
            ctx.request_repaint_after(std::time::Duration::from_millis(66));
        }
        Err(_) => {}
    }
}

pub struct MotionSprite {
    pub id: egui::TextureId,
    pub size: Vec2,
    pub version: u64,
    pub frame: std::sync::Arc<crate::motion::Frame>,
}

pub fn paint_motion(ui: &Ui, rect: Rect, radius: f32, s: &MotionSprite) {
    if !ui.is_rect_visible(rect) || rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let tex_aspect = s.size.x / s.size.y;
    let rect_aspect = rect.width() / rect.height();
    let uv = if rect_aspect > tex_aspect {
        Rect::from_center_size(pos2(0.5, 0.5), vec2(1.0, tex_aspect / rect_aspect))
    } else {
        Rect::from_center_size(pos2(0.5, 0.5), vec2(rect_aspect / tex_aspect, 1.0))
    };
    let shape =
        egui::epaint::RectShape::filled(rect, CornerRadius::same(radius as u8), Color32::WHITE)
            .with_texture(s.id, uv);
    ui.painter().add(shape);
}

pub fn skeleton_rows(ui: &mut Ui, time: f64, rows: usize) {
    for _ in 0..rows {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover());
        if !ui.is_rect_visible(r) {
            continue;
        }
        let cy = r.center().y;
        for (b, radius) in [
            (
                Rect::from_min_size(pos2(r.left() + 10.0, cy - 20.0), Vec2::splat(40.0)),
                theme::thumb_radius(),
            ),
            (
                Rect::from_min_size(
                    pos2(r.left() + 64.0, cy - 13.0),
                    vec2((r.width() * 0.3).min(260.0), 11.0),
                ),
                4.0,
            ),
            (
                Rect::from_min_size(
                    pos2(r.left() + 64.0, cy + 4.0),
                    vec2((r.width() * 0.18).min(160.0), 9.0),
                ),
                4.0,
            ),
        ] {
            ui.painter().rect_filled(b, radius, theme::glass(0.06));
            shimmer_band(ui, b, radius, time);
        }
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(66));
    }
}

pub fn skeleton(ui: &mut Ui, time: f64, rows: usize, card: f32) {
    let shimmer = |ui: &Ui, r: Rect, radius: f32| {
        ui.painter().rect_filled(r, radius, theme::glass(0.06));
        shimmer_band(ui, r, radius, time);
    };
    let top = ui.cursor().top();
    for _ in 0..rows {
        ui.add_space(26.0);
        let (t, _) = ui.allocate_exact_size(vec2(220.0, 26.0), Sense::hover());
        shimmer(ui, t, 6.0);
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            for _ in 0..8 {
                let (r, _) = ui.allocate_exact_size(vec2(card, card + 50.0), Sense::hover());
                shimmer(ui, Rect::from_min_size(r.min, Vec2::splat(card)), 8.0);
                shimmer(
                    ui,
                    Rect::from_min_size(r.min + vec2(0.0, card + 12.0), vec2(card * 0.8, 12.0)),
                    4.0,
                );
                shimmer(
                    ui,
                    Rect::from_min_size(r.min + vec2(0.0, card + 32.0), vec2(card * 0.5, 10.0)),
                    4.0,
                );
            }
        });
    }
    if ui.is_rect_visible(Rect::from_x_y_ranges(
        ui.max_rect().x_range(),
        top..=ui.cursor().top(),
    )) {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(66));
    }
}

#[cfg(test)]
mod shelf_scroll_tests {
    use super::{repeat_offset, shelf_page_starts, shelf_page_target};

    #[test]
    fn repeating_shelves_keep_the_same_visible_items_when_recentered() {
        let cycle = 7.0 * 172.0;
        for offset in [
            -400.0,
            0.0,
            cycle - 1.0,
            cycle * 3.0 + 47.0,
            cycle * 19.0 + 47.0,
        ] {
            let next = repeat_offset(offset, cycle);
            assert!((cycle..3.0 * cycle).contains(&next));
            assert!((next.rem_euclid(cycle) - offset.rem_euclid(cycle)).abs() < 0.01);
        }
    }

    #[test]
    fn arrows_visit_aligned_pages_in_both_directions() {
        let pages = shelf_page_starts(14, 5);
        assert_eq!(pages, [0, 5, 9]);
        let mut target = 0.0;
        for direction in [1, 1, -1] {
            target = shelf_page_target(&pages, 198.0, target, direction);
        }
        assert_eq!(target, 5.0 * 198.0);
        assert_eq!(shelf_page_target(&pages, 198.0, 0.0, -1), 0.0);
    }

    #[test]
    fn short_final_page_is_filled_without_overscrolling() {
        assert_eq!(shelf_page_starts(4, 3), [0, 1]);
        assert_eq!(shelf_page_starts(3, 3), [0]);
        assert_eq!(shelf_page_starts(1, 3), [0]);
        assert_eq!(
            shelf_page_target(&shelf_page_starts(11, 3), 436.0, 2.0 * 436.0, 1),
            3.0 * 436.0
        );
    }
}
