//! Viewport side of the Editable Patch modes: the Weld Target and Bind
//! drags, the Create, Tangent Copy / Paste and Flip Normal Mode clicks.

use crate::gizmo::Projection;
use crate::viewport_widget::creation_anchor;
use crate::LoomApp;
use eframe::egui;
use glam::{Mat4, Vec3};
use loom_commands::{Command, PickMode};
use loom_mesh::patch::PatchMesh;
use loom_scene::NodeId;

/// How near (pixels) the pointer must be to a vertex, handle end or edge to take it.
const PICK_PX: f32 = 8.0;

/// The patch click modes (Weld Target and Bind are drags; their clicks do nothing).
pub fn is_patch_pick(mode: Option<PickMode>) -> bool {
    matches!(mode, Some(PickMode::PatchWeldTarget | PickMode::PatchBind | PickMode::PatchCreate | PickMode::PatchTangentCopy | PickMode::PatchTangentPaste | PickMode::PatchFlipNormal))
}

/// The first selected patch object: its id, lattice and object matrix.
fn patch_node(app: &LoomApp) -> Option<(NodeId, PatchMesh, Mat4)> {
    app.state.selection.iter().find_map(|id| {
        let pm = app.state.scene.node(*id)?.edit_patch()?.patch.clone();
        Some((*id, pm, app.state.scene.object_matrix(*id)))
    })
}

/// Shift+Move of a patch handle: a Shift press on a handle (at the Vertex
/// or Handle level) takes it, and its vertex becomes Corner so the handle
/// moves on its own. `id` is the sub-object of `node` under the pointer;
/// returns true when it was a handle of a patch object.
pub fn shift_handle_press(app: &mut LoomApp, node: NodeId, id: loom_commands::SubObjectId) -> bool {
    let loom_commands::SubObjectId::Vertex(v) = id else { return false };
    if !is_handle(app, node, id) {
        return false;
    }
    if !app.state.sub_selection.contains(node, id) {
        let _ = app.dispatch(Command::SelectSub { node: Some(node.0), ids: vec![v.0], op: loom_commands::SelectOp::Replace });
    }
    if let Err(e) = app.dispatch(Command::PatchShiftMoveHandles) {
        app.state.status_prompt = e;
    }
    true
}

/// `id` of `node` is a patch handle (a lattice point past the vertices).
pub fn is_handle(app: &LoomApp, node: NodeId, id: loom_commands::SubObjectId) -> bool {
    let loom_commands::SubObjectId::Vertex(v) = id else { return false };
    app.state.scene.node(node).and_then(|n| n.edit_patch()).is_some_and(|o| (v.0 as usize) >= o.patch.verts.len())
}

/// The point (index) nearest `p` on screen within `max_px`, skipping `skip`.
fn nearest(points: &[Vec3], world: Mat4, pr: &Projection, p: egui::Pos2, max_px: f32, skip: Option<u32>) -> Option<u32> {
    points
        .iter()
        .enumerate()
        .filter(|(i, _)| Some(*i as u32) != skip)
        .filter_map(|(i, v)| Some((i as u32, pr.screen(world.transform_point3(*v))?.distance(p))))
        .filter(|(_, d)| *d <= max_px)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

/// The open edge nearest `p` on screen within `max_px` (its curve sampled).
fn nearest_edge(pm: &PatchMesh, world: Mat4, pr: &Projection, p: egui::Pos2, max_px: f32) -> Option<usize> {
    let seg = |a: egui::Pos2, b: egui::Pos2| {
        let ab = b - a;
        let t = if ab.length_sq() < 1e-6 { 0.0 } else { ((p - a).dot(ab) / ab.length_sq()).clamp(0.0, 1.0) };
        (a + ab * t).distance(p)
    };
    (0..pm.edges.len())
        .filter(|e| pm.is_open_edge(*e))
        .filter_map(|e| {
            let pts: Vec<egui::Pos2> = pm.edge_points(e, 12).iter().filter_map(|v| pr.screen(world.transform_point3(*v))).collect();
            let d = pts.windows(2).map(|w| seg(w[0], w[1])).fold(f32::MAX, f32::min);
            Some((e, d))
        })
        .filter(|(_, d)| *d <= max_px)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(e, _)| e)
}

/// A Weld Target or Bind drag in progress: the vertex it started on.
#[derive(Clone, Copy)]
struct VertexDrag {
    node: u64,
    vertex: u32,
}

