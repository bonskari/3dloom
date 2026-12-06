//! Editable Patch / Patch Select selection tools: named selections copied
//! between objects, Shrink / Grow / Ring / Loop on the lattice; PatchDeform
//! (WSM) and PathDeform (WSM) reading the object's offset and Move To.

use glam::Vec3;
use loom_commands::{execute, AppState, Command, PrimitiveKind, SelectOp, ShapeKind};
use loom_mesh::VertexId;
use loom_scene::NodeId;

fn sel(s: &AppState) -> NodeId {
    *s.selection.iter().next().unwrap()
}

/// An Editable Patch of `n` × `n` quad patches, 30 units square, at `x`.
fn editable_patch(s: &mut AppState, n: u32, x: f32) -> NodeId {
    execute(s, Command::CreatePatchGrid { quad: true, position: [x, 0.0, 0.0], length: 30.0, width: 30.0 }).unwrap();
    let id = sel(s);
    execute(s, Command::SetParameter { id: id.0, name: "Length Segs".into(), value: n as f64 }).unwrap();
    execute(s, Command::SetParameter { id: id.0, name: "Width Segs".into(), value: n as f64 }).unwrap();
    execute(s, Command::ConvertToEditablePatch).unwrap();
    id
}

/// The cage edge (picked id) between lattice vertices `a` and `b`.
fn edge(s: &AppState, id: NodeId, a: u32, b: u32) -> u32 {
    let cage = s.scene.node(id).unwrap().cage_mesh().into_owned();
    let e = loom_mesh::topo_ops::edge_between(&cage, VertexId(a), VertexId(b)).unwrap();
    cage.canonical_edge_id(e).unwrap().0
}

#[test]
fn a_named_patch_selection_copies_to_another_object() {
    let mut s = AppState::new();
    let a = editable_patch(&mut s, 2, 0.0);
    execute(&mut s, Command::SubObjectLevel { level: 4 }).unwrap();
    execute(&mut s, Command::SelectSub { node: Some(a.0), ids: vec![1, 3], op: SelectOp::Replace }).unwrap();
    execute(&mut s, Command::NamedSubSelectionCopy { name: "pair".into() }).unwrap();
    execute(&mut s, Command::NamedSubSelectionBufferCopy { name: "pair".into() }).unwrap();
    // Another patch object, at the same level: Paste gives it the set and selects it.
    execute(&mut s, Command::SubObjectLevel { level: 0 }).unwrap();
    let b = editable_patch(&mut s, 2, 100.0);
    execute(&mut s, Command::SubObjectLevel { level: 3 }).unwrap();
    assert!(execute(&mut s, Command::NamedSubSelectionBufferPaste).is_err(), "only at the level it was copied at");
    execute(&mut s, Command::SubObjectLevel { level: 4 }).unwrap();
    execute(&mut s, Command::NamedSubSelectionBufferPaste).unwrap();
    assert_eq!(loom_commands::patch_edit::selected_lattice_ids(&s, b), vec![1, 3]);
    assert!(s.named_sub_selections["pair"].iter().any(|(n, _)| *n == b), "the set now belongs to the target too");
    // Ids the target does not have are dropped: a 1 × 1 patch has only patch 0.
    execute(&mut s, Command::SubObjectLevel { level: 0 }).unwrap();
    let c = editable_patch(&mut s, 1, 200.0);
    execute(&mut s, Command::SubObjectLevel { level: 4 }).unwrap();
    execute(&mut s, Command::NamedSubSelectionBufferPaste).unwrap();
    assert!(loom_commands::patch_edit::selected_lattice_ids(&s, c).is_empty());
}

