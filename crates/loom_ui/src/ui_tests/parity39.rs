//! The parity39 round.

use super::*;
use egui::accesskit::Role;

/// The Numerical Expression Evaluator of a spinner whose panel closes
/// (Create tab clicked) is gone: back on the Modify panel the spinner shows
/// without it.
#[test]
fn the_expression_evaluator_closes_with_its_spinners_panel() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1400.0));
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [0.0; 3], size: [10.0; 3] });
    h.click(h.find(Role::Button, "Modify").center());
    h.frames(2);
    h.click(h.spinner_after("Length").center());
    h.mods = egui::Modifiers::CTRL;
    h.key(egui::Key::N);
    h.mods = egui::Modifiers::NONE;
    h.frames(2);
    assert!(h.has(Role::Button, "Paste"), "the evaluator is open");
    let cp = panel(&h, "command_panel");
    let tab = *h.find_all(Role::Button, "Create").iter().find(|r| cp.contains(r.center())).expect("the Create tab");
    h.click(tab.center());
    h.frames(2);
    assert!(!h.has(Role::Button, "Paste"), "gone with the Modify panel");
    h.click(h.find(Role::Button, "Modify").center());
    h.frames(3);
    h.spinner_after("Length");
    assert!(!h.has(Role::Button, "Paste"), "without the evaluator");
}

/// Animation > Transform Controllers: Link Constraint picks the parent with
/// a viewport click; Position/Rotation/Scale gives the object its own
/// transform controller back (the link is gone).
#[test]
fn animation_menu_transform_controllers_link_and_prs() {
    use super::widgets::menu_path;
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1000.0));
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [-30.0, 0.0, 0.0], size: [10.0; 3] });
    let a = *h.app.state.selection.iter().next().unwrap();
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [30.0, 0.0, 0.0], size: [10.0; 3] });
    let b = *h.app.state.selection.iter().next().unwrap();
    framed(&mut h);
    h.cmd(Command::SelectNodes { ids: vec![a.0], op: loom_commands::SelectOp::Replace });
    menu_path(&mut h, &["Animation", "Transform Controllers", "Link Constraint"]);
    h.frames(2);
    h.click(h.screen_of(Vec3::new(32.0, 2.0, 10.0)));
    h.frames(2);
    let link = |h: &Harness| h.app.state.scene.node(a).unwrap().constraints.link.clone();
    assert_eq!(link(&h).map(|l| l.links.iter().map(|x| x.1).collect::<Vec<_>>()), Some(vec![Some(b)]), "A hangs from B");
    menu_path(&mut h, &["Animation", "Transform Controllers", "Position/Rotation/Scale"]);
    h.frames(2);
    assert!(link(&h).is_none(), "Position/Rotation/Scale drops the Link Constraint");
}

/// Right-clicks the track bar at `p` and clicks the `item` check box under Filter.
fn filter(h: &mut Harness, p: egui::Pos2, item: &str) {
    h.run(vec![egui::Event::PointerMoved(p)]);
    h.run(vec![egui::Event::PointerButton { pos: p, button: egui::PointerButton::Secondary, pressed: true, modifiers: egui::Modifiers::NONE }]);
    h.run(vec![egui::Event::PointerButton { pos: p, button: egui::PointerButton::Secondary, pressed: false, modifiers: egui::Modifiers::NONE }]);
    h.frames(1);
    let at = h.find(Role::Button, "Filter").center();
    h.run(vec![egui::Event::PointerMoved(at)]);
    h.frames(3);
    h.click(h.find(Role::CheckBox, item).center());
    h.frames(2);
}

fn bar_times(h: &Harness) -> Vec<f32> {
    loom_commands::anim_cmds::selection_key_times(&h.app.state)
}

