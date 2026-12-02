//! Time slider and track bar (bottom of the viewports): the frame
//! slider with its "current / end" readout and step arrows (red while Auto
//! Key is on), and the track bar with the selection's keys: click selects,
//! drag moves, Shift-drag copies, right-click opens the track bar menu.
//! A right-click on the slider opens the Create Key dialog; a right-drag
//! fills it with the frame it started on and the frame it ended on.

use crate::shortcuts::HoverShortcut;
use crate::LoomApp;
use eframe::egui;
use loom_commands::anim_cmds::TrackBarFilter;
use loom_commands::Command;

/// Track bar key selection and drag, kept between frames.
#[derive(Debug, Clone, Default)]
pub struct TrackBarState {
    /// The selected keys' times in frames (between frames once Snap to Frames is off).
    pub selected: Vec<f32>,
    pub drag_from: Option<f32>,
    /// The time of the key a key drag grabbed (Snap to Frames lands it on a whole frame).
    pub drag_key: f32,
    pub menu_frame: Option<f32>,
    /// The open Create Key dialog.
    pub create_key: Option<CreateKeyDialog>,
    /// The frame a right-drag on the slider started on.
    pub right_drag_from: Option<i32>,
    /// The Mini Curve Editor replaces the track bar.
    pub mini_curve_editor: bool,
    /// A drag on empty track bar: the frame it started on (it selects the keys it spans).
    pub region_from: Option<f32>,
    /// Ctrl+Alt drag: the button, the active segment when it started and the start frame.
    pub segment_drag: Option<(egui::PointerButton, (i32, i32), f32)>,
    /// The pointer is over the track bar (Delete removes its selected keys).
    pub hovered: bool,
    /// A selection range bar drag: the part grabbed (0 start, 1 end, 2 the
    /// whole bar), the selected keys' first and last time and the frame it started on.
    pub range_drag: Option<(u8, (f32, f32), f32)>,
}

/// Create Key: copy the pose at Source Time to keys at Destination Time.
#[derive(Debug, Clone, Copy)]
pub struct CreateKeyDialog {
    pub source: i32,
    pub destination: i32,
    pub position: bool,
    pub rotation: bool,
    pub scale: bool,
}

impl CreateKeyDialog {
    pub fn new(source: i32, destination: i32) -> Self {
        Self { source, destination, position: true, rotation: true, scale: true }
    }
}

fn run(app: &mut LoomApp, cmd: Command) {
    if let Err(e) = app.dispatch(cmd) {
        app.state.status_prompt = e;
    }
}

const THUMB_WIDTH: f32 = 64.0;

/// The "frame / end" thumb. It travels inside the track: flush left
/// at the first frame, flush right at the last, so its label is never cut.
fn thumb_rect(track: egui::Rect, frame: i32, (start, end): (i32, i32)) -> egui::Rect {
    let t = (frame - start) as f32 / (end - start).max(1) as f32;
    let x = track.min.x + t.clamp(0.0, 1.0) * (track.width() - THUMB_WIDTH);
    egui::Rect::from_min_size(egui::pos2(x, track.center().y - 8.0), egui::vec2(THUMB_WIDTH, 16.0))
}

/// The frame whose thumb is centred nearest to `x`.
fn frame_at(track: egui::Rect, x: f32, (start, end): (i32, i32)) -> i32 {
    let span = (track.width() - THUMB_WIDTH).max(1.0);
    let t = ((x - track.min.x - THUMB_WIDTH * 0.5) / span).clamp(0.0, 1.0);
    start + (t * (end - start) as f32).round() as i32
}