#[test]
fn patch_shrink_grow_ring_and_loop_work_on_the_lattice() {
    let mut s = AppState::new();
    let id = editable_patch(&mut s, 3, 0.0);
    // Patch level: the middle patch of 3 × 3 grows to all nine, shrinks back.
    execute(&mut s, Command::SubObjectLevel { level: 4 }).unwrap();
    execute(&mut s, Command::SelectSub { node: Some(id.0), ids: vec![4], op: SelectOp::Replace }).unwrap();
    execute(&mut s, Command::GrowSelection).unwrap();
    assert_eq!(loom_commands::patch_edit::selected_lattice_ids(&s, id).len(), 9);
    execute(&mut s, Command::ShrinkSelection).unwrap();
    assert_eq!(loom_commands::patch_edit::selected_lattice_ids(&s, id), vec![4]);
    // Edge level: the inner edge 5–6 (lattice 4 × 4) loops along its row, rings across the columns.
    execute(&mut s, Command::SubObjectLevel { level: 3 }).unwrap();
    let e = edge(&s, id, 5, 6);
    execute(&mut s, Command::SelectSub { node: Some(id.0), ids: vec![e], op: SelectOp::Replace }).unwrap();
    execute(&mut s, Command::SelectEdgeLoop).unwrap();
    let pm = s.scene.node(id).unwrap().edit_patch().unwrap().patch.clone();
    let lattice = loom_commands::patch_edit::selected_lattice_ids(&s, id);
    assert_eq!(lattice.len(), 3, "the row's three edges");
    assert!(lattice.iter().all(|e| pm.edges[*e as usize].v.iter().all(|v| (pm.verts[*v as usize].y - pm.verts[5].y).abs() < 1e-4)));
    execute(&mut s, Command::SelectSub { node: Some(id.0), ids: vec![e], op: SelectOp::Replace }).unwrap();
    execute(&mut s, Command::SelectEdgeRing).unwrap();
    let lattice = loom_commands::patch_edit::selected_lattice_ids(&s, id);
    assert_eq!(lattice.len(), 4, "the parallel edges of the column");
    let mid = |e: u32| (pm.verts[pm.edges[e as usize].v[0] as usize] + pm.verts[pm.edges[e as usize].v[1] as usize]).x * 0.5;
    assert!(lattice.iter().all(|x| (mid(*x) - mid(lattice[0])).abs() < 1e-4));
}

/// The plane's mean point in world space.
fn world_centre(s: &AppState, id: NodeId) -> Vec3 {
    let m = s.scene.eval_mesh(id).value.mesh.clone();
    let w = s.scene.object_matrix(id);
    m.vertices().iter().map(|v| w.transform_point3(v.position)).fold(Vec3::ZERO, |a, p| a + p) / m.vertex_count() as f32
}

#[test]
fn patch_deform_wsm_reads_the_offset_and_move_to_patch_takes_it_away() {
    let mut s = AppState::new();
    execute(&mut s, Command::CreatePatchGrid { quad: true, position: [0.0, 0.0, 50.0], length: 30.0, width: 30.0 }).unwrap();
    let patch = sel(&s);
    execute(&mut s, Command::CreatePrimitive { kind: PrimitiveKind::Plane, position: [5.0, 0.0, 0.0], size: [10.0, 10.0, 0.0] }).unwrap();
    let plane = sel(&s);
    execute(&mut s, Command::AddModifier { name: "PatchDeform (WSM)".into() }).unwrap();
    execute(&mut s, Command::PickModifierNode { index: 0, node: patch.0 }).unwrap();
    // 50 below the patch and 5 to its side: laid 50 under its surface, shifted along U.
    let c = world_centre(&s, plane);
    assert!((c - Vec3::new(5.0, 0.0, 0.0)).length() < 1e-3, "the offset from the patch is kept: {c}");
    execute(&mut s, Command::ModifierMoveTo { index: 0 }).unwrap();
    let t = s.scene.node(plane).unwrap().transform.position.get();
    assert!((t - Vec3::new(0.0, 0.0, 50.0)).length() < 1e-4, "the object moved onto the patch: {t}");
    let c = world_centre(&s, plane);
    assert!((c - Vec3::new(0.0, 0.0, 50.0)).length() < 1e-3, "centred on the patch (U / V Percent 50): {c}");
    // One undo step puts it back.
    execute(&mut s, Command::UndoSceneOperation).unwrap();
    assert_eq!(s.scene.node(plane).unwrap().transform.position.get(), Vec3::new(5.0, 0.0, 0.0));
    // The object-space version (inserted below the WSM, entry 0) has no Move To.
    execute(&mut s, Command::AddModifier { name: "PatchDeform".into() }).unwrap();
    assert!(execute(&mut s, Command::ModifierMoveTo { index: 0 }).is_err());
}

