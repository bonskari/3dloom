//! Editable Patch Weld Target, Bind / Unbind, Create, Tangent Copy / Paste;
//! keys 1-5 (Main UI Sub-Object Level 1-5) on any object with levels.

use glam::Vec3;
use loom_commands::{execute, AppState, Command, PickMode, PrimitiveKind, SelectOp, SelectionMode};
use loom_mesh::patch::PatchMesh;
use loom_scene::{NodeId, ObjectKind, PatchObject};

fn sel(s: &AppState) -> NodeId {
    *s.selection.iter().next().unwrap()
}

/// An Editable Patch of `n` × `n` quad patches, 30 units square, at the origin.
fn editable_patch(s: &mut AppState, n: u32) -> NodeId {
    execute(s, Command::CreatePatchGrid { quad: true, position: [0.0; 3], length: 30.0, width: 30.0 }).unwrap();
    let id = sel(s);
    execute(s, Command::SetParameter { id: id.0, name: "Length Segs".into(), value: n as f64 }).unwrap();
    execute(s, Command::SetParameter { id: id.0, name: "Width Segs".into(), value: n as f64 }).unwrap();
    execute(s, Command::ConvertToEditablePatch).unwrap();
    id
}

fn lattice(s: &AppState, id: NodeId) -> PatchMesh {
    s.scene.node(id).unwrap().edit_patch().unwrap().patch.clone()
}

#[test]
fn weld_target_fuses_the_dragged_vertex_to_the_target() {
    let mut s = AppState::new();
    let id = editable_patch(&mut s, 2);
    assert!(execute(&mut s, Command::PatchWeldTargetMode).is_err(), "Vertex level only");
    execute(&mut s, Command::SubObjectLevel { level: 1 }).unwrap();
    execute(&mut s, Command::PatchWeldTargetMode).unwrap();
    assert_eq!(s.pick_mode, Some(PickMode::PatchWeldTarget));
    // Corner 0 onto its neighbour 1: patch 0 becomes a tri.
    execute(&mut s, Command::PatchWeldTarget { node: id.0, from: 0, to: 1 }).unwrap();
    let pm = lattice(&s, id);
    assert_eq!(pm.verts.len(), 8);
    assert_eq!(pm.patches.iter().filter(|p| p.v.len() == 3).count(), 1);
    execute(&mut s, Command::UndoSceneOperation).unwrap();
    assert_eq!(lattice(&s, id).verts.len(), 9, "one undo step");
    assert_eq!(s.mesh_patch.patch_target_pixels, 4.0);
}

#[test]
fn tangent_copy_and_paste_with_and_without_length() {
    let mut s = AppState::new();
    let id = editable_patch(&mut s, 1);
    execute(&mut s, Command::SubObjectLevel { level: 2 }).unwrap();
    assert!(execute(&mut s, Command::PatchTangentPasteMode).is_err(), "nothing copied yet");
    let pm = lattice(&s, id);
    // Lengthen the handle at vertex 0 on edge 0, then copy it.
    let e = pm.edges[0].clone();
    let (v0, h0) = (e.v[0], e.vec[0]);
    let mut longer = pm.clone();
    longer.vecs[h0 as usize] = pm.verts[v0 as usize] + Vec3::new(0.0, 0.0, 20.0);
    s.scene.node_mut(id).unwrap().object = ObjectKind::EditablePatch(PatchObject::from_patch(longer.clone()));
    execute(&mut s, Command::PatchTangentCopyMode).unwrap();
    execute(&mut s, Command::PatchTangentCopy { node: id.0, handle: h0 }).unwrap();
    assert_eq!(s.pick_mode, None, "Copy ends at the click");
    // Paste without length: the other handle at the far end turns up, keeping its length.
    let (v1, h1) = (e.v[1], e.vec[1]);
    let own = longer.vecs[h1 as usize].distance(longer.verts[v1 as usize]);
    execute(&mut s, Command::PatchTangentPasteMode).unwrap();
    execute(&mut s, Command::PatchTangentPaste { node: id.0, handle: h1 }).unwrap();
    let d = lattice(&s, id).vecs[h1 as usize] - longer.verts[v1 as usize];
    assert!((d.length() - own).abs() < 1e-4 && d.normalize().distance(Vec3::Z) < 1e-4, "{d}");
    assert_eq!(s.pick_mode, Some(PickMode::PatchTangentPaste), "Paste stays on");
    // Copy Length on: the copied length too.
    execute(&mut s, Command::MeshPatchSetting { name: "Tangent Length".into(), value: 1.0 }).unwrap();
    execute(&mut s, Command::PatchTangentPaste { node: id.0, handle: h1 }).unwrap();
    let d = lattice(&s, id).vecs[h1 as usize] - longer.verts[v1 as usize];
    assert!(d.distance(Vec3::new(0.0, 0.0, 20.0)) < 1e-4, "{d}");
}

