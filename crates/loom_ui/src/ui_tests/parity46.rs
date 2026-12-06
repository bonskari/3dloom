//! The parity46 round: Editable Patch / Patch Select selection tools (By
//! Vertex, Ignore Backfacing, Named Selections Copy / Paste, Shrink / Grow,
//! Ring / Loop, Select Open Edges), the PatchDeform gizmo, Move To Patch /
//! Move to Path.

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

/// A 30 × 30 Quad Patch of `n` × `n` patches at `at`.
fn quad_patch(h: &mut Harness, n: u32, at: [f32; 3]) -> loom_scene::NodeId {
    h.cmd(Command::CreatePatchGrid { quad: true, position: at, length: 30.0, width: 30.0 });
    let id = selected(h)[0];
    h.cmd(Command::SetParameter { id: id.0, name: "Length Segs".into(), value: n as f64 });
    h.cmd(Command::SetParameter { id: id.0, name: "Width Segs".into(), value: n as f64 });
    id
}

/// An Editable Patch of `n` × `n` patches at the origin, framed, Modify panel open.
fn editable_patch(h: &mut Harness, n: u32) -> loom_scene::NodeId {
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1000.0));
    let id = quad_patch(h, n, [0.0; 3]);
    h.cmd(Command::ConvertToEditablePatch);
    framed(h);
    h.app.panel_tab = crate::Tab::Modify;
    h.frames(2);
    id
}

fn world(h: &Harness, id: loom_scene::NodeId, p: Vec3) -> egui::Pos2 {
    h.screen_of(h.app.state.scene.world_matrix(id).transform_point3(p))
}

fn lattice(h: &Harness, id: loom_scene::NodeId) -> Vec<u32> {
    loom_commands::patch_edit::selected_lattice_ids(&h.app.state, id)
}

/// Editable Patch > Selection > By Vertex: at the Patch level a click on
/// the middle vertex takes the four patches round it; at the Handle level a
/// corner vertex gives its two handles; at the Edge level a region round the
/// middle vertex takes its four edges.
#[test]
fn editable_patch_by_vertex_clicks_and_regions() {
    let mut h = Harness::new();
    let id = editable_patch(&mut h, 2);
    h.key(egui::Key::Num4);
    h.click(h.find(Role::CheckBox, "By Vertex").center());
    assert!(h.app.state.select_by_vertex);
    h.click(world(&h, id, Vec3::ZERO));
    assert_eq!(lattice(&h, id), vec![0, 1, 2, 3], "every patch using the vertex");
    h.frames(1);
    assert_eq!(h.text_rects("4 Patches Selected").len(), 1);
    h.key(egui::Key::Num2);
    h.click(world(&h, id, Vec3::new(-15.0, -15.0, 0.0)));
    assert_eq!(lattice(&h, id).len(), 2, "the corner's two handles");
    h.key(egui::Key::Num3);
    h.key(egui::Key::Q);
    let (a, b) = (world(&h, id, Vec3::new(-3.0, -3.0, 0.0)), world(&h, id, Vec3::new(3.0, 3.0, 0.0)));
    h.drag(egui::pos2(a.x.min(b.x), a.y.min(b.y)), egui::pos2(a.x.max(b.x), a.y.max(b.y)));
    assert_eq!(lattice(&h, id).len(), 4, "the middle vertex's four edges");
}

/// Patch Select > Ignore Backfaces: a flipped patch facing away is not
/// picked while it is on, and is again once it is off; Select By Vertex
/// takes the patches round the clicked vertex.
#[test]
fn patch_select_ignore_backfaces_and_select_by_vertex() {
    let mut h = Harness::new();
    let id = editable_patch(&mut h, 2);
    h.cmd(Command::SubObjectLevel { level: 4 });
    h.cmd(Command::SelectSub { node: Some(id.0), ids: vec![0], op: loom_commands::SelectOp::Replace });
    h.cmd(Command::PatchFlipNormals);
    h.cmd(Command::SubObjectLevel { level: 0 });
    menu_path(&mut h, &["Modifiers", "Selection Modifiers", "Patch Select"]);
    h.frames(2);
    h.key(egui::Key::Num4);
    h.click(h.find(Role::CheckBox, "Ignore Backfaces").center());
    assert!(h.app.state.ignore_backfacing);
    eprintln!("DBG ps mode={:?} sel={:?} mods={:?}", h.app.state.selection_mode, selected(&h), h.app.state.scene.node(id).unwrap().modifiers.iter().map(|m| (m.name.clone(), m.sub_level)).collect::<Vec<_>>());
    let back = world(&h, id, Vec3::new(-7.0, -8.0, 0.0));
    h.click(back);
    assert_eq!(h.sub_count(), 0, "the flipped patch faces away");
    h.click(world(&h, id, Vec3::new(7.0, 8.0, 0.0)));
    eprintln!("DBG ps2 sub={} cam={:?} patches={:?}", h.sub_count(), { let c = &h.app.state.active().camera; (c.pitch, c.yaw) }, h.app.state.scene.node(id).unwrap().edit_patch().unwrap().patch.patches.iter().map(|q| q.v.clone()).collect::<Vec<_>>());
    assert_eq!(h.sub_count(), 1, "a patch facing the view");
    h.click(h.find(Role::CheckBox, "Ignore Backfaces").center());
    h.click(back);
    assert_eq!(h.sub_count(), 1);
    match &h.app.state.scene.node(id).unwrap().modifiers[0].modifier {
        loom_scene::Modifier::PatchSelect { selection, .. } => assert_eq!(selection.ids, vec![0]),
        m => panic!("{m:?}"),
    }
    h.click(h.find(Role::CheckBox, "Select By Vertex").center());
    h.click(world(&h, id, Vec3::ZERO));
    assert_eq!(h.sub_count(), 4);
}

