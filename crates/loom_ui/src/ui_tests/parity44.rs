//! The parity44 round.

use super::*;
use egui::accesskit::Role;

/// Opens a menu bar menu and its submenus, then clicks the item.
fn menu_path(h: &mut Harness, path: &[&str]) {
    h.click(h.find(Role::Button, path[0]).center());
    let in_menu = |h: &Harness, label: &str| {
        let cp = egui::containers::panel::PanelState::load(&h.ctx, egui::Id::new("command_panel")).map(|p| p.rect);
        let all = h.find_all(Role::Button, label);
        all.iter().copied().find(|r| !cp.is_some_and(|c| c.contains(r.center()))).unwrap_or_else(|| panic!("no menu entry {label:?}: {all:?}")).center()
    };
    for sub in &path[1..path.len() - 1] {
        let p = in_menu(h, sub);
        h.run(vec![egui::Event::PointerMoved(p)]);
        h.frames(2);
    }
    let p = in_menu(h, path[path.len() - 1]);
    h.click(p);
}

/// Right-clicks the Configure Modifier Sets button (its menu opens).
fn modifier_sets_menu(h: &mut Harness) {
    let cfg = h.find(Role::Button, "Configure Modifier Sets").center();
    h.run(vec![egui::Event::PointerMoved(cfg)]);
    h.run(vec![egui::Event::PointerButton { pos: cfg, button: egui::PointerButton::Secondary, pressed: true, modifiers: egui::Modifiers::NONE }]);
    h.run(vec![egui::Event::PointerButton { pos: cfg, button: egui::PointerButton::Secondary, pressed: false, modifiers: egui::Modifiers::NONE }]);
    h.frames(1);
}

/// The Selection Modifiers set's Turn To Poly / Turn To Mesh buttons add
/// their modifiers (the set named them unlike the Modifier List did, so
/// they never resolved).
#[test]
fn selection_modifiers_set_turn_to_buttons_add_their_modifiers() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1400.0));
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [0.0; 3], size: [10.0; 3] });
    let id = selected(&h)[0];
    h.app.panel_tab = crate::Tab::Modify;
    h.frames(2);
    modifier_sets_menu(&mut h);
    h.click(h.find(Role::Button, "Selection Modifiers").center());
    h.frames(1);
    if !h.app.state.show_modifier_set {
        h.click(h.find(Role::Button, "Configure Modifier Sets").center());
        h.frames(1);
    }
    assert!(h.app.state.show_modifier_set, "the set's buttons show");
    h.click(h.find(Role::Button, "Turn To Poly").center());
    h.frames(1);
    h.click(h.find(Role::Button, "Turn To Mesh").center());
    h.frames(1);
    let names: Vec<String> = h.app.state.scene.node(id).unwrap().modifiers.iter().map(|m| m.name.clone()).collect();
    assert_eq!(names, ["Turn To Poly", "Turn To Mesh"]);
}

/// A light's float parameter.
fn light_value(h: &Harness, id: loom_scene::NodeId, name: &str) -> f32 {
    match h.app.state.scene.node(id).unwrap().object.parameters().into_iter().find(|(n, _)| *n == name).unwrap().1 {
        loom_scene::ParamValue::Float(f) => f,
        v => panic!("{name} is {v:?}"),
    }
}

