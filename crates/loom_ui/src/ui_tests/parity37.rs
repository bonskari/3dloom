//! The parity37 round: the Parameter Collector window.

use super::*;
use egui::accesskit::Role;
use loom_scene::NodeId;

fn window_rect(h: &Harness, id: egui::Id) -> egui::Rect {
    h.ctx.memory(|m| m.area_rect(id)).unwrap_or_else(|| panic!("window {id:?} is shown"))
}

fn pc(h: &Harness) -> egui::Rect {
    window_rect(h, egui::Id::new("Parameter Collector"))
}

/// Types `text` into the spinner at `r` (select all, type, Enter).
fn type_into(h: &mut Harness, r: egui::Rect, text: &str) {
    h.click(r.center());
    h.mods = egui::Modifiers::COMMAND;
    h.key(egui::Key::A);
    h.mods = egui::Modifiers::NONE;
    h.run(vec![egui::Event::Text(text.into())]);
    h.key(egui::Key::Enter);
    h.frames(2);
}

/// Clicks a button of the collector window (toolbar or menu bar) by its text.
fn pc_button(h: &mut Harness, label: &str) {
    let w = pc(h);
    let r = h.find_all(Role::Button, label).into_iter().find(|r| w.contains(r.center())).unwrap_or_else(|| panic!("no {label:?} in the collector"));
    h.click(r.center());
}

/// Opens one of the collector's menus and clicks an entry.
fn pc_menu(h: &mut Harness, menu: &str, item: &str) {
    pc_button(h, menu);
    h.frames(1);
    let r = h.find(Role::Button, item);
    h.click(r.center());
    h.frames(1);
}

/// Animation > Parameter Collector... from the main menu bar.
fn open_collector(h: &mut Harness) {
    h.click(h.find(Role::Button, "Animation").center());
    h.frames(1);
    h.click(h.find(Role::Button, "Parameter Collector...").center());
    h.frames(2);
    assert!(h.app.state.parameter_collector_open);
}

/// Track View Pick: expands `object`, highlights `params`, OK.
fn pick(h: &mut Harness, object: &str, params: &[&str]) {
    let w = window_rect(h, egui::Id::new("collector_pick"));
    h.click(h.text_rect(&format!("+ {object}"), w).expect("the object in Track View Pick").center());
    for p in params {
        let w = window_rect(h, egui::Id::new("collector_pick"));
        h.click(h.text_rect(p, w).unwrap_or_else(|| panic!("{p} in Track View Pick")).center());
    }
    let w = window_rect(h, egui::Id::new("collector_pick"));
    h.click(h.text_rect("OK", w).unwrap().center());
    h.frames(2);
}

/// The Select Parameter button left of a collected parameter's name.
fn select_button(h: &Harness, label: &str) -> egui::Rect {
    let w = pc(h);
    let l = h.find_all(Role::Label, label).into_iter().find(|r| w.contains(r.center())).unwrap_or_else(|| panic!("{label} in the collector"));
    h.widgets
        .iter()
        .filter(|(r, _, b)| *r == Role::Button && b.max.x <= l.min.x + 1.0 && (b.center().y - l.center().y).abs() < l.height())
        .max_by(|a, b| a.2.min.x.total_cmp(&b.2.min.x))
        .map(|w| w.2)
        .expect("the Select Parameter button")
}

fn sphere(h: &mut Harness, x: f32) -> NodeId {
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Sphere, position: [x, 0.0, 0.0], size: [10.0; 3] });
    *h.app.state.selection.iter().next().unwrap()
}

fn pos(h: &Harness, id: NodeId) -> glam::Vec3 {
    h.app.state.scene.node(id).unwrap().transform.position.get()
}

