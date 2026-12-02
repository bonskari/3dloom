//! Time Configuration dialog: Frame Rate, Time Display, Playback (loop/real
//! time state), Animation (active time segment) and Key Steps groups.

use crate::LoomApp;
use eframe::egui;
use loom_commands::Command;

/// The settings when the dialog opened (Cancel puts them back).
#[derive(Clone)]
struct Snapshot {
    range: (i32, i32),
    fps: f32,
    frame: i32,
    playback: loom_commands::anim_cmds::Playback,
    time_config: loom_commands::time_display::TimeConfig,
}

pub fn show(ctx: &egui::Context, app: &mut LoomApp, open: &mut bool) {
    let (start, end) = app.state.frame_range;
    let fps = app.state.fps;
    let snap_id = egui::Id::new("time_configuration_snapshot");
    let snap: Snapshot = ctx.data_mut(|d| d.get_temp_mut_or_insert_with(snap_id, || Snapshot { range: app.state.frame_range, fps: app.state.fps, frame: app.state.current_frame, playback: app.state.playback, time_config: app.state.time_config }).clone());
    let mut done = false;
    egui::Window::new("Time Configuration").open(open).resizable(false).show(ctx, |ui| {
        ui.group(|ui| {
            ui.label(egui::RichText::new("Frame Rate").strong());
            // Custom: chosen with its button (the FPS spinner is live only then) or by a non-standard rate.
            let custom_id = egui::Id::new("time_configuration_custom");
            let mut custom = ui.data(|d| d.get_temp::<bool>(custom_id)).unwrap_or(false) || ![30.0, 24.0, 25.0].iter().any(|f| (fps - f).abs() < 1e-3);
            ui.horizontal(|ui| {
                for (label, f) in [("NTSC", 30.0), ("Film", 24.0), ("PAL", 25.0)] {
                    if ui.radio(!custom && (fps - f).abs() < 1e-3, label).clicked() {
                        custom = false;
                        let _ = app.dispatch(Command::SetTimeConfiguration { start: None, end: None, fps: Some(f) });
                    }
                }
                if ui.radio(custom, "Custom").clicked() {
                    custom = true;
                }
            });
            ui.data_mut(|d| d.insert_temp(custom_id, custom));
            ui.add_enabled_ui(custom, |ui| {
                ui.horizontal(|ui| {
                    ui.label("FPS:");
                    let mut v = fps;
                    if ui.add(crate::spinner::spin(&mut v, 1.0..=1000.0)).changed() {
                        let _ = app.dispatch(Command::SetTimeConfiguration { start: None, end: None, fps: Some(v) });
                    }
                });
            });
        });
        ui.group(|ui| {
            ui.label(egui::RichText::new("Time Display").strong());
            ui.horizontal(|ui| {
                for mode in loom_commands::time_display::TimeDisplay::ALL {
                    if ui.radio(app.state.time_config.display == mode, mode.label()).clicked() {
                        let _ = app.dispatch(Command::SetTimeDisplay { mode });
                    }
                }
            });
        });
        ui.group(|ui| {
            ui.label(egui::RichText::new("Playback").strong());
            let pb = app.state.playback;
            ui.horizontal(|ui| {
                let mut rt = pb.real_time;
                if ui.checkbox(&mut rt, "Real Time").changed() {
                    let _ = app.dispatch(Command::SetPlayback { real_time: Some(rt), loop_playback: None, speed: None, direction: None });
                }
                let mut avo = pb.active_viewport_only;
                if ui.checkbox(&mut avo, "Active Viewport Only").changed() {
                    let _ = app.dispatch(Command::SetActiveViewportOnly { on: avo });
                }
                let mut lp = pb.loop_playback;
                if ui.checkbox(&mut lp, "Loop").changed() {
                    let _ = app.dispatch(Command::SetPlayback { real_time: None, loop_playback: Some(lp), speed: None, direction: None });
                }
            });
            ui.add_enabled_ui(pb.real_time, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Speed:");
                    for (label, v) in [("1/4x", 0.25), ("1/2x", 0.5), ("1x", 1.0), ("2x", 2.0), ("4x", 4.0)] {
                        if ui.radio((pb.speed - v).abs() < 1e-3, label).clicked() {
                            let _ = app.dispatch(Command::SetPlayback { real_time: None, loop_playback: None, speed: Some(v), direction: None });
                        }
                    }
                });
            });
            ui.add_enabled_ui(!pb.real_time, |ui| {
                ui.horizontal(|ui| {
                    use loom_commands::anim_cmds::PlayDirection as D;
                    ui.label("Direction:");
                    for (label, d) in [("Forward", D::Forward), ("Reverse", D::Reverse), ("Ping-Pong", D::PingPong)] {
                        if ui.radio(pb.direction == d, label).clicked() {
                            let _ = app.dispatch(Command::SetPlayback { real_time: None, loop_playback: None, speed: None, direction: Some(d) });
                        }
                    }
                });
            });
        });
        ui.group(|ui| {
            ui.label(egui::RichText::new("Animation").strong());
            let (mut s, mut e) = (start, end);
            ui.horizontal(|ui| {
                ui.label("Start Time:");
                if ui.add(crate::spinner::spin(&mut s, ..)).changed() {
                    let _ = app.dispatch(Command::SetTimeConfiguration { start: Some(s), end: None, fps: None });
                }
                ui.label("End Time:");
                if ui.add(crate::spinner::spin(&mut e, ..)).changed() {
                    let _ = app.dispatch(Command::SetTimeConfiguration { start: None, end: Some(e), fps: None });
                }
            });
            ui.horizontal(|ui| {
                ui.label(format!("Length: {}", end - start));
                ui.label(format!("Frame Count: {}", end - start + 1));
                ui.label("Current Time:");
                let mut f = app.state.current_frame;
                if ui.add(crate::spinner::spin(&mut f, start..=end)).changed() {
                    let _ = app.dispatch(Command::SetFrame { frame: f });
                }
            });
            // Re-scale Time opens its dialog: the active segment stretched to a new one.
            if ui.button("Re-scale Time").clicked() {
                ui.ctx().data_mut(|d| d.insert_temp(rescale_id(), (start, end)));
            }
        });
        rescale_time(ui.ctx(), app, (start, end));
        key_steps(ui, app);
        ui.horizontal(|ui| {
            if ui.button("OK").clicked() {
                done = true;
            }
            if ui.button("Cancel").clicked() {
                let p = &snap.playback;
                let _ = app.dispatch(Command::SetTimeConfiguration { start: Some(snap.range.0), end: Some(snap.range.1), fps: Some(snap.fps) });
                let _ = app.dispatch(Command::SetPlayback { real_time: Some(p.real_time), loop_playback: Some(p.loop_playback), speed: Some(p.speed), direction: Some(p.direction) });
                let _ = app.dispatch(Command::SetFrame { frame: snap.frame });
                let k = snap.time_config.key_steps;
                let _ = app.dispatch(Command::SetTimeDisplay { mode: snap.time_config.display });
                let _ = app.dispatch(Command::SetKeySteps { use_track_bar: Some(k.use_track_bar), selected_only: Some(k.selected_only), use_current_transform: Some(k.use_current_transform), position: Some(k.position), rotation: Some(k.rotation), scale: Some(k.scale) });
                done = true;
            }
        });
    });
    if done || !*open {
        ctx.data_mut(|d| d.remove::<Snapshot>(snap_id));
    }
    if done {
        let _ = app.dispatch(Command::CloseDialog);
    }
}

