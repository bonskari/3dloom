//! The parity36 round: command-level checks.

use loom_commands::{execute, AppState, Command, ShapeKind};
use loom_scene::ObjectKind;

/// Collapse utility, Modifier Stack Result: a circle under Edit Spline
/// stays a shape (an Editable Spline), a circle under Extrude becomes an
/// Editable Poly; both lose their stacks.
#[test]
fn collapse_stack_result_keeps_a_shape_a_shape() {
    let mut s = AppState::new();
    execute(&mut s, Command::CreateShape { kind: ShapeKind::Circle, position: [0.0; 3], size: [20.0, 20.0, 0.0] }).unwrap();
    let a = *s.selection.iter().next().unwrap();
    execute(&mut s, Command::AddModifier { name: "Edit Spline".into() }).unwrap();
    execute(&mut s, Command::CreateShape { kind: ShapeKind::Circle, position: [50.0, 0.0, 0.0], size: [20.0, 20.0, 0.0] }).unwrap();
    let b = *s.selection.iter().next().unwrap();
    execute(&mut s, Command::AddModifier { name: "Extrude".into() }).unwrap();
    execute(&mut s, Command::SetModifierParameter { index: 0, name: "Amount".into(), value: 10.0 }).unwrap();
    assert!(s.scene.evaluated(b, None).value.mesh.face_count() > 0, "an extruded circle");
    execute(&mut s, Command::SelectNodes { ids: vec![a.0, b.0], op: loom_commands::SelectOp::Replace }).unwrap();
    execute(&mut s, Command::CollapseSelected { output: 0, collapse_to: 0, boolean: 0 }).unwrap();
    let na = s.scene.node(a).unwrap();
    assert!(matches!(na.object, ObjectKind::EditableSpline(_)) && na.modifiers.is_empty(), "{}", na.object.base_name());
    let nb = s.scene.node(b).unwrap();
    assert!(matches!(nb.object, ObjectKind::EditablePoly(_)) && nb.modifiers.is_empty(), "{}", nb.object.base_name());
    assert!(nb.object.mesh().face_count() > 0, "the extrusion kept");
    execute(&mut s, Command::UndoSceneOperation).unwrap();
    assert!(matches!(s.scene.node(a).unwrap().object, ObjectKind::Circle { .. }), "one undo step");
    assert!(matches!(s.scene.node(b).unwrap().object, ObjectKind::Circle { .. }));
}
