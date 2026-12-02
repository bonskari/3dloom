//! Animation > Parameter Collector (Alt+2): a window of its own (Key Info
//! and the other dialogs open beside it) with the Collection / Edit /
//! Parameters / Rollout menu bar, the toolbar, and the current collection's
//! rollouts of parameters. Every change is a command.

use crate::LoomApp;
use eframe::egui;
use loom_commands::collector::{self, ParamArg};
use loom_commands::Command;
use loom_scene::collector::ParamCollection;
use loom_scene::NodeId;

/// Put / Link / Get / Remove: the object dialog the Collection menu opens.
#[derive(Clone, Copy, PartialEq)]
enum ObjectOp {
    Put,
    Link,
    Get,
    Remove,
}

impl ObjectOp {
    fn title(self) -> &'static str {
        match self {
            ObjectOp::Put => "Put To Object",
            ObjectOp::Link => "Link To Object",
            ObjectOp::Get => "Get From Object",
            ObjectOp::Remove => "Remove From Object",
        }
    }
}

/// The Notes dialog: one parameter (rollout, index) or the selected ones.
#[derive(Clone, PartialEq)]
struct Notes {
    one: Option<(u32, u32)>,
    param: String,
    name: String,
    url: String,
    notes: String,
}

/// The window's own state between frames.
#[derive(Clone, Default)]
struct Form {
    /// The collection name being typed.
    name: Option<String>,
    /// Track View Pick: add to a new rollout, the expanded objects and the highlighted parameters.
    pick: Option<(bool, Vec<u64>, Vec<(u64, String)>)>,
    /// Rename Rollout: the name being typed.
    rename: Option<String>,
    /// The object dialog and the highlighted object (and stored collection).
    object: Option<(ObjectOp, Option<(u64, usize)>)>,
    notes: Option<Notes>,
    /// Relative mode: the offset shown by the spinner being dragged or typed in.
    rel: Option<((usize, usize), f32)>,
}

fn form_id() -> egui::Id {
    egui::Id::new("parameter_collector_form")
}

fn run(app: &mut LoomApp, c: Command) -> bool {
    match app.dispatch(c) {
        Ok(_) => true,
        Err(e) => {
            app.state.status_prompt = e;
            false
        }
    }
}

/// A menu entry; true when clicked (the menu closes).
fn entry(ui: &mut egui::Ui, label: &str, enabled: bool) -> bool {
    let c = ui.add_enabled(enabled, egui::Button::new(label)).clicked();
    if c {
        ui.close_menu();
    }
    c
}

/// A toggle entry: a check mark shows its state.
fn check(ui: &mut egui::Ui, label: &str, on: bool) -> bool {
    let text = if on { format!("\u{2714} {label}") } else { format!("    {label}") };
    entry(ui, &text, true)
}

fn node_name(app: &LoomApp, id: NodeId) -> String {
    app.state.scene.node(id).map(|n| n.name.clone()).unwrap_or_default()
}

pub fn show(ctx: &egui::Context, app: &mut LoomApp, open: &mut bool) {
    let mut f: Form = ctx.data(|d| d.get_temp(form_id())).unwrap_or_default();
    egui::Window::new("Parameter Collector").open(open).resizable(true).default_width(460.0).show(ctx, |ui| {
        menu_bar(ui, app, &mut f);
        toolbar(ui, app, &mut f);
        ui.separator();
        egui::ScrollArea::vertical().max_height(420.0).auto_shrink([false, true]).show(ui, |ui| rollouts(ui, app, &mut f));
    });
    pick_dialog(ctx, app, &mut f);
    rename_dialog(ctx, app, &mut f);
    object_dialog(ctx, app, &mut f);
    notes_dialog(ctx, app, &mut f);
    ctx.data_mut(|d| d.insert_temp(form_id(), f));
}

fn current(app: &LoomApp) -> ParamCollection {
    app.state.scene.collector.current().cloned().unwrap_or_default()
}

