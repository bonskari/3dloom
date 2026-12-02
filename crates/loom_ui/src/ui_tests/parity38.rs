//! The parity38 round: track bar Snap to Frames, track bar drags on the
//! Parameter Collector's objects, and pick order from viewport clicks.

use super::track_bar::{key_xs, keyed};
use super::*;
use egui::accesskit::Role;
use loom_scene::NodeId;

/// Right-clicks the track bar at `p` and clicks `item` under Configure.
fn configure(h: &mut Harness, p: egui::Pos2, item: &str) {
    h.run(vec![egui::Event::PointerMoved(p)]);
    h.run(vec![egui::Event::PointerButton { pos: p, button: egui::PointerButton::Secondary, pressed: true, modifiers: egui::Modifiers::NONE }]);
    h.run(vec![egui::Event::PointerButton { pos: p, button: egui::PointerButton::Secondary, pressed: false, modifiers: egui::Modifiers::NONE }]);
    h.frames(1);
    let at = h.find(Role::Button, "Configure").center();
    h.run(vec![egui::Event::PointerMoved(at)]);
    h.frames(3);
    h.click(h.find(Role::CheckBox, item).center());
    h.frames(2);
}

/// Snap to Frames (on) lands a dragged key on a whole frame; turned off in
/// Configure, the key stays where it is dropped, between frames, and the
/// track bar still selects and deletes it.
#[test]
fn track_bar_snap_to_frames_off_lets_keys_sit_between_frames() {
    let mut h = Harness::new();
    let (y, x) = keyed(&mut h, &[10, 20]);
    assert!(h.app.state.track_bar_snap_frames, "on at start");
    let times = |h: &Harness| loom_commands::anim_cmds::selection_key_times(&h.app.state);
    h.drag(egui::pos2(x(10.0), y), egui::pos2(x(13.4), y));
    assert_eq!(times(&h), vec![0.0, 13.0, 20.0], "snapped to frame 13");
    configure(&mut h, egui::pos2(x(50.0), y), "Snap to Frames");
    assert!(!h.app.state.track_bar_snap_frames);
    h.drag(egui::pos2(x(13.0), y), egui::pos2(x(15.6), y));
    let t = times(&h);
    assert_eq!(t.len(), 3, "{t:?}");
    assert!((t[1] - 15.6).abs() < 0.15 && (t[1] - t[1].round()).abs() > 0.3, "the key sits between frames: {t:?}");
    assert_eq!(h.app.track_bar.selected, vec![t[1]], "the moved key stays selected");
    // Delete over the track bar removes the off-frame key.
    h.run(vec![egui::Event::PointerMoved(egui::pos2(x(30.0), y))]);
    h.frames(1);
    h.key(egui::Key::Delete);
    assert_eq!(times(&h), vec![0.0, 20.0]);
    // Back on: a drag lands on a whole frame again.
    configure(&mut h, egui::pos2(x(50.0), y), "Snap to Frames");
    assert!(h.app.state.track_bar_snap_frames);
    h.drag(egui::pos2(x(20.0), y), egui::pos2(x(26.7), y));
    assert_eq!(times(&h), vec![0.0, 27.0]);
}

