//! Editable Patch material IDs through conversion, rendering and FBX;
//! Shift+Move of a handle, Create at the Vertex level, Bevel Smoothing,
//! Subdivide / Propagate, Render Steps, Use True Patch Normals and the
//! vertex colours of patch vertices.

use glam::Vec3;
use loom_commands::{execute, AppState, Command, PrimitiveKind, SelectOp, SelectionMode};
use loom_mesh::patch::PatchMesh;
use loom_scene::material::Surfaces;
use loom_scene::NodeId;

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

fn faces_selected(s: &AppState) -> usize {
    s.sub_selection.by_node().map(|(_, f)| f.len()).sum()
}

/// Patch Set ID 2 on one patch of four, then Convert to Editable Poly: the
/// poly's Select ID 2 finds that patch's polygons, Select ID 1 the others.
#[test]
fn patch_material_ids_survive_conversion_to_poly() {
    let mut s = AppState::new();
    let id = editable_patch(&mut s, 2);
    execute(&mut s, Command::SubObjectLevel { level: 4 }).unwrap();
    execute(&mut s, Command::SelectSub { node: Some(id.0), ids: vec![0], op: SelectOp::Replace }).unwrap();
    execute(&mut s, Command::PatchSetId { id: 2 }).unwrap();
    execute(&mut s, Command::SubObjectLevel { level: 0 }).unwrap();
    execute(&mut s, Command::ConvertToEditablePoly).unwrap();
    let faces = s.scene.node(id).unwrap().cage_mesh().face_count();
    execute(&mut s, Command::SelectByMaterialId { id: 2, clear: true }).unwrap();
    let two = faces_selected(&s);
    assert_eq!(two * 4, faces, "one patch of four has ID 2");
    execute(&mut s, Command::SelectByMaterialId { id: 1, clear: true }).unwrap();
    assert_eq!(faces_selected(&s), faces - two, "the rest keep ID 1");
}

/// A poly polygon with Set ID 3, converted to Editable Patch: Patch Select
/// ID 3 finds it.
#[test]
fn poly_material_ids_survive_conversion_to_patch() {
    let mut s = AppState::new();
    execute(&mut s, Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [0.0; 3], size: [10.0; 3] }).unwrap();
    execute(&mut s, Command::ConvertToEditablePoly).unwrap();
    let id = sel(&s);
    execute(&mut s, Command::SelectionMode { mode: SelectionMode::Face }).unwrap();
    execute(&mut s, Command::SelectSub { node: Some(id.0), ids: (0..6).collect(), op: SelectOp::Replace }).unwrap();
    execute(&mut s, Command::SetMaterialId { id: 1 }).unwrap();
    execute(&mut s, Command::SelectSub { node: Some(id.0), ids: vec![0], op: SelectOp::Replace }).unwrap();
    execute(&mut s, Command::SetMaterialId { id: 3 }).unwrap();
    execute(&mut s, Command::SelectionMode { mode: SelectionMode::Object }).unwrap();
    execute(&mut s, Command::ConvertToEditablePatch).unwrap();
    let pm = lattice(&s, id);
    assert_eq!(pm.patches.iter().filter(|p| p.material_id == 3).count(), 1, "{:?}", pm.patches.iter().map(|p| p.material_id).collect::<Vec<_>>());
    assert_eq!(pm.patches.iter().filter(|p| p.material_id == 1).count(), 5);
}

