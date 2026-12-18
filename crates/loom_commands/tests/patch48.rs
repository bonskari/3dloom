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

/// The handles at lattice vertex `v`.
fn handles_at(pm: &PatchMesh, v: u32) -> Vec<usize> {
    pm.edges.iter().flat_map(|e| (0..2).filter(move |s| e.v[*s] == v).map(move |s| e.vec[s] as usize)).collect()
}

/// Shift+Move of a handle of a Coplanar vertex: the vertex becomes Corner
/// and the handle moves alone; with Lock Handles on it is still switched
/// to Corner but the handles move together.
#[test]
fn shift_move_of_a_handle_switches_its_vertex_to_corner() {
    let mut s = AppState::new();
    let id = editable_patch(&mut s, 2);
    let pm = lattice(&s, id);
    let hs = handles_at(&pm, 4);
    let nv = pm.verts.len() as u32;
    execute(&mut s, Command::SubObjectLevel { level: 1 }).unwrap();
    assert!(execute(&mut s, Command::PatchShiftMoveHandles).is_err(), "no handle selected");
    execute(&mut s, Command::SelectSub { node: Some(id.0), ids: vec![nv + hs[0] as u32], op: SelectOp::Replace }).unwrap();
    execute(&mut s, Command::PatchShiftMoveHandles).unwrap();
    assert_eq!(lattice(&s, id).corner, vec![4]);
    execute(&mut s, Command::MoveSelection { delta: [0.0, 0.0, 4.0], system: None }).unwrap();
    let after = lattice(&s, id);
    assert!(hs[1..].iter().all(|k| after.vecs[*k] == pm.vecs[*k]), "the other handles stay");
    // Lock Handles on, another vertex: Corner too, and its handles move together.
    execute(&mut s, Command::PatchLockHandles { on: true }).unwrap();
    let pm = lattice(&s, id);
    let hs = handles_at(&pm, 0);
    execute(&mut s, Command::SelectSub { node: Some(id.0), ids: vec![nv + hs[0] as u32], op: SelectOp::Replace }).unwrap();
    execute(&mut s, Command::PatchShiftMoveHandles).unwrap();
    assert!(lattice(&s, id).corner.contains(&0));
    execute(&mut s, Command::MoveSelection { delta: [0.0, 0.0, 4.0], system: None }).unwrap();
    let after = lattice(&s, id);
    assert!(hs.iter().all(|k| (after.vecs[*k] - pm.vecs[*k] - Vec3::Z * 4.0).length() < 1e-4), "locked: all move");
}

/// Create at the Vertex level adds a vertex of its own; it survives other
/// edits, a patch can be made on it at the Patch level, Delete removes it.
#[test]
fn create_at_the_vertex_level_adds_lone_vertices() {
    let mut s = AppState::new();
    let id = editable_patch(&mut s, 1);
    assert!(execute(&mut s, Command::PatchCreateMode).is_err(), "not at the object level");
    execute(&mut s, Command::SubObjectLevel { level: 1 }).unwrap();
    execute(&mut s, Command::PatchCreateMode).unwrap();
    execute(&mut s, Command::PatchCreatePoint { node: id.0, vertex: None, point: [40.0, 0.0, 0.0] }).unwrap();
    let pm = lattice(&s, id);
    assert_eq!((pm.verts.len(), pm.patches.len()), (5, 1));
    assert!(pm.verts[4].distance(Vec3::new(40.0, 0.0, 0.0)) < 1e-4);
    // Weld elsewhere compacts the lattice: the lone vertex stays.
    execute(&mut s, Command::SelectSub { node: Some(id.0), ids: vec![0, 1], op: SelectOp::Replace }).unwrap();
    execute(&mut s, Command::MeshPatchSetting { name: "Patch Weld Threshold".into(), value: 100.0 }).unwrap();
    execute(&mut s, Command::PatchWeld).unwrap();
    let pm = lattice(&s, id);
    assert_eq!(pm.verts.len(), 4, "two corners welded, the lone vertex kept");
    let lone = pm.loose[0];
    assert!(pm.verts[lone as usize].distance(Vec3::new(40.0, 0.0, 0.0)) < 1e-4);
    // At the Patch level, a tri on the lone vertex and two corners.
    execute(&mut s, Command::UndoSceneOperation).unwrap();
    execute(&mut s, Command::SubObjectLevel { level: 4 }).unwrap();
    if s.pick_mode != Some(loom_commands::PickMode::PatchCreate) {
        execute(&mut s, Command::PatchCreateMode).unwrap();
    }
    for v in [1, 4, 2, 4] {
        execute(&mut s, Command::PatchCreatePoint { node: id.0, vertex: Some(v), point: [0.0; 3] }).unwrap();
    }
    let pm = lattice(&s, id);
    assert_eq!(pm.patches.len(), 2, "a tri on the lone vertex");
    assert!(pm.loose.is_empty(), "no longer lone");
    // Delete at the Vertex level takes a lone vertex.
    execute(&mut s, Command::UndoSceneOperation).unwrap();
    execute(&mut s, Command::SubObjectLevel { level: 1 }).unwrap();
    execute(&mut s, Command::SelectSub { node: Some(id.0), ids: vec![4], op: SelectOp::Replace }).unwrap();
    execute(&mut s, Command::PatchDelete).unwrap();
    assert_eq!(lattice(&s, id).verts.len(), 4);
}