/// Select and Manipulate on a selected Target Spot: its Hotspot and
/// Falloff circles at the target are manipulators. Dragging the falloff
/// circle outward widens the cone; dragging the hotspot circle (grabbed
/// anywhere on it) past the falloff pushes the falloff along, as the
/// spinners do; each drag is one undo step.
#[test]
fn spotlight_hotspot_and_falloff_circles_are_manipulators() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600.0, 1000.0));
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [0.0, 0.0, -10.0], size: [400.0, 400.0, 10.0] });
    let r = h.app.dispatch(Command::CreateLight { kind: loom_commands::light::LightKind::TargetSpot, position: [0.0, 0.0, 200.0], target: [0.0; 3] }).unwrap();
    h.frames(2);
    let spot = h.app.state.scene.nodes().find(|n| matches!(n.object, loom_scene::ObjectKind::Light(_))).map(|n| n.id).unwrap_or_else(|| panic!("a light: {r}"));
    h.cmd(Command::SelectNodes { ids: vec![spot.0], op: loom_commands::SelectOp::Replace });
    h.cmd(Command::SelectAndManipulate);
    h.cmd(Command::MaximizeViewportToggle);
    h.cmd(Command::ZoomExtentsAll);
    h.frames(30);
    let (hot0, fall0) = (light_value(&h, spot, "Hotspot"), light_value(&h, spot, "Falloff"));
    let ms = crate::viewport_widget::manipulators(&h.app);
    let fall = ms.iter().find(|m| m.name == "Falloff").expect("a Falloff manipulator");
    let r_fall = fall.ring.unwrap();
    assert!((r_fall - 200.0 * (fall0 * 0.5).to_radians().tan()).abs() < 0.01, "the falloff circle at the target");
    // The two circles lie a few pixels apart: the press takes the nearer.
    let press = h.screen_of(Vec3::new(r_fall, 0.0, 0.0));
    let i = h.app.state.active_viewport;
    let proj = crate::gizmo::Projection::new(h.app.camera_for(i).view_matrix(), h.app.camera_for(i).projection_matrix(h.app.viewport_rects[i].width() / h.app.viewport_rects[i].height()), h.app.viewport_rects[i]);
    let under: Vec<&str> = ms.iter().filter(|m| m.hits(&proj, press)).map(|m| m.name).collect();
    assert_eq!(under, ["Hotspot", "Falloff"], "both circles are under the press");
    assert_eq!(crate::viewport_widget::manipulator_at(crate::viewport_widget::manipulators(&h.app), &proj, press).map(|m| m.name), Some("Falloff"));
    // Widen the falloff: drag its circle out along X.
    h.drag(h.screen_of(Vec3::new(r_fall, 0.0, 0.0)), h.screen_of(Vec3::new(r_fall + 40.0, 0.0, 0.0)));
    let fall1 = light_value(&h, spot, "Falloff");
    let want = 2.0 * ((r_fall + 40.0) / 200.0).atan().to_degrees();
    assert!((fall1 - want).abs() < 1.5, "the falloff follows the circle: {fall1} vs {want}");
    assert_eq!(light_value(&h, spot, "Hotspot"), hot0, "the hotspot stays");
    h.cmd(Command::UndoSceneOperation);
    assert_eq!(light_value(&h, spot, "Falloff"), fall0, "one undo step");
    // The hotspot circle grabbed on its Y side, dragged past the falloff.
    let r_hot = 200.0 * (hot0 * 0.5).to_radians().tan();
    h.drag(h.screen_of(Vec3::new(0.0, r_hot, 0.0)), h.screen_of(Vec3::new(0.0, r_fall + 30.0, 0.0)));
    let (hot2, fall2) = (light_value(&h, spot, "Hotspot"), light_value(&h, spot, "Falloff"));
    assert!(hot2 > fall0, "the hotspot grew past the old falloff: {hot2}");
    assert!(fall2 > hot2, "the falloff stays outside the hotspot: {fall2} > {hot2}");
}