/// Named Selections > Copy picks a named set from its list into the copy
/// buffer; on another patch object at the same level Paste selects it.
#[test]
fn editable_patch_named_selection_copy_and_paste_between_objects() {
    let mut h = Harness::new();
    let a = editable_patch(&mut h, 2);
    h.cmd(Command::SubObjectLevel { level: 4 });
    h.cmd(Command::SelectSub { node: Some(a.0), ids: vec![1, 3], op: loom_commands::SelectOp::Replace });
    h.cmd(Command::NamedSubSelectionCopy { name: "pair".into() });
    h.cmd(Command::SubObjectLevel { level: 0 });
    let b = quad_patch(&mut h, 2, [60.0, 0.0, 0.0]);
    h.cmd(Command::ConvertToEditablePatch);
    h.cmd(Command::SelectNodes { ids: vec![a.0], op: loom_commands::SelectOp::Replace });
    h.key(egui::Key::Num4);
    h.click(h.find(Role::Button, "Copy").center());
    h.frames(1);
    h.click(h.find(Role::Button, "pair").center());
    assert_eq!(h.app.state.named_sub_buffer.as_ref().map(|b| b.ids.len()), Some(2));
    h.cmd(Command::SubObjectLevel { level: 0 });
    h.cmd(Command::SelectNodes { ids: vec![b.0], op: loom_commands::SelectOp::Replace });
    h.key(egui::Key::Num4);
    h.click(h.find(Role::Button, "Paste").center());
    assert_eq!(lattice(&h, b), vec![1, 3]);
}

/// Editable Patch > Selection at the Patch level: a click reads "Patch 5
/// Selected", Grow takes all nine, Shrink the middle one again; at the Edge
/// level Loop runs along the clicked edge's row, Ring across its column,
/// Select Open Edges adds the twelve outline edges.
#[test]
fn editable_patch_shrink_grow_ring_loop_and_open_edges() {
    let mut h = Harness::new();
    let id = editable_patch(&mut h, 3);
    h.key(egui::Key::Num4);
    h.click(world(&h, id, Vec3::new(1.0, 2.0, 0.0)));
    assert_eq!(lattice(&h, id), vec![4]);
    h.frames(1);
    assert_eq!(h.text_rects("Patch 5 Selected").len(), 1, "one patch: its number");
    h.click(h.find(Role::Button, "Grow").center());
    assert_eq!(lattice(&h, id).len(), 9);
    h.click(h.find(Role::Button, "Shrink").center());
    assert_eq!(lattice(&h, id), vec![4]);
    h.key(egui::Key::Num3);
    h.click(world(&h, id, Vec3::new(0.0, -5.0, 0.0)));
    assert_eq!(lattice(&h, id).len(), 1, "the edge between lattice vertices 5 and 6");
    h.click(h.find(Role::Button, "Loop").center());
    assert_eq!(lattice(&h, id).len(), 3);
    h.click(world(&h, id, Vec3::new(0.0, -5.0, 0.0)));
    h.click(h.find(Role::Button, "Ring").center());
    assert_eq!(lattice(&h, id).len(), 4);
    eprintln!("DBG ring {:?} open {:?}", lattice(&h, id), h.app.state.scene.node(id).unwrap().edit_patch().unwrap().patch.open_edges());
    h.click(h.find(Role::Button, "Select Open Edges").center());
    assert_eq!(lattice(&h, id).len(), 4 + 12);
}

