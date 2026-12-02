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