/// Select and Manipulate with a UVW Map (Planar) the active stack entry:
/// dragging the gizmo's width edge handle changes Width (the edge follows
/// the pointer), the circle beside the U edge U Tile; one undo step each.
#[test]
fn uvw_map_gizmo_edges_and_tile_circles_are_manipulators() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600.0, 1000.0));
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Plane, position: [0.0; 3], size: [100.0, 100.0, 0.0] });
    let id = selected(&h)[0];
    h.cmd(Command::AddModifier { name: "UVW Map".into() });
    h.app.panel_tab = crate::Tab::Modify;
    h.cmd(Command::SelectAndManipulate);
    h.cmd(Command::MaximizeViewportToggle);
    h.cmd(Command::ZoomExtents);
    h.frames(30);
    let param = |h: &Harness, name: &str| match h.app.state.scene.node(id).unwrap().modifiers[0].modifier.parameters().into_iter().find(|(n, _)| *n == name).unwrap().1 {
        loom_scene::ParamValue::Float(f) => f,
        v => panic!("{name} is {v:?}"),
    };
    let w0 = param(&h, "Width");
    let ms = crate::viewport_widget::manipulators(&h.app);
    let names: Vec<&str> = ms.iter().map(|m| m.name).collect();
    assert_eq!(names, ["Width", "Length", "U Tile", "V Tile"]);
    let width = ms.iter().find(|m| m.name == "Width").unwrap();
    let (a, dir) = (width.handle, width.dir);
    h.drag(h.screen_of(a), h.screen_of(a + dir * 10.0));
    let w1 = param(&h, "Width");
    assert!((w1 - (w0 + 20.0)).abs() < 1.0, "the edge followed the pointer: {w0} -> {w1}");
    h.cmd(Command::UndoSceneOperation);
    assert_eq!(param(&h, "Width"), w0, "one undo step");
    let ms = crate::viewport_widget::manipulators(&h.app);
    let tile = ms.iter().find(|m| m.name == "U Tile").unwrap();
    let (a, dir) = (tile.handle, tile.dir);
    h.drag(h.screen_of(a), h.screen_of(a + dir * w0));
    let u = param(&h, "U Tile");
    assert!((u - 2.0).abs() < 0.1, "a gizmo width of drag adds a tile: {u}");
    // Real-World Map Size on: no size or tiling handles.
    h.cmd(Command::SetModifierParameter { index: 0, name: "Real-World Map Size".into(), value: 1.0 });
    assert!(crate::viewport_widget::manipulators(&h.app).is_empty());
}

/// The sub-object selection as sorted raw ids.
fn sub_ids(h: &Harness) -> Vec<u32> {
    let mut v: Vec<u32> = loom_commands::execute::selected_ids_raw(&h.app.state).into_iter().flat_map(|(_, v)| v).collect();
    v.sort_unstable();
    v
}

/// Edit Poly modifier > Selection: Get Stack Selection takes the polygons a
/// Poly Select below passes up; with Use Stack Selection on, Ctrl+D and
/// clicks no longer change the selection, which follows the Poly Select.
#[test]
fn edit_poly_get_and_use_stack_selection() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1400.0));
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [0.0; 3], size: [30.0; 3] });
    let id = selected(&h)[0];
    h.cmd(Command::AddModifier { name: "Poly Select".into() });
    h.cmd(Command::ModifierSubobjectLevel { index: 0, level: 4 });
    h.cmd(Command::SelectSub { node: Some(id.0), ids: vec![0, 2], op: loom_commands::SelectOp::Replace });
    h.cmd(Command::ModifierSubobjectLevel { index: 0, level: 0 });
    h.cmd(Command::AddModifier { name: "Edit Poly".into() });
    h.app.panel_tab = crate::Tab::Modify;
    h.frames(2);
    assert_eq!(h.app.state.scene.node(id).unwrap().active_entry, Some(1), "the Edit Poly is the active entry");
    assert!(sub_ids(&h).is_empty());
    h.click(h.find(Role::Button, "Get Stack Selection").center());
    assert_eq!(h.app.state.selection_mode, SelectionMode::Face, "the stack's level");
    assert_eq!(sub_ids(&h), [0, 2], "the Poly Select's polygons");
    // Use Stack Selection: Select None (Ctrl+D) is refused.
    h.click(h.find(Role::CheckBox, "Use Stack Selection").center());
    assert!(matches!(h.app.state.scene.node(id).unwrap().modifiers[1].modifier, loom_scene::Modifier::EditPoly { use_stack_selection: true, .. }));
    h.mods = egui::Modifiers::COMMAND;
    h.key(egui::Key::D);
    h.mods = egui::Modifiers::NONE;
    assert_eq!(sub_ids(&h), [0, 2], "the selection stays the stack's");
    assert!(h.app.dispatch(Command::SelectSub { node: Some(id.0), ids: vec![1], op: loom_commands::SelectOp::Replace }).is_err());
    // Off again: selecting by hand works.
    h.click(h.find(Role::CheckBox, "Use Stack Selection").center());
    h.mods = egui::Modifiers::COMMAND;
    h.key(egui::Key::D);
    h.mods = egui::Modifiers::NONE;
    assert!(sub_ids(&h).is_empty());
}