/// Line segment end points painted last frame in `color`.
fn segment_points(h: &Harness, color: egui::Color32) -> Vec<egui::Pos2> {
    fn walk(s: &egui::Shape, c: egui::Color32, out: &mut Vec<egui::Pos2>) {
        match s {
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, c, out)),
            egui::Shape::LineSegment { points, stroke } if stroke.color == c => out.extend(points),
            _ => {}
        }
    }
    let mut out = Vec::new();
    h.shapes.iter().for_each(|c| walk(&c.shape, color, &mut out));
    out
}

/// PatchDeform's gizmo is drawn as a copy of the picked patch where the
/// gizmo puts it (at first on the object's pivot); at the Gizmo level the
/// Move tool moves the drawn copy.
#[test]
fn patch_deform_draws_its_gizmo_patch() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1000.0));
    let patch = quad_patch(&mut h, 2, [0.0; 3]);
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Plane, position: [60.0, 0.0, 0.0], size: [10.0, 10.0, 0.0] });
    let plane = selected(&h)[0];
    framed(&mut h);
    h.app.panel_tab = crate::Tab::Modify;
    h.frames(2);
    menu_path(&mut h, &["Modifiers", "Animation Modifiers", "PatchDeform"]);
    h.frames(2);
    h.cmd(Command::PickModifierNode { index: 0, node: patch.0 });
    framed(&mut h);
    eprintln!("DBG gz before active={:?} prompt={:?}", h.app.state.scene.node(plane).unwrap().active_entry, h.app.state.status_prompt);
    let orange = egui::Color32::from_rgb(255, 160, 40);
    let near = |h: &Harness, w: Vec3| segment_points(h, orange).iter().any(|p| p.distance(h.screen_of(w)) < 1.5);
    assert!(segment_points(&h, orange).len() >= 2 * 12 * 9, "the patch copy's twelve edges as curves");
    assert!(near(&h, Vec3::new(60.0 - 15.0, -15.0, 0.0)), "the copy's corner at the plane's pivot");
    assert!(!near(&h, Vec3::new(-15.0, -15.0, 0.0)), "not on the patch itself");
    h.key(egui::Key::Num1);
    eprintln!("DBG gz after active={:?} prompt={:?} mode={:?}", h.app.state.scene.node(plane).unwrap().active_entry, h.app.state.status_prompt, h.app.state.selection_mode);
    assert_eq!(h.app.state.scene.node(plane).unwrap().modifiers[0].sub_level, 1, "the Gizmo level");
    h.cmd(Command::MoveSelection { delta: [0.0, 0.0, 10.0], system: None });
    h.frames(1);
    assert!(near(&h, Vec3::new(45.0, -15.0, 10.0)), "the drawn copy moved with the gizmo");
}

/// PatchDeform (WSM) > Pick Patch, then Move To Patch: the plane moves onto
/// the patch 50 units up and lies on it.
#[test]
fn patch_deform_wsm_move_to_patch_button() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1000.0));
    let patch = quad_patch(&mut h, 2, [0.0, 0.0, 50.0]);
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Plane, position: [5.0, 0.0, 0.0], size: [10.0, 10.0, 0.0] });
    let plane = selected(&h)[0];
    framed(&mut h);
    h.app.panel_tab = crate::Tab::Modify;
    h.frames(2);
    menu_path(&mut h, &["Modifiers", "Animation Modifiers", "PatchDeform (WSM)"]);
    h.frames(2);
    h.click_widget("Pick Patch");
    h.click(world(&h, patch, Vec3::new(7.0, 8.0, 0.0)));
    h.frames(2);
    h.click(h.find(Role::Button, "Move To Patch").center());
    assert_eq!(h.app.state.scene.node(plane).unwrap().transform.position.get(), Vec3::new(0.0, 0.0, 50.0));
    let m = h.app.state.scene.eval_mesh(plane).value.mesh.clone();
    let w = h.app.state.scene.object_matrix(plane);
    assert!(m.vertices().iter().all(|v| (w.transform_point3(v.position).z - 50.0).abs() < 1e-3), "on the patch");
}

/// PathDeform (WSM) > Move to Path: the box goes to the circle's first
/// vertex.
#[test]
fn path_deform_wsm_move_to_path_button() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1000.0));
    h.cmd(Command::CreateShape { kind: loom_commands::ShapeKind::Circle, position: [200.0, 0.0, 0.0], size: [100.0, 100.0, 0.0] });
    let circle = selected(&h)[0];
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [0.0; 3], size: [2.0, 2.0, 10.0] });
    let b = selected(&h)[0];
    h.app.panel_tab = crate::Tab::Modify;
    h.frames(2);
    menu_path(&mut h, &["Modifiers", "Animation Modifiers", "PathDeform (WSM)"]);
    h.frames(2);
    h.cmd(Command::PickModifierNode { index: 0, node: circle.0 });
    h.click(h.find(Role::Button, "Move to Path").center());
    let p = h.app.state.scene.object_matrix(b).w_axis.truncate();
    assert!((p - Vec3::new(250.0, 0.0, 0.0)).length() < 1e-3, "{p}");
}

