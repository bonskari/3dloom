//! Editable Patch / Edit Patch commands. Sub-objects are picked on the
//! patch lattice (`Node::cage_mesh`): vertex ids below the vertex count are
//! the patch vertices, the ones above are the handles; faces are patches.

use crate::command::{Command, SelectOp};
use crate::execute::{commit, selection_json};
use crate::state::{AppState, SelectionMode, SubObjectId};
use loom_mesh::patch::PatchMesh;
use loom_mesh::{FaceId, HalfEdgeId, VertexId};
use loom_scene::{Change, Node, NodeId, ObjectKind, PatchObject};
use serde_json::{json, Value};
use std::collections::BTreeSet;

pub fn handles(c: &Command) -> bool {
    use Command as C;
    matches!(c, C::PatchAddTri | C::PatchAddQuad | C::PatchWeld | C::PatchDelete | C::PatchExtrude { .. } | C::PatchRelax | C::PatchFlipNormals | C::PatchBreak | C::PatchDetach { .. } | C::PatchHide | C::PatchUnhideAll | C::PatchSelectOpenEdges | C::PatchGetSelection { .. } | C::PatchSelectById { .. })
}

pub fn execute(state: &mut AppState, cmd: Command) -> Result<Value, String> {
    use Command as C;
    let edits = !matches!(cmd, C::PatchSelectOpenEdges | C::PatchGetSelection { .. } | C::PatchSelectById { .. });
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
            edit(state, "Extrude", |pm, sel| {
                if sel.patches.is_empty() {
                    return Err("select patches first".into());
                }
                pm.extrude(&sel.patches, amount, outline)
            })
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
        other => Err(format!("not an Editable Patch command: {}", other.name())),
    }
}

/// The selection resolved on the lattice.
#[derive(Default)]
struct PatchSel {
    verts: Vec<u32>,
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
            SubObjectId::Vertex(_) => {}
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
        changes.push(replace_patch_change(node, obj.with_patch(pm)));
    }
    commit(state, label, Change::Group(changes))?;
    Ok(selection_json(state))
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
    new_node.transform = node.transform.clone();
    new_node.object_offset = node.object_offset.clone();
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

/// Delete at a patch level: the patches of the selected vertices, edges or patches.
pub fn delete_selection(state: &mut AppState) -> Result<Value, String> {
    let r = edit(state, "Delete", |pm, sel| {
        let del = pm.patches_of_selection(&sel.verts, &sel.edges, &sel.patches);
        if del.is_empty() {
            return Err("select sub-objects to delete".into());
        }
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
    if let Some((s, interior)) = steps {
        obj.steps.set(s);
        obj.show_interior = interior;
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
