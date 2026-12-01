use egui::{Color32, Rect, Sense, Ui, Vec2, pos2, vec2};

use super::{App, NpTab, player_output, shell, widgets};
use crate::theme;

#[derive(Clone, Default)]
struct Controls {
    track: String,
    shown: bool,
    touched: f64,
}

pub(super) struct Presentation {
    pub chrome: f32,
}

pub(super) fn reset(ctx: &egui::Context) {
    ctx.data_mut(|data| {
        data.remove::<Controls>(egui::Id::unique("live-canvas-controls"));
        data.remove::<String>(egui::Id::unique("live-canvas-source"));
    });
}

#[derive(Clone)]
struct Blur {
    source: egui::TextureId,
    version: u64,
    updated: f64,
    texture: egui::TextureHandle,
}

fn blurred(
    ctx: &egui::Context,
    sprite: &widgets::MotionSprite,
    now: f64,
) -> Option<egui::TextureHandle> {
    let id = egui::Id::unique("live-canvas-blur");
    let previous = ctx.data(|data| data.get_temp::<Blur>(id));
    if let Some(previous) = &previous
        && previous.source == sprite.id
        && (previous.version == sprite.version || now - previous.updated < 0.10)
    {
        return Some(previous.texture.clone());
    }
    let frame = &sprite.frame;
    let image = image::ImageBuffer::<image::Rgba<u8>, &[u8]>::from_raw(
        frame.w as u32,
        frame.h as u32,
        &frame.rgba,
    )?;
    let scale = 160.0 / frame.w.max(frame.h).max(1) as f32;
    let image = image::imageops::resize(
        &image,
        (frame.w as f32 * scale).max(1.0) as u32,
        (frame.h as f32 * scale).max(1.0) as u32,
        image::imageops::FilterType::Triangle,
    );
    let image = image::imageops::blur(&image, 7.0);
    let image = egui::ColorImage::from_rgba_unmultiplied(
        [image.width() as usize, image.height() as usize],
        image.as_raw(),
    );
    let texture = match previous {
        Some(mut previous) => {
            previous.texture.set(image, egui::TextureOptions::LINEAR);
            previous.texture
        }
        None => ctx.load_texture("live-canvas-blur", image, egui::TextureOptions::LINEAR),
    };
    ctx.data_mut(|data| {
        data.insert_temp(
            id,
            Blur {
                source: sprite.id,
                version: sprite.version,
                updated: now,
                texture: texture.clone(),
            },
        )
    });
    Some(texture)
}

fn contained(rect: Rect, size: Vec2) -> Rect {
    let scale = (rect.width() / size.x.max(1.0)).min(rect.height() / size.y.max(1.0));
    Rect::from_center_size(rect.center(), size * scale)
}

fn frost(ui: &Ui, rect: Rect, clip: Rect, texture: egui::TextureId, top: f32, bottom: f32) {
    let area = rect.intersect(clip);
    if !area.is_positive() {
        return;
    }
    let mut mesh = egui::Mesh::with_texture(texture);
    for (point, alpha) in [
        (area.left_top(), top),
        (area.right_top(), top),
        (area.right_bottom(), bottom),
        (area.left_bottom(), bottom),
    ] {
        let uv = pos2(
            (point.x - clip.left()) / clip.width(),
            (point.y - clip.top()) / clip.height(),
        );
        mesh.vertices.push(egui::epaint::Vertex {
            pos: point,
            uv,
            color: Color32::from_white_alpha((alpha.clamp(0.0, 1.0) * 255.0) as u8),
        });
    }
    mesh.indices.extend([0, 1, 2, 0, 2, 3]);
    ui.painter().add(mesh);
}