/// A Position List: the track bar shows every entry's keys and the weight
/// keys; Filter > List Controller – Active Only leaves only the active
/// entry's, Hide Weights drops the weight keys; a drag moves a list entry's key.
#[test]
fn track_bar_filter_list_controller_active_only_and_hide_weights() {
    let mut h = Harness::new();
    h.app.state.prefs.auto_key_default_frame = false;
    let (y, x) = super::track_bar::keyed(&mut h, &[10, 20]);
    let id = *h.app.state.selection.iter().next().unwrap();
    h.cmd(Command::AssignController { id: id.0, track: "Position".into(), controller: "Position List".into() });
    assert_eq!(bar_times(&h), vec![10.0, 20.0], "the list entry's keys show");
    h.cmd(Command::ListAddController { id: id.0, track: "Position".into(), controller: "Bezier Position".into() });
    h.cmd(Command::ListSetActive { id: id.0, track: "Position".into(), index: 1 });
    h.cmd(Command::AutoKeyModeToggle);
    h.cmd(Command::SetFrame { frame: 35 });
    h.cmd(Command::MoveSelection { delta: [0.0, 5.0, 0.0], system: None });
    h.cmd(Command::SetFrame { frame: 45 });
    h.cmd(Command::ListSetWeight { id: id.0, track: "Position".into(), index: 0, weight: 50.0 });
    h.cmd(Command::AutoKeyModeToggle);
    h.cmd(Command::SetFrame { frame: 0 });
    assert_eq!(bar_times(&h), vec![10.0, 20.0, 35.0, 45.0], "both entries' keys and the weight key");
    filter(&mut h, egui::pos2(x(60.0), y), "List Controller – Active Only");
    assert!(h.app.state.track_bar_list_active_only);
    assert_eq!(bar_times(&h), vec![35.0], "only the active entry's keys");
    filter(&mut h, egui::pos2(x(60.0), y), "List Controller – Active Only");
    filter(&mut h, egui::pos2(x(60.0), y), "List Controller – Hide Weights");
    assert_eq!(bar_times(&h), vec![10.0, 20.0, 35.0], "the weight key is hidden");
    // A drag on the track bar moves the (inactive) entry's key.
    h.drag(egui::pos2(x(10.0), y), egui::pos2(x(15.0), y));
    assert_eq!(bar_times(&h), vec![15.0, 20.0, 35.0]);
}

/// Animation layers: the Base Layer's keys, a layer's offset keys and its
/// weight keys all show; Layer Controller – Active Only shows the active
/// layer's alone, Hide Weights drops the weight keys.
#[test]
fn track_bar_filter_layer_controller_active_only_and_hide_weights() {
    let mut h = Harness::new();
    h.app.state.prefs.auto_key_default_frame = false;
    let (y, x) = super::track_bar::keyed(&mut h, &[10, 20]);
    h.cmd(Command::EnableAnimLayers { position: true, rotation: true, scale: false });
    h.cmd(Command::AddAnimLayer { name: Some("Layer01".into()) });
    h.cmd(Command::AutoKeyModeToggle);
    h.cmd(Command::SetFrame { frame: 30 });
    h.cmd(Command::MoveSelection { delta: [0.0, 5.0, 0.0], system: None });
    h.cmd(Command::SetFrame { frame: 40 });
    h.cmd(Command::SetAnimLayerProperty { index: 1, name: "weight".into(), value: 50.0 });
    h.cmd(Command::AutoKeyModeToggle);
    h.cmd(Command::SetFrame { frame: 0 });
    assert_eq!(bar_times(&h), vec![10.0, 20.0, 30.0, 40.0], "base, layer and weight keys");
    filter(&mut h, egui::pos2(x(60.0), y), "Layer Controller – Active Only");
    assert!(h.app.state.track_bar_layer_active_only);
    assert_eq!(bar_times(&h), vec![30.0, 40.0], "Layer01 is active");
    h.cmd(Command::SetActiveAnimLayer { index: 0 });
    assert_eq!(bar_times(&h), vec![10.0, 20.0], "the Base Layer is active");
    h.cmd(Command::SetActiveAnimLayer { index: 1 });
    filter(&mut h, egui::pos2(x(60.0), y), "Layer Controller – Hide Weights");
    assert_eq!(bar_times(&h), vec![30.0], "the weight key is hidden");
    // The layer's key moves on the track bar.
    h.drag(egui::pos2(x(30.0), y), egui::pos2(x(33.0), y));
    assert_eq!(bar_times(&h), vec![33.0]);
}

