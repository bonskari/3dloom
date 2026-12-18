//! The parity47 round: keys 1-5 take the sub-object levels of any object or
//! stack entry that has them (Main UI Sub-Object Level 1-5); Editable Patch
//! Weld Target, Bind / Unbind, Create, Tangent Copy / Paste and Bevel.

use super::*;
use egui::accesskit::Role;

fn sub_level(h: &Harness, id: loom_scene::NodeId, index: usize) -> u32 {
    h.app.state.scene.node(id).unwrap().modifiers[index].sub_level
}

/// A box with the Modify panel open.
fn modify_box(h: &mut Harness) -> loom_scene::NodeId {
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1400.0));
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [0.0; 3], size: [20.0, 20.0, 40.0] });
    let id = selected(h)[0];
    h.app.panel_tab = crate::Tab::Modify;
    h.frames(2);
    id
}

/// Bend picked from the Modifier List on a primitive: 1 enters its Gizmo
/// level, 2 its Center, 2 again the top level; 3 (no third level) leaves it
/// there. The selection mode stays at the object.
#[test]
fn number_keys_take_a_bend_on_a_primitive_to_its_gizmo_and_center() {
    let mut h = Harness::new();
    let id = modify_box(&mut h);
    super::parity44::open_modifier_list(&mut h);
    h.click(h.find(Role::Button, "Bend").center());
    h.frames(1);
    assert_eq!(h.app.state.scene.node(id).unwrap().active_entry, Some(0));
    h.key(egui::Key::Num1);
    assert_eq!(sub_level(&h, id, 0), 1, "the Gizmo level");
    assert_eq!(h.app.state.selection_mode, loom_commands::SelectionMode::Object);
    h.key(egui::Key::Num2);
    assert_eq!(sub_level(&h, id, 0), 2, "the Center level");
    h.key(egui::Key::Num2);
    assert_eq!(sub_level(&h, id, 0), 0, "2 again: the top level");
    h.key(egui::Key::Num3);
    assert_eq!(sub_level(&h, id, 0), 0, "Bend has no third level");
}

/// UVW Map (Gizmo) and FFD 2x2x2 (Control Points, Lattice, Set Volume) take
/// their levels from the number keys too.
#[test]
fn number_keys_take_uvw_map_and_ffd_levels() {
    let mut h = Harness::new();
    let id = modify_box(&mut h);
    h.cmd(Command::AddModifier { name: "UVW Map".into() });
    h.frames(1);
    h.key(egui::Key::Num1);
    assert_eq!(sub_level(&h, id, 0), 1, "UVW Map's Gizmo level");
    h.key(egui::Key::Num1);
    assert_eq!(sub_level(&h, id, 0), 0);
    h.cmd(Command::AddModifier { name: "FFD 2x2x2".into() });
    h.frames(1);
    for (key, level) in [(egui::Key::Num1, 1), (egui::Key::Num2, 2), (egui::Key::Num3, 3)] {
        h.key(key);
        assert_eq!(sub_level(&h, id, 1), level, "FFD level {level}");
    }
    h.key(egui::Key::Num3);
    assert_eq!(sub_level(&h, id, 1), 0);
}

/// Edit Poly on a primitive: 1 is Vertex, 4 Polygon (the selection mode with
/// it), 4 again the top level.
#[test]
fn number_keys_take_edit_poly_levels_on_a_primitive() {
    use loom_commands::SelectionMode as S;
    let mut h = Harness::new();
    let id = modify_box(&mut h);
    h.cmd(Command::AddModifier { name: "Edit Poly".into() });
    h.frames(1);
    h.key(egui::Key::Num1);
    assert_eq!((sub_level(&h, id, 0), h.app.state.selection_mode), (1, S::Vertex));
    h.key(egui::Key::Num4);
    assert_eq!((sub_level(&h, id, 0), h.app.state.selection_mode), (4, S::Face));
    h.key(egui::Key::Num4);
    assert_eq!((sub_level(&h, id, 0), h.app.state.selection_mode), (0, S::Object));
}

/// An Editable Poly with a Bend on top (the active entry): 1 is the Bend's
/// Gizmo, not the poly's Vertex level. A plain primitive has no levels: 1
/// leaves it at the object.
#[test]
fn number_keys_follow_the_active_entry_over_an_editable_poly() {
    use loom_commands::SelectionMode as S;
    let mut h = Harness::new();
    let id = modify_box(&mut h);
    h.key(egui::Key::Num1);
    assert_eq!(h.app.state.selection_mode, S::Object, "a box has no sub-object levels");
    h.cmd(Command::ConvertToEditablePoly);
    h.cmd(Command::AddModifier { name: "Bend".into() });
    h.frames(1);
    h.key(egui::Key::Num1);
    assert_eq!((sub_level(&h, id, 0), h.app.state.selection_mode), (1, S::Object), "the Bend's Gizmo");
}