pub fn show(ctx: &egui::Context, app: &mut LoomApp) {
    // Expert Mode keeps the time slider (with Cancel Expert Mode at its right), not the track bar.
    let expert = app.state.expert_mode;
    let show_track = app.state.show_track_bar && !expert;
    let mini = show_track && app.track_bar.mini_curve_editor;
    let h = if show_track && !mini { 44.0 } else { 24.0 };
    egui::TopBottomPanel::bottom("time_slider").exact_height(h).show(ctx, |ui| {
        let (start, end) = app.state.frame_range;
        let frame = app.state.current_frame;
        ui.horizontal(|ui| {
            if crate::icons::Icon::new(crate::icons::PREVIOUS_FRAME, "Backup Time One Unit").show(ui, &app.state).clicked() {
                run(app, Command::BackupTimeOneUnit);
            }
            let avail = ui.available_width() - if expert { 160.0 } else { 40.0 };
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(avail, 18.0), egui::Sense::click_and_drag());
            // Time Slider Capture: the mouse's x scrubs; any mouse button ends it.
            if app.state.time_capture {
                if ui.input(|i| i.pointer.any_pressed()) {
                    run(app, Command::TimeSliderCaptureToggle);
                } else if let Some(p) = ui.input(|i| i.pointer.hover_pos()) {
                    let t = ((p.x - rect.left()) / rect.width().max(1.0)).clamp(0.0, 1.0);
                    let f = start + (t * (end - start) as f32).round() as i32;
                    if f != app.state.current_frame {
                        run(app, Command::SetFrame { frame: f });
                    }
                }
            }
            let painter = ui.painter_at(rect);
            // Auto Key turns the slider red.
            let bg = if app.state.auto_key { app.color("Auto Key Background").gamma_multiply(0.65) } else { egui::Color32::from_gray(60) };
            painter.rect_filled(rect, 2.0, bg);
            let thumb = thumb_rect(rect, frame, (start, end));
            painter.rect_filled(thumb, 2.0, egui::Color32::from_gray(120));
            // The label stays whole inside the slider even when it is wider than the thumb.
            let label = {
                let (fps, mode) = (app.state.fps, app.state.time_config.display);
                let f = |x| loom_commands::time_display::format(x, fps, mode);
                format!("{} / {}", f(frame), f(end))
            };
            let galley = painter.layout_no_wrap(label, egui::FontId::proportional(12.0), egui::Color32::WHITE);
            let half = galley.size().x / 2.0 + 2.0;
            let cx = thumb.center().x.clamp(rect.min.x + half, (rect.max.x - half).max(rect.min.x + half));
            painter.galley(egui::pos2(cx - galley.size().x / 2.0, thumb.center().y - galley.size().y / 2.0), galley, egui::Color32::WHITE);
            if resp.dragged() || resp.clicked() {
                if let Some(p) = resp.interact_pointer_pos() {
                    let f = frame_at(rect, p.x, (start, end));
                    if f != frame {
                        run(app, Command::SetFrame { frame: f });
                    }
                }
            }
            if resp.drag_started_by(egui::PointerButton::Secondary) {
                app.track_bar.right_drag_from = Some(frame);
            }
            if resp.drag_stopped_by(egui::PointerButton::Secondary) {
                if let Some(source) = app.track_bar.right_drag_from.take() {
                    app.track_bar.create_key = Some(CreateKeyDialog::new(source, app.state.current_frame));
                }
            }
            if resp.secondary_clicked() {
                app.track_bar.create_key = Some(CreateKeyDialog::new(frame, frame));
            }
            if crate::icons::Icon::new(crate::icons::NEXT_FRAME, "Forward Time One Unit").show(ui, &app.state).clicked() {
                run(app, Command::ForwardTimeOneUnit);
            }
            if expert && ui.button("Cancel Expert Mode").on_hover_cmd(&app.state, "Cancel Expert Mode", Command::ExpertModeToggle.name()).clicked() {
                run(app, Command::ExpertModeToggle);
            }
        });
        if show_track && !mini {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                if crate::icons::Icon::new(crate::icons::CURVE_EDITOR, "Open Mini Curve Editor").show(ui, &app.state).clicked() {
                    app.track_bar.mini_curve_editor = true;
                }
                track_bar(ui, app);
            });
        }
    });
    if mini {
        // Above the time slider, where the track bar was; a fixed height so the content never grows the panel (and moves its rows) frame to frame.
        egui::TopBottomPanel::bottom("mini_curve_editor").exact_height(280.0).show(ctx, |ui| {
            ui.horizontal(|ui| {
                if crate::icons::Icon::new(crate::icons::CURVE_EDITOR, "Close Mini Curve Editor").on(true).show(ui, &app.state).clicked() {
                    app.track_bar.mini_curve_editor = false;
                }
                ui.label("Mini Curve Editor");
            });
            ui.push_id("mini_curve_editor", |ui| crate::track_view::mini_curve_editor(ui, app));
        });
    }
    create_key_dialog(ctx, app);
}