pub(super) fn surface(app: &mut App, ui: &mut Ui, rect: Rect, now: f64) -> Option<Presentation> {
    if !app.live_canvas
        || !app.anim_canvas
        || app
            .playing_track()
            .is_some_and(|track| app.shows_video(track))
    {
        reset(ui.ctx());
        return None;
    }
    let track = app.shown().cloned()?;
    let px = (rect.width() * ui.ctx().pixels_per_point()).min(1280.0) as u32;
    let sprite = app.song_canvas(ui.ctx(), &track, px, rect.height() > rect.width())?;
    let source_id = egui::Id::unique("live-canvas-source");
    let source = format!("{}:{:?}", track.id, sprite.id);
    if ui
        .ctx()
        .data(|data| data.get_temp::<String>(source_id))
        .as_deref()
        != Some(track.id.as_str())
        && ui.input(|input| input.pointer.any_down())
    {
        return None;
    }
    ui.ctx()
        .data_mut(|data| data.insert_temp(source_id, track.id.clone()));
    let id = egui::Id::unique("live-canvas-controls");
    let response = widgets::named(
        ui.interact(rect, id.with("tap"), Sense::click()),
        "Show or hide player controls",
    );
    let busy = app.np_tab != NpTab::Art
        || app.mixing()
        || egui::Popup::is_any_open(ui.ctx())
        || player_output::is_open(ui.ctx())
        || ui.input(|input| input.pointer.any_down());
    let activity = ui.input(|input| {
        input.events.iter().any(|event| {
            matches!(
                event,
                egui::Event::PointerMoved(_)
                    | egui::Event::MouseWheel { .. }
                    | egui::Event::Key { pressed: true, .. }
            )
        })
    });
    let mut controls = ui
        .ctx()
        .data(|data| data.get_temp::<Controls>(id).unwrap_or_default());
    let shown = controls.update(
        &source,
        now,
        app.playing(),
        app.canvas_auto_hide,
        busy,
        activity,
        response.clicked(),
    );
    if shown && app.canvas_auto_hide && app.playing() && !busy {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs_f64(
                (5.0 - (now - controls.touched)).max(0.02),
            ));
    }
    ui.ctx().data_mut(|data| data.insert_temp(id, controls));
    let chrome = theme::anim_bool(ui.ctx(), id.with("shown"), shown, 0.26);
    let clip = contained(rect, sprite.size);
    let blur = blurred(ui.ctx(), &sprite, now);
    ui.painter().rect_filled(rect, 0.0, Color32::BLACK);
    if let Some(texture) = &blur {
        let background = widgets::MotionSprite {
            id: texture.id(),
            size: texture.size_vec2(),
            version: sprite.version,
            frame: sprite.frame.clone(),
        };
        widgets::paint_motion(ui, rect, 0.0, &background);
        ui.painter().rect_filled(rect, 0.0, theme::shade(0.32));
    }
    ui.painter().image(
        sprite.id,
        clip,
        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
        Color32::WHITE,
    );
    let deck_height = if app.show_player_volume {
        350.0_f32
    } else {
        286.0_f32
    };
    let deck = Rect::from_min_max(
        pos2(rect.left(), (rect.bottom() - deck_height).max(rect.top())),
        rect.max,
    );
    if let Some(texture) = &blur {
        let fade = Rect::from_min_max(
            deck.min,
            pos2(deck.right(), deck.top() + deck.height() * 0.28),
        );
        frost(ui, fade, clip, texture.id(), 0.0, chrome);
        frost(
            ui,
            Rect::from_min_max(pos2(deck.left(), fade.bottom()), deck.max),
            clip,
            texture.id(),
            chrome,
            chrome,
        );
    }
    shell::vgradient(
        ui.painter(),
        deck,
        Color32::TRANSPARENT,
        theme::shade(0.66 * chrome),
    );
    shell::vgradient(
        ui.painter(),
        Rect::from_min_size(rect.min, vec2(rect.width(), 110.0)),
        theme::shade(0.30 * chrome),
        Color32::TRANSPARENT,
    );
    if app.np_tab != NpTab::Art {
        ui.painter().rect_filled(rect, 0.0, theme::shade(0.56));
    }
    Some(Presentation { chrome })
}