fn menu_bar(ui: &mut egui::Ui, app: &mut LoomApp, f: &mut Form) {
    let c = current(app);
    let named = !c.name.is_empty();
    let rollout = c.selected_rollout.is_some();
    let any_selected = c.selected().next().is_some();
    let auto_key = app.state.auto_key;
    egui::menu::bar(ui, |ui| {
        ui.menu_button("Collection", |ui| {
            if entry(ui, "New Collection", named) {
                run(app, Command::CollectorNewCollection);
            }
            if entry(ui, "Duplicate Collection", named) {
                run(app, Command::CollectorDuplicateCollection);
            }
            if entry(ui, "Delete Collection", named) {
                run(app, Command::CollectorDeleteCollection);
            }
            ui.separator();
            let tb = app.state.collector_track_bar;
            for (label, option, on) in [
                ("Show Keys in Track Bar", "show", tb.show),
                ("Isolate Keys in Track Bar", "isolate", tb.isolate),
                ("Show Selected Keys in Track Bar", "show_selected", tb.show_selected),
                ("Isolate Selected Keys in Track Bar", "isolate_selected", tb.isolate_selected),
            ] {
                if check(ui, label, on) {
                    run(app, Command::CollectorTrackBarKeys { option: option.into(), on: !on });
                }
            }
            ui.separator();
            for op in [ObjectOp::Put, ObjectOp::Link, ObjectOp::Get, ObjectOp::Remove] {
                let label = match op {
                    ObjectOp::Put => "Put to Object...",
                    ObjectOp::Link => "Link to Object...",
                    ObjectOp::Get => "Get from Object...",
                    ObjectOp::Remove => "Remove from Object...",
                };
                if entry(ui, label, true) {
                    f.object = Some((op, None));
                }
            }
        });
        ui.menu_button("Edit", |ui| {
            if entry(ui, "Select All", true) {
                run(app, Command::CollectorSelect { mode: "all".into() });
            }
            if entry(ui, "Select All Rollout", rollout) {
                run(app, Command::CollectorSelect { mode: "rollout".into() });
            }
            if entry(ui, "Select None", true) {
                run(app, Command::CollectorSelect { mode: "none".into() });
            }
            if entry(ui, "Select Invert", true) {
                run(app, Command::CollectorSelect { mode: "invert".into() });
            }
            ui.separator();
            if entry(ui, "Delete Selected", any_selected) {
                run(app, Command::CollectorDeleteSelected);
            }
            if entry(ui, "Delete All", true) {
                run(app, Command::CollectorDeleteAll);
            }
            ui.separator();
            let (multi, rel) = (app.state.collector_multiple_edits, app.state.collector_relative);
            if check(ui, "Multiple Edits", multi) {
                run(app, Command::CollectorSetMode { multiple_edits: Some(!multi), relative: None });
            }
            if check(ui, "Absolute/Relative", rel) {
                run(app, Command::CollectorSetMode { multiple_edits: None, relative: Some(!rel) });
            }
            ui.separator();
            if entry(ui, "Edit Notes...", any_selected) {
                if let Some(p) = c.selected().next() {
                    f.notes = Some(Notes { one: None, param: p.param.clone(), name: p.display_name.clone(), url: p.url.clone(), notes: p.notes.clone() });
                }
            }
        });
        ui.menu_button("Parameters", |ui| {
            if entry(ui, "Add to Selected...", rollout) {
                f.pick = Some((false, Vec::new(), Vec::new()));
            }
            if entry(ui, "Add to New Rollout...", true) {
                f.pick = Some((true, Vec::new(), Vec::new()));
            }
            for (label, dir) in [("Move Up", "up"), ("Move Down", "down"), ("Move Up By Rollout", "up_rollout"), ("Move Down By Rollout", "down_rollout")] {
                if entry(ui, label, any_selected) {
                    run(app, Command::CollectorMoveParameters { direction: dir.into() });
                }
            }
            ui.separator();
            if entry(ui, "Key All", auto_key) {
                run(app, Command::CollectorKey { all: true });
            }
            if entry(ui, "Key Selected", auto_key && any_selected) {
                run(app, Command::CollectorKey { all: false });
            }
            if entry(ui, "Reset All", true) {
                run(app, Command::CollectorReset { all: true });
            }
            if entry(ui, "Reset Selected", any_selected) {
                run(app, Command::CollectorReset { all: false });
            }
        });
        ui.menu_button("Rollout", |ui| {
            if entry(ui, "New Rollout", true) {
                run(app, Command::CollectorNewRollout { selected_parameters: false });
            }
            if entry(ui, "New Rollout Selected Parameters", true) {
                run(app, Command::CollectorNewRollout { selected_parameters: true });
            }
            if entry(ui, "Rename Rollout...", rollout) {
                f.rename = c.selected_rollout.and_then(|r| c.rollouts.get(r)).map(|r| r.name.clone());
            }
            if entry(ui, "Delete Rollout", rollout) {
                run(app, Command::CollectorDeleteRollout { move_to: None });
            }
            if entry(ui, "Delete Rollout Move Up", rollout) {
                run(app, Command::CollectorDeleteRollout { move_to: Some("up".into()) });
            }
            if entry(ui, "Delete Rollout Move Down", rollout) {
                run(app, Command::CollectorDeleteRollout { move_to: Some("down".into()) });
            }
        });
    });
}

