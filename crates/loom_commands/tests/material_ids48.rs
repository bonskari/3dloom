//! Material IDs a modifier sets or selects by are the IDs Set ID and the
//! Multi/Sub-Object material show (ID 1 is the first sub-material): Material,
//! Shell's Override Mat IDs, Material By Element, Vol. Select and Unwrap
//! UVW's Select MatID.

use loom_commands::{execute, AppState, Command, PrimitiveKind, SelectOp, SelectionMode};
use loom_scene::NodeId;

fn poly_box(s: &mut AppState) -> NodeId {
    execute(s, Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [0.0; 3], size: [10.0; 3] }).unwrap();
    execute(s, Command::ConvertToEditablePoly).unwrap();
    let id = *s.selection.iter().next().unwrap();
    // Every polygon ID 1, then polygons 0 and 1 ID 2.
    execute(s, Command::SelectionMode { mode: SelectionMode::Face }).unwrap();
    execute(s, Command::SelectSub { node: Some(id.0), ids: (0..6).collect(), op: SelectOp::Replace }).unwrap();
    execute(s, Command::SetMaterialId { id: 1 }).unwrap();
    execute(s, Command::SelectSub { node: Some(id.0), ids: vec![0, 1], op: SelectOp::Replace }).unwrap();
    execute(s, Command::SetMaterialId { id: 2 }).unwrap();
    execute(s, Command::SelectionMode { mode: SelectionMode::Object }).unwrap();
    id
}

fn add(s: &mut AppState, name: &str) {
    execute(s, Command::AddModifier { name: name.into() }).unwrap();
}

fn set(s: &mut AppState, index: u32, name: &str, value: f64) {
    execute(s, Command::SetModifierParameter { index, name: name.into(), value }).unwrap();
}

/// Collapses the stack, then counts the polygons Select ID `id` finds.
fn collapsed_with_id(s: &mut AppState, id: u16) -> usize {
    execute(s, Command::SelectionMode { mode: SelectionMode::Object }).unwrap();
    execute(s, Command::ConvertToEditablePoly).unwrap();
    execute(s, Command::SelectByMaterialId { id, clear: true }).unwrap();
    s.sub_selection.by_node().map(|(_, f)| f.len()).sum()
}

#[test]
fn material_modifier_sets_the_set_id_number() {
    let mut s = AppState::new();
    poly_box(&mut s);
    add(&mut s, "Material");
    set(&mut s, 0, "Material ID", 7.0);
    assert_eq!(collapsed_with_id(&mut s, 7), 6);
}

#[test]
fn shell_override_inner_mat_id_is_the_set_id_number() {
    let mut s = AppState::new();
    poly_box(&mut s);
    add(&mut s, "Shell");
    set(&mut s, 0, "Inner Amount", 1.0);
    set(&mut s, 0, "Override Inner Mat ID", 1.0);
    set(&mut s, 0, "Inner Mat ID", 4.0);
    assert_eq!(collapsed_with_id(&mut s, 4), 6);
}

#[test]
fn material_by_element_starts_at_id_1() {
    let mut s = AppState::new();
    poly_box(&mut s);
    add(&mut s, "Material By Element");
    set(&mut s, 0, "ID Count", 3.0);
    assert_eq!(collapsed_with_id(&mut s, 1), 6, "one element: the first ID");
}

#[test]
fn vol_select_by_material_id_takes_the_set_id_polygons() {
    let mut s = AppState::new();
    let id = poly_box(&mut s);
    add(&mut s, "Vol. Select");
    set(&mut s, 0, "Stack Selection Level", 2.0);
    set(&mut s, 0, "Select By", 1.0);
    set(&mut s, 0, "Material ID", 2.0);
    let sel = s.scene.eval_mesh(id).value.selection.clone();
    assert_eq!(sel.map(|(_, ids)| ids), Some(vec![0, 1]), "the two ID 2 polygons");
}

#[test]
fn unwrap_select_matid_takes_the_set_id_polygons() {
    let mut s = AppState::new();
    poly_box(&mut s);
    add(&mut s, "Unwrap UVW");
    set(&mut s, 0, "Select MatID", 2.0);
    execute(&mut s, Command::SelectByMaterialIdUnwrap).unwrap();
    let st = loom_commands::unwrap::status(&s);
    let faces = st["face_selection"].as_array().map(|a| a.len());
    assert_eq!(faces, Some(2), "{st}");
}
