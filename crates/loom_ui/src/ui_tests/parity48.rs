//! The parity48 round: Editable Patch lattice drawn at the object offset,
//! Shift+Move of a handle, Create at the Vertex level, Bevel Smoothing,
//! Subdivide / Propagate, Render Steps, Use True Patch Normals and the
//! vertex colours of patch vertices.

use super::*;
use super::parity47::{at, click_last, editable_patch, lattice};
use egui::accesskit::Role;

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

/// Types `text` into the field at `r` (select all, type, Enter).
fn type_into(h: &mut Harness, r: egui::Rect, text: &str) {
    h.click(r.center());
    h.mods = egui::Modifiers::COMMAND;
    h.key(egui::Key::A);
    h.mods = egui::Modifiers::NONE;
    h.run(vec![egui::Event::Text(text.into())]);
    h.key(egui::Key::Enter);
    h.frames(2);
}

/// The handles at lattice vertex `v`.
fn handles_at(pm: &loom_mesh::patch::PatchMesh, v: u32) -> Vec<usize> {
    pm.edges.iter().flat_map(|e| (0..2).filter(move |s| e.v[*s] == v).map(move |s| e.vec[s] as usize)).collect()
}

/// Select and Move, Shift held, a drag on a handle of the middle vertex:
/// the vertex becomes Corner and only that handle moves.
#[test]
fn shift_drag_of_a_patch_handle_breaks_it() {
    let mut h = Harness::new();
    let id = editable_patch(&mut h, 2);
    h.key(egui::Key::W);
    h.key(egui::Key::Num1);
    let pm = lattice(&h, id);
    let hs = handles_at(&pm, 4);
    let from = at(&h, id, pm.vecs[hs[0]]);
    h.mods = egui::Modifiers::SHIFT;
    h.drag(from, from + egui::vec2(0.0, -40.0));
    h.mods = egui::Modifiers::NONE;
    let after = lattice(&h, id);
    assert_eq!(after.corner, vec![4], "Shift+Move made the vertex Corner");
    assert!(after.vecs[hs[0]].distance(pm.vecs[hs[0]]) > 0.5, "the handle moved");
    assert!(hs[1..].iter().all(|k| after.vecs[*k] == pm.vecs[*k]), "the other handles stayed");
    assert_eq!(after.verts, pm.verts, "no vertex moved");
}

/// Geometry > Create at the Vertex level: each click in free space adds a
/// vertex there.
#[test]
fn patch_create_at_the_vertex_level_clicks_vertices() {
    let mut h = Harness::new();
    let id = editable_patch(&mut h, 1);
    h.key(egui::Key::Num1);
    click_last(&mut h, "Create");
    assert_eq!(h.app.state.pick_mode, Some(loom_commands::PickMode::PatchCreate));
    h.click(at(&h, id, Vec3::new(40.0, 0.0, 0.0)));
    h.click(at(&h, id, Vec3::new(40.0, 10.0, 0.0)));
    let pm = lattice(&h, id);
    assert_eq!((pm.verts.len(), pm.patches.len()), (6, 1));
    assert!(pm.verts[4].distance(Vec3::new(40.0, 0.0, 0.0)) < 1.0 && pm.verts[5].distance(Vec3::new(40.0, 10.0, 0.0)) < 1.0, "{:?}", &pm.verts[4..]);
}

/// Geometry > Subdivide with Propagate off: the clicked patch of a 2 × 2
/// grid splits into four, its neighbours stay; Propagate on (the default)
/// splits them as well.
#[test]
fn patch_subdivide_button_and_propagate() {
    let mut h = Harness::new();
    let id = editable_patch(&mut h, 2);
    h.key(egui::Key::Num4);
    let c = at(&h, id, Vec3::new(-7.0, -7.0, 0.0));
    h.click(c);
    assert!(h.app.state.mesh_patch.patch_propagate);
    h.click(h.find(Role::CheckBox, "Propagate").center());
    assert!(!h.app.state.mesh_patch.patch_propagate);
    h.click_widget("Subdivide");
    assert_eq!(lattice(&h, id).patches.len(), 7);
    h.cmd(Command::UndoSceneOperation);
    h.click(h.find(Role::CheckBox, "Propagate").center());
    h.click(c);
    h.click_widget("Subdivide");
    assert_eq!(lattice(&h, id).patches.len(), 4 + 2 + 2 + 1, "the side neighbours in two, the far one whole");
}