fn toolbar(ui: &mut egui::Ui, app: &mut LoomApp, f: &mut Form) {
    let c = current(app);
    let named = !c.name.is_empty();
    let rollout = c.selected_rollout.is_some();
    let any_selected = c.selected().next().is_some();
    ui.horizontal(|ui| {
        // The collection name: Enter names the collection (or duplicates a named one under the new name).
        let mut text = f.name.clone().unwrap_or_else(|| c.name.clone());
        let r = ui.add(egui::TextEdit::singleline(&mut text).desired_width(160.0).hint_text("Collection name"));
        if r.has_focus() {
            f.name = Some(text.clone());
        }
        if r.lost_focus() {
            if ui.input(|i| i.key_pressed(egui::Key::Enter)) && !text.trim().is_empty() && text.trim() != c.name {
                run(app, Command::CollectorNameCollection { name: text.trim().to_owned() });
            }
            f.name = None;
        }
        let list: Vec<(usize, String)> = app.state.scene.collector.collections.iter().enumerate().filter(|(_, x)| !x.name.is_empty()).map(|(i, x)| (i, x.name.clone())).collect();
        egui::ComboBox::from_id_salt("collector_collections").selected_text("").width(24.0).show_ui(ui, |ui| {
            for (i, name) in list {
                if ui.selectable_label(i == app.state.scene.collector.current, &name).clicked() {
                    run(app, Command::CollectorChooseCollection { index: i as u32 });
                }
            }
        });
        if ui.add_enabled(named, egui::Button::new("New")).on_hover_text("New Collection").clicked() {
            run(app, Command::CollectorNewCollection);
        }
        if ui.add_enabled(named, egui::Button::new("Duplicate")).on_hover_text("Duplicate Collection").clicked() {
            run(app, Command::CollectorDuplicateCollection);
        }
        if ui.add_enabled(named, egui::Button::new("Delete")).on_hover_text("Delete Collection").clicked() {
            run(app, Command::CollectorDeleteCollection);
        }
    });
    ui.horizontal_wrapped(|ui| {
        let (multi, rel) = (app.state.collector_multiple_edits, app.state.collector_relative);
        if ui.selectable_label(multi, "Multiple Edits").clicked() {
            run(app, Command::CollectorSetMode { multiple_edits: Some(!multi), relative: None });
        }
        if ui.selectable_label(rel, if rel { "Relative" } else { "Absolute" }).on_hover_text("Absolute/Relative").clicked() {
            run(app, Command::CollectorSetMode { multiple_edits: None, relative: Some(!rel) });
        }
        if ui.add_enabled(app.state.auto_key && any_selected, egui::Button::new("Key Selected")).on_disabled_hover_text("Turn on Auto Key and select parameters").clicked() {
            run(app, Command::CollectorKey { all: false });
        }
        if ui.add_enabled(any_selected, egui::Button::new("Reset Selected")).clicked() {
            run(app, Command::CollectorReset { all: false });
        }
        if ui.add_enabled(any_selected, egui::Button::new("Move Parameters Down")).clicked() {
            run(app, Command::CollectorMoveParameters { direction: "down".into() });
        }
        if ui.add_enabled(any_selected, egui::Button::new("Move Parameters Up")).clicked() {
            run(app, Command::CollectorMoveParameters { direction: "up".into() });
        }
        if ui.add_enabled(rollout, egui::Button::new("Add to Selected Rollout")).clicked() {
            f.pick = Some((false, Vec::new(), Vec::new()));
        }
        if ui.button("Add to New Rollout").clicked() {
            f.pick = Some((true, Vec::new(), Vec::new()));
        }
        if ui.add_enabled(any_selected, egui::Button::new("Delete Selected")).clicked() {
            run(app, Command::CollectorDeleteSelected);
        }
        if ui.button("Delete All").clicked() {
            run(app, Command::CollectorDeleteAll);
        }
    });
}