/// Filter > Parameter Collector Keys: off, the Parameter Collector's Show
/// Keys in Track Bar no longer brings the collected object's keys.
#[test]
fn track_bar_filter_parameter_collector_keys() {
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
    assert!(h.app.state.track_bar_collector_keys, "on by default");
    assert_eq!(bar_times(&h), vec![10.0, 30.0], "B's keys through the Parameter Collector");
    let xs = super::track_bar::key_xs(&h);
    let c = h.app.color("Position Keys");
    let y = h.shapes.iter().find_map(|s| if let egui::Shape::Rect(r) = &s.shape { (r.fill == c && r.rect.width() < 7.0).then(|| r.rect.center().y) } else { None }).expect("a key mark");
    filter(&mut h, egui::pos2((xs[0] + xs[1]) / 2.0, y), "Parameter Collector Keys");
    assert!(!h.app.state.track_bar_collector_keys);
    assert!(bar_times(&h).is_empty(), "A has no keys of its own");
    assert!(super::track_bar::key_xs(&h).is_empty());
}

/// The track bar's Controller Properties lists a Position List; its dialog
/// shows the entries in order: Set Active moves the arrow (not the entry)
/// and a move then keys the active entry; Cut and Paste reorder; the name
/// field renames.
#[test]
fn list_controller_dialog_set_active_cut_paste_and_rename() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1000.0));
    h.app.state.prefs.auto_key_default_frame = false;
    let (y, x) = super::track_bar::keyed(&mut h, &[10]);
    let id = *h.app.state.selection.iter().next().unwrap();
    h.cmd(Command::AssignController { id: id.0, track: "Position".into(), controller: "Position List".into() });
    h.cmd(Command::ListAddController { id: id.0, track: "Position".into(), controller: "Bezier Position".into() });
    let items = |h: &Harness| -> Vec<serde_json::Value> {
        let t = loom_commands::controllers::find_track(&h.app.state, id, "Position").unwrap();
        loom_scene::tracks::read(&h.app.state.scene, &t).unwrap().controller_json()["List"].as_array().unwrap().clone()
    };
    let names = |h: &Harness| -> Vec<String> { items(h).iter().map(|i| i["name"].as_str().unwrap().to_owned()).collect() };
    let first = names(&h)[0].clone();
    assert_eq!(names(&h), [first.as_str(), "Bezier Position"]);
    // Track bar right-click > Controller Properties > the List.
    let p = egui::pos2(x(40.0), y);
    h.run(vec![egui::Event::PointerMoved(p)]);
    h.run(vec![egui::Event::PointerButton { pos: p, button: egui::PointerButton::Secondary, pressed: true, modifiers: egui::Modifiers::NONE }]);
    h.run(vec![egui::Event::PointerButton { pos: p, button: egui::PointerButton::Secondary, pressed: false, modifiers: egui::Modifiers::NONE }]);
    h.frames(1);
    // The menu may open with the entry under the pointer: come at it from the side.
    let at = h.find(Role::Button, "Controller Properties").center();
    h.run(vec![egui::Event::PointerMoved(at - egui::vec2(20.0, 0.0))]);
    h.run(vec![egui::Event::PointerMoved(at)]);
    h.frames(3);
    let bname = h.app.state.scene.node(id).unwrap().name.clone();
    h.click(h.find(Role::Button, &format!("{bname}: Position (Position List)")).center());
    h.frames(2);
    assert_eq!(h.app.state.dialog, Some(loom_commands::Dialog::ListController));
    let top = |h: &Harness, t: &str| h.text_rects(t)[0].center();
    h.click(top(&h, "Bezier Position"));
    h.click(h.find(Role::Button, "Set Active").center());
    h.frames(2);
    assert_eq!(names(&h), [first.as_str(), "Bezier Position"], "Set Active keeps the order");
    assert_eq!(items(&h)[1]["active"], serde_json::json!(true));
    // A move under Auto Key keys the active (second) entry.
    h.cmd(Command::AutoKeyModeToggle);
    h.cmd(Command::SetFrame { frame: 30 });
    h.cmd(Command::MoveSelection { delta: [0.0, 5.0, 0.0], system: None });
    h.cmd(Command::AutoKeyModeToggle);
    h.cmd(Command::SetFrame { frame: 0 });
    let bez: loom_scene::param::KeyedTracks = serde_json::from_value(items(&h)[1]["controller"]["Keys"].clone()).expect("the Bezier entry is keyed");
    assert!(bez.tracks[1].key_at(30.0).is_some(), "the active entry took the key");
    // Cut the Bezier entry and paste it above the first.
    h.click(h.find(Role::Button, "Cut").center());
    h.frames(2);
    assert_eq!(names(&h), [first.as_str()]);
    h.click(top(&h, &first));
    h.click(h.find(Role::Button, "Paste").center());
    h.frames(2);
    assert_eq!(names(&h), ["Bezier Position", first.as_str()], "pasted above the selected entry");
    assert!(h.app.state.list_clipboard.is_none(), "the clipboard is empty after Paste");
    // The name field renames the selected entry.
    h.click(top(&h, "Bezier Position"));
    let w = h.find(Role::Label, "Weight:");
    let field = h.widgets.iter().filter(|x| x.0 == Role::TextInput && x.2.min.y > w.max.y).min_by(|a, b| a.2.min.y.total_cmp(&b.2.min.y)).expect("the name field").2;
    h.click(field.center());
    h.key(egui::Key::End);
    h.run(vec![egui::Event::Text("2".into())]);
    h.frames(2);
    assert_eq!(names(&h)[0], "Bezier Position2");
}