/// Two boxes: B keyed at 10 and 30 (Position), A selected and unkeyed. With
/// B's Position X collected and Show Keys in Track Bar on, dragging B's key
/// on the track bar moves B's keys; with Isolate Keys only the X keys move.
#[test]
fn track_bar_drags_move_the_parameter_collector_objects_keys() {
    let mut h = Harness::new();
    h.app.state.prefs.auto_key_default_frame = false;
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [0.0; 3], size: [10.0; 3] });
    let a = *h.app.state.selection.iter().next().unwrap();
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [40.0, 0.0, 0.0], size: [10.0; 3] });
    let b = *h.app.state.selection.iter().next().unwrap();
    h.cmd(Command::AutoKeyModeToggle);
    for f in [10, 30] {
        h.cmd(Command::SetFrame { frame: f });
        h.cmd(Command::MoveSelection { delta: [5.0, 5.0, 0.0], system: None });
    }
    h.cmd(Command::AutoKeyModeToggle);
    h.cmd(Command::SetFrame { frame: 0 });
    h.cmd(Command::SelectNodes { ids: vec![a.0], op: loom_commands::SelectOp::Replace });
    h.cmd(Command::CollectorAddParameters { params: vec![loom_commands::collector::ParamArg { id: b.0, param: "Position X".into() }], new_rollout: true });
    h.cmd(Command::CollectorTrackBarKeys { option: "show".into(), on: true });
    h.frames(2);
    let xs = key_xs(&h);
    assert_eq!(xs.len(), 2, "B's keys show on the track bar: {xs:?}");
    let x = |f: f32| xs[0] + (f - 10.0) * (xs[1] - xs[0]) / 20.0;
    let c = h.app.color("Position Keys");
    let y = h.shapes.iter().find_map(|s| if let egui::Shape::Rect(r) = &s.shape { (r.fill == c && r.rect.width() < 7.0).then(|| r.rect.center().y) } else { None }).expect("a key mark");
    let comp_times = |h: &Harness, c: usize| -> Vec<f32> { h.app.state.scene.node(b).unwrap().transform.position.keys().unwrap().tracks[c].keys.iter().map(|k| k.time).collect() };
    h.drag(egui::pos2(x(10.0), y), egui::pos2(x(20.0), y));
    assert_eq!(comp_times(&h, 0), vec![20.0, 30.0], "B's X keys moved though only A is selected");
    assert_eq!(comp_times(&h, 1), vec![20.0, 30.0], "Show Keys shows B's whole Position track");
    assert_eq!(h.app.state.selection.iter().copied().collect::<Vec<NodeId>>(), vec![a], "the selection stays");
    // Right-click B's key: Key Properties lists B's keyed tracks there.
    let p = egui::pos2(x(20.0), y);
    h.run(vec![egui::Event::PointerMoved(p)]);
    h.run(vec![egui::Event::PointerButton { pos: p, button: egui::PointerButton::Secondary, pressed: true, modifiers: egui::Modifiers::NONE }]);
    h.run(vec![egui::Event::PointerButton { pos: p, button: egui::PointerButton::Secondary, pressed: false, modifiers: egui::Modifiers::NONE }]);
    h.frames(1);
    let at = h.find(Role::Button, "Key Properties").center();
    h.run(vec![egui::Event::PointerMoved(at)]);
    h.frames(3);
    let bname = h.app.state.scene.node(b).unwrap().name.clone();
    assert!(h.has(Role::Button, &format!("{bname}: Position X")), "B's key in the list");
    h.key(egui::Key::Escape);
    h.click(egui::pos2(x(60.0), y));
    h.frames(1);
    // Isolate Keys: the track bar shows (and moves) only the collected X keys.
    h.cmd(Command::CollectorTrackBarKeys { option: "show".into(), on: false });
    h.cmd(Command::CollectorTrackBarKeys { option: "isolate".into(), on: true });
    h.frames(2);
    h.drag(egui::pos2(x(20.0), y), egui::pos2(x(25.0), y));
    assert_eq!(comp_times(&h, 0), vec![25.0, 30.0], "X moved");
    assert_eq!(comp_times(&h, 1), vec![20.0, 30.0], "Y stays: it is not shown");
}

/// Viewport selection keeps the pick order: a click, Ctrl+clicks (which
/// toggle), and region drags (plain, Ctrl to add, Alt to subtract) all
/// go through the ordered selection command.
#[test]
fn viewport_clicks_and_regions_keep_the_pick_order() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1600.0));
    let mut ids = Vec::new();
    for x in [-30.0, 0.0, 30.0] {
        h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [x, 0.0, 0.0], size: [10.0; 3] });
        ids.push(*h.app.state.selection.iter().next().unwrap());
    }
    let (a, b, c) = (ids[0], ids[1], ids[2]);
    h.cmd(Command::SelectNodes { ids: vec![], op: loom_commands::SelectOp::Replace });
    framed(&mut h);
    h.frames(2);
    let top = |h: &Harness, x: f32| h.screen_of(Vec3::new(x + 2.0, 2.0, 10.0));
    let order = |h: &Harness| h.app.state.picked();
    h.click(top(&h, 30.0));
    assert_eq!(order(&h), vec![c], "a click picks C");
    h.mods = egui::Modifiers::CTRL;
    h.click(top(&h, -30.0));
    h.click(top(&h, 0.0));
    assert_eq!(order(&h), vec![c, a, b], "Ctrl+clicks add in the order clicked");
    h.click(top(&h, -30.0));
    assert_eq!(order(&h), vec![c, b], "Ctrl+click on a selected object takes it out");
    h.click(top(&h, -30.0));
    assert_eq!(order(&h), vec![c, b, a], "picked again, it goes last");
    h.mods = egui::Modifiers::NONE;
    // The screen box around one box, padded.
    let around = |h: &Harness, x0: f32| -> (egui::Pos2, egui::Pos2) {
        let mut r = egui::Rect::NOTHING;
        for dx in [-5.0, 5.0] {
            for dy in [-5.0, 5.0] {
                for z in [0.0, 10.0] {
                    r.extend_with(h.screen_of(Vec3::new(x0 + dx, dy, z)));
                }
            }
        }
        let r = r.expand(8.0);
        (r.left_top(), r.right_bottom())
    };
    let (p, q) = around(&h, 0.0);
    h.drag(p, q);
    assert_eq!(order(&h), vec![b], "a plain region replaces the selection");
    h.mods = egui::Modifiers::CTRL;
    let (p, q) = around(&h, 30.0);
    h.drag(p, q);
    let (p, q) = around(&h, -30.0);
    h.drag(p, q);
    assert_eq!(order(&h), vec![b, c, a], "Ctrl regions add in the order dragged");
    h.mods = egui::Modifiers::ALT;
    let (p, q) = around(&h, 30.0);
    h.drag(p, q);
    assert_eq!(order(&h), vec![b, a], "an Alt region takes C out, the order stays");
    h.mods = egui::Modifiers::NONE;
}