fn create_key_dialog(ctx: &egui::Context, app: &mut LoomApp) {
    let Some(mut d) = app.track_bar.create_key else { return };
    let mut open = true;
    let mut done = false;
    egui::Window::new("Create Key").collapsible(false).resizable(false).open(&mut open).show(ctx, |ui| {
        egui::Grid::new("create_key_times").show(ui, |ui| {
            ui.label("Source Time:");
            ui.add(crate::spinner::spin(&mut d.source, ..));
            ui.end_row();
            ui.label("Destination Time:");
            ui.add(crate::spinner::spin(&mut d.destination, ..));
            ui.end_row();
        });
        ui.checkbox(&mut d.position, "Position");
        ui.checkbox(&mut d.rotation, "Rotation");
        ui.checkbox(&mut d.scale, "Scale");
        ui.horizontal(|ui| {
            if ui.button("OK").clicked() {
                run(app, Command::CreateKey { source: Some(d.source), destination: Some(d.destination), position: Some(d.position), rotation: Some(d.rotation), scale: Some(d.scale) });
                done = true;
            }
            if ui.button("Cancel").clicked() {
                done = true;
            }
        });
    });
    app.track_bar.create_key = (open && !done).then_some(d);
}

/// Configure > Show Selection Range: with two or more keys selected, a bar
/// from the first to the last; dragging an end scales the keys about the
/// other end, dragging the middle moves them; the release is one command.
fn selection_range(ui: &mut egui::Ui, app: &mut LoomApp, tb: &mut TrackBarState, bar: egui::Rect, x_of: impl Fn(f32) -> f32, f_of: impl Fn(f32) -> f32) {
    let painter = ui.painter_at(bar);
    let resp = ui.interact(bar, ui.id().with("track_bar_range"), egui::Sense::click_and_drag());
    if tb.selected.len() < 2 {
        tb.range_drag = None;
        return;
    }
    let lo = tb.selected.iter().copied().fold(f32::INFINITY, f32::min);
    let hi = tb.selected.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let snap = app.state.track_bar_snap_frames;
    if resp.drag_started() {
        // From where the button went down, not where the drag was recognised.
        if let Some(p) = ui.input(|i| i.pointer.press_origin()).or(resp.interact_pointer_pos()) {
            let (xl, xh) = (x_of(lo), x_of(hi));
            let part = if (p.x - xl).abs() <= 5.0 { 0 } else if (p.x - xh).abs() <= 5.0 { 1 } else if p.x > xl && p.x < xh { 2 } else { 3 };
            tb.range_drag = (part < 3).then_some((part, (lo, hi), f_of(p.x)));
        }
    }
    // The span shown: as dragged so far.
    // Snap to Frames: a dragged end lands on a whole frame, the whole bar moves by whole frames.
    let span = |tb: &TrackBarState| -> (f32, f32) {
        let (Some((part, (a, b), from)), Some(p)) = (tb.range_drag, resp.interact_pointer_pos()) else { return (lo, hi) };
        let d = f_of(p.x) - from;
        let on = |v: f32| if snap { v.round() } else { v };
        match part {
            0 => (on(a + d).min(b - 1.0), b),
            1 => (a, on(b + d).max(a + 1.0)),
            _ => {
                let d = if snap { d.round() } else { d };
                (a + d, b + d)
            }
        }
    };
    let (s, e) = span(tb);
    let r = egui::Rect::from_x_y_ranges(x_of(s) - 3.0..=x_of(e) + 3.0, bar.y_range());
    painter.rect_filled(r, 1.0, app.color("Selected Keys"));
    for x in [r.min.x + 1.5, r.max.x - 1.5] {
        painter.line_segment([egui::pos2(x, r.min.y), egui::pos2(x, r.max.y)], egui::Stroke::new(2.0_f32, egui::Color32::from_gray(30)));
    }
    if resp.drag_stopped() && tb.range_drag.take().is_some() && (s, e) != (lo, hi) {
        let frames = tb.selected.clone();
        run(app, Command::RescaleKeysInTime { frames: frames.clone(), start: s, end: e });
        tb.selected = frames
            .iter()
            .map(|f| {
                let v = s + (*f - lo) * (e - s) / (hi - lo);
                if snap { v.round() } else { v }
            })
            .collect();
        tb.selected.dedup_by(|a, b| (*a - *b).abs() < 1e-3);
    }
}

