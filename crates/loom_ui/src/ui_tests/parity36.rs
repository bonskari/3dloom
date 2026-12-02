//! The parity36 round.

use super::*;
use crate::dialogs::environment::TITLE as ENV_TITLE;
use egui::accesskit::Role;
use loom_scene::environment::EffectKind;
use loom_scene::ObjectKind;

fn window_rect(h: &Harness, id: egui::Id) -> egui::Rect {
    h.ctx.memory(|m| m.area_rect(id)).unwrap_or_else(|| panic!("window {id:?} is shown"))
}

fn geometry(h: &Harness) -> Vec<loom_scene::NodeId> {
    h.app.state.scene.nodes().filter(|n| !n.object.is_helper() && !n.object.is_shape()).map(|n| n.id).collect()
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

/// Utilities > Collapse with Mesh > Boolean > Subtraction: two overlapping
/// boxes become one Editable Mesh, the first minus the second; one undo
/// step brings both back.
#[test]
fn collapse_utility_boolean_subtraction_makes_one_editable_mesh() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1600.0));
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [0.0; 3], size: [10.0; 3] });
    let a = *h.app.state.selection.iter().next().unwrap();
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [5.0, 0.0, 0.0], size: [10.0; 3] });
    let b = *h.app.state.selection.iter().next().unwrap();
    h.cmd(Command::SelectNodes { ids: vec![a.0, b.0], op: loom_commands::SelectOp::Replace });
    h.app.panel_tab = crate::Tab::Utilities;
    h.frames(2);
    h.click_widget("Collapse");
    h.frames(2);
    assert_eq!(h.app.utility, crate::command_panel::utilities::Utility::Collapse);
    assert!(!h.text_rects("2 Objects Selected.").is_empty(), "the Selected Object line");
    h.click(h.find(Role::RadioButton, "Boolean").center());
    h.click(h.find(Role::RadioButton, "Subtraction").center());
    h.click(h.find(Role::Button, "Collapse Selected").center());
    h.frames(2);
    assert_eq!(geometry(&h), vec![a], "one object left: {:?}", geometry(&h));
    let n = h.app.state.scene.node(a).unwrap();
    assert!(matches!(n.object, ObjectKind::EditableMesh(_)), "an Editable Mesh");
    let xs: Vec<f32> = n.object.mesh().vertices().iter().map(|v| v.position.x).collect();
    assert!(xs.iter().all(|x| *x <= 0.0 + 1e-3), "the second box was cut away: {xs:?}");
    h.cmd(Command::UndoSceneOperation);
    assert_eq!(geometry(&h).len(), 2, "one undo step");
}

/// Utilities > Collapse with Modifier Stack Result: a bent box collapses to
/// an Editable Poly without a stack; the Collapse To options are off.
#[test]
fn collapse_utility_modifier_stack_result_collapses_each_stack() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1600.0));
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [0.0; 3], size: [10.0; 3] });
    let a = *h.app.state.selection.iter().next().unwrap();
    h.cmd(Command::AddModifier { name: "Bend".into() });
    h.app.panel_tab = crate::Tab::Utilities;
    h.frames(2);
    h.click_widget("Collapse");
    h.frames(2);
    h.click(h.find(Role::RadioButton, "Modifier Stack Result").center());
    h.frames(1);
    h.click(h.find(Role::Button, "Collapse Selected").center());
    h.frames(2);
    let n = h.app.state.scene.node(a).unwrap();
    assert!(matches!(n.object, ObjectKind::EditablePoly(_)) && n.modifiers.is_empty(), "the stack collapsed");
    h.click(h.find(Role::Button, "Close").center());
    assert_eq!(h.app.utility, crate::command_panel::utilities::Utility::None);
}

/// Time Configuration > Re-scale Time opens its dialog; New Length 200
/// and OK stretch keys at 0 and 50 to 0 and 100 over 0-200.
#[test]
fn rescale_time_dialog_stretches_the_keys() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1100.0));
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [0.0; 3], size: [10.0; 3] });
    h.cmd(Command::AutoKeyModeToggle);
    h.cmd(Command::SetFrame { frame: 50 });
    h.cmd(Command::MoveSelection { delta: [20.0, 0.0, 0.0], system: None });
    h.cmd(Command::AutoKeyModeToggle);
    h.cmd(Command::TimeConfiguration);
    h.click(h.find(Role::Button, "Re-scale Time").center());
    h.frames(2);
    let win = window_rect(&h, egui::Id::new("Re-scale Time"));
    assert!(h.text_rect("Start: 0    End: 100    Length: 100", win).is_some(), "the current segment");
    let length = h.spinner_after("Length:");
    type_into(&mut h, length, "200");
    let win = window_rect(&h, egui::Id::new("Re-scale Time"));
    click_text(&mut h, "OK", win, 0.0);
    h.frames(2);
    assert_eq!(h.app.state.frame_range, (0, 200));
    assert_eq!(loom_commands::anim_cmds::selection_key_times(&h.app.state), vec![0.0, 100.0]);
    assert!(h.ctx.memory(|m| m.area_rect(egui::Id::new("Re-scale Time"))).is_none() || h.text_rects("Current:").is_empty(), "the dialog closed");
}