/// Views > xView > T-Vertices and Overlapped UVW Faces: each runs on the
/// selected Editable Poly and shows its result in the active view.
#[test]
fn xview_t_vertices_and_overlapped_uvw_faces() {
    use super::widgets::menu_path;
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1000.0));
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Plane, position: [0.0; 3], size: [20.0, 20.0, 0.0] });
    h.cmd(Command::ConvertToEditablePoly);
    for (label, test) in [("T-Vertices", loom_commands::xview::XViewTest::TVertices), ("Overlapped UVW Faces", loom_commands::xview::XViewTest::OverlappedUvwFaces)] {
        menu_path(&mut h, &["Views", "xView", label]);
        assert_eq!(h.app.state.xview.test, Some(test));
        h.frames(2);
        let (_, msg) = loom_commands::xview::results(&h.app.state, None);
        assert!(!h.text_rects(&format!("{label}: {msg}")).is_empty(), "the result in the active view: {msg}");
        assert!(msg.starts_with("0 "), "a plane has neither: {msg}");
    }
}

/// Modifiers menu: with a box selected the spline modifiers (Lathe, Extrude)
/// are greyed out (a click does nothing, not even an error) and Edit Poly is
/// not; with a circle selected Lathe applies.
#[test]
fn modifiers_menu_greys_out_modifiers_the_selection_cannot_take() {
    let mut h = Harness::new();
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [0.0; 3], size: [10.0; 3] });
    let pick = |h: &mut Harness, path: &[&str]| {
        h.click(h.find(Role::Button, path[0]).center());
        h.frames(1);
        let at = h.find(Role::Button, path[1]).center();
        h.run(vec![egui::Event::PointerMoved(at)]);
        h.frames(3);
        h.click(h.find(Role::Button, path[2]).center());
        h.frames(1);
        if h.has(Role::Button, path[1]) {
            h.key(egui::Key::Escape);
            h.frames(1);
        }
    };
    let stack = |h: &Harness| -> Vec<String> {
        let id = *h.app.state.selection.iter().next().unwrap();
        h.app.state.scene.node(id).unwrap().modifiers.iter().map(|m| m.name.clone()).collect()
    };
    pick(&mut h, &["Modifiers", "Patch/Spline Editing", "Lathe"]);
    pick(&mut h, &["Modifiers", "Mesh Editing", "Extrude"]);
    assert!(stack(&h).is_empty(), "a box takes no Lathe or Extrude: {:?}", stack(&h));
    assert!(!h.app.state.status_prompt.contains("requires a shape"), "greyed out: the click never reached Add Modifier ({})", h.app.state.status_prompt);
    pick(&mut h, &["Modifiers", "Mesh Editing", "Edit Poly"]);
    assert_eq!(stack(&h), ["Edit Poly"]);
    h.cmd(Command::CreateShape { kind: loom_commands::ShapeKind::Circle, position: [30.0, 0.0, 0.0], size: [10.0, 10.0, 0.0] });
    pick(&mut h, &["Modifiers", "Patch/Spline Editing", "Lathe"]);
    assert_eq!(stack(&h), ["Lathe"], "a circle takes Lathe");
}

/// The modifier stack shows an instanced object (and the modifiers of its
/// shared pipeline) in boldface; a plain copy stays in plain type.
#[test]
fn modifier_stack_shows_an_instanced_pipeline_in_boldface() {
    let mut h = Harness::new();
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [0.0; 3], size: [10.0; 3] });
    h.cmd(Command::AddModifier { name: "Bend".into() });
    h.click(h.find(Role::Button, "Modify").center());
    h.frames(2);
    let strong = h.ctx.style().visuals.strong_text_color();
    let bend_bold = |h: &Harness| h.text_formats("Bend").iter().any(|f| f.color == strong);
    assert!(!bend_bold(&h), "a lone object's stack is in plain type");
    h.cmd(Command::CloneOptions { kind: loom_commands::CloneKind::Instance, copies: 1, name: None, offset: Some([20.0, 0.0, 0.0]), rotate_deg: None, scale: None });
    h.frames(2);
    assert!(bend_bold(&h), "the instance's shared Bend is bold");
    assert!(h.text_formats("Box").iter().any(|f| f.color == strong), "and so is its base object");
}