/// A 3 × 3 grid's middle patch extruded 9 up: Bevel Smoothing Smooth at
/// Start lays the side edges' handles at the old outline flat in the grid
/// (pointing into the hole), Smooth at Finish lays them at the cap flat in
/// the cap (pointing outward); Linear leaves them on the straight side.
/// The sides are in smoothing group 1.
#[test]
fn bevel_smoothing_shapes_the_sides() {
    let side = |start: u32, finish: u32| {
        let mut s = AppState::new();
        let id = editable_patch(&mut s, 3);
        execute(&mut s, Command::MeshPatchSetting { name: "Bevel Smoothing Start".into(), value: start as f64 }).unwrap();
        execute(&mut s, Command::MeshPatchSetting { name: "Bevel Smoothing Finish".into(), value: finish as f64 }).unwrap();
        execute(&mut s, Command::SubObjectLevel { level: 4 }).unwrap();
        execute(&mut s, Command::SelectSub { node: Some(id.0), ids: vec![4], op: SelectOp::Replace }).unwrap();
        execute(&mut s, Command::PatchExtrude { amount: 9.0, outline: 0.0 }).unwrap();
        let pm = lattice(&s, id);
        // The side edge from the old corner (-5, -5, 0) up to (-5, -5, 9).
        let low = pm.verts.iter().position(|v| v.distance(Vec3::new(-5.0, -5.0, 0.0)) < 1e-3).unwrap() as u32;
        let high = pm.verts.iter().position(|v| v.distance(Vec3::new(-5.0, -5.0, 9.0)) < 1e-3).unwrap() as u32;
        let (e, rev) = pm.edge_index(low, high).unwrap();
        let [h0, h1] = pm.edges[e].vec;
        let (hl, hh) = if rev { (pm.vecs[h1 as usize], pm.vecs[h0 as usize]) } else { (pm.vecs[h0 as usize], pm.vecs[h1 as usize]) };
        let groups: Vec<u32> = pm.patches[9..].iter().map(|p| p.smoothing_groups).collect();
        (hl, hh, groups)
    };
    let (hl, hh, groups) = side(1, 1);
    assert!((hl - Vec3::new(-5.0, -5.0, 3.0)).length() < 1e-3 && (hh - Vec3::new(-5.0, -5.0, 6.0)).length() < 1e-3, "Linear: straight ({hl}, {hh})");
    assert!(groups.iter().all(|g| *g == 1), "sides in group 1: {groups:?}");
    let (hl, hh, _) = side(0, 2);
    assert!(hl.z.abs() < 1e-3 && hl.x > -5.0 && hl.y > -5.0, "Start Smooth: flat, into the hole: {hl}");
    assert!((hh - Vec3::new(-5.0, -5.0, 6.0)).length() < 1e-3, "Finish None: as extruded: {hh}");
    let (_, hh, _) = side(2, 0);
    assert!((hh.z - 9.0).abs() < 1e-3 && hh.x < -5.0 && hh.y < -5.0, "Finish Smooth: flat in the cap, outward: {hh}");
}