/// Extrude & Bevel > Bevel Smoothing: Start Smooth picked, Extrude: the
/// side edge leaves the grid flat.
#[test]
fn patch_bevel_smoothing_radio_buttons() {
    let mut h = Harness::new();
    let id = editable_patch(&mut h, 3);
    h.key(egui::Key::Num4);
    h.click(at(&h, id, Vec3::new(0.0, 0.0, 0.0)));
    assert_eq!(h.sub_count(), 1);
    let smooth = h.find_all(Role::RadioButton, "Smooth");
    assert_eq!(smooth.len(), 2, "Start and Finish");
    h.click(smooth[0].center());
    assert_eq!(h.app.state.mesh_patch.patch_bevel_start, loom_mesh::patch::BevelSmoothing::Smooth);
    assert_eq!(h.app.state.mesh_patch.patch_bevel_finish, loom_mesh::patch::BevelSmoothing::Linear);
    h.click_widget("Extrude");
    let pm = lattice(&h, id);
    let low = pm.verts.iter().position(|v| v.distance(Vec3::new(-5.0, -5.0, 0.0)) < 1e-3).unwrap() as u32;
    let high = pm.verts.iter().position(|v| v.distance(Vec3::new(-5.0, -5.0, 10.0)) < 1e-3).expect("extruded 10 up") as u32;
    let c = pm.edge_curve(low, high);
    assert!(c[1].z.abs() < 1e-3, "Start Smooth: the side leaves flat: {:?}", c);
    assert!((c[2] - Vec3::new(-5.0, -5.0, 20.0 / 3.0)).length() < 1e-3, "Finish Linear: {:?}", c);
}

/// Surface > Render Steps spinner and Use True Patch Normals checkbox.
#[test]
fn patch_render_steps_and_true_normals() {
    let mut h = Harness::new();
    let id = editable_patch(&mut h, 1);
    let r = h.spinner_after("Render Steps:");
    type_into(&mut h, r, "2");
    let patch = |h: &Harness| h.app.state.scene.node(id).unwrap().edit_patch().unwrap().clone();
    assert_eq!(patch(&h).render_steps.get(), 2);
    assert_eq!(patch(&h).steps.get(), 5, "View Steps unchanged");
    h.click(h.find(Role::CheckBox, "Use True Patch Normals").center());
    assert!(patch(&h).true_normals);
    let mesh = h.app.state.scene.eval_mesh(id).value.mesh.clone();
    assert!((0..mesh.half_edge_count() as u32).any(|e| mesh.explicit_normal(loom_mesh::HalfEdgeId(e)).is_some()), "explicit normals on");
}

/// Vertex level Surface Properties: the Alpha spinner sets the selected
/// vertex's alpha; Select Vertex By > Select takes the white vertices.
#[test]
fn patch_vertex_surface_properties_alpha_and_select() {
    let mut h = Harness::new();
    let id = editable_patch(&mut h, 1);
    h.key(egui::Key::Num1);
    h.click(at(&h, id, Vec3::new(-15.0, -15.0, 0.0)));
    assert_eq!(h.sub_count(), 1);
    assert!(!h.text_rects("Select Vertex By").is_empty(), "the patch's Surface Properties group");
    let r = h.spinner_after("Alpha:");
    type_into(&mut h, r, "40");
    let p = lattice(&h, id).paint_of(0);
    assert!((p.alpha - 0.4).abs() < 1e-4, "{p:?}");
    h.click_widget("Select");
    assert_eq!(loom_commands::patch_edit::selected_lattice_ids(&h.app.state, id), vec![0, 1, 2, 3], "every white vertex");
}
