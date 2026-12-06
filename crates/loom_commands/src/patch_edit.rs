//! Editable Patch / Edit Patch commands. Sub-objects are picked on the
//! patch lattice (`Node::cage_mesh`): vertex ids below the vertex count are
//! the patch vertices, the ones above are the handles; faces are patches.

use crate::command::{Command, SelectOp};
use crate::execute::{commit, selection_json};
use crate::state::{AppState, PickMode, SelectionMode, SubObjectId};
use loom_mesh::patch::PatchMesh;
use loom_mesh::{FaceId, HalfEdgeId, VertexId};
use loom_scene::{Change, Node, NodeId, ObjectKind, PatchObject};
use serde_json::{json, Value};
use std::collections::BTreeSet;

pub fn handles(c: &Command) -> bool {
    use Command as C;
    matches!(
        c,
        C::PatchAddTri
            | C::PatchAddQuad
            | C::PatchWeld
            | C::PatchDelete
            | C::PatchExtrude { .. }
            | C::PatchRelax
            | C::PatchFlipNormals
            | C::PatchBreak
            | C::PatchDetach { .. }
            | C::PatchHide
            | C::PatchUnhideAll
            | C::PatchSelectOpenEdges
            | C::PatchGetSelection { .. }
            | C::PatchSelectById { .. }
            | C::PatchWeldTargetMode
            | C::PatchWeldTarget { .. }
            | C::PatchBindMode
            | C::PatchBind { .. }
            | C::PatchUnbind
            | C::PatchCreateMode
            | C::PatchCreatePoint { .. }
            | C::PatchTangentCopyMode
            | C::PatchTangentPasteMode
            | C::PatchTangentCopy { .. }
            | C::PatchTangentPaste { .. }
            | C::PatchVertexType { .. }
            | C::PatchLockHandles { .. }
            | C::PatchSmooth
            | C::PatchUnify
            | C::PatchFlipNormalMode
            | C::PatchFlipPatch { .. }
            | C::PatchSetId { .. }
            | C::PatchSetSmoothing { .. }
            | C::PatchSelectBySmoothing { .. }
            | C::PatchCreateShape { .. }
            | C::PatchShiftMoveHandles
            | C::PatchSubdivide
    )
}