#[test]
fn path_deform_wsm_move_to_path_puts_the_object_at_the_path_start() {
    let mut s = AppState::new();
    execute(&mut s, Command::CreateShape { kind: ShapeKind::Circle, position: [200.0, 0.0, 0.0], size: [100.0, 100.0, 0.0] }).unwrap();
    let circle = sel(&s);
    execute(&mut s, Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [0.0; 3], size: [2.0, 2.0, 10.0] }).unwrap();
    let b = sel(&s);
    execute(&mut s, Command::AddModifier { name: "PathDeform (WSM)".into() }).unwrap();
    execute(&mut s, Command::PickModifierNode { index: 0, node: circle.0 }).unwrap();
    execute(&mut s, Command::SetModifierParameter { index: 0, name: "Path Deform Axis".into(), value: 2.0 }).unwrap();
    let before = world_centre(&s, b);
    execute(&mut s, Command::ModifierMoveTo { index: 0 }).unwrap();
    // The box's local Z (the Path Deform Axis) now runs along the path from its first vertex.
    let w = s.scene.object_matrix(b);
    assert!((w.w_axis.truncate() - Vec3::new(250.0, 0.0, 0.0)).length() < 1e-3, "at the first vertex: {}", w.w_axis);
    let c = world_centre(&s, b);
    assert!((c - Vec3::new(250.0, 0.0, 0.0)).length() < 6.0, "on the path where it starts: {c}");
    assert!(before.distance(c) > 10.0, "picking alone left the offset in: {before}");
    let along = w.transform_vector3(Vec3::Z).normalize();
    assert!(along.dot(Vec3::Y).abs() > 0.99, "Z along the circle's tangent at its start: {along}");
}

#[test]
fn patch_break_splits_a_vertex_between_its_patches() {
    let mut s = AppState::new();
    let id = editable_patch(&mut s, 2, 0.0);
    execute(&mut s, Command::SubObjectLevel { level: 1 }).unwrap();
    // The middle vertex (4) of the 3 × 3 lattice is used by all four patches.
    execute(&mut s, Command::SelectSub { node: Some(id.0), ids: vec![4], op: SelectOp::Replace }).unwrap();
    execute(&mut s, Command::PatchBreak).unwrap();
    let pm = s.scene.node(id).unwrap().edit_patch().unwrap().patch.clone();
    assert_eq!(pm.verts.len(), 9 + 3, "one vertex per patch there");
    assert_eq!(pm.patches.len(), 4);
    // Each patch now has its own corner there: moving one leaves the others.
    let mid: Vec<u32> = (0..pm.verts.len() as u32).filter(|v| pm.verts[*v as usize] == Vec3::ZERO).collect();
    assert_eq!(mid.len(), 4);
    assert!(mid.iter().all(|v| pm.patches.iter().filter(|p| p.v.contains(v)).count() == 1));
    assert_eq!(pm.open_edges().len(), 8 + 8, "the four inner edges came apart");
    // A corner of the grid belongs to one patch: nothing to break.
    execute(&mut s, Command::SelectSub { node: Some(id.0), ids: vec![0], op: SelectOp::Replace }).unwrap();
    assert!(execute(&mut s, Command::PatchBreak).is_err());
}

