//! Welder, Quadify Mesh, and Channel Info's Clear / Paste / Add putting
//! UVW Mapping modifiers on the stack.

use loom_commands::{execute, AppState, Command, PrimitiveKind};
use loom_mesh::HalfEdgeId;
use loom_scene::{Modifier, NodeId, ObjectKind};

fn sel(s: &AppState) -> NodeId {
    *s.selection.iter().next().unwrap()
}

/// A 10-unit box as an Editable Mesh exploded into its six sides (elements):
/// 24 vertices, every corner a tear of three.
fn torn_box(s: &mut AppState) -> NodeId {
    execute(s, Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [0.0; 3], size: [10.0; 3] }).unwrap();
    execute(s, Command::ConvertToEditableMesh).unwrap();
    let id = sel(s);
    execute(s, Command::SubObjectLevel { level: 3 }).unwrap();
    execute(s, Command::MeshPatchSetting { name: "Explode To Objects".into(), value: 0.0 }).unwrap();
    execute(s, Command::MeshExplode { name: None }).unwrap();
    execute(s, Command::SubObjectLevel { level: 0 }).unwrap();
    id
}

#[test]
fn welder_welds_vertices_or_matches_normals() {
    let mut s = AppState::new();
    let id = torn_box(&mut s);
    assert_eq!(s.scene.eval_mesh(id).value.mesh.vertex_count(), 24);
    execute(&mut s, Command::AddModifier { name: "Welder".into() }).unwrap();
    // Normals (the default): the 24 vertices stay, the corners share one normal.
    let m = s.scene.eval_mesh(id).value.mesh.clone();
    assert_eq!(m.vertex_count(), 24);
    let he = m.half_edges().iter().position(|h| h.face.is_some()).unwrap();
    let n = m.explicit_normal(HalfEdgeId(he as u32)).expect("an explicit normal at the welded corner");
    let (lo, hi) = m.aabb();
    let p = m.vertex_position(m.half_edges()[he].origin).unwrap() - (lo + hi) * 0.5;
    assert!((n - p.normalize()).length() < 1e-3, "the corner's three faces averaged: {n} at {p}");
    // Verts: the tears close.
    execute(&mut s, Command::SetModifierParameter { index: 0, name: "Weld".into(), value: 0.0 }).unwrap();
    assert_eq!(s.scene.eval_mesh(id).value.mesh.vertex_count(), 8);
}

#[test]
fn quadify_mesh_cuts_into_quads_of_the_given_size() {
    let mut s = AppState::new();
    execute(&mut s, Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [0.0; 3], size: [10.0; 3] }).unwrap();
    let id = sel(&s);
    execute(&mut s, Command::AddModifier { name: "Quadify Mesh".into() }).unwrap();
    let m = s.scene.eval_mesh(id).value.mesh.clone();
    let quads = |m: &loom_mesh::Mesh| (0..m.face_count() as u32).all(|f| m.face_vertex_ids(loom_mesh::FaceId(f)).unwrap().len() == 4);
    assert!(quads(&m));
    // Quad Size 4 % of 10 units: edges of 10 / 32 after five cuts.
    assert_eq!(m.face_count(), 6 * 4usize.pow(5));
    execute(&mut s, Command::SetModifierParameter { index: 0, name: "Quad Size %".into(), value: 30.0 }).unwrap();
    assert_eq!(s.scene.eval_mesh(id).value.mesh.face_count(), 6 * 4usize.pow(2), "bigger quads, fewer of them");
    // Triangles become quads too.
    execute(&mut s, Command::CreatePrimitive { kind: PrimitiveKind::Sphere, position: [50.0, 0.0, 0.0], size: [10.0; 3] }).unwrap();
    execute(&mut s, Command::AddModifier { name: "Quadify Mesh".into() }).unwrap();
    assert!(quads(&s.scene.eval_mesh(sel(&s)).value.mesh));
}

#[test]
fn channel_info_clear_paste_and_add_put_modifiers_on_the_stack() {
    let mut s = AppState::new();
    execute(&mut s, Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [0.0; 3], size: [10.0; 3] }).unwrap();
    let id = sel(&s);
    assert!(s.scene.eval_mesh(id).value.mesh.map(1).is_some());
    execute(&mut s, Command::ChannelInfoClear { id: id.0, channel: 1 }).unwrap();
    let n = s.scene.node(id).unwrap();
    assert!(matches!(n.object, ObjectKind::Box { .. }), "the object stays a Box");
    assert!(matches!(n.modifiers[0].modifier, Modifier::UvwMappingClear { channel: 1 }));
    assert!(s.scene.eval_mesh(id).value.mesh.map(1).is_none());
    // Removing the modifier brings the data back.
    execute(&mut s, Command::DeleteModifier { index: 0 }).unwrap();
    assert!(s.scene.eval_mesh(id).value.mesh.map(1).is_some());
    // Copy channel 1, paste into channel 3.
    execute(&mut s, Command::ChannelInfoCopy { id: id.0, channel: 1 }).unwrap();
    execute(&mut s, Command::ChannelInfoPaste { id: id.0, channel: 3 }).unwrap();
    let n = s.scene.node(id).unwrap();
    assert_eq!(n.modifiers[0].name, "UVW Mapping Paste");
    let m = s.scene.eval_mesh(id).value.mesh.clone();
    assert_eq!(m.map(3), m.map(1));
    // Add: a new channel after the last.
    let r = execute(&mut s, Command::ChannelInfoAdd { id: id.0 }).unwrap();
    assert_eq!(r["added"], 4);
    assert_eq!(s.scene.node(id).unwrap().modifiers[1].name, "UVW Mapping Add");
    assert!(s.scene.eval_mesh(id).value.mesh.map(4).is_some());
    // Undo takes the modifier off again.
    execute(&mut s, Command::UndoSceneOperation).unwrap();
    assert_eq!(s.scene.node(id).unwrap().modifiers.len(), 1);
}

#[test]
fn attribute_holder_needs_to_be_the_current_modifier() {
    let mut s = AppState::new();
    execute(&mut s, Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [0.0; 3], size: [10.0; 3] }).unwrap();
    let id = sel(&s);
    let add = |s: &mut AppState| execute(s, Command::AddCustomAttribute { id: None, name: "Amount".into(), attr_type: Some("integer".into()), value: Some(7.4), min: Some(1.0), max: Some(50.0), current_modifier: Some(true) });
    assert!(add(&mut s).is_err(), "no Attribute Holder");
    execute(&mut s, Command::AddModifier { name: "Attribute Holder".into() }).unwrap();
    add(&mut s).unwrap();
    match &s.scene.node(id).unwrap().modifiers[0].modifier {
        Modifier::AttributeHolder { attributes } => assert_eq!(attributes["Amount"].value.get(), 7.0, "an integer, rounded"),
        m => panic!("{m:?}"),
    }
    // A track named after it, for wiring and keys.
    let tracks = loom_scene::tracks::node_tracks(s.scene.node(id).unwrap());
    assert!(tracks.iter().any(|t| t.name == "Attribute Holder / Amount"), "{:?}", tracks.iter().map(|t| &t.name).collect::<Vec<_>>());
    execute(&mut s, Command::SetModifierParameter { index: 0, name: "Amount".into(), value: 99.0 }).unwrap();
    match &s.scene.node(id).unwrap().modifiers[0].modifier {
        Modifier::AttributeHolder { attributes } => assert_eq!(attributes["Amount"].value.get(), 50.0, "kept in its range"),
        m => panic!("{m:?}"),
    }
}
