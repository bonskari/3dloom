//! Patch Select, Delete Patch and PatchDeform; an Editable Patch passing its
//! sub-object selection up the stack.

use glam::Vec3;
use loom_commands::{execute, AppState, Command, PrimitiveKind, SelectOp};
use loom_scene::{Modifier, NodeId};

fn sel(s: &AppState) -> NodeId {
    *s.selection.iter().next().unwrap()
}

/// A 30 × 30 Quad Patch of 2 × 2 patches.
fn quad_patch(s: &mut AppState) -> NodeId {
    execute(s, Command::CreatePatchGrid { quad: true, position: [0.0; 3], length: 30.0, width: 30.0 }).unwrap();
    let id = sel(s);
    execute(s, Command::SetParameter { id: id.0, name: "Length Segs".into(), value: 2.0 }).unwrap();
    execute(s, Command::SetParameter { id: id.0, name: "Width Segs".into(), value: 2.0 }).unwrap();
    id
}

#[test]
fn patch_select_stores_a_patch_selection_and_delete_patch_deletes_it() {
    let mut s = AppState::new();
    let id = quad_patch(&mut s);
    execute(&mut s, Command::AddModifier { name: "Patch Select".into() }).unwrap();
    let levels = s.scene.node(id).unwrap().modifiers[0].modifier.sub_levels().to_vec();
    assert_eq!(levels, ["Vertex", "Handle", "Edge", "Patch", "Element"]);
    execute(&mut s, Command::ModifierSubobjectLevel { index: 0, level: 4 }).unwrap();
    assert_eq!(s.level_label(s.selection_mode), "Patch");
    execute(&mut s, Command::SelectSub { node: Some(id.0), ids: vec![1], op: SelectOp::Replace }).unwrap();
    match &s.scene.node(id).unwrap().modifiers[0].modifier {
        Modifier::PatchSelect { selection, .. } => assert_eq!((selection.level, selection.ids.clone()), (4, vec![1])),
        m => panic!("{m:?}"),
    }
    let e = s.scene.eval_mesh(id);
    assert_eq!(e.value.patch_selection, Some((4, vec![1])), "the selection flows up");
    // The patch's own surface faces are selected for mesh modifiers above.
    let (_, faces) = e.value.selection.clone().expect("a face selection");
    assert_eq!(faces.len(), 36, "one patch at the grid's 5 steps: 6 x 6 faces");
    // The transform tools move nothing at a Patch Select level.
    let before = s.scene.eval_mesh(id).value.mesh.aabb();
    execute(&mut s, Command::MoveSelection { delta: [5.0, 0.0, 0.0], system: None }).ok();
    assert_eq!(s.scene.eval_mesh(id).value.mesh.aabb(), before);
    // Back to the top level, then Delete Patch removes the selected patch.
    execute(&mut s, Command::ModifierSubobjectLevel { index: 0, level: 0 }).unwrap();
    execute(&mut s, Command::AddModifier { name: "Delete Patch".into() }).unwrap();
    let e = s.scene.eval_mesh(id);
    assert!(e.warnings.is_empty(), "{:?}", e.warnings);
    assert_eq!(e.value.patch.as_ref().unwrap().patches.len(), 3);
    assert_eq!(e.value.mesh.face_count(), 3 * 36);
    // Removing Delete Patch brings it back.
    execute(&mut s, Command::DeleteModifier { index: 1 }).unwrap();
    assert_eq!(s.scene.eval_mesh(id).value.patch.as_ref().unwrap().patches.len(), 4);
}

#[test]
fn patch_select_vertex_level_and_get_selection_and_open_edges() {
    let mut s = AppState::new();
    let id = quad_patch(&mut s);
    execute(&mut s, Command::AddModifier { name: "Patch Select".into() }).unwrap();
    // Vertex 4 is the grid's centre: every patch uses it.
    execute(&mut s, Command::ModifierSubobjectLevel { index: 0, level: 1 }).unwrap();
    execute(&mut s, Command::SelectSub { node: Some(id.0), ids: vec![4], op: SelectOp::Replace }).unwrap();
    let e = s.scene.eval_mesh(id);
    let (_, verts) = e.value.selection.clone().expect("a vertex selection");
    assert_eq!(verts.len(), 1, "the surface vertex at the lattice vertex");
    // Patch level: Get Vertex Selection takes the patches using it.
    execute(&mut s, Command::ModifierSubobjectLevel { index: 0, level: 4 }).unwrap();
    execute(&mut s, Command::PatchGetSelection { from: 1 }).unwrap();
    assert_eq!(s.sub_selection.len(), 4);
    // Edge level: the open edges are the 8 outline edges.
    execute(&mut s, Command::ModifierSubobjectLevel { index: 0, level: 3 }).unwrap();
    execute(&mut s, Command::PatchSelectOpenEdges).unwrap();
    assert_eq!(s.sub_selection.len(), 8);
    match &s.scene.node(id).unwrap().modifiers[0].modifier {
        Modifier::PatchSelect { selection, .. } => assert_eq!((selection.level, selection.ids.len()), (3, 8)),
        m => panic!("{m:?}"),
    }
    // Patch Select never edits: the Editable Patch commands refuse.
    assert!(execute(&mut s, Command::PatchDelete).is_err());
    // Re-entering the level picks the stored selection again.
    execute(&mut s, Command::ModifierSubobjectLevel { index: 0, level: 0 }).unwrap();
    execute(&mut s, Command::ModifierSubobjectLevel { index: 0, level: 3 }).unwrap();
    assert_eq!(s.sub_selection.len(), 8);
}