/// Opens Environment and Effects > Lens Effects > Ring Element > the Radial
/// Color's Falloff Curve (the Radial Falloff dialog).
pub(super) fn open_radial_falloff(h: &mut Harness) {
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600.0, 1400.0));
    h.cmd(Command::AddEffect { kind: "Lens Effects".into(), name: None });
    h.key(egui::Key::Num8);
    h.frames(2);
    for label in ["Effects", "Lens Effects", "Glow Element", "Ring Element"] {
        let win = window_rect(h, egui::Id::new(ENV_TITLE));
        click_text(h, label, win, 0.0);
        h.frames(12);
    }
    let win = window_rect(h, egui::Id::new(ENV_TITLE));
    for _ in 0..20 {
        if h.text_rect("Size Curve", win).is_some() {
            break;
        }
        let m = h.mods;
        h.run(vec![egui::Event::PointerMoved(win.center()), egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, -120.0), modifiers: m }]);
        h.frames(20);
    }
    let win = window_rect(h, egui::Id::new(ENV_TITLE));
    let first = h.find_all(Role::Button, "Falloff Curve").into_iter().filter(|r| win.contains(r.center())).min_by(|a, b| a.top().total_cmp(&b.top())).expect("Falloff Curve buttons");
    h.click(first.center());
    h.frames(4);
}

fn ring_falloff(h: &Harness) -> (Vec<[f32; 2]>, Vec<bool>) {
    let EffectKind::Glow(g) = &h.app.state.scene.environment.effects[0].kind else { panic!("Lens Effects") };
    (g.ring.curves.radial_falloff.clone(), g.ring.curves.radial_falloff_bezier.clone())
}

/// The curve dialog's graph: the 160 px tall rect drawn in the window.
pub(super) fn graph_rect(h: &Harness, win: egui::Rect) -> egui::Rect {
    fn walk(s: &egui::Shape, win: egui::Rect, out: &mut Vec<egui::Rect>) {
        match s {
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, win, out)),
            egui::Shape::Rect(r) if win.contains_rect(r.rect) && (r.rect.height() - 160.0).abs() < 1.0 => out.push(r.rect),
            _ => {}
        }
    }
    let mut v = Vec::new();
    h.shapes.iter().for_each(|s| walk(&s.shape, win, &mut v));
    v.into_iter().max_by(|a, b| a.area().total_cmp(&b.area())).expect("the graph")
}

/// The lens curve dialog: Add Point's flyout > Add Bezier Point and a click
/// add a Bezier point; the Vertical Position field sets it; Scale Point
/// halves it by a drag; Pan moves the graph; Delete Point removes it.
#[test]
fn lens_curve_dialog_bezier_point_value_fields_scale_pan_and_delete() {
    let mut h = Harness::new();
    open_radial_falloff(&mut h);
    let cw = window_rect(&h, egui::Id::new("lens_curve_window"));
    // The second flyout arrow is Add Point's.
    let arrows: Vec<egui::Rect> = h.find_all(Role::Button, crate::icons::DOWN).into_iter().filter(|r| cw.contains(r.center())).collect();
    assert_eq!(arrows.len(), 2, "Move and Add Point flyouts");
    h.click(arrows.iter().max_by(|a, b| a.left().total_cmp(&b.left())).unwrap().center());
    h.frames(2);
    h.click(h.find(Role::Button, "Add Bezier Point").center());
    h.frames(2);
    let cw = window_rect(&h, egui::Id::new("lens_curve_window"));
    let g = graph_rect(&h, cw);
    h.click(g.center());
    h.frames(2);
    let (pts, flags) = ring_falloff(&h);
    assert_eq!(pts.len(), 3, "{pts:?}");
    assert_eq!(flags, vec![false, true, false], "a Bezier point");
    // The status bar: Horizontal then Vertical Position of the selected point.
    let cw = window_rect(&h, egui::Id::new("lens_curve_window"));
    let mut spins: Vec<egui::Rect> = h.widgets.iter().filter(|(r, _, w)| *r == Role::SpinButton && cw.contains(w.center()) && w.top() > g.bottom()).map(|w| w.2).collect();
    spins.sort_by(|a, b| a.left().total_cmp(&b.left()));
    type_into(&mut h, spins[1], "0.8");
    let (pts, _) = ring_falloff(&h);
    assert!((pts[1][1] - 0.8).abs() < 1e-4, "{pts:?}");
    // Between Bezier neighbours the curve is no longer straight.
    let mid = loom_scene::environment::LensCurves::at_curve(&pts, &[false, true, false], &[], pts[1][0] / 2.0);
    assert!((mid - (1.0 + 0.8) / 2.0).abs() > 1e-3, "smooth through the Bezier point: {mid}");
    // Scale Point: a drag 50 px down halves it.
    h.click(h.find(Role::Button, "Scale Point").center());
    let p = point_on_screen(&h, cw);
    h.drag(p, p + egui::vec2(0.0, 50.0));
    let (pts, _) = ring_falloff(&h);
    assert!((pts[1][1] - 0.4).abs() < 0.02, "scaled to half: {pts:?}");
    // Pan: the points move with the graph.
    let before = point_on_screen(&h, cw);
    h.click(h.find(Role::Button, "Pan").center());
    h.drag(g.center() + egui::vec2(0.0, 30.0), g.center() + egui::vec2(40.0, 30.0));
    let after = point_on_screen(&h, cw);
    assert!((after.x - before.x - 40.0).abs() < 2.0, "panned: {before:?} -> {after:?}");
    h.click(h.find(Role::Button, "Zoom Extents").center());
    h.frames(1);
    // Delete Point removes the selected point; undo brings it back.
    h.click(h.find(Role::Button, "Delete Point").center());
    let (pts, flags) = ring_falloff(&h);
    assert_eq!((pts.len(), flags.len()), (2, 2));
    h.cmd(Command::UndoSceneOperation);
    assert_eq!(ring_falloff(&h).0.len(), 3);
}