/// Red brackets at the corners of a value keyed at this frame.
fn key_brackets(ui: &egui::Ui, r: egui::Rect) {
    let s = egui::Stroke::new(1.5_f32, egui::Color32::from_rgb(220, 40, 40));
    let l = 4.0;
    let p = ui.painter();
    for (c, dx, dy) in [(r.left_top(), l, l), (r.right_top(), -l, l), (r.left_bottom(), l, -l), (r.right_bottom(), -l, -l)] {
        p.line_segment([c, c + egui::vec2(dx, 0.0)], s);
        p.line_segment([c, c + egui::vec2(0.0, dy)], s);
    }
}

fn rollouts(ui: &mut egui::Ui, app: &mut LoomApp, f: &mut Form) {
    let c = current(app);
    if c.rollouts.is_empty() {
        ui.weak("Add to New Rollout picks parameters from any object's tracks.");
    }
    let width = ui.available_width();
    let mut titles: Vec<egui::Rect> = Vec::new();
    let mut dropped: Option<(usize, f32)> = None;
    let frame = app.state.current_frame as f32;
    for (ri, r) in c.rollouts.iter().enumerate() {
        let selected = c.selected_rollout == Some(ri);
        // The title bar: a click expands / collapses, a drag moves the rollout.
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 20.0), egui::Sense::click_and_drag());
        let p = ui.painter();
        p.rect_filled(rect, 2.0, ui.visuals().widgets.inactive.bg_fill);
        let title = if selected { format!("> {} <", r.name) } else { r.name.clone() };
        let sign = if r.open { "-" } else { "+" };
        p.text(egui::pos2(rect.left() + 6.0, rect.center().y), egui::Align2::LEFT_CENTER, sign, egui::FontId::proportional(13.0), ui.visuals().text_color());
        p.text(rect.center(), egui::Align2::CENTER_CENTER, &title, egui::FontId::proportional(13.0), ui.visuals().strong_text_color());
        titles.push(rect);
        if resp.clicked() {
            run(app, Command::CollectorRolloutOpen { rollout: ri as u32, open: !r.open });
        }
        if resp.drag_stopped() {
            if let Some(pos) = resp.interact_pointer_pos().or_else(|| ui.ctx().pointer_latest_pos()) {
                dropped = Some((ri, pos.y));
            }
        }
        // The bar under the title selects the rollout (orange-yellow when selected).
        let (bar, bresp) = ui.allocate_exact_size(egui::vec2(width, 6.0), egui::Sense::click());
        let fill = if selected { egui::Color32::from_rgb(240, 170, 40) } else { ui.visuals().widgets.noninteractive.bg_fill };
        ui.painter().rect_filled(bar, 1.0, fill);
        if bresp.on_hover_text("Select the rollout").clicked() {
            run(app, Command::CollectorSelectRollout { rollout: ri as u32 });
        }
        if !r.open {
            continue;
        }
        for (pi, prm) in r.params.iter().enumerate() {
            let Some(n) = app.state.scene.node(prm.node) else { continue };
            let kind = collector::kind(n, &prm.param);
            let range = n.custom_attributes.iter().find(|a| a.name.eq_ignore_ascii_case(&prm.param)).map(|a| (a.min.min(a.max), a.min.max(a.max)));
            let keyed = collector::keyed_at(n, &prm.param, frame);
            let animated = collector::key_track(n, &prm.param).and_then(|(t, _)| loom_scene::tracks::read_node(n, &t)).is_some_and(|a| a.is_animated());
            let tip = format!("{} ({})", prm.param, n.name);
            // A custom attribute's own Parameter Name (Set Parameter Notes) shows until the collector gives one.
            let attr_name = n.custom_attributes.iter().find(|a| a.name.eq_ignore_ascii_case(&prm.param)).map(|a| a.display_name.clone()).unwrap_or_default();
            let label = if prm.display_name.is_empty() && !attr_name.is_empty() { attr_name } else { prm.shown_name().to_owned() };
            let value = collector::value(&app.state.scene, prm).unwrap_or(0.0);
            ui.horizontal(|ui| {
                // Select Parameter: a small check button (right-click: its Notes).
                let sel = ui.add(egui::Button::new(" ").selected(prm.selected).fill(if prm.selected { egui::Color32::from_rgb(240, 170, 40) } else { ui.visuals().widgets.inactive.weak_bg_fill }).min_size(egui::vec2(14.0, 14.0))).on_hover_text("Select Parameter (right-click: Notes)");
                if sel.clicked() {
                    run(app, Command::CollectorSelectParameter { rollout: ri as u32, index: pi as u32, on: None });
                }
                if sel.secondary_clicked() {
                    f.notes = Some(Notes { one: Some((ri as u32, pi as u32)), param: prm.param.clone(), name: prm.display_name.clone(), url: prm.url.clone(), notes: prm.notes.clone() });
                }
                ui.add_sized(egui::vec2(130.0, 18.0), egui::Label::new(label).truncate()).on_hover_text(&tip);
                let rel = app.state.collector_relative && kind != "boolean";
                let shown = if rel { f.rel.filter(|(k, _)| *k == (ri, pi)).map(|(_, v)| v).unwrap_or(0.0) } else { value };
                let mut out = None;
                let resp = match kind {
                    "boolean" => {
                        let mut b = value != 0.0;
                        let r = ui.checkbox(&mut b, "");
                        if r.changed() {
                            out = Some(if b { 1.0 } else { 0.0 });
                        }
                        r
                    }
                    "integer" => {
                        let mut i = shown.round() as i32;
                        let r = match range.filter(|_| !rel) {
                            Some((a, b)) => ui.add(crate::spinner::spin(&mut i, a.round() as i32..=b.round() as i32)),
                            None => ui.add(crate::spinner::spin(&mut i, ..)),
                        };
                        if r.changed() {
                            out = Some(i as f32);
                        }
                        r
                    }
                    _ => {
                        let mut v = shown;
                        let r = match range.filter(|_| !rel) {
                            Some((a, b)) => ui.add(crate::spinner::spin(&mut v, a..=b)),
                            None => ui.add(crate::spinner::spin(&mut v, ..)),
                        };
                        if r.changed() {
                            out = Some(v);
                        }
                        r
                    }
                };
                if keyed {
                    key_brackets(ui, resp.rect);
                }
                if let Some(v) = out {
                    // Relative: each change adds what the spinner moved since the last one.
                    let send = if rel { v - shown } else { v };
                    if rel {
                        f.rel = Some(((ri, pi), v));
                    }
                    run(app, Command::CollectorSetValue { rollout: ri as u32, index: pi as u32, value: send });
                } else if rel && !resp.dragged() && !resp.has_focus() && f.rel.is_some_and(|(k, _)| k == (ri, pi)) {
                    // Released: the shown offset goes back to 0.
                    f.rel = None;
                }
                // Properties: Key Info for the parameter's key here (else the nearest one).
                if ui.add_enabled(animated, egui::Button::new("...")).on_hover_text("Properties").clicked() {
                    if let Some(n) = app.state.scene.node(prm.node) {
                        let times = collector::key_times(n, &prm.param);
                        if let (Some((t, c)), Some(time)) = (collector::key_track(n, &prm.param), times.iter().copied().min_by(|a, b| (a - frame).abs().total_cmp(&(b - frame).abs()))) {
                            let key = loom_commands::track_view::KeyArg { id: prm.node.0, track: t.name, comp: c as u32, time };
                            if run(app, Command::TrackViewSelectKeys { keys: vec![key], op: loom_commands::SelectOp::Replace }) {
                                run(app, Command::PropertiesTrackView);
                            }
                        }
                    }
                }
            });
        }
    }
    // A dropped title bar: the rollout goes where it was let go.
    if let Some((from, y)) = dropped {
        let to = titles.iter().enumerate().filter(|(i, r)| *i != from && r.center().y < y).count();
        if to != from {
            run(app, Command::CollectorMoveRollout { from: from as u32, to: to as u32 });
        }
    }
}