pub fn execute(state: &mut AppState, cmd: Command) -> Result<Value, String> {
    use Command as C;
    let edits = !matches!(cmd, C::PatchSelectOpenEdges | C::PatchGetSelection { .. } | C::PatchSelectById { .. } | C::PatchTangentCopy { .. } | C::PatchSelectBySmoothing { .. } | C::PatchCreateShape { .. });
    if edits && state.selection.iter().any(|id| state.scene.node(*id).is_some_and(|n| n.patch_select_active())) {
        return Err(format!("{}: Patch Select only selects; use Edit Patch to change the patch", cmd.name()));
    }
    match cmd {
        C::PatchAddTri | C::PatchAddQuad => {
            let quad = matches!(cmd, C::PatchAddQuad);
            let r = edit(state, if quad { "Add Quad" } else { "Add Tri" }, |pm, sel| {
                if sel.edges.is_empty() {
                    return Err("select open edges first".into());
                }
                for e in &sel.edges {
                    pm.add_on_edge(*e, quad)?;
                }
                Ok(())
            });
            state.sub_selection.clear();
            r
        }
        C::PatchWeld => {
            let t = state.mesh_patch.patch_weld_threshold;
            let r = edit(state, "Weld", |pm, sel| {
                if pm.weld(&sel.verts, t) == 0 {
                    return Err("Weld: no selected vertices are within the threshold".into());
                }
                Ok(())
            });
            state.sub_selection.clear();
            r
        }
        C::PatchDelete => delete_selection(state),
        C::PatchExtrude { amount, outline } => {
            state.mesh_patch.patch_extrude = amount;
            state.mesh_patch.patch_outline = outline;
            let (start, finish) = (state.mesh_patch.patch_bevel_start, state.mesh_patch.patch_bevel_finish);
            edit(state, "Extrude", |pm, sel| {
                if sel.patches.is_empty() {
                    return Err("select patches first".into());
                }
                pm.bevel(&sel.patches, amount, outline, start, finish)
            })
        }
        C::PatchShiftMoveHandles => edit(state, "Corner", |pm, sel| {
            let vs: BTreeSet<u32> = sel.handles.iter().filter_map(|h| handle_vertex(pm, *h)).collect();
            if vs.is_empty() {
                return Err("Shift+Move: select handles first".into());
            }
            pm.corner.retain(|v| !vs.contains(v));
            pm.corner.extend(vs);
            Ok(())
        }),
        C::PatchSubdivide => {
            if !matches!(patch_level(state), 3..=5) {
                return Err("Subdivide works at the Edge, Patch and Element levels".into());
            }
            let propagate = state.mesh_patch.patch_propagate;
            let r = edit(state, "Subdivide", |pm, sel| {
                if pm.subdivide(&sel.patches, &sel.edges, propagate) == 0 {
                    return Err("Subdivide: select edges or patches first".into());
                }
                Ok(())
            });
            state.sub_selection.clear();
            r
        }
        C::PatchRelax => {
            let (a, it, keep) = (state.mesh_patch.relax_amount, state.mesh_patch.relax_iterations, state.mesh_patch.relax_keep_boundary);
            edit(state, "Relax", |pm, sel| {
                let verts: Vec<u32> = if sel.verts.is_empty() { (0..pm.verts.len() as u32).collect() } else { sel.verts.clone() };
                pm.relax(&verts, a, it, keep);
                Ok(())
            })
        }
        C::PatchFlipNormals => edit(state, "Flip Normals", |pm, sel| {
            if sel.patches.is_empty() {
                return Err("select patches first".into());
            }
            pm.flip(&sel.patches);
            Ok(())
        }),
        C::PatchBreak => {
            let r = edit(state, "Break", |pm, sel| {
                if sel.verts.is_empty() {
                    return Err("Break: select vertices first".into());
                }
                let added: usize = sel.verts.iter().map(|v| pm.break_vertex(*v)).sum();
                if added == 0 {
                    return Err("Break: the selected vertices are used by one patch each".into());
                }
                Ok(())
            });
            state.sub_selection.clear();
            r
        }
        C::PatchDetach { name, copy } => detach(state, name, copy),
        C::PatchHide => {
            let r = edit(state, "Hide", |pm, sel| {
                let hide = pm.patches_of_selection(&sel.verts, &sel.edges, &sel.patches);
                if hide.is_empty() {
                    return Err("Hide: select sub-objects first".into());
                }
                if pm.patches.iter().enumerate().all(|(i, p)| p.hidden || hide.contains(&i)) {
                    return Err("Hide: at least one patch must stay visible".into());
                }
                for i in hide {
                    pm.patches[i].hidden = true;
                }
                Ok(())
            });
            state.sub_selection.clear();
            r
        }
        C::PatchUnhideAll => edit(state, "Unhide All", |pm, _| {
            if !pm.patches.iter().any(|p| p.hidden) {
                return Err("Unhide All: nothing is hidden".into());
            }
            pm.patches.iter_mut().for_each(|p| p.hidden = false);
            Ok(())
        }),
        C::PatchSelectOpenEdges => {
            if patch_level(state) != 3 {
                return Err("Select Open Edges: go to the Edge level".into());
            }
            add_to_selection(state, |pm, _| (3, pm.open_edges().into_iter().map(|e| e as u32).collect()))
        }
        C::PatchGetSelection { from } => {
            let to = patch_level(state);
            if !matches!(from, 1 | 3 | 4) || to == 0 || to == from {
                return Err("Get Selection: go to another sub-object level than the one taken from".into());
            }
            let ids: Vec<NodeId> = state.selection.iter().copied().collect();
            for id in ids {
                let Some(n) = state.scene.node(id) else { continue };
                let Some(a) = n.editing_patch_entry() else { continue };
                let loom_scene::Modifier::PatchSelect { last, input, .. } = &n.modifiers[a].modifier else { continue };
                let src = last.get(&from).cloned().unwrap_or_default();
                let pm = input.patch.clone();
                let got = contained(&pm, from, &src, to);
                for sub in cage_ids(&pm, to, &got) {
                    state.sub_selection.insert(id, sub);
                }
            }
            Ok(selection_json(state))
        }
        C::PatchSelectById { id: mat, op } => {
            if !matches!(patch_level(state), 4 | 5) {
                return Err("Select by Material ID: go to the Patch or Element level".into());
            }
            let level = patch_level(state);
            if op == SelectOp::Replace {
                state.sub_selection.clear();
            }
            let ids: Vec<NodeId> = state.selection.iter().copied().collect();
            for id in ids {
                let Some(pm) = state.scene.node(id).and_then(|n| n.edit_patch()).map(|o| o.patch.clone()) else { continue };
                let hits: Vec<u32> = pm.patches.iter().enumerate().filter(|(_, p)| p.material_id as u32 == mat).map(|(i, _)| i as u32).collect();
                for sub in cage_ids(&pm, level, &hits) {
                    if op == SelectOp::Subtract {
                        state.sub_selection.remove(id, sub);
                    } else {
                        state.sub_selection.insert(id, sub);
                    }
                }
            }
            Ok(selection_json(state))
        }
        C::PatchWeldTargetMode => toggle_pick(state, PickMode::PatchWeldTarget, &[1], "Weld Target works at the Vertex level"),
        C::PatchBindMode => toggle_pick(state, PickMode::PatchBind, &[1], "Bind works at the Vertex level"),
        C::PatchCreateMode => toggle_pick(state, PickMode::PatchCreate, &[1, 4, 5], "Create works at the Vertex, Patch and Element levels"),
        C::PatchTangentCopyMode => toggle_pick(state, PickMode::PatchTangentCopy, &[1, 2], "Tangent Copy works at the Vertex and Handle levels"),
        C::PatchTangentPasteMode => {
            if state.mesh_patch.patch_tangent.is_none() {
                return Err("Tangent Paste: copy a handle first".into());
            }
            toggle_pick(state, PickMode::PatchTangentPaste, &[1, 2], "Tangent Paste works at the Vertex and Handle levels")
        }
        C::PatchWeldTarget { node, from, to } => {
            let r = edit_node(state, NodeId(node), "Weld Target", |pm| if pm.weld_to(from, to) { Ok(()) } else { Err("Weld Target: drag one vertex onto another".into()) });
            state.sub_selection.clear();
            r
        }
        C::PatchBind { node, vertex, edge } => edit_node(state, NodeId(node), "Bind", |pm| pm.bind(vertex, edge as usize)),
        C::PatchUnbind => edit(state, "Unbind", |pm, sel| {
            if pm.unbind(&sel.verts) == 0 {
                return Err("Unbind: select bound vertices first".into());
            }
            Ok(())
        }),
        C::PatchTangentCopy { node, handle } => {
            let pm = &state.scene.node(NodeId(node)).and_then(|n| n.edit_patch()).ok_or("Tangent Copy: pick a handle of an Editable Patch")?.patch;
            let v = handle_vertex(pm, handle).ok_or("Tangent Copy: no such handle")?;
            let d = pm.vecs[handle as usize] - pm.verts[v as usize];
            state.mesh_patch.patch_tangent = Some(d.to_array());
            // Copy ends at the click.
            if state.pick_mode == Some(PickMode::PatchTangentCopy) {
                state.pick_mode = None;
            }
            Ok(json!({ "tangent": d.to_array() }))
        }
        C::PatchTangentPaste { node, handle } => {
            let copied = glam::Vec3::from(state.mesh_patch.patch_tangent.ok_or("Tangent Paste: copy a handle first")?);
            let length = state.mesh_patch.patch_tangent_length;
            edit_node(state, NodeId(node), "Tangent Paste", |pm| {
                let v = handle_vertex(pm, handle).ok_or("Tangent Paste: no such handle")?;
                let at = pm.verts[v as usize];
                let own = pm.vecs[handle as usize].distance(at);
                let len = if length || own < 1e-6 { copied.length() } else { own };
                pm.vecs[handle as usize] = at + copied.normalize_or_zero() * len;
                Ok(())
            })
        }
        C::PatchCreatePoint { node, vertex, point } => create_point(state, node, vertex, point),
        C::PatchVertexType { corner } => edit(state, if corner { "Corner" } else { "Coplanar" }, |pm, sel| {
            if sel.verts.is_empty() {
                return Err("Coplanar / Corner: select patch vertices first".into());
            }
            pm.corner.retain(|v| !sel.verts.contains(v));
            if corner {
                pm.corner.extend(sel.verts.iter().copied());
            }
            Ok(())
        }),
        C::PatchLockHandles { on } => edit(state, "Lock Handles", |pm, _| {
            pm.lock_handles = on;
            Ok(())
        }),
        C::PatchSmooth => {
            let level = patch_level(state);
            edit(state, "Patch Smooth", |pm, sel| {
                let verts: Vec<u32> = if level == 0 {
                    (0..pm.verts.len() as u32).collect()
                } else {
                    let mut v: BTreeSet<u32> = sel.verts.iter().copied().collect();
                    v.extend(sel.edges.iter().filter_map(|e| pm.edges.get(*e)).flat_map(|e| e.v));
                    v.extend(sel.patches.iter().filter_map(|p| pm.patches.get(*p)).flat_map(|p| p.v.clone()));
                    v.into_iter().collect()
                };
                if verts.is_empty() {
                    return Err("Patch Smooth: select sub-objects first (or go to the object level)".into());
                }
                pm.smooth_handles(&verts);
                Ok(())
            })
        }
        C::PatchUnify => edit(state, "Unify", |pm, _| {
            pm.unify();
            Ok(())
        }),
        C::PatchFlipNormalMode => toggle_pick(state, PickMode::PatchFlipNormal, &[4, 5], "Flip Normal Mode works at the Patch and Element levels"),
        C::PatchFlipPatch { node, patch } => edit_node(state, NodeId(node), "Flip Normal", |pm| {
            if (patch as usize) >= pm.patches.len() {
                return Err("Flip Normal: no such patch".into());
            }
            pm.flip(&[patch as usize]);
            Ok(())
        }),
        C::PatchSetId { id } => {
            if !(1..=65535).contains(&id) {
                return Err("Set ID: material IDs run from 1 to 65535".into());
            }
            edit(state, "Set ID", |pm, sel| {
                if sel.patches.is_empty() {
                    return Err("Set ID: select patches first".into());
                }
                for p in &sel.patches {
                    pm.patches[*p].material_id = id as u16;
                }
                Ok(())
            })
        }
        C::PatchSetSmoothing { bits, add } => edit(state, "Smoothing Groups", |pm, sel| {
            if sel.patches.is_empty() {
                return Err("Smoothing Groups: select patches first".into());
            }
            for p in &sel.patches {
                let g = &mut pm.patches[*p].smoothing_groups;
                *g = if add { *g | bits } else { bits };
            }
            Ok(())
        }),
        C::PatchSelectBySmoothing { bits, clear } => {
            let level = patch_level(state);
            if !matches!(level, 4 | 5) {
                return Err("Select By SG: go to the Patch or Element level".into());
            }
            if clear {
                state.sub_selection.clear();
            }
            add_to_selection(state, |pm, _| (level, pm.patches.iter().enumerate().filter(|(_, p)| p.smoothing_groups & bits != 0).map(|(i, _)| i as u32).collect()))
        }
        C::PatchCreateShape { name } => create_shape(state, name),
        other => Err(format!("not an Editable Patch command: {}", other.name())),
    }
}