/// The selected (white) point's centre in the curve dialog.
pub(super) fn point_on_screen(h: &Harness, win: egui::Rect) -> egui::Pos2 {
    fn walk(s: &egui::Shape, win: egui::Rect, out: &mut Vec<egui::Pos2>) {
        match s {
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, win, out)),
            egui::Shape::Circle(c) if c.fill == egui::Color32::WHITE && win.contains(c.center) => out.push(c.center),
            egui::Shape::Rect(r) if r.fill == egui::Color32::WHITE && r.rect.width() < 8.0 && win.contains(r.rect.center()) => out.push(r.rect.center()),
            _ => {}
        }
    }
    let mut v = Vec::new();
    h.shapes.iter().for_each(|s| walk(&s.shape, win, &mut v));
    *v.first().expect("the selected point")
}

/// Utilities > More... > Batch ProOptimizer > Batch Optimization: with the
/// scene saved, Current Directory and Number by optimization level, Start
/// writes one file per Predefined Vertex % into Results, each with fewer
/// vertices, and the log beside the scene.
#[test]
fn batch_pro_optimizer_writes_a_file_per_level() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1300.0));
    let dir = std::env::temp_dir().join(format!("loom-p36-batch-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Sphere, position: [0.0; 3], size: [20.0; 3] });
    let scene = dir.join("ball.loom");
    h.cmd(Command::SaveFileAs { path: Some(scene.to_string_lossy().into_owned()) });
    let full = h.app.state.scene.nodes().find(|n| !n.object.is_helper()).unwrap().object.mesh().vertex_count();
    h.app.panel_tab = crate::Tab::Utilities;
    h.frames(2);
    h.click(h.find(Role::Button, "More...").center());
    h.frames(30);
    let win = window_rect(&h, egui::Id::new("utilities_more"));
    h.click(h.text_rect("Batch ProOptimizer", win).expect("listed").center());
    let win = window_rect(&h, egui::Id::new("utilities_more"));
    h.click(h.text_rect("OK", win).unwrap().center());
    h.frames(2);
    assert_eq!(h.app.utility, crate::command_panel::utilities::Utility::BatchProOptimizer);
    h.click(h.find(Role::CheckBox, "Apply Modifier").center());
    assert!(!h.app.state.batch_optimize.apply_modifier);
    h.click(h.find(Role::CheckBox, "Apply Modifier").center());
    h.click(h.find(Role::Button, "Batch Optimization").center());
    h.frames(3);
    h.click(h.find(Role::RadioButton, "Number by optimization level").center());
    assert!(h.app.state.batch_optimize.number_by_level);
    h.click(h.find(Role::Button, "Start").center());
    h.frames(2);
    let results = dir.join("Results");
    for pct in [25, 50, 65, 75, 90] {
        let f = results.join(format!("ball_{pct}.loom"));
        assert!(f.exists(), "{} written: {}", f.display(), h.app.state.status_prompt);
        let (doc, _) = loom_commands::file::read_any(&f).unwrap();
        let n = doc.scene.nodes().find(|n| !n.object.is_helper()).unwrap().object.mesh().vertex_count();
        assert!(n < full, "{pct}%: {n} of {full} vertices");
    }
    assert!(dir.join("BatchProOptimizer.txt").exists(), "the log");
    // A second run renames instead of overwriting.
    h.click(h.find(Role::Button, "Start").center());
    h.frames(2);
    assert!(results.join("ball_25_1.loom").exists(), "auto rename");
    let _ = std::fs::remove_dir_all(&dir);
}