/// Modifiers > Conversion > Turn To Patch: a box's six quads flow up as six
/// quad patches (an Edit Patch above edits them); Quads to Quad Patches off
/// gives twelve triangle patches.
#[test]
fn turn_to_patch_turns_quads_into_quad_patches() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1400.0));
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [0.0; 3], size: [30.0; 3] });
    let id = selected(&h)[0];
    h.app.panel_tab = crate::Tab::Modify;
    h.frames(2);
    menu_path(&mut h, &["Modifiers", "Conversion", "Turn To Patch"]);
    h.frames(2);
    assert_eq!(h.app.state.scene.node(id).unwrap().modifiers.last().map(|m| m.name.as_str()), Some("Turn To Patch"));
    let patch = h.app.state.scene.eval_mesh(id).value.patch.clone().expect("patches flow up");
    assert_eq!(patch.patches.len(), 6);
    assert!(patch.patches.iter().all(|p| p.is_quad()), "quad patches");
    // Quads to Quad Patches off: triangles.
    // The Parameters grid: the label, its checkbox to the right on the row.
    let l = h.find(Role::Label, "Quads to Quad Patches");
    let cb = h.widgets.iter().filter(|(r, _, w)| *r == Role::CheckBox && w.min.x >= l.max.x - 1.0 && (w.center().y - l.center().y).abs() < l.height()).map(|w| w.2).min_by(|a, b| a.min.x.total_cmp(&b.min.x)).expect("its checkbox");
    h.click(cb.center());
    let patch = h.app.state.scene.eval_mesh(id).value.patch.clone().expect("patches flow up");
    assert_eq!(patch.patches.len(), 12);
    assert!(patch.patches.iter().all(|p| !p.is_quad()));
    // An Edit Patch above takes the patches.
    h.cmd(Command::AddModifier { name: "Edit Patch".into() });
    match &h.app.state.scene.node(id).unwrap().modifiers[1].modifier {
        loom_scene::Modifier::EditPatch { patch, .. } => assert_eq!(patch.patch.patches.len(), 12),
        m => panic!("{m:?}"),
    }
}

/// Select and Manipulate with an HI chain's goal selected: the Swivel Angle
/// handle sits on the elbow, on a circle round the root-to-goal axis;
/// dragging it a quarter turn round the circle turns the swivel angle by
/// about 90 degrees, in one undo step.
#[test]
fn hi_solver_swivel_angle_manipulator() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600.0, 1000.0));
    let r = h.app.dispatch(Command::CreateBoneChain { points: vec![[0.0; 3], [0.0, 0.0, 20.0], [20.0, 0.0, 20.0], [20.0, 0.0, 40.0]], name: None }).unwrap();
    let ids: Vec<loom_scene::NodeId> = r["nodes"].as_array().unwrap().iter().map(|v| loom_scene::NodeId(v.as_u64().unwrap())).collect();
    h.cmd(Command::CreateIkChain { start: ids[0].0, end: ids[2].0, solver: "hi".into(), name: None });
    let goal = h.app.state.scene.ik_chains[0].goal;
    h.cmd(Command::SelectNodes { ids: vec![goal.0], op: loom_commands::SelectOp::Replace });
    h.cmd(Command::SelectAndManipulate);
    h.cmd(Command::MaximizeViewportToggle);
    h.cmd(Command::ZoomExtentsAll);
    h.frames(30);
    let ms = crate::viewport_widget::manipulators(&h.app);
    let m = ms.iter().find(|m| m.name == "Swivel Angle").expect("a Swivel Angle manipulator");
    let elbow = h.app.state.scene.world_matrix(ids[1]).w_axis.truncate();
    assert!(m.handle.distance(elbow) < 1e-3, "the handle on the elbow: {:?} vs {elbow:?}", m.handle);
    let up = m.plane_up.unwrap();
    let (from, to) = (m.handle, m.origin + up * m.ring.unwrap());
    h.drag(h.screen_of(from), h.screen_of(to));
    let sw = h.app.state.scene.ik_chains[0].swivel_deg;
    assert!((sw - 90.0).abs() < 15.0, "a quarter turn: {sw}");
    h.cmd(Command::UndoSceneOperation);
    assert_eq!(h.app.state.scene.ik_chains[0].swivel_deg, 0.0, "one undo step");
}