#[test]
fn patch_select_by_material_id() {
    let mut s = AppState::new();
    quad_patch(&mut s);
    execute(&mut s, Command::AddModifier { name: "Patch Select".into() }).unwrap();
    execute(&mut s, Command::ModifierSubobjectLevel { index: 0, level: 4 }).unwrap();
    execute(&mut s, Command::PatchSelectById { id: 1, op: SelectOp::Replace }).unwrap();
    assert_eq!(s.sub_selection.len(), 4, "every patch has ID 1");
    execute(&mut s, Command::PatchSelectById { id: 2, op: SelectOp::Replace }).unwrap();
    assert_eq!(s.sub_selection.len(), 0);
}

#[test]
fn editable_patch_passes_its_selection_up_to_delete_patch() {
    let mut s = AppState::new();
    let id = quad_patch(&mut s);
    execute(&mut s, Command::ConvertToEditablePatch).unwrap();
    execute(&mut s, Command::AddModifier { name: "Delete Patch".into() }).unwrap();
    // Without a selection, the whole object goes (as Delete Mesh).
    assert_eq!(s.scene.eval_mesh(id).value.patch.as_ref().unwrap().patches.len(), 0);
    // Select a patch on the Editable Patch below.
    execute(&mut s, Command::ModifierSubobjectLevel { index: 0, level: 0 }).ok();
    execute(&mut s, Command::SelectStackEntry { index: None }).unwrap();
    execute(&mut s, Command::SubObjectLevel { level: 4 }).unwrap();
    execute(&mut s, Command::SelectSub { node: Some(id.0), ids: vec![0, 3], op: SelectOp::Replace }).unwrap();
    assert_eq!(s.scene.eval_mesh(id).value.patch.as_ref().unwrap().patches.len(), 2, "the two selected patches are deleted");
}

#[test]
fn patch_deform_lays_an_object_on_a_patch() {
    let mut s = AppState::new();
    let patch = quad_patch(&mut s);
    // Bend the patch into an arch: raise the middle column of vertices.
    execute(&mut s, Command::ConvertToEditablePatch).unwrap();
    execute(&mut s, Command::SubObjectLevel { level: 1 }).unwrap();
    execute(&mut s, Command::SelectSub { node: Some(patch.0), ids: vec![1, 4, 7], op: SelectOp::Replace }).unwrap();
    execute(&mut s, Command::MoveSelection { delta: [0.0, 0.0, 10.0], system: None }).unwrap();
    execute(&mut s, Command::SubObjectLevel { level: 0 }).unwrap();
    assert_eq!(s.scene.node(patch).unwrap().object.patch().unwrap().patch.verts[4].z, 10.0);
    execute(&mut s, Command::CreatePrimitive { kind: PrimitiveKind::Plane, position: [100.0, 0.0, 0.0], size: [10.0, 10.0, 0.0] }).unwrap();
    let plane = sel(&s);
    execute(&mut s, Command::AddModifier { name: "PatchDeform".into() }).unwrap();
    let before = s.scene.eval_mesh(plane).value.mesh.clone();
    execute(&mut s, Command::PickModifierNode { index: 0, node: patch.0 }).unwrap();
    let after = s.scene.eval_mesh(plane).value.mesh.clone();
    assert!(s.scene.eval_mesh(plane).warnings.is_empty(), "{:?}", s.scene.eval_mesh(plane).warnings);
    // U / V Percent 50: the plane's centre sits on the patch's centre, raised by the arch.
    let centre = |m: &loom_mesh::Mesh| m.vertices().iter().map(|v| v.position).fold(Vec3::ZERO, |a, p| a + p) / m.vertex_count() as f32;
    assert!((centre(&before) - Vec3::ZERO).length() < 1e-3);
    let c = centre(&after);
    assert!(c.z > 5.0, "laid on the raised middle of the patch: {c}");
    // U Percent moves it along the patch.
    execute(&mut s, Command::SetModifierParameter { index: 0, name: "U Percent".into(), value: 20.0 }).unwrap();
    let c2 = centre(&s.scene.eval_mesh(plane).value.mesh);
    assert!(c2.x < c.x - 5.0, "moved toward the patch's left edge: {c2}");
    // The patch must be a patch.
    execute(&mut s, Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [0.0, 100.0, 0.0], size: [5.0; 3] }).unwrap();
    let boxid = sel(&s);
    execute(&mut s, Command::SelectNodes { ids: vec![plane.0], op: SelectOp::Replace }).unwrap();
    assert!(execute(&mut s, Command::PickModifierNode { index: 0, node: boxid.0 }).is_err());
}

#[test]
fn patch_deform_wsm_uses_the_patch_where_it_is() {
    let mut s = AppState::new();
    let patch = quad_patch(&mut s);
    execute(&mut s, Command::MoveSelection { delta: [0.0, 0.0, 50.0], system: None }).unwrap();
    execute(&mut s, Command::CreatePrimitive { kind: PrimitiveKind::Plane, position: [100.0, 0.0, 0.0], size: [10.0, 10.0, 0.0] }).unwrap();
    let plane = sel(&s);
    execute(&mut s, Command::AddModifier { name: "PatchDeform (WSM)".into() }).unwrap();
    execute(&mut s, Command::PickModifierNode { index: 0, node: patch.0 }).unwrap();
    // The WSM reads the object where it is relative to the patch; Move To Patch
    // puts it on the patch (agent/parity46: the offset was ignored before).
    execute(&mut s, Command::ModifierMoveTo { index: 0 }).unwrap();
    let m = s.scene.eval_mesh(plane).value.mesh.clone();
    let world = s.scene.object_matrix(plane);
    let z: Vec<f32> = m.vertices().iter().map(|v| world.transform_point3(v.position).z).collect();
    assert!(z.iter().all(|z| (z - 50.0).abs() < 1e-3), "on the patch at Z 50: {z:?}");
}