fn track_bar(ui: &mut egui::Ui, app: &mut LoomApp) {
    let (start, end) = app.state.frame_range;
    let frame = app.state.current_frame;
    // Show Selection Range adds the selection range bar under the keys.
    let range_on = app.state.track_bar_selection_range;
    let (full, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), if range_on { 23.0 } else { 16.0 }), egui::Sense::hover());
    let rect = egui::Rect::from_min_size(full.min, egui::vec2(full.width(), 16.0));
    let resp = ui.interact(rect, ui.id().with("track_bar_keys"), egui::Sense::click_and_drag());
    let painter = ui.painter_at(full);
    painter.rect_filled(rect, 0.0, egui::Color32::from_gray(45));
    let frames = (end - start).max(1) as f32;
    let x_of = |f: f32| rect.min.x + (f - start as f32) / frames * rect.width();
    let f_of = |x: f32| start as f32 + (x - rect.min.x) / rect.width() * frames;
    let step = ((frames / (rect.width() / 60.0).max(1.0)).ceil() as i32).max(1);
    let mut f = start;
    while f <= end {
        let x = x_of(f as f32);
        painter.line_segment([egui::pos2(x, rect.max.y - 4.0), egui::pos2(x, rect.max.y)], egui::Stroke::new(1.0_f32, egui::Color32::from_gray(150)));
        if app.state.track_bar_frame_numbers {
            painter.text(egui::pos2(x + 2.0, rect.min.y), egui::Align2::LEFT_TOP, loom_commands::time_display::format(f, app.state.fps, app.state.time_config.display), egui::FontId::proportional(10.0), egui::Color32::from_gray(190));
        }
        f += step;
    }
    let x = x_of(frame as f32);
    painter.line_segment([egui::pos2(x, rect.min.y), egui::pos2(x, rect.max.y)], egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(100, 170, 255)));
    // A region drag on empty track bar: the span it selects.
    if let (Some(a), Some(p)) = (app.track_bar.region_from, resp.interact_pointer_pos()) {
        let r = egui::Rect::from_x_y_ranges(x_of(a).min(p.x)..=x_of(a).max(p.x), rect.y_range());
        painter.rect_filled(r, 0.0, egui::Color32::from_white_alpha(30));
        painter.rect_stroke(r, 0.0, egui::Stroke::new(1.0_f32, egui::Color32::from_gray(200)), egui::StrokeKind::Inside);
    }
    // The selection's keys (by the track bar filter), coloured by what they key:
    // position, rotation and scale keys apart from the others.
    let kinds = loom_commands::anim_cmds::selection_key_kinds(&app.state);
    let times: Vec<f32> = kinds.iter().map(|(t, _)| *t).collect();
    let mut tb = app.track_bar.clone();
    tb.selected.retain(|s| times.iter().any(|t| (*t - *s).abs() < 1e-3));
    tb.hovered = resp.hovered();
    // A right-click during a key drag cancels it: the keys stay where they were.
    if tb.drag_from.is_some() && ui.input(|i| i.pointer.button_pressed(egui::PointerButton::Secondary)) {
        tb.drag_from = None;
    }
    // Snap to Frames: the grabbed key lands on a whole frame (the others keep their distance to it); off, keys can sit between frames.
    let snap = app.state.track_bar_snap_frames;
    let drag_dt = tb
        .drag_from
        .zip(resp.interact_pointer_pos())
        .map(|(a, p)| {
            let d = f_of(p.x) - a;
            if snap { (tb.drag_key + d).round() - tb.drag_key } else { d }
        })
        .unwrap_or(0.0);
    for (t, k) in &kinds {
        let sel = tb.selected.iter().any(|s| (*t - *s).abs() < 1e-3);
        let shown = if sel && resp.dragged() { *t + drag_dt } else { *t };
        if shown != *t {
            // A ghost line where a moving key was.
            let gx = x_of(*t);
            painter.line_segment([egui::pos2(gx, rect.min.y + 2.0), egui::pos2(gx, rect.max.y - 1.0)], egui::Stroke::new(1.0_f32, egui::Color32::from_gray(160)));
        }
        let r = egui::Rect::from_center_size(egui::pos2(x_of(shown), rect.center().y + 2.0), egui::vec2(5.0, 11.0));
        if sel {
            painter.rect_filled(r, 0.0, app.color("Selected Keys"));
            continue;
        }
        // A key of several kinds shows a band of each colour.
        let bands: Vec<egui::Color32> = [(k.position, "Position Keys"), (k.rotation, "Rotation Keys"), (k.scale, "Scale Keys"), (k.other, "Other Keys")].iter().filter(|(on, _)| *on).map(|(_, e)| app.color(e)).collect();
        let h = r.height() / bands.len().max(1) as f32;
        for (i, c) in bands.iter().enumerate() {
            painter.rect_filled(egui::Rect::from_min_size(egui::pos2(r.min.x, r.min.y + i as f32 * h), egui::vec2(r.width(), h)), 0.0, *c);
        }
    }
    if range_on {
        selection_range(ui, app, &mut tb, egui::Rect::from_x_y_ranges(full.x_range(), rect.max.y + 1.0..=full.max.y), x_of, f_of);
    }
    let key_at = |x: f32| times.iter().copied().find(|t| (x_of(*t) - x).abs() < 4.0);
    if resp.clicked() {
        if let Some(p) = resp.interact_pointer_pos() {
            match key_at(p.x) {
                Some(t) => {
                    if ui.input(|i| i.modifiers.ctrl) {
                        if !tb.selected.contains(&t) {
                            tb.selected.push(t);
                        }
                    } else {
                        tb.selected = vec![t];
                    }
                }
                None => tb.selected.clear(),
            }
        }
    }
    let ctrl_alt = ui.input(|i| i.modifiers.ctrl && i.modifiers.alt);
    if resp.drag_started() && ctrl_alt {
        // Ctrl+Alt drag: left moves the active segment's start, right its end, middle both.
        let button = [egui::PointerButton::Primary, egui::PointerButton::Secondary, egui::PointerButton::Middle].into_iter().find(|b| resp.dragged_by(*b)).unwrap_or(egui::PointerButton::Primary);
        tb.segment_drag = resp.interact_pointer_pos().map(|p| (button, (start, end), f_of(p.x)));
    } else if resp.drag_started() {
        // From where the button went down, not where the drag was recognised.
        if let Some(p) = ui.input(|i| i.pointer.press_origin()).or(resp.interact_pointer_pos()) {
            if let Some(t) = key_at(p.x) {
                if !tb.selected.contains(&t) {
                    tb.selected = vec![t];
                }
                tb.drag_from = Some(f_of(p.x));
                tb.drag_key = t;
            } else {
                // A drag on empty track bar selects the keys it spans.
                tb.drag_from = None;
                tb.region_from = Some(f_of(p.x));
            }
        }
    }
    if let (Some((button, (s0, e0), from)), Some(p)) = (tb.segment_drag, resp.interact_pointer_pos()) {
        // The frame scale stays the one the drag started with.
        let d = ((p.x - rect.min.x) / rect.width() * (e0 - s0).max(1) as f32 + s0 as f32 - from).round() as i32;
        let (ns, ne) = match button {
            egui::PointerButton::Primary => ((s0 + d).min(e0 - 1), e0),
            egui::PointerButton::Secondary => (s0, (e0 + d).max(s0 + 1)),
            _ => (s0 + d, e0 + d),
        };
        if (ns, ne) != (start, end) {
            run(app, Command::SetTimeConfiguration { start: Some(ns), end: Some(ne), fps: None });
        }
    }
    if resp.drag_stopped() && tb.segment_drag.take().is_some() {
        tb.drag_from = None;
        tb.region_from = None;
    }
    if resp.drag_stopped() {
        if let (Some(a), Some(p)) = (tb.region_from.take(), resp.interact_pointer_pos()) {
            let (lo, hi) = (a.min(f_of(p.x)), a.max(f_of(p.x)));
            if !ui.input(|i| i.modifiers.ctrl) {
                tb.selected.clear();
            }
            for t in times.iter().filter(|t| **t >= lo - 0.5 && **t <= hi + 0.5) {
                if !tb.selected.contains(t) {
                    tb.selected.push(*t);
                }
            }
        }
        if tb.drag_from.take().is_some() && drag_dt != 0.0 && !tb.selected.is_empty() {
            let copy = ui.input(|i| i.modifiers.shift);
            let d = drag_dt;
            // The key furthest along the drag goes first, so no key lands on one still to move.
            let mut sel = tb.selected.clone();
            sel.sort_by(|a, b| if d > 0.0 { b.total_cmp(a) } else { a.total_cmp(b) });
            for s in &sel {
                let cmd = if copy { Command::CopyKeys { from: *s, to: *s, delta: d } } else { Command::MoveKeysInTime { from: *s, to: *s, delta: d } };
                run(app, cmd);
            }
            if !copy {
                tb.selected = sel.iter().map(|s| s + d).collect();
            }
        }
    }
    if resp.secondary_clicked() && !ctrl_alt {
        tb.menu_frame = resp.interact_pointer_pos().map(|p| key_at(p.x).unwrap_or_else(|| f_of(p.x).round()));
    }
    let menu_frame = tb.menu_frame;
    app.track_bar = tb;
    resp.context_menu(|ui| {
        let at = menu_frame.unwrap_or(frame as f32);
        let at_frame = at.round() as i32;
        // Key Properties: the tracks keyed at this frame open in Key Info (every
        // object the track bar shows keys of, the Parameter Collector's too;
        // a List's entries and weights as the List Controller filters let through).
        let reach = loom_commands::anim_cmds::list_reach(&app.state);
        let keyed: Vec<(loom_scene::tracks::TrackPath, u32)> = loom_commands::anim_cmds::bar_nodes(&app.state)
            .into_iter()
            .flat_map(|id| loom_scene::tracks::list_tracks(&app.state.scene, id))
            .filter(|t| loom_commands::anim_cmds::track_bar_allows(&app.state, t))
            .flat_map(|t| {
                let entries = app.state.scene.node(t.node).map(|n| loom_scene::tracks::list_entry_tracks(n, &t, reach)).unwrap_or_default();
                std::iter::once(t).chain(entries)
            })
            .flat_map(|t| {
                let comps: Vec<u32> = loom_scene::tracks::read(&app.state.scene, &t).and_then(|p| p.keys().map(|k| k.tracks.iter().enumerate().filter(|(_, tr)| tr.key_at(at).is_some()).map(|(c, _)| c as u32).collect())).unwrap_or_default();
                comps.into_iter().map(move |c| (t.clone(), c))
            })
            .collect();
        ui.menu_button("Key Properties", |ui| {
            if keyed.is_empty() {
                ui.label("No keys at this frame");
            }
            for (t, c) in &keyed {
                let name = app.state.scene.node(t.node).map(|n| n.name.clone()).unwrap_or_default();
                let axis = if t.ty == loom_scene::param::ParamType::Vec3 { [" X", " Y", " Z"][*c as usize % 3] } else { "" };
                if ui.button(format!("{name}: {}{axis}", t.name)).clicked() {
                    run(app, Command::TrackViewSelectKeys { keys: vec![loom_commands::track_view::KeyArg { id: t.node.0, track: t.name.clone(), comp: *c, time: at }], op: loom_commands::SelectOp::Replace });
                    run(app, Command::PropertiesTrackView);
                    ui.close_menu();
                }
            }
        });
        // Controller Properties: the selection's procedural controllers with a dialog.
        let procedural: Vec<loom_scene::tracks::TrackPath> = app
            .state
            .selection
            .iter()
            .flat_map(|id| loom_scene::tracks::list_tracks(&app.state.scene, *id))
            .filter(|t| matches!(loom_commands::ctl_props::controller_kind(&app.state, t.node, &t.name).as_deref(), Some("Expression" | "Noise" | "Spring" | "Audio" | "List")))
            .collect();
        ui.menu_button("Controller Properties", |ui| {
            if procedural.is_empty() {
                ui.label("No procedural controllers");
            }
            for t in &procedural {
                let name = app.state.scene.node(t.node).map(|n| n.name.clone()).unwrap_or_default();
                let kind = loom_scene::tracks::read(&app.state.scene, t).map(|p| p.controller_name(loom_scene::tracks::Role::of(t))).unwrap_or_default();
                if ui.button(format!("{name}: {} ({kind})", t.name)).clicked() {
                    run(app, Command::ControllerProperties { id: t.node.0, track: t.name.clone() });
                    ui.close_menu();
                }
            }
        });
        ui.separator();
        // Delete Key: one keyed track at this frame, or All of them.
        ui.menu_button("Delete Key", |ui| {
            if keyed.is_empty() {
                ui.label("No keys at this frame");
            }
            for (t, c) in &keyed {
                let name = app.state.scene.node(t.node).map(|n| n.name.clone()).unwrap_or_default();
                let axis = if t.ty == loom_scene::param::ParamType::Vec3 { [" X", " Y", " Z"][*c as usize % 3] } else { "" };
                if ui.button(format!("{name}: {}{axis}", t.name)).clicked() {
                    run(app, Command::TrackViewSelectKeys { keys: vec![loom_commands::track_view::KeyArg { id: t.node.0, track: t.name.clone(), comp: *c, time: at }], op: loom_commands::SelectOp::Replace });
                    run(app, Command::TrackViewDeleteKeys);
                    ui.close_menu();
                }
            }
            if ui.add_enabled(!keyed.is_empty(), egui::Button::new("All")).clicked() {
                run(app, Command::DeleteKeys { from: at, to: at });
                ui.close_menu();
            }
        });
        let sel = app.track_bar.selected.clone();
        if ui.add_enabled(!sel.is_empty(), egui::Button::new("Delete Selected Keys")).clicked() {
            for s in sel {
                run(app, Command::DeleteKeys { from: s, to: s });
            }
            app.track_bar.selected.clear();
            ui.close_menu();
        }
        ui.menu_button("Filter", |ui| {
            for (label, f) in [("All Keys", TrackBarFilter::AllKeys), ("All Transform Keys", TrackBarFilter::AllTransformKeys), ("Current Transform", TrackBarFilter::CurrentTransform), ("Object", TrackBarFilter::Object), ("Material", TrackBarFilter::Material)] {
                if ui.radio(app.state.track_bar_filter == f, label).clicked() {
                    run(app, Command::SetTrackBarFilter { filter: f });
                    ui.close_menu();
                }
            }
            ui.separator();
            let mut on = app.state.track_bar_keyable_only;
            if ui.checkbox(&mut on, "Keyable Tracks Only").clicked() {
                run(app, Command::TrackBarKeyableOnlyToggle);
                ui.close_menu();
            }
            for (label, on, c) in [
                ("Parameter Collector Keys", app.state.track_bar_collector_keys, Command::TrackBarCollectorKeysToggle),
                ("List Controller – Active Only", app.state.track_bar_list_active_only, Command::TrackBarListActiveOnlyToggle),
                ("List Controller – Hide Weights", app.state.track_bar_list_hide_weights, Command::TrackBarListHideWeightsToggle),
                ("Layer Controller – Active Only", app.state.track_bar_layer_active_only, Command::TrackBarLayerActiveOnlyToggle),
                ("Layer Controller – Hide Weights", app.state.track_bar_layer_hide_weights, Command::TrackBarLayerHideWeightsToggle),
            ] {
                let mut on = on;
                if ui.checkbox(&mut on, label).clicked() {
                    run(app, c);
                    ui.close_menu();
                }
            }
        });
        ui.menu_button("Configure", |ui| {
            let mut on = app.state.track_bar_frame_numbers;
            if ui.checkbox(&mut on, "Show Frame Numbers").clicked() {
                run(app, Command::TrackBarShowFrameNumbersToggle);
                ui.close_menu();
            }
            let mut on = app.state.track_bar_selection_range;
            if ui.checkbox(&mut on, "Show Selection Range").clicked() {
                run(app, Command::TrackBarShowSelectionRangeToggle);
                ui.close_menu();
            }
            let mut on = app.state.track_bar_snap_frames;
            if ui.checkbox(&mut on, "Snap to Frames").clicked() {
                run(app, Command::TrackBarSnapToFramesToggle);
                ui.close_menu();
            }
        });
        ui.separator();
        if ui.button("Create Key...").clicked() {
            app.track_bar.create_key = Some(CreateKeyDialog::new(frame, at_frame));
            ui.close_menu();
        }
        if ui.button(format!("Go to Time ({at_frame})")).clicked() {
            run(app, Command::SetFrame { frame: at_frame });
            ui.close_menu();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thumb_stays_inside_the_track_and_round_trips() {
        let track = egui::Rect::from_min_size(egui::pos2(20.0, 0.0), egui::vec2(800.0, 18.0));
        assert_eq!(thumb_rect(track, 0, (0, 100)).min.x, track.min.x);
        assert_eq!(thumb_rect(track, 100, (0, 100)).max.x, track.max.x);
        for f in [0, 1, 37, 99, 100] {
            assert_eq!(frame_at(track, thumb_rect(track, f, (0, 100)).center().x, (0, 100)), f);
        }
    }
}