/// Clicks the Modifier List open (the combo left of the set button).
pub(super) fn open_modifier_list(h: &mut Harness) {
    let set_button = h.find(Role::Button, "Show / hide the modifier button set");
    let list = h.widgets.iter().filter(|(r, _, w)| *r == Role::ComboBox && w.max.x <= set_button.min.x + 1.0 && (w.center().y - set_button.center().y).abs() < set_button.height()).max_by(|a, b| a.2.min.x.total_cmp(&b.2.min.x)).map(|w| w.2).expect("the Modifier List");
    h.click(list.center());
    h.frames(1);
}

/// A node's evaluated vertices relative to its pivot.
fn local_shape(h: &Harness, id: loom_scene::NodeId) -> Vec<Vec3> {
    h.app.state.scene.eval_mesh(id).value.mesh.vertices().iter().map(|v| v.position).collect()
}

/// Modifier List > Use Pivot Points (off by default, offered with several
/// objects selected): a Bend added to two boxes is one modifier about the
/// selection's centre, so the boxes bend differently and an Angle change on
/// one changes both; with Use Pivot Points on each bends about its own pivot.
#[test]
fn use_pivot_points_off_bends_the_selection_as_a_whole() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1400.0));
    let mut boxes = Vec::new();
    for x in [-30.0, 30.0] {
        h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [x, 0.0, 0.0], size: [10.0, 10.0, 40.0] });
        boxes.push(selected(&h)[0]);
    }
    let (a, b) = (boxes[0], boxes[1]);
    h.cmd(Command::SelectNodes { ids: vec![a.0, b.0], op: loom_commands::SelectOp::Replace });
    h.app.panel_tab = crate::Tab::Modify;
    h.frames(2);
    open_modifier_list(&mut h);
    assert!(!h.app.state.use_pivot_points, "off by default");
    assert!(h.has(Role::CheckBox, "Use Pivot Points"), "the list's first item");
    h.click(h.find(Role::Button, "Bend").center());
    h.frames(1);
    let sa = &h.app.state.scene.node(a).unwrap().modifiers[0];
    let sb = &h.app.state.scene.node(b).unwrap().modifiers[0];
    assert_eq!((sa.instance_of, sb.instance_of), (None, Some((a, 0))), "one modifier shared by both");
    h.cmd(Command::SetModifierParameter { index: 0, name: "Angle".into(), value: 90.0 });
    let (ma, mb) = (local_shape(&h, a), local_shape(&h, b));
    let differ = ma.iter().zip(&mb).any(|(p, q)| p.distance(*q) > 0.5);
    assert!(differ, "about the selection's centre the two boxes bend differently");
    // One Angle for both: set from b alone.
    h.cmd(Command::SelectNodes { ids: vec![b.0], op: loom_commands::SelectOp::Replace });
    h.cmd(Command::SetModifierParameter { index: 0, name: "Angle".into(), value: 45.0 });
    let angle_a = match h.app.state.scene.resolved_modifier(a, 0).unwrap().parameters().into_iter().find(|(n, _)| *n == "Angle").unwrap().1 {
        loom_scene::ParamValue::Float(f) => f,
        v => panic!("{v:?}"),
    };
    assert_eq!(angle_a, 45.0);
    // Use Pivot Points on: two more Bends work about each pivot alike.
    h.cmd(Command::SelectNodes { ids: vec![a.0, b.0], op: loom_commands::SelectOp::Replace });
    h.cmd(Command::DeleteModifier { index: 0 });
    open_modifier_list(&mut h);
    h.click(h.find(Role::CheckBox, "Use Pivot Points").center());
    assert!(h.app.state.use_pivot_points);
    if !h.has(Role::Button, "Bend") {
        open_modifier_list(&mut h);
    }
    h.click(h.find(Role::Button, "Bend").center());
    h.frames(1);
    assert_eq!(h.app.state.scene.node(b).unwrap().modifiers[0].instance_of, None, "each its own");
    h.cmd(Command::SetModifierParameter { index: 0, name: "Angle".into(), value: 90.0 });
    let (ma, mb) = (local_shape(&h, a), local_shape(&h, b));
    assert!(ma.iter().zip(&mb).all(|(p, q)| p.distance(*q) < 1e-3), "about their own pivots they bend alike");
}