/// The selection resolved on the lattice.
#[derive(Default)]
struct PatchSel {
    verts: Vec<u32>,
    /// Handles (lattice handle indices) picked at the Vertex or Handle level.
    handles: Vec<u32>,
    edges: Vec<usize>,
    patches: Vec<usize>,
}

fn resolve(node: &Node, pm: &PatchMesh, ids: &BTreeSet<SubObjectId>) -> PatchSel {
    let cage = node.cage_mesh();
    let nv = pm.verts.len() as u32;
    let mut s = PatchSel::default();
    for id in ids {
        match id {
            SubObjectId::Vertex(v) if v.0 < nv => s.verts.push(v.0),
            SubObjectId::Vertex(v) => s.handles.push(v.0 - nv),
            SubObjectId::Edge(e) => {
                if let Some((a, b)) = cage.edge_vertices(*e) {
                    if let Some((i, _)) = pm.edge_index(a.0, b.0) {
                        if !s.edges.contains(&i) {
                            s.edges.push(i);
                        }
                    }
                }
            }
            SubObjectId::Face(f) if (f.0 as usize) < pm.patches.len() => s.patches.push(f.0 as usize),
            SubObjectId::Face(_) => {}
        }
    }
    s
}

/// The change that stores an edited patch object: the active Edit Patch
/// entry's, else the base object's.
pub(crate) fn replace_patch_change(node: &Node, patch: PatchObject) -> Change {
    match node.editing_patch_entry() {
        Some(a) => {
            let mut after = node.modifiers.clone();
            if let Some(p) = after[a].modifier.edit_patch_mut() {
                *p = patch;
            }
            Change::SetStack { id: node.id, before: node.modifiers.clone(), after }
        }
        None => Change::ReplaceObject { id: node.id, before: Box::new(node.object.clone()), after: Box::new(ObjectKind::EditablePatch(patch)) },
    }
}