/// Editable Patch > Selection > Filter at the Vertex level: with Vectors on
/// (the default) a click on a handle takes it; Vectors off leaves handles
/// alone and greys Vertices out (one stays on); Vertices off leaves the
/// vertices alone.
#[test]
fn editable_patch_filter_vertices_and_vectors() {
    let mut h = Harness::new();
    let id = editable_patch(&mut h, 1);
    let (nv, handle, corner) = {
        let pm = &h.app.state.scene.node(id).unwrap().edit_patch().unwrap().patch;
        (pm.verts.len() as u32, pm.vecs[pm.edges[0].vec[0] as usize], pm.verts[pm.edges[0].v[0] as usize])
    };
    h.key(egui::Key::Num1);
    let picked = |h: &Harness| -> Vec<u32> { h.app.state.sub_selection.iter().filter_map(|(_, s)| match s { loom_commands::SubObjectId::Vertex(v) => Some(v.0), _ => None }).collect() };
    h.click(world(&h, id, handle));
    assert!(matches!(picked(&h).as_slice(), [v] if *v >= nv), "a handle: {:?}", picked(&h));
    h.click(h.find(Role::CheckBox, "Vectors").center());
    assert!(!h.app.state.mesh_patch.filter_vectors);
    h.click(world(&h, id, handle));
    assert!(picked(&h).is_empty(), "handles are filtered out");
    h.click(h.find(Role::CheckBox, "Vertices").center());
    assert!(h.app.state.mesh_patch.filter_vertices, "the last one on cannot be turned off");
    h.click(world(&h, id, corner));
    assert_eq!(picked(&h).len(), 1);
    h.click(h.find(Role::CheckBox, "Vectors").center());
    h.click(h.find(Role::CheckBox, "Vertices").center());
    assert!(!h.app.state.mesh_patch.filter_vertices);
    h.click(world(&h, id, corner));
    assert!(picked(&h).is_empty(), "vertices are filtered out");
}

/// Editable Patch > Geometry: Break at the Vertex level opens the middle
/// vertex; Detach with Copy at the Patch level makes a new patch object and
/// keeps the patch.
#[test]
fn editable_patch_break_and_detach_buttons() {
    let mut h = Harness::new();
    let id = editable_patch(&mut h, 2);
    h.key(egui::Key::Num1);
    h.click(world(&h, id, Vec3::ZERO));
    h.click(h.find(Role::Button, "Break").center());
    assert_eq!(h.app.state.scene.node(id).unwrap().edit_patch().unwrap().patch.verts.len(), 12);
    h.key(egui::Key::Num4);
    h.click(world(&h, id, Vec3::new(7.0, 8.0, 0.0)));
    let before = h.app.state.scene.nodes().count();
    h.click(h.find(Role::CheckBox, "Copy").center());
    h.click(h.find(Role::Button, "Detach").center());
    assert_eq!(h.app.state.scene.nodes().count(), before + 1, "a new object");
    assert_eq!(h.app.state.scene.node(id).unwrap().edit_patch().unwrap().patch.patches.len(), 4, "copied, not moved");
}

/// Editable Patch > Geometry > Hide at the Patch level: the clicked patch
/// goes from the view and cannot be clicked; Unhide All brings it back.
#[test]
fn editable_patch_hide_and_unhide_all_buttons() {
    let mut h = Harness::new();
    let id = editable_patch(&mut h, 2);
    h.key(egui::Key::Num4);
    let p = world(&h, id, Vec3::new(7.0, 8.0, 0.0));
    h.click(p);
    assert_eq!(h.sub_count(), 1);
    h.click(h.find(Role::Button, "Hide").center());
    eprintln!("DBG hide sub={} buttons={:?} {:?} screen={:?}", h.sub_count(), h.find_all(Role::Button, "Hide"), h.find_all(Role::Button, "Unhide All"), h.screen);
    h.click(p);
    eprintln!("DBG hide2 sel={:?} mode={:?} tab={:?} hidden={:?}", selected(&h), h.app.state.selection_mode, h.app.panel_tab, h.app.state.scene.node(id).unwrap().edit_patch().unwrap().patch.patches.iter().map(|q| q.hidden).collect::<Vec<_>>());
    assert_eq!(h.sub_count(), 0, "a hidden patch is not picked");
    h.click(h.find(Role::Button, "Unhide All").center());
    h.click(p);
    assert_eq!(h.sub_count(), 1);
}