/// The reference's exercise by hand: Add To New Rollout picks X Position
/// in Track View Pick (a rollout "Parameters 1"), Add To Selected Rollout
/// adds Y and Z; with all three selected and Multiple Edits on, typing in
/// one spinner moves all three; Relative adds what is typed and shows 0
/// again afterwards.
#[test]
fn parameter_collector_multiple_edits_and_relative() {
    let mut h = Harness::new();
    let a = sphere(&mut h, 0.0);
    open_collector(&mut h);
    pc_button(&mut h, "Add to New Rollout");
    let name = h.app.state.scene.node(a).unwrap().name.clone();
    pick(&mut h, &name, &["Position X"]);
    assert!(h.text_rect("> Parameters 1 <", pc(&h)).is_some(), "a new, selected rollout");
    pc_button(&mut h, "Add to Selected Rollout");
    let name = h.app.state.scene.node(a).unwrap().name.clone();
    pick(&mut h, &name, &["Position Y", "Position Z"]);
    let c = h.app.state.scene.collector.current().unwrap();
    assert_eq!(c.rollouts[0].params.iter().map(|p| p.param.as_str()).collect::<Vec<_>>(), ["Position X", "Position Y", "Position Z"]);
    for p in ["Position X", "Position Y", "Position Z"] {
        let b = select_button(&h, p);
        h.click(b.center());
    }
    assert_eq!(h.app.state.scene.collector.current().unwrap().selected().count(), 3);
    // All three to 0 first, as the exercise does.
    pc_button(&mut h, "Reset Selected");
    assert_eq!(pos(&h, a), glam::Vec3::ZERO);
    pc_button(&mut h, "Multiple Edits");
    assert!(h.app.state.collector_multiple_edits);
    let y = h.spinner_after("Position Y");
    type_into(&mut h, y, "30");
    assert_eq!(pos(&h, a), glam::Vec3::splat(30.0), "all three move by the same amount");
    pc_button(&mut h, "Absolute");
    assert!(h.app.state.collector_relative, "Relative mode");
    let y = h.spinner_after("Position Y");
    type_into(&mut h, y, "0.65");
    assert!((pos(&h, a) - glam::Vec3::splat(30.65)).length() < 1e-3, "{}", pos(&h, a));
    // The spinner is back at 0: another 1 adds a whole 1.
    let y = h.spinner_after("Position Y");
    type_into(&mut h, y, "1");
    assert!((pos(&h, a) - glam::Vec3::splat(31.65)).length() < 1e-3, "{}", pos(&h, a));
    pc_button(&mut h, "Relative");
    assert!(!h.app.state.collector_relative, "Absolute again");
}

/// The menu bar and the rollouts: Rollout > New Rollout adds "Parameters
/// 2"; dragging its title bar above the first moves it; a click on a title
/// collapses it; Edit > Select All; Collection > Show Keys in Track Bar; a
/// name typed in the name field names the collection and New starts an
/// empty one.
#[test]
fn parameter_collector_menus_and_rollouts() {
    let mut h = Harness::new();
    let a = sphere(&mut h, 0.0);
    open_collector(&mut h);
    pc_button(&mut h, "Add to New Rollout");
    let name = h.app.state.scene.node(a).unwrap().name.clone();
    pick(&mut h, &name, &["Position X"]);
    pc_menu(&mut h, "Rollout", "New Rollout");
    let names = |h: &Harness| h.app.state.scene.collector.current().unwrap().rollouts.iter().map(|r| r.name.clone()).collect::<Vec<_>>();
    assert_eq!(names(&h), ["Parameters 1", "Parameters 2"]);
    let second = h.text_rect("> Parameters 2 <", pc(&h)).expect("the new rollout, selected");
    let first = h.text_rect("Parameters 1", pc(&h)).unwrap();
    h.drag(second.center(), egui::pos2(first.center().x, first.top() - 4.0));
    h.frames(2);
    assert_eq!(names(&h), ["Parameters 2", "Parameters 1"], "dragged above");
    let first = h.text_rect("Parameters 1", pc(&h)).unwrap();
    h.click(first.center());
    assert!(!h.app.state.scene.collector.current().unwrap().rollouts[1].open, "collapsed");
    pc_menu(&mut h, "Edit", "Select All");
    assert_eq!(h.app.state.scene.collector.current().unwrap().selected().count(), 1);
    pc_menu(&mut h, "Collection", "Show Keys in Track Bar");
    assert!(h.app.state.collector_track_bar.show);
    // The name field: Enter names the collection; then New empties the window.
    let field = h.text_rect("Collection name", pc(&h)).expect("the empty name field's hint");
    h.click(field.center());
    h.run(vec![egui::Event::Text("Hand".into())]);
    h.key(egui::Key::Enter);
    h.frames(2);
    assert_eq!(h.app.state.scene.collector.current().unwrap().name, "Hand");
    pc_button(&mut h, "New");
    let c = h.app.state.scene.collector.current().unwrap();
    assert!(c.name.is_empty() && c.rollouts.is_empty(), "a new, empty collection");
}