fn edit(state: &mut AppState, label: &str, mut f: impl FnMut(&mut PatchMesh, &PatchSel) -> Result<(), String>) -> Result<Value, String> {
    let ids: Vec<NodeId> = state.selection.iter().copied().filter(|id| state.scene.node(*id).is_some_and(|n| n.edit_patch().is_some())).collect();
    if ids.is_empty() {
        return Err(format!("{label}: select an Editable Patch"));
    }
    let mut changes = Vec::new();
    for id in ids {
        let node = state.scene.node(id).ok_or("missing node")?;
        let obj = node.edit_patch().ok_or("not a patch")?.clone();
        let sel_ids: BTreeSet<SubObjectId> = state.sub_selection.iter().filter(|(n, _)| *n == id).map(|(_, s)| s).collect();
        let sel = resolve(node, &obj.patch, &sel_ids);
        let mut pm = obj.patch.clone();
        f(&mut pm, &sel)?;
        pm.apply_binds();
        changes.push(replace_patch_change(node, obj.with_patch(pm)));
    }
    commit(state, label, Change::Group(changes))?;
    Ok(selection_json(state))
}

/// Edits the lattice of patch object `id` (picked in the viewport, not by the selection).
fn edit_node(state: &mut AppState, id: NodeId, label: &str, f: impl FnOnce(&mut PatchMesh) -> Result<(), String>) -> Result<Value, String> {
    let node = state.scene.node(id).ok_or("missing node")?;
    let obj = node.edit_patch().ok_or_else(|| format!("{label}: pick on an Editable Patch"))?.clone();
    let mut pm = obj.patch.clone();
    f(&mut pm)?;
    pm.apply_binds();
    let change = replace_patch_change(node, obj.with_patch(pm));
    commit(state, label, change)?;
    Ok(selection_json(state))
}

/// Edit Vertex Colors: the selected patch vertices (or those of the
/// selected edges / patches) take `f`.
pub fn paint_vertices(state: &mut AppState, label: &str, f: impl Fn(&mut loom_mesh::patch::VertexPaint)) -> Result<Value, String> {
    edit(state, label, |pm, sel| {
        let mut vs: BTreeSet<u32> = sel.verts.iter().copied().collect();
        vs.extend(sel.edges.iter().filter_map(|e| pm.edges.get(*e)).flat_map(|e| e.v));
        vs.extend(sel.patches.iter().filter_map(|p| pm.patches.get(*p)).flat_map(|p| p.v.clone()));
        if vs.is_empty() {
            return Err(format!("{label}: select patch vertices first"));
        }
        for v in vs {
            let mut p = pm.paint_of(v);
            f(&mut p);
            pm.set_paint(v, p);
        }
        Ok(())
    })
}

/// Select Vertex By: the patch vertices whose colour (or illumination) is
/// within `range` of `target` in each channel, at the Vertex level.
pub fn select_by_paint(state: &mut AppState, target: [f32; 3], range: [f32; 3], illumination: bool) -> Result<Value, String> {
    let ids: Vec<NodeId> = state.selection.iter().copied().filter(|id| state.scene.node(*id).is_some_and(|n| n.edit_patch().is_some())).collect();
    if ids.is_empty() {
        return Err("Select Vertex By: select an Editable Patch".into());
    }
    if patch_level(state) != 1 {
        crate::execute(state, Command::SubObjectLevel { level: 1 })?;
    }
    state.sub_selection.clear();
    for id in ids {
        let Some(pm) = state.scene.node(id).and_then(|n| n.edit_patch()).map(|o| o.patch.clone()) else { continue };
        for v in 0..pm.verts.len() as u32 {
            let p = pm.paint_of(v);
            let c = if illumination { p.illum } else { p.color };
            if (0..3).all(|i| (c[i] - target[i]).abs() <= range[i] + 1e-6) {
                state.sub_selection.insert(id, SubObjectId::Vertex(VertexId(v)));
            }
        }
    }
    Ok(selection_json(state))
}