/// Subdivide at the Patch level: the patch splits into four along its
/// curves (a lifted handle's edge keeps its shape); without Propagate the
/// neighbour stays whole, with it the neighbour splits in two.
#[test]
fn subdivide_and_propagate() {
    let mut s = AppState::new();
    // Two patches side by side: 2 wide, 1 long.
    execute(&mut s, Command::CreatePatchGrid { quad: true, position: [0.0; 3], length: 30.0, width: 60.0 }).unwrap();
    let id = sel(&s);
    execute(&mut s, Command::SetParameter { id: id.0, name: "Width Segs".into(), value: 2.0 }).unwrap();
    execute(&mut s, Command::ConvertToEditablePatch).unwrap();
    // Lift the first handle of the bottom edge of patch 0 so the edge curves.
    let mut pm = lattice(&s, id);
    let (e, _) = pm.edge_index(0, 1).unwrap();
    pm.vecs[pm.edges[e].vec[0] as usize].z = 6.0;
    let curve = pm.edge_curve(0, 1);
    s.scene.node_mut(id).unwrap().object = loom_scene::ObjectKind::EditablePatch(loom_scene::PatchObject::from_patch(pm));
    assert!(execute(&mut s, Command::PatchSubdivide).is_err(), "not at the object level");
    execute(&mut s, Command::SubObjectLevel { level: 4 }).unwrap();
    execute(&mut s, Command::SelectSub { node: Some(id.0), ids: vec![0], op: SelectOp::Replace }).unwrap();
    execute(&mut s, Command::MeshPatchSetting { name: "Propagate".into(), value: 0.0 }).unwrap();
    execute(&mut s, Command::PatchSubdivide).unwrap();
    let pm = lattice(&s, id);
    assert_eq!((pm.patches.len(), pm.verts.len()), (5, 11), "four and the whole neighbour");
    // The bottom edge's midpoint is on the old curve, and its halves follow it.
    let bez = |c: [Vec3; 4], t: f32| c[0] * (1.0 - t).powi(3) + c[1] * 3.0 * (1.0 - t).powi(2) * t + c[2] * 3.0 * (1.0 - t) * t * t + c[3] * t.powi(3);
    let m = pm.verts.iter().position(|v| v.distance(bez(curve, 0.5)) < 1e-3).expect("the midpoint on the curve") as u32;
    let half = pm.edge_curve(0, m);
    assert!(bez(half, 0.5).distance(bez(curve, 0.25)) < 1e-3, "the half follows the curve");
    execute(&mut s, Command::UndoSceneOperation).unwrap();
    execute(&mut s, Command::SelectSub { node: Some(id.0), ids: vec![0], op: SelectOp::Replace }).unwrap();
    execute(&mut s, Command::MeshPatchSetting { name: "Propagate".into(), value: 1.0 }).unwrap();
    execute(&mut s, Command::PatchSubdivide).unwrap();
    let pm = lattice(&s, id);
    assert_eq!((pm.patches.len(), pm.verts.len()), (6, 12), "the neighbour split in two as well");
    // Edge level: the patches along a picked edge split in two.
    execute(&mut s, Command::UndoSceneOperation).unwrap();
    execute(&mut s, Command::SubObjectLevel { level: 3 }).unwrap();
    let pm = lattice(&s, id);
    let cage = s.scene.node(id).unwrap().cage_mesh().into_owned();
    let left = loom_mesh::topo_ops::edge_between(&cage, loom_mesh::VertexId(0), loom_mesh::VertexId(3)).and_then(|h| cage.canonical_edge_id(h)).unwrap();
    assert!(pm.edge_index(0, 3).is_some());
    execute(&mut s, Command::SelectSub { node: Some(id.0), ids: vec![left.0], op: SelectOp::Replace }).unwrap();
    execute(&mut s, Command::MeshPatchSetting { name: "Propagate".into(), value: 0.0 }).unwrap();
    execute(&mut s, Command::PatchSubdivide).unwrap();
    assert_eq!(lattice(&s, id).patches.len(), 3, "the left patch in two, the other whole");
}

/// Render Steps tessellate a render, View Steps the viewports.
#[test]
fn render_steps_tessellate_renders() {
    let mut s = AppState::new();
    let id = editable_patch(&mut s, 1);
    execute(&mut s, Command::SetParameter { id: id.0, name: "Render Steps".into(), value: 1.0 }).unwrap();
    let view = s.scene.eval_mesh(id).value.mesh.face_count();
    let render = loom_scene::anim::with_rendering(|| s.scene.eval_mesh(id).value.mesh.face_count());
    assert_eq!((view, render), (36, 4), "View Steps 5: 6 × 6 faces; Render Steps 1: 2 × 2");
    assert_eq!(s.scene.eval_mesh(id).value.mesh.face_count(), 36, "the viewports again");
}