/// A 30 × 30 Editable Patch of `n` × `n` patches at the origin, a small box
/// at x = 70 so Zoom Extents leaves room right of the patch; the patch is
/// selected, framed, the Modify panel open.
pub(super) fn editable_patch(h: &mut Harness, n: u32) -> loom_scene::NodeId {
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1400.0));
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [70.0, 0.0, 0.0], size: [2.0, 2.0, 2.0] });
    h.cmd(Command::CreatePatchGrid { quad: true, position: [0.0; 3], length: 30.0, width: 30.0 });
    let id = selected(h)[0];
    h.cmd(Command::SetParameter { id: id.0, name: "Length Segs".into(), value: n as f64 });
    h.cmd(Command::SetParameter { id: id.0, name: "Width Segs".into(), value: n as f64 });
    h.cmd(Command::ConvertToEditablePatch);
    h.cmd(Command::TopView);
    framed(h);
    h.app.panel_tab = crate::Tab::Modify;
    h.frames(2);
    id
}

pub(super) fn lattice(h: &Harness, id: loom_scene::NodeId) -> loom_mesh::patch::PatchMesh {
    h.app.state.scene.node(id).unwrap().edit_patch().unwrap().patch.clone()
}

pub(super) fn at(h: &Harness, id: loom_scene::NodeId, p: Vec3) -> egui::Pos2 {
    h.screen_of(h.app.state.scene.object_matrix(id).transform_point3(p))
}

/// The lowest painted text `label` (the Geometry rollout's, below a tab or
/// the Selection rollout's of the same name).
pub(super) fn click_last(h: &mut Harness, label: &str) {
    let r = *h.text_rects(label).last().unwrap_or_else(|| panic!("no {label:?} shown"));
    h.click(r.center());
}

/// Geometry > Weld > Target (Vertex level): a drag from a corner onto its
/// neighbour welds it there.
#[test]
fn patch_weld_target_drags_a_vertex_onto_another() {
    let mut h = Harness::new();
    let id = editable_patch(&mut h, 2);
    h.key(egui::Key::Num1);
    h.click_widget("Target");
    assert_eq!(h.app.state.pick_mode, Some(loom_commands::PickMode::PatchWeldTarget));
    let (from, to) = (at(&h, id, Vec3::new(-15.0, -15.0, 0.0)), at(&h, id, Vec3::new(0.0, -15.0, 0.0)));
    h.drag(from, to);
    let pm = lattice(&h, id);
    assert_eq!(pm.verts.len(), 8, "the corner fused onto its neighbour");
    // A drag ending away from every vertex welds nothing.
    h.drag(at(&h, id, Vec3::new(15.0, 15.0, 0.0)), at(&h, id, Vec3::new(7.0, 7.0, 0.0)));
    assert_eq!(lattice(&h, id).verts.len(), 8);
}

/// Geometry > Bind: a drag from the edge-based vertex of the finer side onto
/// the coarser side's open edge puts it on that edge; Unbind lets it go.
#[test]
fn patch_bind_drags_an_edge_vertex_onto_an_edge_and_unbind_frees_it() {
    let mut h = Harness::new();
    let id = editable_patch(&mut h, 1);
    let mut pm = loom_mesh::patch::PatchMesh::default();
    for p in [[0.0, 0.0], [20.0, 0.0], [20.0, 20.0], [0.0, 20.0], [22.5, 10.0], [40.0, 0.0], [40.0, 10.0], [40.0, 20.0]] {
        pm.verts.push(Vec3::new(p[0] - 20.0, p[1] - 10.0, 0.0));
    }
    pm.add_patch(vec![0, 1, 2, 3]);
    pm.add_patch(vec![1, 5, 6, 4]);
    pm.add_patch(vec![4, 6, 7, 2]);
    h.app.state.scene.node_mut(id).unwrap().object = loom_scene::ObjectKind::EditablePatch(loom_scene::PatchObject::from_patch(pm));
    h.app.state.mesh_dirty = true;
    h.frames(2);
    h.key(egui::Key::Num1);
    h.click_widget("Bind");
    h.drag(at(&h, id, Vec3::new(2.5, 0.0, 0.0)), at(&h, id, Vec3::new(0.0, -5.0, 0.0)));
    let pm = lattice(&h, id);
    assert_eq!(pm.binds.len(), 1, "bound");
    assert!(pm.verts[4].distance(Vec3::new(0.0, 0.0, 0.0)) < 0.3, "on the edge: {}", pm.verts[4]);
    h.click_widget("Bind");
    assert_eq!(h.app.state.pick_mode, None, "Bind again ends the mode");
    h.click(at(&h, id, Vec3::new(0.0, 0.0, 0.0)));
    assert_eq!(h.sub_count(), 1);
    h.click_widget("Unbind");
    assert!(lattice(&h, id).binds.is_empty());
}