/// A Multi/Sub-Object material (1 red, 2 blue) on a patch with one patch at
/// ID 2: its surface faces draw blue, the rest red.
#[test]
fn patch_material_ids_pick_their_multi_sub_material() {
    let mut s = AppState::new();
    let id = editable_patch(&mut s, 2);
    execute(&mut s, Command::SetMaterialType { kind: "Multi/Sub-Object".into(), keep_old: None }).unwrap();
    execute(&mut s, Command::MultiSubSetNumber { number: 2 }).unwrap();
    execute(&mut s, Command::MultiSubSetEntry { index: 0, id: None, name: None, enabled: None, color: Some([255, 0, 0]) }).unwrap();
    execute(&mut s, Command::MultiSubSetEntry { index: 1, id: None, name: None, enabled: None, color: Some([0, 0, 255]) }).unwrap();
    execute(&mut s, Command::AssignMaterialToSelection).unwrap();
    execute(&mut s, Command::SubObjectLevel { level: 4 }).unwrap();
    execute(&mut s, Command::SelectSub { node: Some(id.0), ids: vec![0], op: SelectOp::Replace }).unwrap();
    execute(&mut s, Command::PatchSetId { id: 2 }).unwrap();
    let surfaces = s.scene.node_surfaces(id).unwrap();
    assert!(matches!(surfaces, Surfaces::PerId(_)));
    let mesh = s.scene.eval_mesh(id).value.mesh.clone();
    let blue = mesh.faces().iter().filter(|f| surfaces.for_face(f.material_id).diffuse == Vec3::Z).count();
    let red = mesh.faces().iter().filter(|f| surfaces.for_face(f.material_id).diffuse == Vec3::X).count();
    assert_eq!((blue * 4, red * 4), (mesh.face_count(), mesh.face_count() * 3), "one patch blue, three red");
}

fn tmp(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join("loom-patch48-tests");
    std::fs::create_dir_all(&d).unwrap();
    d.join(name)
}

/// FBX export of a poly with two material IDs and no material: the file
/// keeps the two IDs apart (material indices 0 and 1); imported back, the
/// poly's Select ID 2 finds the same polygons.
#[test]
fn fbx_keeps_material_ids_both_ways() {
    loom_commands::settings::use_test_config_dir();
    let mut s = AppState::new();
    execute(&mut s, Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [0.0; 3], size: [10.0; 3] }).unwrap();
    execute(&mut s, Command::ConvertToEditablePoly).unwrap();
    let id = sel(&s);
    execute(&mut s, Command::SelectionMode { mode: SelectionMode::Face }).unwrap();
    execute(&mut s, Command::SelectSub { node: Some(id.0), ids: (0..6).collect(), op: SelectOp::Replace }).unwrap();
    execute(&mut s, Command::SetMaterialId { id: 1 }).unwrap();
    execute(&mut s, Command::SelectSub { node: Some(id.0), ids: vec![2, 3], op: SelectOp::Replace }).unwrap();
    execute(&mut s, Command::SetMaterialId { id: 2 }).unwrap();
    execute(&mut s, Command::SelectionMode { mode: SelectionMode::Object }).unwrap();
    let f = tmp("ids.fbx");
    execute(&mut s, Command::ExportFile { path: Some(f.to_string_lossy().into_owned()) }).unwrap();
    let doc = loom_fbx::read(&std::fs::read(&f).unwrap(), 0.01).unwrap();
    let loom_fbx::FbxKind::Mesh { mesh, materials } = &doc.nodes.iter().find(|n| matches!(n.kind, loom_fbx::FbxKind::Mesh { .. })).unwrap().kind else { panic!() };
    assert_eq!(materials.len(), 2, "two material slots: {materials:?}");
    let mut ids: Vec<u16> = mesh.faces().iter().map(|f| f.material_id).collect();
    ids.sort();
    assert_eq!(ids, vec![1, 1, 1, 1, 2, 2], "the file's first and second material");
    let mut back = AppState::new();
    execute(&mut back, Command::ImportFile { path: Some(f.to_string_lossy().into_owned()) }).unwrap();
    let node = back.scene.nodes().find(|n| n.edit_poly().is_some()).unwrap().id;
    execute(&mut back, Command::SelectNodes { ids: vec![node.0], op: SelectOp::Replace }).unwrap();
    execute(&mut back, Command::SelectByMaterialId { id: 2, clear: true }).unwrap();
    assert_eq!(faces_selected(&back), 2, "Select ID 2 after the round trip");
}