#[test]
fn create_makes_a_quad_at_the_fourth_corner_and_a_tri_on_a_repeated_corner() {
    let mut s = AppState::new();
    let id = editable_patch(&mut s, 1);
    assert!(execute(&mut s, Command::PatchCreateMode).is_err(), "Patch / Element levels only");
    execute(&mut s, Command::SubObjectLevel { level: 4 }).unwrap();
    execute(&mut s, Command::PatchCreateMode).unwrap();
    // Quad: corner 1 (15, -15) and 2 (15, 15) of the grid, then two points in free space.
    let pm = lattice(&s, id);
    let at = |v: u32| pm.verts[v as usize].to_array();
    let (c1, c2) = ([15.0, -15.0, 0.0], [15.0, 15.0, 0.0]);
    let v1 = (0..4).find(|v| pm.verts[*v as usize].distance(Vec3::from(c1)) < 1e-4).unwrap();
    let v2 = (0..4).find(|v| pm.verts[*v as usize].distance(Vec3::from(c2)) < 1e-4).unwrap();
    for (v, p) in [(Some(v1), at(v1)), (None, [45.0, -15.0, 0.0]), (None, [45.0, 15.0, 0.0])] {
        execute(&mut s, Command::PatchCreatePoint { node: id.0, vertex: v, point: p }).unwrap();
    }
    assert_eq!(lattice(&s, id).patches.len(), 1, "three corners so far");
    execute(&mut s, Command::PatchCreatePoint { node: id.0, vertex: Some(v2), point: at(v2) }).unwrap();
    let pm2 = lattice(&s, id);
    assert_eq!((pm2.patches.len(), pm2.verts.len()), (2, 6));
    assert!(pm2.patches[1].is_quad());
    // Tri: three corners, then the first one again; with two, a repeat does nothing.
    execute(&mut s, Command::PatchCreatePoint { node: id.0, vertex: Some(v2), point: at(v2) }).unwrap();
    execute(&mut s, Command::PatchCreatePoint { node: id.0, vertex: Some(v2), point: at(v2) }).unwrap();
    assert_eq!(lattice(&s, id).patches.len(), 2);
    execute(&mut s, Command::PatchCreatePoint { node: id.0, vertex: None, point: [15.0, 45.0, 0.0] }).unwrap();
    execute(&mut s, Command::PatchCreatePoint { node: id.0, vertex: None, point: [-15.0, 45.0, 0.0] }).unwrap();
    execute(&mut s, Command::PatchCreatePoint { node: id.0, vertex: Some(v2), point: at(v2) }).unwrap();
    let pm3 = lattice(&s, id);
    assert_eq!(pm3.patches.len(), 3);
    assert_eq!(pm3.patches[2].v.len(), 3);
    // A right-click (Exit Pick Mode) after three corners makes the tri; the next leaves Create.
    for p in [[60.0, 0.0, 0.0], [70.0, 0.0, 0.0], [70.0, 10.0, 0.0]] {
        execute(&mut s, Command::PatchCreatePoint { node: id.0, vertex: None, point: p }).unwrap();
    }
    execute(&mut s, Command::ExitPickMode).unwrap();
    assert_eq!(lattice(&s, id).patches.len(), 4);
    assert_eq!(s.pick_mode, Some(PickMode::PatchCreate));
    execute(&mut s, Command::ExitPickMode).unwrap();
    assert_eq!(s.pick_mode, None);
}

/// One 20 × 20 quad on the left, two 20 × 10 quads on its right sharing
/// its corners 1 and 2, their middle vertex 4 off the left quad's edge.
fn t_junction(s: &mut AppState) -> NodeId {
    let id = editable_patch(s, 1);
    let mut pm = PatchMesh::default();
    for p in [[0.0, 0.0], [20.0, 0.0], [20.0, 20.0], [0.0, 20.0], [21.0, 10.0], [40.0, 0.0], [40.0, 10.0], [40.0, 20.0]] {
        pm.verts.push(Vec3::new(p[0], p[1], 0.0));
    }
    pm.add_patch(vec![0, 1, 2, 3]);
    pm.add_patch(vec![1, 5, 6, 4]);
    pm.add_patch(vec![4, 6, 7, 2]);
    s.scene.node_mut(id).unwrap().object = ObjectKind::EditablePatch(PatchObject::from_patch(pm));
    id
}