/// The vertex handle `h` sits at.
fn handle_vertex(pm: &PatchMesh, h: u32) -> Option<u32> {
    pm.edges.iter().find_map(|e| (0..2).find(|s| e.vec[*s] == h).map(|s| e.v[s]))
}

/// A patch mode button: on at the given patch levels, again off.
fn toggle_pick(state: &mut AppState, mode: PickMode, levels: &[u32], wrong_level: &str) -> Result<Value, String> {
    if state.pick_mode == Some(mode) {
        state.pick_mode = None;
        state.mesh_patch.patch_create.clear();
        return Ok(json!({ "pick": null }));
    }
    if !levels.contains(&patch_level(state)) || !state.patch_selected() {
        return Err(wrong_level.into());
    }
    state.pick_mode = Some(mode);
    state.pick_source = None;
    state.poly_drag = None;
    state.mesh_patch.patch_create.clear();
    Ok(json!({ "pick": format!("{mode:?}") }))
}

/// Create: one more corner. The fourth makes a quad; a click on a corner
/// already in the sequence makes a tri from three (with fewer, nothing).
fn create_point(state: &mut AppState, node: u64, vertex: Option<u32>, point: [f32; 3]) -> Result<Value, String> {
    // The Vertex level: each click is a new vertex of its own.
    if patch_level(state) == 1 {
        let to_local = state.scene.object_matrix(NodeId(node)).inverse();
        return edit_node(state, NodeId(node), "Create Vertex", |pm| {
            let v = pm.verts.len() as u32;
            pm.verts.push(to_local.transform_point3(glam::Vec3::from(point)));
            pm.loose.push(v);
            Ok(())
        });
    }
    let seq = &mut state.mesh_patch.patch_create;
    if seq.iter().any(|(n, _, _)| *n != node) {
        seq.clear();
    }
    if let Some(v) = vertex {
        if seq.iter().any(|(_, w, _)| *w == Some(v)) {
            return if seq.len() == 3 { finish_create(state) } else { Ok(json!({ "corners": seq.len() })) };
        }
    }
    seq.push((node, vertex, point));
    if seq.len() == 4 {
        return finish_create(state);
    }
    Ok(json!({ "corners": seq.len() }))
}

/// The patch from the Create corners so far (three or four); new vertices
/// for the clicks in free space.
pub fn finish_create(state: &mut AppState) -> Result<Value, String> {
    let seq = std::mem::take(&mut state.mesh_patch.patch_create);
    if !(3..=4).contains(&seq.len()) {
        return Ok(json!({ "corners": 0 }));
    }
    let id = NodeId(seq[0].0);
    let to_local = state.scene.object_matrix(id).inverse();
    edit_node(state, id, "Create", |pm| {
        let mut corners = Vec::new();
        for (_, v, p) in &seq {
            match v {
                Some(v) if (*v as usize) < pm.verts.len() => corners.push(*v),
                _ => {
                    pm.verts.push(to_local.transform_point3(glam::Vec3::from(*p)));
                    corners.push(pm.verts.len() as u32 - 1);
                }
            }
        }
        pm.add_patch(corners);
        Ok(())
    })
}

/// Detach: the selected patches of the first selected patch object leave
/// as a new Editable Patch in the same place (its View Steps kept); Copy
/// leaves the originals.
fn detach(state: &mut AppState, name: Option<String>, copy: bool) -> Result<Value, String> {
    if !matches!(patch_level(state), 4 | 5) {
        return Err("Detach: go to the Patch or Element level".into());
    }
    let id = state.selection.iter().copied().find(|id| state.scene.node(*id).is_some_and(|n| n.edit_patch().is_some())).ok_or("Detach: select an Editable Patch")?;
    let node = state.scene.node(id).ok_or("missing node")?;
    let obj = node.edit_patch().ok_or("not a patch")?.clone();
    let sel_ids: BTreeSet<SubObjectId> = state.sub_selection.iter().filter(|(n, _)| *n == id).map(|(_, s)| s).collect();
    let sel = resolve(node, &obj.patch, &sel_ids);
    if sel.patches.is_empty() {
        return Err("Detach: select patches first".into());
    }
    let part = obj.patch.extract(&sel.patches);
    let name = name.filter(|n| !n.trim().is_empty()).unwrap_or_else(|| state.scene.next_name("Object"));
    let mut new_node = Node::new(&name, ObjectKind::EditablePatch(obj.with_patch(part)));
    // Reorient: the object's local frame goes onto the active grid's origin (the home grid's: the world origin).
    if !state.mesh_patch.patch_detach_reorient {
        new_node.transform = node.transform.clone();
        new_node.object_offset = node.object_offset.clone();
    }
    new_node.inherit = node.inherit;
    new_node.layer = node.layer;
    new_node.parent = node.parent;
    new_node.wire_color = node.wire_color;
    let mut changes = Vec::new();
    if !copy {
        let mut rest = obj.patch.clone();
        rest.delete_patches(&sel.patches);
        changes.push(replace_patch_change(node, obj.with_patch(rest)));
    }
    changes.push(Change::AddNode(new_node));
    commit(state, "Detach", Change::Group(changes))?;
    state.sub_selection.clear();
    Ok(json!({ "detached": name }))
}