/// Geometry > Create (Patch level): an existing corner, two clicks in free
/// space and the other corner make a quad beside the patch.
#[test]
fn patch_create_clicks_four_corners_for_a_quad() {
    let mut h = Harness::new();
    let id = editable_patch(&mut h, 1);
    h.key(egui::Key::Num4);
    click_last(&mut h, "Create");
    assert_eq!(h.app.state.pick_mode, Some(loom_commands::PickMode::PatchCreate));
    for p in [[15.0, -15.0], [40.0, -15.0], [40.0, 15.0], [15.0, 15.0]] {
        h.click(at(&h, id, Vec3::new(p[0], p[1], 0.0)));
    }
    let pm = lattice(&h, id);
    assert_eq!((pm.patches.len(), pm.verts.len()), (2, 6), "a quad on two old corners and two new ones");
    assert!(pm.verts[4..].iter().all(|v| v.x > 35.0 && v.z.abs() < 0.5), "{:?}", pm.verts);
}

/// Geometry > Tangent (Handle level): Copy, a click on one handle end; Paste,
/// a click on another: it takes the copied direction and keeps its length.
#[test]
fn patch_tangent_copy_and_paste_click_handle_ends() {
    let mut h = Harness::new();
    let id = editable_patch(&mut h, 1);
    h.key(egui::Key::Num2);
    let pm = lattice(&h, id);
    // The handle at (-15, -15) along +X, and the one at (15, -15) along +Y.
    let find = |pm: &loom_mesh::patch::PatchMesh, p: Vec3| (0..pm.vecs.len() as u32).find(|i| pm.vecs[*i as usize].distance(p) < 1e-3).unwrap();
    let along_x = find(&pm, Vec3::new(-5.0, -15.0, 0.0));
    let along_y = find(&pm, Vec3::new(15.0, -5.0, 0.0));
    click_last(&mut h, "Copy");
    h.click(at(&h, id, pm.vecs[along_x as usize]));
    assert_eq!(h.app.state.pick_mode, None, "Copy ends at the click");
    click_last(&mut h, "Paste");
    h.click(at(&h, id, pm.vecs[along_y as usize]));
    let d = lattice(&h, id).vecs[along_y as usize] - Vec3::new(15.0, -15.0, 0.0);
    assert!(d.distance(Vec3::new(10.0, 0.0, 0.0)) < 1e-3, "the copied direction, its own length: {d}");
}

/// Geometry > Bevel (Patch level): drag the selected patch out, release,
/// move to outline it, click: one patch on top with four sides.
#[test]
fn patch_bevel_drags_out_then_outlines() {
    let mut h = Harness::new();
    let id = editable_patch(&mut h, 1);
    h.key(egui::Key::Num4);
    let c = at(&h, id, Vec3::new(5.0, 5.0, 0.0));
    h.click(c);
    assert_eq!(h.sub_count(), 1);
    h.click_widget("Bevel");
    h.drag(c, c - egui::vec2(0.0, 60.0));
    let up = c - egui::vec2(0.0, 40.0);
    h.run(vec![egui::Event::PointerMoved(up)]);
    h.click(up);
    let pm = lattice(&h, id);
    assert_eq!(pm.patches.len(), 5, "the patch and four sides");
    let top: Vec<Vec3> = pm.patches[0].v.iter().map(|v| pm.verts[*v as usize]).collect();
    assert!(top.iter().all(|v| v.z > 1.0), "extruded: {top:?}");
    assert!(top.iter().all(|v| v.x.abs() < 14.9), "outlined inward: {top:?}");
}

/// Surface Properties (Patch level): a smoothing group button adds the
/// group to the selected patch, Clear All takes them away; Flip Normal Mode
/// turns over the patch clicked, Unify turns it back.
#[test]
fn patch_surface_properties_groups_flip_mode_and_unify() {
    let mut h = Harness::new();
    let id = editable_patch(&mut h, 2);
    h.key(egui::Key::Num4);
    h.click(at(&h, id, Vec3::new(-7.0, -7.0, 0.0)));
    assert_eq!(h.sub_count(), 1);
    let picked = loom_commands::patch_edit::selected_lattice_ids(&h.app.state, id)[0] as usize;
    // Close the Geometry rollout so Surface Properties below it is in view.
    h.click_widget("Geometry");
    h.click_widget("17");
    assert_eq!(lattice(&h, id).patches[picked].smoothing_groups, 1 | 1 << 16);
    h.click_widget("Clear All");
    assert_eq!(lattice(&h, id).patches[picked].smoothing_groups, 0);
    h.click_widget("Flip Normal Mode");
    h.click(at(&h, id, Vec3::new(7.0, 7.0, 0.0)));
    let pm = lattice(&h, id);
    assert_eq!((0..4).filter(|p| pm.patch_normal(*p).z < 0.0).count(), 1, "the clicked patch turned over");
    h.click_widget("Flip Normal Mode");
    h.click_widget("Unify");
    let pm = lattice(&h, id);
    assert!((0..4).all(|p| pm.patch_normal(p).z > 0.0));
}