/// Track View Pick: the objects and their single-value tracks; click to
/// highlight several, OK adds them.
fn pick_dialog(ctx: &egui::Context, app: &mut LoomApp, f: &mut Form) {
    let Some((new_rollout, mut expanded, mut picked)) = f.pick.clone() else { return };
    let (mut ok, mut cancel) = (false, false);
    let mut nodes: Vec<(u64, String)> = app.state.scene.nodes().map(|n| (n.id.0, n.name.clone())).collect();
    nodes.sort_by(|a, b| a.1.cmp(&b.1));
    egui::Window::new("Track View Pick").id(egui::Id::new("collector_pick")).collapsible(false).default_width(280.0).show(ctx, |ui| {
        egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
            for (nid, name) in &nodes {
                let open = expanded.contains(nid);
                if ui.selectable_label(open, format!("{} {name}", if open { "-" } else { "+" })).clicked() {
                    if open {
                        expanded.retain(|x| x != nid);
                    } else {
                        expanded.push(*nid);
                    }
                }
                if !open {
                    continue;
                }
                let params = app.state.scene.node(NodeId(*nid)).map(loom_commands::extras::reaction_parameters).unwrap_or_default();
                for p in params {
                    ui.horizontal(|ui| {
                        ui.add_space(16.0);
                        let key = (*nid, p.clone());
                        let on = picked.contains(&key);
                        if ui.selectable_label(on, &p).clicked() {
                            if on {
                                picked.retain(|x| *x != key);
                            } else {
                                picked.push(key);
                            }
                        }
                    });
                }
            }
        });
        ui.horizontal(|ui| {
            ok = ui.add_enabled(!picked.is_empty(), egui::Button::new("OK")).clicked();
            cancel = ui.button("Cancel").clicked();
        });
    });
    f.pick = Some((new_rollout, expanded, picked.clone()));
    if ok {
        let params = picked.into_iter().map(|(id, param)| ParamArg { id, param }).collect();
        if run(app, Command::CollectorAddParameters { params, new_rollout }) {
            f.pick = None;
        }
    }
    if cancel {
        f.pick = None;
    }
}