/// Attach (Editable Patch): `other` joins the selected patch object `target`
/// as patches (a non-patch object is converted), in place, or with Reorient
/// in the target's own frame as it was in its own.
pub fn attach(state: &mut AppState, target: NodeId, other: NodeId) -> Result<Value, String> {
    let onode = state.scene.node(other).ok_or("missing node")?;
    let incoming = match onode.edit_patch() {
        Some(o) => o.patch.clone(),
        None => onode.object.patch_mesh().unwrap_or_else(|| PatchMesh::from_mesh(&onode.object.display_output())),
    };
    if incoming.patches.is_empty() {
        return Err("Attach: that object has no surface to attach".into());
    }
    let m = if state.mesh_patch.patch_attach_reorient { glam::Mat4::IDENTITY } else { state.scene.object_matrix(target).inverse() * state.scene.object_matrix(other) };
    let tnode = state.scene.node(target).ok_or("missing node")?;
    let obj = tnode.edit_patch().ok_or("Attach: select an Editable Patch")?.clone();
    let mut pm = obj.patch.clone();
    pm.append(&incoming, m);
    let changes = vec![replace_patch_change(tnode, obj.with_patch(pm)), Change::RemoveNode(other)];
    commit(state, "Attach", Change::Group(changes))?;
    state.selection.remove(&other);
    Ok(json!({ "attached": other.0 }))
}

/// Create Shape (Edge level): one Bezier spline per selected edge (every
/// edge with none selected) of the first selected patch object, in world
/// space as a new Editable Spline.
fn create_shape(state: &mut AppState, name: Option<String>) -> Result<Value, String> {
    if patch_level(state) != 3 {
        return Err("Create Shape: go to the Edge level".into());
    }
    let id = state.selection.iter().copied().find(|id| state.scene.node(*id).is_some_and(|n| n.edit_patch().is_some())).ok_or("Create Shape: select an Editable Patch")?;
    let node = state.scene.node(id).ok_or("missing node")?;
    let pm = node.edit_patch().ok_or("not a patch")?.patch.clone();
    let sel_ids: BTreeSet<SubObjectId> = state.sub_selection.iter().filter(|(n, _)| *n == id).map(|(_, s)| s).collect();
    let mut edges = resolve(node, &pm, &sel_ids).edges;
    if edges.is_empty() {
        edges = (0..pm.edges.len()).collect();
    }
    let world = state.scene.object_matrix(id);
    let w = |p: glam::Vec3| world.transform_point3(p);
    let splines: Vec<loom_shape::Spline> = edges
        .iter()
        .map(|e| {
            let [p0, h0, h1, p1] = pm.edge_curve(pm.edges[*e].v[0], pm.edges[*e].v[1]);
            let a = loom_shape::Knot::bezier(w(p0), glam::Vec3::ZERO, w(h0) - w(p0));
            let b = loom_shape::Knot::bezier(w(p1), w(h1) - w(p1), glam::Vec3::ZERO);
            let mut s = loom_shape::Spline::new(vec![a, b], false);
            for k in &mut s.knots {
                k.kind = loom_shape::KnotKind::BezierCorner;
            }
            s
        })
        .collect();
    let count = splines.len();
    let name = name.filter(|n| !n.trim().is_empty()).unwrap_or_else(|| state.scene.next_name("Shape"));
    let shape = loom_shape::Shape::from_splines(splines);
    let new_node = Node::new(&name, ObjectKind::EditableSpline(loom_scene::ShapeObject::from_shape(shape)));
    commit(state, "Create Shape", Change::AddNode(new_node))?;
    Ok(json!({ "name": name, "splines": count }))
}

/// Delete at a patch level: the patches of the selected vertices, edges or patches.
pub fn delete_selection(state: &mut AppState) -> Result<Value, String> {
    let r = edit(state, "Delete", |pm, sel| {
        let del = pm.patches_of_selection(&sel.verts, &sel.edges, &sel.patches);
        // Lone vertices (Create at the Vertex level) go too.
        let lone = sel.verts.iter().any(|v| pm.loose.contains(v));
        if del.is_empty() && !lone {
            return Err("select sub-objects to delete".into());
        }
        pm.loose.retain(|v| !sel.verts.contains(v));
        pm.delete_patches(&del.into_iter().collect::<Vec<_>>());
        Ok(())
    });
    state.sub_selection.clear();
    r
}

/// Selecting on a patch: Vertex level takes vertices, Handle level handles,
/// Edge edges, Patch patches, Element the patches joined to the clicked one.
pub fn select_sub(state: &mut AppState, node: NodeId, ids: &[u32], op: SelectOp) -> Result<Value, String> {
    let n = state.scene.node(node).ok_or("missing node")?;
    let pm = n.edit_patch().ok_or("not a patch")?.patch.clone();
    let cage = n.cage_mesh().into_owned();
    let nv = pm.verts.len() as u32;
    let handles = state.mesh_patch.handle_level;
    // Filter (Editable / Edit Patch): at the Vertex level vectors can be
    // picked too, and vertices can be left out.
    let filter = !n.patch_select_active();
    let (verts_on, vecs_on) = if filter { (state.mesh_patch.filter_vertices, state.mesh_patch.filter_vectors) } else { (true, false) };
    if op == SelectOp::Replace {
        state.sub_selection.clear();
    }
    for raw in ids {
        let picked: Vec<SubObjectId> = match state.selection_mode {
            SelectionMode::Vertex if handles => (*raw >= nv && (*raw as usize) < cage.vertex_count()).then_some(SubObjectId::Vertex(VertexId(*raw))).into_iter().collect(),
            SelectionMode::Vertex => ((*raw < nv && verts_on) || (*raw >= nv && (*raw as usize) < cage.vertex_count() && vecs_on)).then_some(SubObjectId::Vertex(VertexId(*raw))).into_iter().collect(),
            SelectionMode::Edge | SelectionMode::Border => cage.canonical_edge_id(HalfEdgeId(*raw)).map(SubObjectId::Edge).into_iter().collect(),
            SelectionMode::Face => ((*raw as usize) < pm.patches.len()).then_some(SubObjectId::Face(FaceId(*raw))).into_iter().collect(),
            SelectionMode::Element if (*raw as usize) < pm.patches.len() => pm.element_of(*raw as usize).into_iter().map(|p| SubObjectId::Face(FaceId(p as u32))).collect(),
            _ => Vec::new(),
        };
        for id in picked {
            if op == SelectOp::Subtract {
                state.sub_selection.remove(node, id);
            } else {
                state.sub_selection.insert(node, id);
            }
        }
    }
    Ok(selection_json(state))
}