/// Configure Modifier Sets > Sets: a set chosen from the list fills the
/// buttons; a typed name with Save keeps it (it shows in the Configure
/// Modifier Sets menu and in the settings), Delete drops it.
#[test]
fn configure_modifier_sets_saves_and_deletes_named_sets() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1400.0));
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [0.0; 3], size: [10.0; 3] });
    h.app.panel_tab = crate::Tab::Modify;
    h.frames(2);
    h.cmd(Command::ConfigureModifierSetsDialog);
    h.frames(2);
    // Choose Subdivision Surfaces from the Sets list.
    let sets = h.find(Role::Label, "Sets:");
    let combo = h.widgets.iter().filter(|w| w.0 == Role::ComboBox && (w.2.center().y - sets.center().y).abs() < sets.height()).map(|w| w.2).next().expect("the Sets list");
    h.click(combo.center());
    h.frames(1);
    h.click(h.find(Role::Button, "Subdivision Surfaces").center());
    h.frames(2);
    assert_eq!(h.app.state.modifier_set, ["TurboSmooth", "MeshSmooth", "HSDS", "Tessellate"]);
    // Rename it in the field and Save.
    let field = h.widgets.iter().filter(|w| w.0 == Role::TextInput && w.2.min.x > sets.max.x - 1.0 && (w.2.center().y - sets.center().y).abs() < sets.height()).map(|w| w.2).next().expect("the Sets field");
    h.click(field.center());
    h.mods = egui::Modifiers::CTRL;
    h.key(egui::Key::A);
    h.mods = egui::Modifiers::NONE;
    h.run(vec![egui::Event::Text("Smoothing".into())]);
    h.frames(1);
    let win = h.ctx.memory(|m| m.area_rect(egui::Id::new("Configure Modifier Sets"))).expect("the dialog");
    h.click(h.text_rect("Save", win).expect("Save").center());
    h.frames(2);
    assert_eq!(h.app.state.saved_modifier_sets, vec![("Smoothing".to_owned(), vec!["TurboSmooth".to_owned(), "MeshSmooth".into(), "HSDS".into(), "Tessellate".into()])]);
    assert_eq!(h.app.settings().modifier_sets, h.app.state.saved_modifier_sets, "kept in the settings file");
    // The Configure Modifier Sets menu offers it.
    h.cmd(Command::ConfigureModifierSetsDialog);
    h.cmd(Command::ConfigureModifierSets { names: vec!["Bend".into()] });
    let cfg = h.find(Role::Button, "Configure Modifier Sets").center();
    h.run(vec![egui::Event::PointerMoved(cfg)]);
    h.run(vec![egui::Event::PointerButton { pos: cfg, button: egui::PointerButton::Secondary, pressed: true, modifiers: egui::Modifiers::NONE }]);
    h.run(vec![egui::Event::PointerButton { pos: cfg, button: egui::PointerButton::Secondary, pressed: false, modifiers: egui::Modifiers::NONE }]);
    h.frames(1);
    h.click(h.find(Role::Button, "Smoothing").center());
    h.frames(2);
    assert_eq!(h.app.state.modifier_set, ["TurboSmooth", "MeshSmooth", "HSDS", "Tessellate"], "the saved set from the menu");
    // Delete, back in the dialog with the name still in the field.
    h.cmd(Command::ConfigureModifierSetsDialog);
    h.frames(2);
    let win = h.ctx.memory(|m| m.area_rect(egui::Id::new("Configure Modifier Sets"))).expect("the dialog");
    h.click(h.text_rect("Delete", win).expect("Delete").center());
    h.frames(2);
    assert!(h.app.state.saved_modifier_sets.is_empty());
}

