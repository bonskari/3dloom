//! The parity47 round: keys 1-5 take the sub-object levels of any object or
//! stack entry that has them (Main UI Sub-Object Level 1-5).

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