/// The patch lattice flowing into stack entry `at` of `id` (its View Steps
/// kept), for Patch Select to pick on; empty when no patch flows in.
pub fn input_lattice(state: &AppState, id: NodeId, at: usize) -> PatchObject {
    let (patch, steps) = match at.checked_sub(1) {
        Some(prev) => {
            let e = state.scene.evaluated(id, Some(prev));
            (e.value.patch.clone(), e.value.patch_steps)
        }
        None => state.scene.node(id).map(|n| (n.object.patch_mesh(), n.object.patch_steps())).unwrap_or_default(),
    };
    let mut obj = PatchObject::from_patch(patch.unwrap_or_default());
    if let Some((s, interior, normals)) = steps {
        obj.steps.set(s);
        obj.show_interior = interior;
        obj.true_normals = normals;
    }
    obj
}

/// A sub-object selection as lattice indices at a patch level (1 Vertex,
/// 2 Handle, 3 Edge, 4 Patch, 5 Element), from the picked cage ids.
fn lattice_ids(pm: &PatchMesh, level: u32, raw: &[u32]) -> Vec<u32> {
    let nv = pm.verts.len() as u32;
    match level {
        1 => raw.iter().copied().filter(|v| *v < nv).collect(),
        2 => raw.iter().filter(|v| **v >= nv).map(|v| v - nv).filter(|h| (*h as usize) < pm.vecs.len()).collect(),
        3 => {
            let cage = pm.cage();
            let mut out: Vec<u32> = raw.iter().filter_map(|e| cage.edge_vertices(HalfEdgeId(*e))).filter_map(|(a, b)| pm.edge_index(a.0, b.0)).map(|(i, _)| i as u32).collect();
            out.sort_unstable();
            out.dedup();
            out
        }
        4 | 5 => raw.iter().copied().filter(|p| (*p as usize) < pm.patches.len()).collect(),
        _ => Vec::new(),
    }
}

/// The selected sub-objects of patch node `id` as lattice indices at the
/// current patch level (the selection information line numbers them).
pub fn selected_lattice_ids(state: &AppState, id: NodeId) -> Vec<u32> {
    let Some(obj) = state.scene.node(id).and_then(|n| n.edit_patch()) else { return Vec::new() };
    let ids: Vec<SubObjectId> = state.sub_selection.iter().filter(|(n, _)| *n == id).map(|(_, s)| s).collect();
    let raw = crate::poly::raw_ids(state.selection_mode, &ids);
    lattice_ids(&obj.patch, patch_level(state), &raw)
}

/// The picked cage ids of a lattice selection (the reverse of `lattice_ids`).
fn cage_ids(pm: &PatchMesh, level: u32, ids: &[u32]) -> Vec<SubObjectId> {
    let nv = pm.verts.len() as u32;
    match level {
        1 => ids.iter().map(|v| SubObjectId::Vertex(VertexId(*v))).collect(),
        2 => ids.iter().map(|h| SubObjectId::Vertex(VertexId(nv + h))).collect(),
        3 => {
            let cage = pm.cage();
            ids.iter()
                .filter_map(|e| pm.edges.get(*e as usize))
                .filter_map(|e| loom_mesh::topo_ops::edge_between(&cage, VertexId(e.v[0]), VertexId(e.v[1])))
                .filter_map(|h| cage.canonical_edge_id(h))
                .map(SubObjectId::Edge)
                .collect()
        }
        4 | 5 => ids.iter().map(|p| SubObjectId::Face(FaceId(*p))).collect(),
        _ => Vec::new(),
    }
}

/// Entering a Patch Select level: the lattice flowing in is taken again
/// and the selection stored at that level is picked again.
pub fn enter_patch_select_level(state: &mut AppState, id: NodeId, index: usize, level: u32) {
    let input = input_lattice(state, id, index);
    let stored = match state.scene.node_mut(id).map(|n| &mut n.modifiers[index].modifier) {
        Some(loom_scene::Modifier::PatchSelect { selection, input: snap, .. }) => {
            *snap = input.clone();
            (selection.level == level && selection.vertices == input.patch.verts.len() && selection.faces == input.patch.patches.len()).then(|| selection.ids.clone())
        }
        _ => return,
    };
    for sub in cage_ids(&input.patch, level, &stored.unwrap_or_default()) {
        state.sub_selection.insert(id, sub);
    }
}