/// Preferences > Viewports > Show Vertices As Dots and Size: an Editable
/// Poly at Vertex level shows its vertices as solid squares of the Size;
/// off, as tick marks.
#[test]
fn preferences_show_vertices_as_dots_and_size() {
    let mut h = Harness::new();
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [0.0; 3], size: [20.0; 3] });
    h.cmd(Command::ConvertToEditablePoly);
    h.cmd(Command::SelectionMode { mode: loom_commands::SelectionMode::Vertex });
    let grey = egui::Color32::from_gray(210);
    let dots = |h: &Harness, side: f32| -> usize {
        fn walk(s: &egui::Shape, c: egui::Color32, side: f32, n: &mut usize) {
            match s {
                egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, c, side, n)),
                egui::Shape::Rect(r) if r.fill == c && (r.rect.width() - side).abs() < 0.01 && (r.rect.height() - side).abs() < 0.01 => *n += 1,
                _ => {}
            }
        }
        let mut n = 0;
        h.shapes.iter().for_each(|s| walk(&s.shape, grey, side, &mut n));
        n
    };
    let ticks = |h: &Harness| -> usize {
        fn walk(s: &egui::Shape, c: egui::Color32, n: &mut usize) {
            match s {
                egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, c, n)),
                egui::Shape::LineSegment { stroke, .. } if stroke.color == c => *n += 1,
                _ => {}
            }
        }
        let mut n = 0;
        h.shapes.iter().for_each(|s| walk(&s.shape, grey, &mut n));
        n
    };
    h.frames(2);
    let at_default = dots(&h, 5.0);
    assert!(at_default >= 8, "the box's 8 vertices as squares in each view showing them: {at_default}");
    h.cmd(Command::Preferences);
    let win = h.ctx.memory(|m| m.area_rect(egui::Id::new("Preference Settings"))).unwrap();
    h.click(h.text_rect("Viewports", win).unwrap().center());
    // Size 5: 11-pixel squares.
    h.click(h.spinner_after("Size:").center());
    h.mods = egui::Modifiers::COMMAND;
    h.key(egui::Key::A);
    h.mods = egui::Modifiers::NONE;
    h.run(vec![egui::Event::Text("5".into())]);
    h.key(egui::Key::Enter);
    h.frames(2);
    assert_eq!(h.app.state.prefs.vertex_size, 5);
    assert_eq!(dots(&h, 11.0), at_default, "bigger squares");
    let other_lines = ticks(&h);
    let win = h.ctx.memory(|m| m.area_rect(egui::Id::new("Preference Settings"))).unwrap();
    h.click(h.text_rect("Show Vertices As Dots", win).expect("the checkbox").center());
    h.frames(2);
    assert!(!h.app.state.prefs.vertex_dots);
    assert_eq!(dots(&h, 11.0), 0, "no squares");
    assert_eq!(ticks(&h) - other_lines, at_default * 2, "a tick mark (two strokes) per vertex");
}