/// With Auto Key on, Key Selected keys the selected parameter only; its
/// Properties button opens Key Info for that key, beside the collector.
#[test]
fn parameter_collector_key_selected_and_properties() {
    let mut h = Harness::new();
    h.app.state.prefs.auto_key_default_frame = false;
    let a = sphere(&mut h, 0.0);
    h.cmd(Command::CollectorAddParameters { params: vec![loom_commands::collector::ParamArg { id: a.0, param: "Position X".into() }, loom_commands::collector::ParamArg { id: a.0, param: "Position Y".into() }], new_rollout: true });
    open_collector(&mut h);
    h.cmd(Command::AutoKeyModeToggle);
    h.cmd(Command::SetFrame { frame: 10 });
    let b = select_button(&h, "Position Y");
    h.click(b.center());
    pc_button(&mut h, "Key Selected");
    let k = h.app.state.scene.node(a).unwrap().transform.position.keys().expect("keyed").clone();
    assert!(k.tracks[1].key_at(10.0).is_some() && k.tracks[0].keys.is_empty(), "only Y keyed");
    // Y's Properties button (the one on its row).
    let l = h.find(Role::Label, "Position Y");
    let props = h.find_all(Role::Button, "...").into_iter().find(|r| (r.center().y - l.center().y).abs() < l.height()).expect("Y's Properties button");
    h.click(props.center());
    h.frames(2);
    assert_eq!(h.app.state.dialog, Some(loom_commands::Dialog::KeyInfo), "Key Info opens");
    assert!(h.app.state.parameter_collector_open, "beside the collector");
    let sel = &h.app.state.track_view.selected_keys;
    assert!(sel.len() == 1 && sel[0].comp == 1 && sel[0].time == 10.0, "Y's key at 10");
}

/// Collection > Put to Object...: highlight an object, Pick; Get from
/// Object... brings the stored collection back after Delete All.
#[test]
fn parameter_collector_put_and_get_from_object() {
    let mut h = Harness::new();
    let a = sphere(&mut h, 0.0);
    let holder = sphere(&mut h, 40.0);
    h.cmd(Command::CollectorAddParameters { params: vec![loom_commands::collector::ParamArg { id: a.0, param: "Position X".into() }], new_rollout: true });
    open_collector(&mut h);
    pc_menu(&mut h, "Collection", "Put to Object...");
    let w = window_rect(&h, egui::Id::new("collector_object"));
    let holder_name = h.app.state.scene.node(holder).unwrap().name.clone();
    h.click(h.text_rect(&holder_name, w).expect("the object in the list").center());
    let w = window_rect(&h, egui::Id::new("collector_object"));
    h.click(h.text_rect("Pick", w).unwrap().center());
    h.frames(2);
    assert_eq!(h.app.state.scene.node(holder).unwrap().collections.len(), 1);
    pc_button(&mut h, "Delete All");
    assert!(h.app.state.scene.collector.current().unwrap().rollouts.is_empty());
    pc_menu(&mut h, "Collection", "Get from Object...");
    let w = window_rect(&h, egui::Id::new("collector_object"));
    h.click(h.text_rect(&format!("{holder_name}: (unnamed)"), w).expect("the stored collection").center());
    let w = window_rect(&h, egui::Id::new("collector_object"));
    h.click(h.text_rect("Pick", w).unwrap().center());
    h.frames(2);
    let c = h.app.state.scene.collector.current().unwrap();
    assert_eq!(c.rollouts[0].params[0].param, "Position X");
    assert!(h.text_rect("Position X", pc(&h)).is_some(), "shown again");
}