fn rename_dialog(ctx: &egui::Context, app: &mut LoomApp, f: &mut Form) {
    let Some(mut name) = f.rename.clone() else { return };
    let (mut ok, mut cancel) = (false, false);
    egui::Window::new("Rename Rollout").id(egui::Id::new("collector_rename")).collapsible(false).resizable(false).show(ctx, |ui| {
        let r = ui.add(egui::TextEdit::singleline(&mut name).desired_width(200.0));
        ok = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        ui.horizontal(|ui| {
            ok |= ui.button("OK").clicked();
            cancel = ui.button("Cancel").clicked();
        });
    });
    f.rename = Some(name.clone());
    if (ok && run(app, Command::CollectorRenameRollout { name })) || cancel {
        f.rename = None;
    }
}

/// Put To / Link To Object: highlight an object, then Pick. Get From /
/// Remove From Object: highlight a collection stored on an object, then Pick.
fn object_dialog(ctx: &egui::Context, app: &mut LoomApp, f: &mut Form) {
    let Some((op, mut hl)) = f.object else { return };
    let (mut pick, mut cancel) = (false, false);
    let stored = matches!(op, ObjectOp::Get | ObjectOp::Remove);
    let mut rows: Vec<(u64, usize, String)> = Vec::new();
    let mut nodes: Vec<&loom_scene::Node> = app.state.scene.nodes().collect();
    nodes.sort_by(|a, b| a.name.cmp(&b.name));
    for n in nodes {
        if stored {
            for (i, c) in n.collections.iter().enumerate() {
                let cname = if c.name.is_empty() { "(unnamed)" } else { c.name.as_str() };
                rows.push((n.id.0, i, format!("{}: {cname}", n.name)));
            }
        } else {
            rows.push((n.id.0, 0, n.name.clone()));
        }
    }
    egui::Window::new(op.title()).id(egui::Id::new("collector_object")).collapsible(false).default_width(240.0).show(ctx, |ui| {
        if let (ObjectOp::Link, Some(l)) = (op, app.state.scene.collector.link) {
            ui.weak(format!("Linked to {}", node_name(app, l)));
        }
        if rows.is_empty() {
            ui.weak(if stored { "No object holds a collection." } else { "The scene has no objects." });
        }
        egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
            for (id, i, label) in &rows {
                if ui.selectable_label(hl == Some((*id, *i)), label).clicked() {
                    hl = Some((*id, *i));
                }
            }
        });
        ui.horizontal(|ui| {
            pick = ui.add_enabled(hl.is_some(), egui::Button::new("Pick")).clicked();
            cancel = ui.button("Cancel").clicked();
        });
    });
    f.object = Some((op, hl));
    if pick {
        if let Some((id, index)) = hl {
            let c = match op {
                ObjectOp::Put => Command::CollectorPutToObject { id, link: false },
                ObjectOp::Link => Command::CollectorPutToObject { id, link: true },
                ObjectOp::Get => Command::CollectorGetFromObject { id, index: index as u32 },
                ObjectOp::Remove => Command::CollectorRemoveFromObject { id, index: index as u32 },
            };
            if run(app, c) {
                f.object = None;
            }
        }
    }
    if cancel {
        f.object = None;
    }
}