/// A node's object float parameter.
fn obj_param(h: &Harness, id: loom_scene::NodeId, name: &str) -> f32 {
    h.app.state.scene.node(id).unwrap().object.parameters().into_iter().find(|(n, _)| *n == name).unwrap_or_else(|| panic!("no {name}")).1.as_f64() as f32
}

/// The Top viewport made active and maximized.
fn top_maximized(h: &mut Harness) {
    let top = h.app.state.viewports.iter().position(|v| v.kind == loom_commands::ViewKind::Top).unwrap();
    h.app.state.active_viewport = top;
    h.cmd(Command::MaximizeViewportToggle);
    h.frames(3);
}

/// Create > Helpers > Manipulators > Slider: a click puts the slider there
/// in screen space. Wired to a box's Height, dragging its triangle in
/// Select and Manipulate drives the height; the circle hides the bar; off
/// manipulate a click on it selects it.
#[test]
fn slider_manipulator_is_placed_by_a_click_and_drives_a_wired_parameter() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600.0, 1000.0));
    top_maximized(&mut h);
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [0.0; 3], size: [10.0; 3] });
    let bx = selected(&h)[0];
    menu_path(&mut h, &["Create", "Helpers", "Manipulators", "Slider"]);
    h.frames(2);
    let rect = h.app.viewport_rects[h.app.state.active_viewport];
    let at = rect.min + egui::vec2(200.0, 150.0);
    h.click(at);
    h.frames(2);
    let slider = h.app.state.scene.nodes().find(|n| matches!(&n.object, loom_scene::ObjectKind::Manipulator(m) if m.kind == loom_scene::ManipKind::Slider)).map(|n| n.id).expect("a slider");
    assert!((obj_param(&h, slider, "X Position") - 200.0 / rect.width()).abs() < 1e-3);
    assert!((obj_param(&h, slider, "Y Position") - 150.0 / rect.height()).abs() < 1e-3);
    assert_eq!((obj_param(&h, slider, "Value"), obj_param(&h, slider, "Minimum"), obj_param(&h, slider, "Maximum"), obj_param(&h, slider, "Width")), (0.0, 0.0, 100.0, 100.0));
    h.app.start_create(None);
    h.cmd(Command::WireParameter { source_node: slider.0, source_param: "Value".into(), target_node: bx.0, target_param: "Height".into(), two_way: None, scale: None, offset: None, expression: None });
    h.cmd(Command::SelectAndManipulate);
    h.frames(2);
    let m = match &h.app.state.scene.node(slider).unwrap().object { loom_scene::ObjectKind::Manipulator(m) => (**m).clone(), _ => unreachable!() };
    let l = crate::viewport_widget::slider_layout(&m, rect);
    // The triangle dragged to three quarters of the bar.
    let to = egui::pos2(l.bar.0.x + 0.75 * (l.bar.1.x - l.bar.0.x), l.triangle.y);
    h.drag(l.triangle + egui::vec2(0.0, 3.0), to);
    assert!((obj_param(&h, slider, "Value") - 75.0).abs() < 0.02, "value {}", obj_param(&h, slider, "Value"));
    assert!((obj_param(&h, bx, "Height") - 75.0).abs() < 0.02, "the wired height follows");
    h.cmd(Command::UndoSceneOperation);
    assert_eq!(obj_param(&h, slider, "Value"), 0.0, "one undo step");
    // The circle hides the bar (the label stays), and shows it again.
    h.click(l.toggle);
    assert_eq!(obj_param(&h, slider, "Hide"), 1.0);
    h.click(l.toggle);
    assert_eq!(obj_param(&h, slider, "Hide"), 0.0);
    // The square moves it.
    h.drag(l.mover.center(), l.mover.center() + egui::vec2(100.0, 50.0));
    assert!((obj_param(&h, slider, "X Position") - 300.0 / rect.width()).abs() < 2e-3);
    // Off manipulate, a click on the bar selects the slider.
    h.cmd(Command::SelectAndManipulate);
    h.cmd(Command::SelectNone);
    let l = crate::viewport_widget::slider_layout(&match &h.app.state.scene.node(slider).unwrap().object { loom_scene::ObjectKind::Manipulator(m) => (**m).clone(), _ => unreachable!() }, rect);
    h.click(egui::pos2((l.bar.0.x + l.bar.1.x) * 0.5, l.bar.0.y));
    assert_eq!(selected(&h), vec![slider]);
}