#[test]
fn patch_detach_moves_or_copies_patches_to_a_new_object() {
    let mut s = AppState::new();
    let id = editable_patch(&mut s, 2, 0.0);
    execute(&mut s, Command::SubObjectLevel { level: 4 }).unwrap();
    execute(&mut s, Command::SelectSub { node: Some(id.0), ids: vec![0, 1], op: SelectOp::Replace }).unwrap();
    execute(&mut s, Command::PatchDetach { name: Some("Lid".into()), copy: true }).unwrap();
    assert_eq!(s.scene.node(id).unwrap().edit_patch().unwrap().patch.patches.len(), 4, "Copy leaves the originals");
    let lid = s.scene.nodes().find(|n| n.name == "Lid").unwrap();
    assert_eq!(lid.object.patch().unwrap().patch.patches.len(), 2);
    assert_eq!(lid.object.patch().unwrap().patch.verts.len(), 6, "two patches side by side");
    execute(&mut s, Command::SelectSub { node: Some(id.0), ids: vec![3], op: SelectOp::Replace }).unwrap();
    execute(&mut s, Command::PatchDetach { name: None, copy: false }).unwrap();
    assert_eq!(s.scene.node(id).unwrap().edit_patch().unwrap().patch.patches.len(), 3, "moved out");
    assert!(s.scene.nodes().any(|n| n.name.starts_with("Object") && n.object.patch().is_some_and(|p| p.patch.patches.len() == 1)));
    // One undo takes the detach back.
    execute(&mut s, Command::UndoSceneOperation).unwrap();
    assert_eq!(s.scene.node(id).unwrap().edit_patch().unwrap().patch.patches.len(), 4);
}

#[test]
fn patch_hide_and_unhide_all() {
    let mut s = AppState::new();
    let id = editable_patch(&mut s, 2, 0.0);
    let shown = |s: &AppState| s.scene.eval_mesh(id).value.mesh.faces().iter().filter(|f| !f.hidden).count();
    let all = shown(&s);
    // Vertex level: hiding a corner vertex hides its one patch.
    execute(&mut s, Command::SubObjectLevel { level: 1 }).unwrap();
    execute(&mut s, Command::SelectSub { node: Some(id.0), ids: vec![0], op: SelectOp::Replace }).unwrap();
    execute(&mut s, Command::PatchHide).unwrap();
    let pm = s.scene.node(id).unwrap().edit_patch().unwrap().patch.clone();
    assert_eq!(pm.patches.iter().filter(|p| p.hidden).count(), 1);
    assert_eq!(shown(&s), all * 3 / 4, "its surface is not drawn");
    // Its lattice corner can no longer be picked.
    execute(&mut s, Command::SelectSub { node: Some(id.0), ids: vec![0], op: SelectOp::Replace }).unwrap();
    let cage = s.scene.node(id).unwrap().cage_mesh().into_owned();
    assert!(cage.vertices()[0].hidden && !cage.vertices()[4].hidden);
    // Hiding every patch is refused.
    execute(&mut s, Command::SubObjectLevel { level: 4 }).unwrap();
    execute(&mut s, Command::SelectSub { node: Some(id.0), ids: vec![1, 2, 3], op: SelectOp::Replace }).unwrap();
    assert!(execute(&mut s, Command::PatchHide).is_err());
    execute(&mut s, Command::PatchUnhideAll).unwrap();
    assert_eq!(shown(&s), all);
}

#[test]
fn flipping_one_patch_keeps_every_patch_pickable() {
    let mut s = AppState::new();
    let id = editable_patch(&mut s, 2, 0.0);
    execute(&mut s, Command::SubObjectLevel { level: 4 }).unwrap();
    execute(&mut s, Command::SelectSub { node: Some(id.0), ids: vec![0], op: SelectOp::Replace }).unwrap();
    execute(&mut s, Command::PatchFlipNormals).unwrap();
    // Before, the flipped patch against its neighbours left the cage with no polygons at all.
    let cage = s.scene.node(id).unwrap().cage_mesh().into_owned();
    assert_eq!(cage.face_count(), 4);
    execute(&mut s, Command::SelectSub { node: Some(id.0), ids: vec![2], op: SelectOp::Replace }).unwrap();
    assert_eq!(loom_commands::patch_edit::selected_lattice_ids(&s, id), vec![2]);
}
