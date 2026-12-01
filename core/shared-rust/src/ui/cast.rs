use super::{App, Repeat, widgets};
use crate::{audio::AudioCmd, cast::Event, theme};
use egui::{RichText, Ui};
use std::sync::atomic::Ordering;
use std::time::Duration;

pub(super) fn poll(app: &mut App) {
    let Some(cast) = app.audio.cast() else {
        return;
    };
    for event in cast.events() {
        match event {
            Event::Connected { at, playing } => {
                let at = at.unwrap_or_else(|| {
                    app.resume_at
                        .unwrap_or_else(|| app.audio.status.position_smooth())
                });
                cast.initial_play(playing.unwrap_or_else(|| app.playing() || app.buffering));
                if app.current().is_some() {
                    app.play_current_at(at, false);
                }
            }
            Event::Disconnected {
                at,
                playing,
                resume,
                error,
            } => {
                let at = app.resume_at.unwrap_or(at);
                app.next_as = app.playing_as().cloned();
                app.generation += 1;
                app.audio
                    .status
                    .wanted_gen
                    .store(app.generation, Ordering::Relaxed);
                app.audio.send(AudioCmd::StopAt(at));
                app.buffering = false;
                if app.current().is_some() {
                    if resume && playing {
                        app.play_current_at(at, false);
                    } else {
                        app.resume_at = Some(at);
                    }
                }
                if let Some(error) = error {
                    app.toast(error);
                }
            }
            Event::Finished(generation) if generation == app.generation && !app.jam.guest() => {
                if app.queue.repeat == Repeat::One {
                    app.play_current();
                } else {
                    app.next();
                }
            }
            Event::Error(error) => app.toast(error),
            _ => {}
        }
    }
    if let Some(clock) = app.audio.status.remote_clock() {
        app.buffering = clock.buffering;
    }
}

pub(super) fn outputs(app: &mut App, ui: &mut Ui) {
    let Some(cast) = app.audio.cast() else {
        return;
    };
    cast.discover(false);
    let state = cast.state();
    ui.add_space(16.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new("Chromecast").font(theme::semibold(16.0)));
        if widgets::pill(ui, "Refresh", None, false).clicked() {
            cast.discover(true);
        }
    });
    if let Some(device) = &state.connected {
        ui.label(format!("Connected to {}", device.name));
        if widgets::pill(ui, "Play on this computer", None, false).clicked() {
            cast.disconnect(true);
        }
    }
    if state.scanning {
        ui.label(
            RichText::new("Looking for Cast devices on this network…").color(theme::text_dim()),
        );
    } else if state.devices.is_empty() {
        ui.label(RichText::new("No Cast devices found. Connect this computer and your receiver to the same network.").color(theme::text_dim()));
    }
    for device in state.devices {
        let selected = state
            .connected
            .as_ref()
            .is_some_and(|current| current.ip == device.ip);
        if ui
            .add_enabled_ui(!state.connecting && !selected, |ui| {
                super::player_output::output_row(ui, &device.name, selected)
            })
            .inner
        {
            let at = app
                .resume_at
                .unwrap_or_else(|| app.audio.status.position_smooth());
            cast.connect(device, at, app.playing() || app.buffering);
        }
    }
    if state.connecting {
        ui.label("Connecting to Chromecast…");
    }
    if let Some(error) = state.error {
        ui.label(RichText::new(error).color(theme::text_dim()));
    }
    ui.ctx().request_repaint_after(Duration::from_millis(500));
}