pub(super) fn deck(
    app: &mut App,
    ui: &mut Ui,
    rect: Rect,
    track: &crate::model::Track,
    now: f64,
    chrome: f32,
) {
    let controls_height = if app.show_player_volume { 254.0 } else { 190.0 };
    let width = (rect.width() - 48.0).min(460.0).max(240.0);
    let top = rect.bottom() - controls_height - 10.0 + (1.0 - chrome) * (controls_height + 30.0);
    let art = Rect::from_center_size(pos2(rect.center().x, top), vec2(width, 0.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    child.multiply_opacity(chrome);
    if chrome < 0.02 {
        child.disable();
    }
    super::nowplaying::track_controls(app, &mut child, art, track, false, now);
}

impl Controls {
    fn update(
        &mut self,
        track: &str,
        now: f64,
        playing: bool,
        auto_hide: bool,
        busy: bool,
        activity: bool,
        tap: bool,
    ) -> bool {
        if self.track != track {
            self.track = track.to_owned();
            self.shown = true;
            self.touched = now;
        }
        if busy {
            self.shown = true;
            self.touched = now;
        } else if tap {
            self.shown = !self.shown;
            self.touched = now;
        } else if activity {
            self.shown = true;
            self.touched = now;
        }
        if !playing || !auto_hide {
            self.touched = now;
        } else if self.shown && now - self.touched >= 5.0 {
            self.shown = false;
        }
        self.shown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reopening_the_player_shows_controls_for_a_fresh_five_seconds() {
        let ctx = egui::Context::default();
        let id = egui::Id::unique("live-canvas-controls");
        let mut controls = Controls::default();
        controls.update("song", 0.0, true, true, false, false, false);
        assert!(!controls.update("song", 6.0, true, true, false, false, false));
        ctx.data_mut(|data| data.insert_temp(id, controls));
        reset(&ctx);
        let mut reopened = ctx.data(|data| data.get_temp::<Controls>(id).unwrap_or_default());
        assert!(reopened.update("song", 100.0, true, true, false, false, false));
        assert!(reopened.update("song", 104.9, true, true, false, false, false));
    }

    #[test]
    fn tall_and_wide_canvas_clips_keep_their_whole_picture() {
        let viewport = Rect::from_min_size(pos2(10.0, 20.0), vec2(1200.0, 800.0));
        let portrait = contained(viewport, vec2(1080.0, 1920.0));
        assert_eq!(portrait.center(), viewport.center());
        assert!((portrait.width() - 450.0).abs() < 0.01);
        assert_eq!(portrait.height(), viewport.height());
        let viewport = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 1200.0));
        let landscape = contained(viewport, vec2(1920.0, 1080.0));
        assert_eq!(landscape.width(), viewport.width());
        assert!((landscape.height() - 450.0).abs() < 0.01);
    }

    #[test]
    #[ignore]
    fn public_canvas_decodes_blurs_pauses_and_resumes() {
        use std::time::{Duration, Instant};
        let rt = tokio::runtime::Runtime::new().unwrap();
        let _ = env_logger::try_init();
        let http = crate::proxy::http();
        let clip = rt
            .block_on(crate::canvas::resolve(
                &http,
                &crate::data_dir(),
                Some("Anti-Hero"),
                "Taylor Swift",
                Some("Midnights"),
                false,
                false,
            ))
            .expect("no public canvas found");
        let ctx = egui::Context::default();
        let motion = crate::motion::play(&ctx, clip.playback_url(false), 640);
        let started = Instant::now();
        while motion.latest().is_none() && started.elapsed() < Duration::from_secs(60) {
            std::thread::sleep(Duration::from_millis(50));
        }
        let (version, frame) = motion.latest().expect("no frame decoded");
        assert_eq!(frame.rgba.len(), frame.w * frame.h * 4);
        let tex = ctx.load_texture(
            "test-canvas",
            egui::ColorImage::from_rgba_unmultiplied([frame.w, frame.h], &frame.rgba),
            egui::TextureOptions::LINEAR,
        );
        let sprite = widgets::MotionSprite {
            id: tex.id(),
            size: tex.size_vec2(),
            version,
            frame,
        };
        let glass = blurred(&ctx, &sprite, 0.0).expect("no blurred canvas");
        assert!(glass.size()[0] <= 160 && glass.size()[1] <= 160);
        motion.set_paused(true);
        std::thread::sleep(Duration::from_millis(100));
        let paused = motion.latest().unwrap().0;
        std::thread::sleep(Duration::from_millis(250));
        assert_eq!(motion.latest().unwrap().0, paused);
        motion.set_paused(false);
        let resumed = Instant::now();
        while motion.latest().unwrap().0 == paused && resumed.elapsed() < Duration::from_secs(3) {
            std::thread::sleep(Duration::from_millis(20));
        }
        motion.stop();
        assert!(motion.latest().unwrap().0 > paused);
        println!(
            "Public {:?} canvas decoded; live blur, pause and resume passed",
            clip.source
        );
    }

    #[test]
    fn controls_hide_after_five_idle_seconds_and_return_on_tap() {
        let mut controls = Controls::default();
        assert!(controls.update("song", 0.0, true, true, false, false, false));
        assert!(controls.update("song", 4.9, true, true, false, false, false));
        assert!(!controls.update("song", 5.0, true, true, false, false, false));
        assert!(controls.update("song", 6.0, true, true, false, true, true));
        assert!(!controls.update("song", 7.0, true, true, false, false, true));
        assert!(controls.update("song", 8.0, true, true, false, true, false));
    }

    #[test]
    fn pause_popups_dragging_and_disabled_auto_hide_hold_the_controls() {
        let mut controls = Controls::default();
        controls.update("song", 0.0, true, true, false, false, false);
        assert!(controls.update("song", 8.0, false, true, false, false, false));
        assert!(controls.update("song", 20.0, true, true, true, false, false));
        assert!(controls.update("song", 24.9, true, true, false, false, false));
        assert!(controls.update("song", 99.0, true, false, false, false, false));
        assert!(controls.update("next song", 120.0, true, true, false, false, false));
    }
}