#[test]
fn bind_holds_a_vertex_on_an_edge_until_unbind() {
    let mut s = AppState::new();
    let id = t_junction(&mut s);
    execute(&mut s, Command::SubObjectLevel { level: 1 }).unwrap();
    execute(&mut s, Command::PatchBindMode).unwrap();
    let e = lattice(&s, id).edge_index(1, 2).unwrap().0 as u32;
    assert!(execute(&mut s, Command::PatchBind { node: id.0, vertex: 0, edge: e }).is_err(), "a corner vertex");
    execute(&mut s, Command::PatchBind { node: id.0, vertex: 4, edge: e }).unwrap();
    let pm = lattice(&s, id);
    assert!(pm.verts[4].distance(Vec3::new(20.0, 10.0, 0.0)) < 0.2, "{}", pm.verts[4]);
    assert_eq!(pm.binds.len(), 1);
    // Moving the bound vertex does not take it off the edge.
    execute(&mut s, Command::SelectSub { node: Some(id.0), ids: vec![4], op: SelectOp::Replace }).unwrap();
    execute(&mut s, Command::MoveSelection { delta: [0.0, 0.0, 5.0], system: None }).unwrap();
    assert!(lattice(&s, id).verts[4].z.abs() < 1e-4, "bound vertices cannot be moved directly");
    execute(&mut s, Command::PatchUnbind).unwrap();
    assert!(lattice(&s, id).binds.is_empty());
    execute(&mut s, Command::MoveSelection { delta: [0.0, 0.0, 5.0], system: None }).unwrap();
    assert!((lattice(&s, id).verts[4].z - 5.0).abs() < 1e-4, "free again");
    assert!(execute(&mut s, Command::PatchUnbind).is_err(), "nothing bound");
}

/// Keys 1-5: a modifier's own levels on a primitive (Bend: Gizmo, Center),
/// Editable Spline's three levels, nothing on a bare primitive.
#[test]
fn sub_object_level_keys_take_any_objects_levels() {
    let mut s = AppState::new();
    execute(&mut s, Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [0.0; 3], size: [10.0; 3] }).unwrap();
    let one = loom_commands::keymap::parse_chord("1").unwrap();
    assert_eq!(s.hotkey(one), Some("Sub-Object Level 1"));
    assert!(execute(&mut s, Command::SubObjectLevel1).is_err(), "a box has no levels");
    assert_eq!(s.selection_mode, SelectionMode::Object);
    execute(&mut s, Command::AddModifier { name: "Bend".into() }).unwrap();
    let id = sel(&s);
    execute(&mut s, Command::SubObjectLevel2).unwrap();
    assert_eq!(s.scene.node(id).unwrap().modifiers[0].sub_level, 2);
    execute(&mut s, Command::SubObjectLevel2).unwrap();
    assert_eq!(s.scene.node(id).unwrap().modifiers[0].sub_level, 0);
    // Editable Spline: 3 is the Spline level.
    execute(&mut s, Command::CreateShape { kind: loom_commands::ShapeKind::Circle, position: [40.0, 0.0, 0.0], size: [10.0, 0.0, 0.0] }).unwrap();
    execute(&mut s, Command::ConvertToEditableSpline).unwrap();
    execute(&mut s, Command::SubObjectLevel3).unwrap();
    assert_eq!(s.selection_mode, SelectionMode::Face);
    execute(&mut s, Command::SubObjectLevel3).unwrap();
    assert_eq!(s.selection_mode, SelectionMode::Object);
}

#[test]
fn patch_smooth_unify_and_flip_one_patch() {
    let mut s = AppState::new();
    let id = editable_patch(&mut s, 2);
    // Object level: every handle; again, nothing changes.
    execute(&mut s, Command::PatchSmooth).unwrap();
    let once = lattice(&s, id);
    execute(&mut s, Command::PatchSmooth).unwrap();
    assert_eq!(lattice(&s, id), once);
    execute(&mut s, Command::SubObjectLevel { level: 4 }).unwrap();
    execute(&mut s, Command::PatchFlipNormalMode).unwrap();
    execute(&mut s, Command::PatchFlipPatch { node: id.0, patch: 2 }).unwrap();
    let pm = lattice(&s, id);
    assert!(pm.patch_normal(2).z < -0.9, "patch 2 turned over");
    execute(&mut s, Command::PatchUnify).unwrap();
    let pm = lattice(&s, id);
    assert!((0..4).all(|p| pm.patch_normal(p).z > 0.9), "all one way again");
}