/// Key Steps: which keys the Key Mode buttons step between.
fn key_steps(ui: &mut egui::Ui, app: &mut LoomApp) {
    let k = app.state.time_config.key_steps;
    let none = Command::SetKeySteps { use_track_bar: None, selected_only: None, use_current_transform: None, position: None, rotation: None, scale: None };
    ui.group(|ui| {
        ui.label(egui::RichText::new("Key Steps").strong());
        let mut set = |ui: &mut egui::Ui, on: bool, label: &str, f: &dyn Fn(&mut Command, bool)| {
            let mut v = on;
            if ui.checkbox(&mut v, label).changed() {
                let mut c = none.clone();
                f(&mut c, v);
                let _ = app.dispatch(c);
            }
        };
        set(ui, k.use_track_bar, "Use TrackBar", &|c, v| if let Command::SetKeySteps { use_track_bar, .. } = c { *use_track_bar = Some(v) });
        ui.add_enabled_ui(!k.use_track_bar, |ui| {
            set(ui, k.selected_only, "Selected Objects Only", &|c, v| if let Command::SetKeySteps { selected_only, .. } = c { *selected_only = Some(v) });
            set(ui, k.use_current_transform, "Use Current Transform", &|c, v| if let Command::SetKeySteps { use_current_transform, .. } = c { *use_current_transform = Some(v) });
            ui.add_enabled_ui(!k.use_current_transform, |ui| {
                ui.horizontal(|ui| {
                    set(ui, k.position, "Position", &|c, v| if let Command::SetKeySteps { position, .. } = c { *position = Some(v) });
                    set(ui, k.rotation, "Rotation", &|c, v| if let Command::SetKeySteps { rotation, .. } = c { *rotation = Some(v) });
                    set(ui, k.scale, "Scale", &|c, v| if let Command::SetKeySteps { scale, .. } = c { *scale = Some(v) });
                });
            });
        });
    });
}

fn rescale_id() -> egui::Id {
    egui::Id::new("rescale_time")
}

/// Time Configuration > Re-scale Time: the active segment (Current Start,
/// End, Length) and the segment its keys are stretched or shrunk into (New
/// Start, End and Length, which moves End); OK re-scales every key.
fn rescale_time(ctx: &egui::Context, app: &mut LoomApp, (start, end): (i32, i32)) {
    let Some((mut ns, mut ne)) = ctx.data(|d| d.get_temp::<(i32, i32)>(rescale_id())) else { return };
    let mut close = false;
    let mut open = true;
    egui::Window::new("Re-scale Time").open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
        ui.label(egui::RichText::new("Current:").strong());
        ui.label(format!("Start: {start}    End: {end}    Length: {}", end - start));
        ui.separator();
        ui.label(egui::RichText::new("New:").strong());
        egui::Grid::new("rescale_time_new").num_columns(2).show(ui, |ui| {
            ui.label("Start:");
            let len = ne - ns;
            if ui.add(crate::spinner::spin(&mut ns, ..)).changed() {
                ne = ns + len;
            }
            ui.end_row();
            ui.label("End:");
            ui.add(crate::spinner::spin(&mut ne, ns + 1..));
            ui.end_row();
            ui.label("Length:");
            let mut l = ne - ns;
            if ui.add(crate::spinner::spin(&mut l, 1..)).changed() {
                ne = ns + l;
            }
            ui.end_row();
        });
        ui.horizontal(|ui| {
            if ui.button("OK").clicked() {
                if let Err(e) = app.dispatch(Command::RescaleTime { start: ns, end: ne }) {
                    app.state.status_prompt = e;
                }
                close = true;
            }
            if ui.button("Cancel").clicked() {
                close = true;
            }
        });
    });
    ctx.data_mut(|d| if close || !open { d.remove::<(i32, i32)>(rescale_id()) } else { d.insert_temp(rescale_id(), (ns, ne)) });
}