/// Create > Helpers > Manipulators > Plane Angle in Top: the drag sets
/// Distance; in Select and Manipulate the lever's handle turns about the
/// pivot and sets Angle (a quarter turn = 90).
#[test]
fn plane_angle_manipulator_is_dragged_out_and_turned() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600.0, 1000.0));
    top_maximized(&mut h);
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [0.0; 3], size: [100.0; 3] });
    h.cmd(Command::ZoomExtents);
    h.cmd(Command::SelectNone);
    menu_path(&mut h, &["Create", "Helpers", "Manipulators", "Plane Angle"]);
    h.frames(2);
    h.drag(h.screen_of(Vec3::ZERO), h.screen_of(Vec3::new(40.0, 0.0, 0.0)));
    h.app.start_create(None);
    let id = h.app.state.scene.nodes().find(|n| matches!(&n.object, loom_scene::ObjectKind::Manipulator(m) if m.kind == loom_scene::ManipKind::PlaneAngle)).map(|n| n.id).expect("a plane angle");
    let d = obj_param(&h, id, "Distance");
    assert!((d - 40.0).abs() < 1.0, "distance {d}");
    assert_eq!((obj_param(&h, id, "Angle"), obj_param(&h, id, "Size")), (0.0, 1.0));
    h.cmd(Command::SelectNodes { ids: vec![id.0], op: loom_commands::SelectOp::Replace });
    h.cmd(Command::SelectAndManipulate);
    h.frames(2);
    let ms = crate::viewport_widget::manipulators(&h.app);
    let m = ms.iter().find(|m| m.id == id).expect("its manipulator");
    // In Top the lever points up the screen (+Y).
    assert!((m.handle - Vec3::new(0.0, d, 0.0)).length() < 0.5, "handle {:?}", m.handle);
    // A quarter turn counter-clockwise: to -X.
    let (a, b) = (h.screen_of(m.handle), h.screen_of(Vec3::new(-d, 0.0, 0.0)));
    let mid = h.screen_of(Vec3::new(-d * 0.7071, d * 0.7071, 0.0));
    h.run(vec![egui::Event::PointerMoved(a)]);
    h.run(vec![egui::Event::PointerButton { pos: a, button: egui::PointerButton::Primary, pressed: true, modifiers: egui::Modifiers::NONE }]);
    for p in [mid, b] {
        h.run(vec![egui::Event::PointerMoved(p)]);
    }
    h.run(vec![egui::Event::PointerButton { pos: b, button: egui::PointerButton::Primary, pressed: false, modifiers: egui::Modifiers::NONE }]);
    h.frames(1);
    let ang = obj_param(&h, id, "Angle");
    assert!((ang - 90.0).abs() < 1.0, "angle {ang}");
    let m = crate::viewport_widget::manipulators(&h.app).into_iter().find(|m| m.id == id).unwrap();
    assert!((m.handle - Vec3::new(-d, 0.0, 0.0)).length() < 0.5, "the lever follows: {:?}", m.handle);
}