/// Preferences > Viewports > Handle Size: a selected Bezier spline vertex's
/// handle squares are 2 × Size + 1 pixels (7 at the default 3); Size 5 makes
/// them 11.
#[test]
fn preferences_handle_size_sizes_spline_handles() {
    let mut h = Harness::new();
    h.cmd(Command::CreateShape { kind: loom_commands::ShapeKind::Circle, position: [0.0; 3], size: [20.0, 20.0, 0.0] });
    h.cmd(Command::ConvertToEditableSpline);
    h.cmd(Command::SelectionMode { mode: loom_commands::SelectionMode::Vertex });
    h.cmd(Command::SelectAll);
    let green = egui::Color32::from_rgb(90, 230, 90);
    let squares = |h: &Harness, side: f32| -> usize {
        fn walk(s: &egui::Shape, c: egui::Color32, side: f32, n: &mut usize) {
            match s {
                egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, c, side, n)),
                egui::Shape::Rect(r) if r.fill == c && (r.rect.width() - side).abs() < 0.01 => *n += 1,
                _ => {}
            }
        }
        let mut n = 0;
        h.shapes.iter().for_each(|s| walk(&s.shape, green, side, &mut n));
        n
    };
    h.frames(2);
    let n = squares(&h, 7.0);
    assert!(n >= 8, "two handles on each of the circle's four vertices: {n}");
    h.cmd(Command::Preferences);
    let win = h.ctx.memory(|m| m.area_rect(egui::Id::new("Preference Settings"))).unwrap();
    h.click(h.text_rect("Viewports", win).unwrap().center());
    h.click(h.spinner_after("Handle Size:").center());
    h.mods = egui::Modifiers::COMMAND;
    h.key(egui::Key::A);
    h.mods = egui::Modifiers::NONE;
    h.run(vec![egui::Event::Text("5".into())]);
    h.key(egui::Key::Enter);
    h.frames(2);
    assert_eq!(h.app.state.prefs.handle_size, 5);
    assert_eq!(squares(&h, 11.0), n);
    assert_eq!(squares(&h, 7.0), 0);
}