/// The patch level the selection mode is at (handles at the Vertex mode).
fn patch_level(state: &AppState) -> u32 {
    match state.selection_mode {
        SelectionMode::Object => 0,
        SelectionMode::Vertex if state.mesh_patch.handle_level => 2,
        SelectionMode::Vertex => 1,
        SelectionMode::Edge | SelectionMode::Border => 3,
        SelectionMode::Face => 4,
        SelectionMode::Element => 5,
    }
}

/// After every command, for a node whose patch levels are live (Editable
/// Patch, an active Edit Patch or Patch Select): the selection at a level is
/// passed up the stack (Editable / Edit Patch) or stored (Patch Select).
/// Returns false for any other node.
pub fn sync_patch_selection(state: &mut AppState, id: NodeId, raw: &[u32]) -> bool {
    let Some(node) = state.scene.node(id) else { return false };
    if node.active_entry.is_some() && node.editing_patch_entry().is_none() {
        return false;
    }
    let Some(obj) = node.edit_patch() else { return false };
    let level = patch_level(state);
    let ids = lattice_ids(&obj.patch, level, raw);
    match node.editing_patch_entry() {
        Some(a) => {
            if let loom_scene::Modifier::PatchSelect { selection, input, .. } = &node.modifiers[a].modifier {
                // Leaving to the top level keeps what Patch Select stored.
                let sub = node.modifiers[a].sub_level;
                if sub == 0 || level == 0 {
                    return true;
                }
                let wanted = loom_scene::StoredSelection { level: sub, ids: ids.clone(), vertices: input.patch.verts.len(), faces: input.patch.patches.len() };
                if *selection != wanted {
                    if let Some(loom_scene::Modifier::PatchSelect { selection, last, .. }) = state.scene.node_mut(id).map(|n| &mut n.modifiers[a].modifier) {
                        *selection = wanted;
                        last.insert(sub, ids);
                    }
                    state.mesh_dirty = true;
                }
                return true;
            }
            let wanted = (level > 0).then_some((level, ids));
            if obj.passes_up != wanted {
                if let Some(p) = state.scene.node_mut(id).and_then(|n| n.modifiers[a].modifier.edit_patch_mut()) {
                    p.passes_up = wanted;
                }
                state.mesh_dirty = true;
            }
        }
        None => {
            // Only worth passing when something above uses it.
            let wanted = (level > 0 && !node.modifiers.is_empty()).then_some((level, ids));
            if obj.passes_up != wanted {
                if let Some(p) = state.scene.node_mut(id).and_then(|n| n.object.patch_mut()) {
                    p.passes_up = wanted;
                }
                state.mesh_dirty = true;
            }
        }
    }
    true
}

/// Adds lattice sub-objects (level, ids) to the sub-object selection of each
/// selected node with patch levels.
fn add_to_selection(state: &mut AppState, f: impl Fn(&PatchMesh, NodeId) -> (u32, Vec<u32>)) -> Result<Value, String> {
    let ids: Vec<NodeId> = state.selection.iter().copied().collect();
    for id in ids {
        let Some(pm) = state.scene.node(id).and_then(|n| n.edit_patch()).map(|o| o.patch.clone()) else { continue };
        let (level, got) = f(&pm, id);
        for sub in cage_ids(&pm, level, &got) {
            state.sub_selection.insert(id, sub);
        }
    }
    Ok(selection_json(state))
}

/// Get from Other Levels: the sub-objects at level `to` that contain (or,
/// for vertices and edges, belong to) the selection `src` at level `from`.
fn contained(pm: &PatchMesh, from: u32, src: &[u32], to: u32) -> Vec<u32> {
    let verts: BTreeSet<u32> = match from {
        1 => src.iter().copied().collect(),
        3 => src.iter().filter_map(|e| pm.edges.get(*e as usize)).flat_map(|e| e.v).collect(),
        _ => src.iter().filter_map(|p| pm.patches.get(*p as usize)).flat_map(|p| p.v.clone()).collect(),
    };
    let src_edges: BTreeSet<usize> = match from {
        3 => src.iter().map(|e| *e as usize).collect(),
        4 => src.iter().filter_map(|p| pm.patches.get(*p as usize)).flat_map(|p| (0..p.v.len()).filter_map(|k| pm.edge_index(p.v[k], p.v[(k + 1) % p.v.len()]).map(|x| x.0)).collect::<Vec<_>>()).collect(),
        _ => BTreeSet::new(),
    };
    match to {
        1 => verts.into_iter().collect(),
        3 if from == 1 => pm.edges.iter().enumerate().filter(|(_, e)| e.v.iter().any(|v| verts.contains(v))).map(|(i, _)| i as u32).collect(),
        3 => src_edges.into_iter().map(|e| e as u32).collect(),
        4 | 5 => {
            let mut out: BTreeSet<u32> = BTreeSet::new();
            for (i, p) in pm.patches.iter().enumerate() {
                let n = p.v.len();
                let hit = match from {
                    1 => p.v.iter().any(|v| verts.contains(v)),
                    3 => (0..n).any(|k| pm.edge_index(p.v[k], p.v[(k + 1) % n]).is_some_and(|x| src_edges.contains(&x.0))),
                    _ => src.contains(&(i as u32)),
                };
                if hit {
                    if to == 5 {
                        out.extend(pm.element_of(i).into_iter().map(|q| q as u32));
                    } else {
                        out.insert(i as u32);
                    }
                }
            }
            out.into_iter().collect()
        }
        _ => Vec::new(),
    }
}