/// Ctrl+N in a spinner field opens the Numerical Expression Evaluator: the
/// typed expression's Result, Paste puts it in the field (the box's Length);
/// Cancel leaves the field as it was. The scene is not reset by the Ctrl+N.
#[test]
fn ctrl_n_in_a_spinner_opens_the_numerical_expression_evaluator() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1400.0));
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [0.0; 3], size: [10.0; 3] });
    let id = *h.app.state.selection.iter().next().unwrap();
    h.app.panel_tab = crate::Tab::Modify;
    h.frames(2);
    let length = |h: &Harness| match h.app.state.scene.node(id).unwrap().object.parameters().into_iter().find(|(n, _)| *n == "Length").unwrap().1 {
        loom_scene::ParamValue::Float(v) => v,
        v => panic!("{v:?}"),
    };
    let open = |h: &mut Harness| {
        h.click(h.spinner_after("Length").center());
        h.mods = egui::Modifiers::CTRL;
        h.key(egui::Key::N);
        h.mods = egui::Modifiers::NONE;
        h.frames(2);
    };
    open(&mut h);
    assert!(h.has(Role::Button, "Paste"), "the evaluator is open");
    assert!(h.app.state.scene.node(id).is_some(), "Ctrl+N in a field is not New Scene");
    h.run(vec![egui::Event::Text("2*pi*10".into())]);
    h.frames(2);
    h.click(h.find(Role::Button, "Paste").center());
    h.frames(2);
    assert!((length(&h) - 62.831_85).abs() < 1e-3, "Paste set Length: {}", length(&h));
    assert!(!h.has(Role::Button, "Paste"), "and closed it");
    open(&mut h);
    h.run(vec![egui::Event::Text("5".into())]);
    h.click(h.find(Role::Button, "Cancel").center());
    h.frames(2);
    assert!((length(&h) - 62.831_85).abs() < 1e-3, "Cancel keeps the value");
    assert!(!h.has(Role::Button, "Cancel"));
}

/// Isolate Selection works at the object level only: Alt+Q at Vertex level
/// leaves the scene as it is; at object level it isolates, and from Vertex
/// level Alt+Q still exits.
#[test]
fn isolate_selection_is_refused_at_a_sub_object_level() {
    let mut h = Harness::new();
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [0.0; 3], size: [10.0; 3] });
    let a = *h.app.state.selection.iter().next().unwrap();
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [60.0, 0.0, 0.0], size: [10.0; 3] });
    let b = *h.app.state.selection.iter().next().unwrap();
    h.cmd(Command::SelectNodes { ids: vec![a.0], op: loom_commands::SelectOp::Replace });
    h.cmd(Command::ConvertToEditablePoly);
    h.cmd(Command::SelectionMode { mode: loom_commands::SelectionMode::Vertex });
    let alt_q = |h: &mut Harness| {
        h.mods = egui::Modifiers::ALT;
        h.key(egui::Key::Q);
        h.mods = egui::Modifiers::NONE;
    };
    alt_q(&mut h);
    assert!(h.app.state.isolation.is_none() && !h.app.state.scene.node(b).unwrap().hidden, "nothing isolated at Vertex level");
    h.cmd(Command::SelectionMode { mode: loom_commands::SelectionMode::Object });
    alt_q(&mut h);
    assert!(h.app.state.scene.node(b).unwrap().hidden, "isolated at object level");
    h.cmd(Command::SelectionMode { mode: loom_commands::SelectionMode::Vertex });
    alt_q(&mut h);
    assert!(h.app.state.isolation.is_none() && !h.app.state.scene.node(b).unwrap().hidden, "Exit works at any level");
}

/// Bone Tools > Bone Coloring: the Start Color swatch opens the Color
/// Selector (as every colour swatch does), not a plain colour picker.
#[test]
fn bone_coloring_swatches_open_the_color_selector() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1400.0));
    let ids = super::parity32::chain(&mut h, 2);
    h.cmd(Command::SelectNodes { ids: ids.iter().map(|i| i.0).collect(), op: loom_commands::SelectOp::Replace });
    h.cmd(Command::BoneTools);
    h.frames(2);
    h.app.bone_gradient_start = [0, 0, 0];
    h.click(h.find(Role::Button, "Start Color").center());
    h.frames(2);
    assert!(!h.text_rects("Color Selector").is_empty(), "the Color Selector opens");
    assert!(!h.text_rects("Red:").is_empty() && !h.text_rects("Sat.:").is_empty(), "with its RGB and HSV rows");
}
