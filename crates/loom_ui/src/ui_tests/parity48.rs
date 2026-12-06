//! The parity48 round: Editable Patch lattice drawn at the object offset,
//! Shift+Move of a handle, Create at the Vertex level, Bevel Smoothing,
//! Subdivide / Propagate, Render Steps, Use True Patch Normals and the
//! vertex colours of patch vertices.

use super::*;
use super::parity47::{at, editable_patch, lattice};

/// Centres of the filled squares painted last frame in `color`.
fn squares(h: &Harness, color: egui::Color32) -> Vec<egui::Pos2> {
    fn walk(s: &egui::Shape, c: egui::Color32, out: &mut Vec<egui::Pos2>) {
        match s {
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, c, out)),
            egui::Shape::Rect(r) if r.fill == c => out.push(r.rect.center()),
            _ => {}
        }
    }
    let mut out = Vec::new();
    h.shapes.iter().for_each(|c| walk(&c.shape, color, &mut out));
    out
}

/// The handle colour of the patch lattice.
const HANDLE: egui::Color32 = egui::Color32::from_rgb(230, 200, 60);

/// The pivot moved off the patch (Affect Pivot Only): at the Vertex level the
/// lattice handles are drawn where the handles are, not shifted by the move.
#[test]
fn patch_lattice_draws_at_the_object_offset() {
    let mut h = Harness::new();
    let id = editable_patch(&mut h, 1);
    h.cmd(Command::AffectPivotOnly);
    h.cmd(Command::MoveSelection { delta: [12.0, 7.0, 0.0], system: Some(loom_commands::CoordSystem::World) });
    h.cmd(Command::AffectPivotOnly);
    assert!(h.app.state.scene.node(id).unwrap().object_offset.matrix() != glam::Mat4::IDENTITY, "the pivot left the patch");
    h.key(egui::Key::Num1);
    h.frames(1);
    let drawn = squares(&h, HANDLE);
    let pm = lattice(&h, id);
    assert_eq!(drawn.len(), pm.vecs.len());
    for v in &pm.vecs {
        let p = at(&h, id, *v);
        assert!(drawn.iter().any(|d| d.distance(p) < 1.0), "a handle drawn at {p:?}: {drawn:?}");
    }
}