/// Utilities > Collapse with Boolean Subtraction takes the objects in pick
/// order: the box clicked first keeps its place and loses what the box
/// Ctrl+clicked after it covers.
#[test]
fn collapse_utility_subtracts_from_the_first_picked_object() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1600.0));
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [0.0; 3], size: [10.0; 3] });
    let a = *h.app.state.selection.iter().next().unwrap();
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [5.0, 0.0, 0.0], size: [10.0; 3] });
    let b = *h.app.state.selection.iter().next().unwrap();
    h.cmd(Command::SelectNodes { ids: vec![], op: loom_commands::SelectOp::Replace });
    framed(&mut h);
    // B first (its top face beyond A), then A with Ctrl.
    h.click(h.screen_of(Vec3::new(8.5, 3.0, 10.0)));
    assert_eq!(h.app.state.selection.iter().copied().collect::<Vec<_>>(), vec![b], "the click picks B");
    h.mods = egui::Modifiers::CTRL;
    h.click(h.screen_of(Vec3::new(-3.5, 3.0, 10.0)));
    h.mods = egui::Modifiers::NONE;
    assert_eq!(h.app.state.selection.len(), 2, "Ctrl adds A");
    h.app.panel_tab = crate::Tab::Utilities;
    h.frames(2);
    h.click_widget("Collapse");
    h.frames(2);
    h.click(h.find(Role::RadioButton, "Boolean").center());
    h.click(h.find(Role::RadioButton, "Subtraction").center());
    h.click(h.find(Role::Button, "Collapse Selected").center());
    h.frames(2);
    assert!(h.app.state.scene.node(a).is_none(), "A went into B");
    let n = h.app.state.scene.node(b).expect("B is the result");
    let xs: Vec<f32> = n.object.mesh().vertices().iter().map(|v| v.position.x).collect();
    // B's mesh is local to its pivot at x = 5: A covered the local x < 0 half.
    assert!(xs.iter().all(|x| *x >= -1e-3), "A was cut away from B: {xs:?}");
}

/// A lens curve dialog's Bezier point shows two handles when selected;
/// dragging one sets the slope the curve passes through the point with (one
/// undo step), the other handle staying in line.
#[test]
fn lens_curve_bezier_handle_drag_sets_the_slope() {
    use crate::ui_tests::parity36::{graph_rect, open_radial_falloff, point_on_screen};
    let mut h = Harness::new();
    open_radial_falloff(&mut h);
    let cw = window_rect(&h, egui::Id::new("lens_curve_window"));
    // Add Point's flyout (the second arrow) > Add Bezier Point, then a click in the graph.
    let arrows: Vec<egui::Rect> = h.find_all(Role::Button, crate::icons::DOWN).into_iter().filter(|r| cw.contains(r.center())).collect();
    h.click(arrows.iter().max_by(|a, b| a.left().total_cmp(&b.left())).unwrap().center());
    h.frames(2);
    h.click(h.find(Role::Button, "Add Bezier Point").center());
    h.frames(2);
    let g = graph_rect(&h, window_rect(&h, egui::Id::new("lens_curve_window")));
    h.click(g.center());
    h.frames(2);
    let curves = |h: &Harness| {
        let loom_scene::environment::EffectKind::Glow(g) = &h.app.state.scene.environment.effects[0].kind else { panic!("Lens Effects") };
        g.ring.curves.clone()
    };
    assert_eq!(curves(&h).radial_falloff_bezier, vec![false, true, false]);
    // Back to Move: the selected Bezier point shows its handles (outlined circles).
    h.click(h.find(Role::Button, "Move").center());
    h.frames(2);
    fn handles(s: &egui::Shape, out: &mut Vec<egui::Pos2>) {
        match s {
            egui::Shape::Vec(v) => v.iter().for_each(|s| handles(s, out)),
            egui::Shape::Circle(c) if c.fill == egui::Color32::TRANSPARENT && c.stroke.color == egui::Color32::from_rgb(120, 200, 255) => out.push(c.center),
            _ => {}
        }
    }
    let mut ends = Vec::new();
    h.shapes.iter().for_each(|c| handles(&c.shape, &mut ends));
    assert_eq!(ends.len(), 2, "two handles: {ends:?}");
    let p = point_on_screen(&h, window_rect(&h, egui::Id::new("lens_curve_window")));
    let right = *ends.iter().max_by(|a, b| a.x.total_cmp(&b.x)).unwrap();
    // The handle rises to level with the point: the curve goes through it flat.
    h.drag(right, egui::pos2(right.x, p.y));
    h.frames(2);
    let c = curves(&h);
    let s = c.radial_falloff_slopes.get(1).copied().flatten().expect("the point has a handle slope");
    assert!(s.abs() < 0.05, "flat through the point: {s}");
    let x = c.radial_falloff[1][0];
    let near = loom_scene::environment::LensCurves::at_curve(&c.radial_falloff, &c.radial_falloff_bezier, &c.radial_falloff_slopes, x + 0.01);
    assert!((near - c.radial_falloff[1][1]).abs() < 0.005, "level just past the point: {near}");
    h.cmd(Command::UndoSceneOperation);
    assert!(curves(&h).radial_falloff_slopes.iter().all(|s| s.is_none()), "one undo step");
}