/// Preferences > Viewports > Draw Links as Lines: Display Links draws the
/// link with its diamond; with the preference on, a plain line.
#[test]
fn preferences_draw_links_as_lines() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1400.0));
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [0.0; 3], size: [10.0; 3] });
    let a = *h.app.state.selection.iter().next().unwrap();
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [40.0, 0.0, 0.0], size: [10.0; 3] });
    let b = *h.app.state.selection.iter().next().unwrap();
    h.cmd(Command::SetParent { id: b.0, parent: Some(a.0) });
    h.app.panel_tab = crate::Tab::Display;
    h.frames(2);
    h.click_widget("Link Display");
    h.click(h.find(Role::CheckBox, "Display Links").center());
    assert!(h.app.state.scene.node(b).unwrap().display.display_links);
    let diamonds = |h: &Harness| -> usize {
        fn walk(s: &egui::Shape, n: &mut usize) {
            match s {
                egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, n)),
                egui::Shape::Path(p) if p.closed && p.points.len() == 4 && p.fill == egui::Color32::TRANSPARENT && (p.points[0].x - p.points[2].x).abs() < 0.01 && (p.points[0].y - p.points[2].y - -8.0).abs() < 0.01 => *n += 1,
                _ => {}
            }
        }
        let mut n = 0;
        h.shapes.iter().for_each(|s| walk(&s.shape, &mut n));
        n
    };
    h.frames(2);
    let n = diamonds(&h);
    assert!(n >= 1, "the link's diamond shows");
    h.cmd(Command::Preferences);
    let win = h.ctx.memory(|m| m.area_rect(egui::Id::new("Preference Settings"))).unwrap();
    h.click(h.text_rect("Viewports", win).unwrap().center());
    let win = h.ctx.memory(|m| m.area_rect(egui::Id::new("Preference Settings"))).unwrap();
    h.click(h.text_rect("Draw Links as Lines", win).expect("the checkbox").center());
    h.frames(2);
    assert!(h.app.state.prefs.links_as_lines);
    assert_eq!(diamonds(&h), 0, "plain lines");
}

/// Preferences > Viewports > Backface Cull on Object Creation: objects
/// created after it is turned on start with Backface Cull on; earlier ones keep theirs.
#[test]
fn preferences_backface_cull_on_object_creation() {
    let mut h = Harness::new();
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [0.0; 3], size: [10.0; 3] });
    let a = *h.app.state.selection.iter().next().unwrap();
    assert!(!h.app.state.scene.node(a).unwrap().display.backface_cull);
    h.cmd(Command::Preferences);
    let win = h.ctx.memory(|m| m.area_rect(egui::Id::new("Preference Settings"))).unwrap();
    h.click(h.text_rect("Viewports", win).unwrap().center());
    let win = h.ctx.memory(|m| m.area_rect(egui::Id::new("Preference Settings"))).unwrap();
    h.click(h.text_rect("Backface Cull on Object Creation", win).expect("the checkbox").center());
    assert!(h.app.state.prefs.backface_cull_on_creation);
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Sphere, position: [30.0, 0.0, 0.0], size: [10.0; 3] });
    let b = *h.app.state.selection.iter().next().unwrap();
    assert!(h.app.state.scene.node(b).unwrap().display.backface_cull, "the new sphere culls its backfaces");
    assert!(!h.app.state.scene.node(a).unwrap().display.backface_cull, "the box made before keeps its setting");
}

/// Configure Modifier Sets: a modifier dragged from the Modifiers list onto
/// a button takes that button.
#[test]
fn configure_modifier_sets_drag_a_modifier_onto_a_button() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1400.0));
    h.cmd(Command::ConfigureModifierSetsDialog);
    h.frames(2);
    assert_eq!(h.app.state.modifier_set, ["XForm", "Normal", "Smooth", "Poly Select"]);
    let win = h.ctx.memory(|m| m.area_rect(egui::Id::new("Configure Modifier Sets"))).expect("the dialog");
    let bend = h.text_rects("Bend").into_iter().find(|r| win.contains_rect(*r)).unwrap_or_else(|| panic!("Bend in the Modifiers list: {:?} in {win:?}", h.text_rects("Bend")));
    let smooth = h.text_rects("Smooth").into_iter().find(|r| win.contains_rect(*r) && r.min.x > bend.max.x).expect("the Smooth button");
    h.drag(bend.center(), smooth.center());
    h.frames(2);
    assert_eq!(h.app.state.modifier_set, ["XForm", "Normal", "Bend", "Poly Select"]);
}