#[test]
fn patch_material_ids_and_smoothing_groups() {
    let mut s = AppState::new();
    let id = editable_patch(&mut s, 2);
    execute(&mut s, Command::SubObjectLevel { level: 4 }).unwrap();
    execute(&mut s, Command::SelectSub { node: Some(id.0), ids: vec![0, 3], op: SelectOp::Replace }).unwrap();
    execute(&mut s, Command::PatchSetId { id: 7 }).unwrap();
    assert!(execute(&mut s, Command::PatchSetId { id: 0 }).is_err());
    execute(&mut s, Command::PatchSetSmoothing { bits: 1 << 4, add: false }).unwrap();
    let pm = lattice(&s, id);
    assert_eq!((pm.patches[0].material_id, pm.patches[3].material_id, pm.patches[1].material_id), (7, 7, 1));
    assert_eq!((pm.patches[0].smoothing_groups, pm.patches[1].smoothing_groups), (1 << 4, 1));
    execute(&mut s, Command::SelectNone).unwrap();
    execute(&mut s, Command::PatchSelectById { id: 7, op: SelectOp::Replace }).unwrap();
    assert_eq!(s.sub_selection.len(), 2);
    execute(&mut s, Command::PatchSelectBySmoothing { bits: 1, clear: true }).unwrap();
    assert_eq!(s.sub_selection.len(), 2, "patches 1 and 2 keep group 1");
    execute(&mut s, Command::PatchSetSmoothing { bits: 0, add: false }).unwrap();
    assert!(lattice(&s, id).patches[1].smoothing_groups == 0, "Clear All");
}

#[test]
fn patch_create_shape_detach_reorient_and_attach() {
    let mut s = AppState::new();
    let id = editable_patch(&mut s, 1);
    execute(&mut s, Command::SubObjectLevel { level: 3 }).unwrap();
    let r = execute(&mut s, Command::PatchCreateShape { name: Some("Edges".into()) }).unwrap();
    assert_eq!(r["splines"], 4, "every edge with none selected");
    let shape = s.scene.nodes().find(|n| n.name == "Edges").unwrap().edit_shape().unwrap();
    assert_eq!(shape.splines.len(), 4);
    // Detach with Reorient: the new object sits at the world origin in its own frame.
    execute(&mut s, Command::SelectNodes { ids: vec![id.0], op: SelectOp::Replace }).unwrap();
    execute(&mut s, Command::SubObjectLevel { level: 0 }).unwrap();
    execute(&mut s, Command::MoveSelection { delta: [100.0, 0.0, 0.0], system: None }).unwrap();
    execute(&mut s, Command::SubObjectLevel { level: 4 }).unwrap();
    execute(&mut s, Command::SelectSub { node: Some(id.0), ids: vec![0], op: SelectOp::Replace }).unwrap();
    execute(&mut s, Command::MeshPatchSetting { name: "Detach Reorient".into(), value: 1.0 }).unwrap();
    execute(&mut s, Command::PatchDetach { name: Some("Moved".into()), copy: true }).unwrap();
    let moved = s.scene.nodes().find(|n| n.name == "Moved").unwrap().id;
    assert!(s.scene.world_matrix(moved).w_axis.truncate().length() < 1e-4, "at the origin");
    // Attach a box: it comes in as patches where it stood and goes from the scene.
    execute(&mut s, Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [100.0, 50.0, 0.0], size: [10.0; 3] }).unwrap();
    let b = sel(&s);
    execute(&mut s, Command::SelectNodes { ids: vec![id.0], op: SelectOp::Replace }).unwrap();
    execute(&mut s, Command::Attach).unwrap();
    execute(&mut s, Command::PickHit { id: b.0 }).unwrap();
    assert!(s.scene.node(b).is_none());
    let pm = lattice(&s, id);
    assert_eq!(pm.patches.len(), 1 + 6);
    let world = s.scene.object_matrix(id);
    let top = pm.verts.iter().map(|v| world.transform_point3(*v)).fold(f32::MIN, |m, v| m.max(v.y));
    assert!((top - 55.0).abs() < 1e-3, "the box stays where it was: {top}");
}