/// Notes: Parameter Name (shown in the collector instead of the track's
/// name), URL with Go, and Notes, for one parameter or all selected ones. A
/// field's text is kept when it loses the focus or the dialog closes.
fn notes_dialog(ctx: &egui::Context, app: &mut LoomApp, f: &mut Form) {
    let Some(mut n) = f.notes.clone() else { return };
    let mut open = true;
    let mut commit = false;
    egui::Window::new("Notes").id(egui::Id::new("parameter_collector_notes")).open(&mut open).resizable(false).collapsible(false).show(ctx, |ui| {
        ui.label("Parameter Name:");
        commit |= ui.add(egui::TextEdit::singleline(&mut n.name).desired_width(260.0).hint_text(n.param.as_str())).lost_focus();
        ui.label("URL:");
        ui.horizontal(|ui| {
            commit |= ui.add(egui::TextEdit::singleline(&mut n.url).desired_width(220.0)).lost_focus();
            if ui.add_enabled(!n.url.trim().is_empty(), egui::Button::new("Go")).clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(n.url.trim()));
            }
        });
        ui.label("Notes:");
        commit |= ui.add(egui::TextEdit::multiline(&mut n.notes).desired_width(260.0).desired_rows(4)).lost_focus();
    });
    if commit || !open {
        run(app, Command::CollectorSetNotes { rollout: n.one.map(|o| o.0), index: n.one.map(|o| o.1), display_name: Some(n.name.clone()), url: Some(n.url.clone()), notes: Some(n.notes.clone()) });
    }
    f.notes = open.then_some(n);
}