/// Weld Target / Bind: a press on a vertex starts the drag, the release on
/// a target vertex (Weld Target, within the pixels spinner) or an open edge
/// (Bind) runs it. Returns true while the mode owns the pointer.
pub fn drag(app: &mut LoomApp, ctx: &egui::Context, pointer: &egui::PointerState, hovered: bool, p: egui::Pos2, pr: &Projection) -> bool {
    let mode = app.state.pick_mode;
    if !matches!(mode, Some(PickMode::PatchWeldTarget | PickMode::PatchBind)) {
        return false;
    }
    let id = egui::Id::new("patch_vertex_drag");
    if pointer.button_pressed(egui::PointerButton::Primary) && hovered {
        app.poly_dragging = true;
        if let Some((node, pm, world)) = patch_node(app) {
            if let Some(v) = nearest(&pm.verts, world, pr, p, PICK_PX, None) {
                ctx.data_mut(|d| d.insert_temp(id, VertexDrag { node: node.0, vertex: v }));
            }
        }
        return true;
    }
    let started: Option<VertexDrag> = ctx.data(|d| d.get_temp(id));
    if pointer.button_released(egui::PointerButton::Primary) || !pointer.button_down(egui::PointerButton::Primary) {
        let owned = app.poly_dragging || started.is_some();
        app.poly_dragging = false;
        ctx.data_mut(|d| d.remove::<VertexDrag>(id));
        let Some(s) = started else { return owned };
        let Some(pm) = app.state.scene.node(NodeId(s.node)).and_then(|n| n.edit_patch()).map(|o| o.patch.clone()) else { return true };
        let world = app.state.scene.object_matrix(NodeId(s.node));
        let cmd = if mode == Some(PickMode::PatchWeldTarget) {
            nearest(&pm.verts, world, pr, p, app.state.mesh_patch.patch_target_pixels, Some(s.vertex)).map(|to| Command::PatchWeldTarget { node: s.node, from: s.vertex, to })
        } else {
            nearest_edge(&pm, world, pr, p, PICK_PX).map(|e| Command::PatchBind { node: s.node, vertex: s.vertex, edge: e as u32 })
        };
        if let Some(c) = cmd {
            if let Err(e) = app.dispatch(c) {
                app.state.status_prompt = e;
            }
        }
        return true;
    }
    started.is_some() || app.poly_dragging
}

/// A click while a patch click mode is on: Create takes a vertex or a point
/// in free space; Tangent Copy / Paste a handle end.
pub fn click(app: &mut LoomApp, index: usize, p: egui::Pos2, rect: egui::Rect, view: Mat4, proj: Mat4) {
    let pr = Projection::new(view, proj, rect);
    let Some((node, pm, world)) = patch_node(app) else { return };
    let vertex_level = app.state.selection_mode == loom_commands::SelectionMode::Vertex && !app.state.mesh_patch.handle_level;
    let cmd = match app.state.pick_mode {
        // The Vertex level: a click anywhere adds a vertex there.
        Some(PickMode::PatchCreate) if vertex_level => creation_anchor(app, index, p, rect, view, proj).map(|(at, _)| Command::PatchCreatePoint { node: node.0, vertex: None, point: at.to_array() }),
        Some(PickMode::PatchCreate) => match nearest(&pm.verts, world, &pr, p, PICK_PX, None) {
            Some(v) => Some(Command::PatchCreatePoint { node: node.0, vertex: Some(v), point: world.transform_point3(pm.verts[v as usize]).to_array() }),
            None => creation_anchor(app, index, p, rect, view, proj).map(|(at, _)| Command::PatchCreatePoint { node: node.0, vertex: None, point: at.to_array() }),
        },
        Some(PickMode::PatchTangentCopy) => nearest(&pm.vecs, world, &pr, p, PICK_PX, None).map(|h| Command::PatchTangentCopy { node: node.0, handle: h }),
        Some(PickMode::PatchTangentPaste) => nearest(&pm.vecs, world, &pr, p, PICK_PX, None).map(|h| Command::PatchTangentPaste { node: node.0, handle: h }),
        Some(PickMode::PatchFlipNormal) => match crate::viewport_widget::pick_face(app, p, rect, view, proj) {
            Some(crate::viewport_widget::Pick::SubObject { mesh, id: loom_commands::SubObjectId::Face(f) }) if app.world_meshes()[mesh].0 == node => Some(Command::PatchFlipPatch { node: node.0, patch: f.0 }),
            _ => None,
        },
        _ => None,
    };
    if let Some(c) = cmd {
        if let Err(e) = app.dispatch(c) {
            app.state.status_prompt = e;
        }
    }
}