/// A Cone Angle manipulator (made in Top, pointing down -Z): dragging its
/// base circle outward opens the cone; the angle matches the new radius.
#[test]
fn cone_angle_manipulator_opens_by_its_base_circle() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600.0, 1000.0));
    top_maximized(&mut h);
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [0.0; 3], size: [200.0, 200.0, 10.0] });
    h.cmd(Command::ZoomExtents);
    h.cmd(Command::SelectNone);
    menu_path(&mut h, &["Create", "Helpers", "Manipulators", "Cone Angle"]);
    h.frames(2);
    h.drag(h.screen_of(Vec3::ZERO), h.screen_of(Vec3::new(50.0, 0.0, 0.0)));
    h.app.start_create(None);
    let id = h.app.state.scene.nodes().find(|n| matches!(&n.object, loom_scene::ObjectKind::Manipulator(m) if m.kind == loom_scene::ManipKind::ConeAngle)).map(|n| n.id).expect("a cone angle");
    let d = obj_param(&h, id, "Distance");
    assert!((d - 50.0).abs() < 1.0, "distance {d}");
    assert_eq!(obj_param(&h, id, "Angle"), 45.0);
    h.cmd(Command::SelectNodes { ids: vec![id.0], op: loom_commands::SelectOp::Replace });
    h.cmd(Command::SelectAndManipulate);
    h.frames(2);
    let m = crate::viewport_widget::manipulators(&h.app).into_iter().find(|m| m.id == id).expect("its manipulator");
    let r = m.ring.unwrap();
    assert!((r - d * 22.5_f32.to_radians().tan()).abs() < 0.05);
    h.drag(h.screen_of(m.handle), h.screen_of(m.handle + m.dir * 20.0));
    let want = 2.0 * ((r + 20.0) / d).atan().to_degrees();
    let ang = obj_param(&h, id, "Angle");
    assert!((ang - want).abs() < 1.0, "angle {ang} vs {want}");
}

/// A Planar UVW Map gizmo seen edge-on (Front, the gizmo flat in XY):
/// its Width handle still follows the pointer.
#[test]
fn uvw_map_width_handle_drags_with_the_gizmo_edge_on() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600.0, 1000.0));
    let front = h.app.state.viewports.iter().position(|v| v.kind == loom_commands::ViewKind::Front).unwrap();
    h.app.state.active_viewport = front;
    h.cmd(Command::MaximizeViewportToggle);
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Plane, position: [0.0; 3], size: [100.0, 100.0, 0.0] });
    let id = selected(&h)[0];
    h.cmd(Command::AddModifier { name: "UVW Map".into() });
    h.app.panel_tab = crate::Tab::Modify;
    h.cmd(Command::SelectAndManipulate);
    h.cmd(Command::ZoomExtents);
    h.frames(30);
    let width = |h: &Harness| h.app.state.scene.node(id).unwrap().modifiers[0].modifier.parameters().into_iter().find(|(n, _)| *n == "Width").unwrap().1.as_f64() as f32;
    let w0 = width(&h);
    let m = crate::viewport_widget::manipulators(&h.app).into_iter().find(|m| m.name == "Width").expect("the Width handle");
    h.drag(h.screen_of(m.handle), h.screen_of(m.handle + m.dir * 10.0));
    let w1 = width(&h);
    assert!((w1 - (w0 + 20.0)).abs() < 1.0, "{w0} -> {w1}");
}