/// Geometry: Patch Smooth on a lifted vertex sets its handles into its
/// tangent plane; Create Shape at the Edge level makes a spline per edge.
#[test]
fn patch_smooth_and_create_shape_buttons() {
    let mut h = Harness::new();
    let id = editable_patch(&mut h, 2);
    h.key(egui::Key::Num1);
    h.click(at(&h, id, Vec3::ZERO));
    h.cmd(Command::MoveSelection { delta: [0.0, 0.0, 8.0], system: None });
    let before = lattice(&h, id);
    h.click_widget("Patch Smooth");
    let after = lattice(&h, id);
    assert_ne!(before.vecs, after.vecs, "the handles moved");
    let again = { h.click_widget("Patch Smooth"); lattice(&h, id) };
    assert_eq!(after, again, "a second Patch Smooth changes nothing");
    h.key(egui::Key::Num3);
    let count = h.app.state.scene.len();
    h.click_widget("Create Shape");
    assert_eq!(h.app.state.scene.len(), count + 1);
    let shape = h.app.state.scene.nodes().find(|n| n.name.starts_with("Shape")).and_then(|n| n.edit_shape()).expect("the new shape");
    assert_eq!(shape.splines.len(), 12, "one spline per edge of the 2 × 2 patch");
}

/// Geometry > Attach: click the button, then the box: it joins the patch
/// object as six patches.
#[test]
fn patch_attach_clicks_an_object_into_the_patch() {
    let mut h = Harness::new();
    let id = editable_patch(&mut h, 1);
    let boxes: Vec<loom_scene::NodeId> = h.app.state.scene.nodes().filter(|n| n.name.starts_with("Box")).map(|n| n.id).collect();
    h.click_widget("Attach");
    h.click(h.screen_of(Vec3::new(70.0, 0.0, 2.0)));
    assert!(h.app.state.scene.node(boxes[0]).is_none(), "the box went into the patch object");
    assert_eq!(lattice(&h, id).patches.len(), 1 + 6);
}

/// The middle vertex's handles: lifting one handle of a Coplanar vertex
/// (the default) turns the others; the quad menu's Corner leaves them,
/// and Lock Handles then moves them all alike.
#[test]
fn patch_vertex_types_from_the_quad_menu_and_lock_handles() {
    let mut h = Harness::new();
    let id = editable_patch(&mut h, 2);
    let pm = lattice(&h, id);
    let hs: Vec<usize> = pm.edges.iter().flat_map(|e| (0..2).filter(move |s| e.v[*s] == 4).map(move |s| e.vec[s] as usize)).collect();
    let nv = pm.verts.len() as u32;
    let lift = |h: &mut Harness| {
        h.cmd(Command::SelectSub { node: Some(id.0), ids: vec![nv + hs[0] as u32], op: loom_commands::SelectOp::Replace });
        h.cmd(Command::MoveSelection { delta: [0.0, 0.0, 4.0], system: None });
        lattice(h, id)
    };
    h.key(egui::Key::Num1);
    let after = lift(&mut h);
    assert!(hs[1..].iter().any(|k| after.vecs[*k] != pm.vecs[*k]), "Coplanar: the others turn");
    h.cmd(Command::UndoSceneOperation);
    // Right-click the middle vertex, Corner.
    let mid = at(&h, id, pm.verts[4]);
    h.click(mid);
    right_click(&mut h, mid);
    assert!(h.app.quad_menu.is_some());
    let r = h.text_rects("Corner");
    h.click(r[0].center());
    assert_eq!(lattice(&h, id).corner, vec![4]);
    let after = lift(&mut h);
    assert!(hs[1..].iter().all(|k| after.vecs[*k] == pm.vecs[*k]), "Corner: the others stay");
    h.cmd(Command::UndoSceneOperation);
    h.click(h.find(Role::CheckBox, "Lock Handles").center());
    assert!(lattice(&h, id).lock_handles);
    let after = lift(&mut h);
    assert!(hs[1..].iter().all(|k| (after.vecs[*k] - pm.vecs[*k] - Vec3::Z * 4.0).length() < 1e-3), "Lock Handles: all move");
}
