//! The parity39 round.

use super::*;
use egui::accesskit::Role;

/// The Numerical Expression Evaluator of a spinner whose panel closes
/// (Create tab clicked) is gone: back on the Modify panel the spinner shows
/// without it.
#[test]
fn the_expression_evaluator_closes_with_its_spinners_panel() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1400.0));
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [0.0; 3], size: [10.0; 3] });
    h.click(h.find(Role::Button, "Modify").center());
    h.frames(2);
    h.click(h.spinner_after("Length").center());
    h.mods = egui::Modifiers::CTRL;
    h.key(egui::Key::N);
    h.mods = egui::Modifiers::NONE;
    h.frames(2);
    assert!(h.has(Role::Button, "Paste"), "the evaluator is open");
    let cp = panel(&h, "command_panel");
    let tab = *h.find_all(Role::Button, "Create").iter().find(|r| cp.contains(r.center())).expect("the Create tab");
    h.click(tab.center());
    h.frames(2);
    assert!(!h.has(Role::Button, "Paste"), "gone with the Modify panel");
    h.click(h.find(Role::Button, "Modify").center());
    h.frames(3);
    h.spinner_after("Length");
    assert!(!h.has(Role::Button, "Paste"), "without the evaluator");
}