/// Use True Patch Normals: the surface corners carry the patch's own
/// normal (at a patch corner, across its two handles); off, none.
#[test]
fn true_patch_normals_come_from_the_surface() {
    let mut s = AppState::new();
    let id = editable_patch(&mut s, 1);
    let mut pm = lattice(&s, id);
    // Tilt the handle at corner 0 along +X up, so the corner's normal leans.
    let (e, _) = pm.edge_index(0, 1).unwrap();
    pm.vecs[pm.edges[e].vec[0] as usize].z = 5.0;
    let tilted = pm.clone();
    s.scene.node_mut(id).unwrap().object = loom_scene::ObjectKind::EditablePatch(loom_scene::PatchObject::from_patch(pm));
    let corner_normal = |s: &AppState| {
        let mesh = s.scene.eval_mesh(id).value.mesh.clone();
        let v = mesh.vertices().iter().position(|v| v.position.distance(Vec3::new(-15.0, -15.0, 0.0)) < 1e-3).unwrap();
        let he = (0..mesh.half_edge_count() as u32).map(loom_mesh::HalfEdgeId).find(|h| mesh.half_edges()[h.0 as usize].origin.0 as usize == v && mesh.half_edges()[h.0 as usize].face.is_some()).unwrap();
        mesh.explicit_normal(he)
    };
    assert_eq!(corner_normal(&s), None, "off: smoothing groups shade");
    execute(&mut s, Command::SetParameter { id: id.0, name: "Use True Patch Normals".into(), value: 1.0 }).unwrap();
    let n = corner_normal(&s).expect("an explicit normal");
    let (e0, e3) = (tilted.edge_curve(0, 1), tilted.edge_curve(0, 3));
    let want = (e0[1] - e0[0]).cross(e3[1] - e3[0]).normalize();
    assert!(n.distance(want) < 1e-2, "{n} vs {want}");
}

/// Edit Vertex Colors at the Vertex level: the vertex's colour, illumination
/// and alpha; the surface takes them across; Select Vertex By finds it.
#[test]
fn patch_vertex_colors_and_select_by_color() {
    let mut s = AppState::new();
    let id = editable_patch(&mut s, 1);
    execute(&mut s, Command::SubObjectLevel { level: 1 }).unwrap();
    execute(&mut s, Command::SelectSub { node: Some(id.0), ids: vec![0], op: SelectOp::Replace }).unwrap();
    execute(&mut s, Command::SetVertexColor { rgb: [255, 0, 0] }).unwrap();
    execute(&mut s, Command::SetVertexIllumination { rgb: [0, 255, 0] }).unwrap();
    execute(&mut s, Command::SetVertexAlpha { alpha: 50.0 }).unwrap();
    let p = lattice(&s, id).paint_of(0);
    assert_eq!((p.color, p.illum, p.alpha), ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], 0.5));
    let mesh = s.scene.eval_mesh(id).value.mesh.clone();
    let at = |q: Vec3| mesh.vertices().iter().find(|v| v.position.distance(q) < 1e-3).unwrap().clone();
    assert_eq!(at(Vec3::new(-15.0, -15.0, 0.0)).color, [1.0, 0.0, 0.0], "the corner");
    let mid = at(Vec3::new(0.0, -15.0, 0.0)).color;
    assert!((mid[1] - 0.5).abs() < 0.01 && (mid[0] - 1.0).abs() < 1e-3, "half way along the edge: {mid:?}");
    assert_eq!(at(Vec3::new(15.0, 15.0, 0.0)).color, [1.0; 3]);
    execute(&mut s, Command::SelectNone).unwrap();
    execute(&mut s, Command::SelectNodes { ids: vec![id.0], op: SelectOp::Replace }).unwrap();
    execute(&mut s, Command::SelectByVertexColor { rgb: [250, 5, 5], range: [10, 10, 10], illumination: false }).unwrap();
    let picked: Vec<u32> = loom_commands::patch_edit::selected_lattice_ids(&s, id);
    assert_eq!(picked, vec![0]);
    execute(&mut s, Command::SelectByVertexColor { rgb: [0, 255, 0], range: [0, 0, 0], illumination: true }).unwrap();
    assert_eq!(loom_commands::patch_edit::selected_lattice_ids(&s, id), vec![0]);
}
