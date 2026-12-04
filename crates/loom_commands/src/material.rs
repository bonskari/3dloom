//! Material Editor commands: sample slots, material types (Standard,
//! Multi/Sub-Object, Blend), maps, navigation through a material's levels,
//! assignment to objects and faces. Every edit is one undo step
//! (`Change::SetMaterials`); moving between levels is not an edit.

use crate::command::Command as C;
use crate::execute::{commit, edit_meshes, selected_faces};
use crate::AppState;
use loom_scene::material_types;
use loom_scene::material::{
    default_amount, map_at, map_at_mut, map_slot_at_mut, next_material_id, resolve_level, Blend, Level, Map, MapType, MaterialEditorSlots, MaterialKind, MaterialLibrary, NavStep, SampleType, StandardMaterial,
    SubMaterial, SLOT_COUNT,
};
use loom_scene::{Change, MaterialId, NodeId, ObjectKind, Param};
use serde_json::{json, Value};

pub fn handles(c: &C) -> bool {
    matches!(
        c,
        C::MaterialEditorToggle
            | C::MaterialEditorSlot { .. }
            | C::SetMaterialColor { .. }
            | C::KeyMaterialParameter { .. }
            | C::SetMaterialParameter { .. }
            | C::SetShader { .. }
            | C::SetMaterialMap { .. }
            | C::RenameMaterial { .. }
            | C::AssignMaterialToSelection
            | C::GetMaterialFromObject { .. }
            | C::ResetMaterial { .. }
            | C::SetMaterialType { .. }
            | C::MultiSubSetNumber { .. }
            | C::MultiSubAdd
            | C::MultiSubDelete { .. }
            | C::MultiSubSetEntry { .. }
            | C::MaterialEditorGoToSub { .. }
            | C::MaterialEditorGoToMap { .. }
            | C::NewMap { .. }
            | C::SetMapType { .. }
            | C::MaterialEditorGoToParent
            | C::MaterialEditorGoForwardToSibling
            | C::MaterialEditorNavigate { .. }
            | C::SetMapParameter { .. }
            | C::SetMapColor { .. }
            | C::SwapMapColors
            | C::SetMapBitmap { .. }
            | C::RenameCompositeLayer { .. }
            | C::ReloadBitmaps
            | C::SetMaterialMapEnabled { .. }
            | C::SetBitmapGamma { .. }
            | C::SetMaterialMapAmount { .. }
            | C::CopyMap { .. }
            | C::CopyMaterialToSlot { .. }
            | C::AssignMaterialToNode { .. }
            | C::AssignMaterialToFaces { .. }
            | C::GetMaterial { .. }
            | C::DropBitmap { .. }
            | C::SetMaterialEditorOption { .. }
            | C::SetMaterialEditorBackgroundFile { .. }
            | C::SetSampleType { .. }
            | C::SetMaterialEditorLightColor { .. }
            | C::PickMaterialFromObject
            | C::MaterialMapNavigator
            | C::MakeMaterialCopy
            | C::MaterialMakeUnique
            | C::PutMaterialToScene
            | C::SelectByMaterial
            | C::ResetMaterialEditorSlots
            | C::CondenseMaterialEditorSlots
            | C::RestoreMaterialEditorSlots
            | C::MultiSubSort { .. }
            | C::CleanMultiMaterial { .. }
            | C::BitmapPathEditor
            | C::BitmapPathSet { .. }
            | C::MakeMaterialPreview { .. }
            | C::MissingMapCoordinates { .. }
            | C::MaterialExplorer
            | C::AssignMaterialById { .. }
            | C::TypeButtonCopy { .. }
            | C::TypeButtonPaste { .. }
            | C::TypeButtonClear
            | C::CopyMaterialColor { .. }
            | C::RenderMap { .. }
    )
}

fn slot_index(state: &AppState, slot: Option<u32>) -> Result<usize, String> {
    let i = slot.map(|s| s as usize).unwrap_or(state.scene.material_editor.active);
    if i >= SLOT_COUNT {
        return Err(format!("no sample slot {i} (0-{})", SLOT_COUNT - 1));
    }
    Ok(i)
}

fn snapshot(state: &AppState) -> Box<(MaterialLibrary, MaterialEditorSlots)> {
    Box::new((state.scene.materials.clone(), state.scene.material_editor.clone()))
}

/// The slot's material put in the library (a default slot gets an id now).
fn ensure_in_library(lib: &mut MaterialLibrary, slots: &mut MaterialEditorSlots, slot: usize, material: StandardMaterial) -> MaterialId {
    match slots.slots[slot] {
        Some(id) => {
            lib.insert(id, material);
            id
        }
        None => {
            let id = next_material_id(lib);
            lib.insert(id, material);
            slots.slots[slot] = Some(id);
            id
        }
    }
}

/// The slot's top material id, put in the library first if the slot is untouched.
fn top_id(lib: &mut MaterialLibrary, slots: &mut MaterialEditorSlots, slot: usize) -> MaterialId {
    match slots.slots[slot].filter(|id| lib.contains_key(id)) {
        Some(id) => id,
        None => {
            slots.slots[slot] = None;
            ensure_in_library(lib, slots, slot, StandardMaterial::slot_default(slot))
        }
    }
}

/// A new Standard material in the library, named as the reference names them ("Material #12").
fn new_material(lib: &mut MaterialLibrary) -> MaterialId {
    let id = next_material_id(lib);
    lib.insert(id, StandardMaterial::new(format!("Material #{}", id.0)));
    id
}

/// The level the editor shows: (material, map steps below it). Steps that no
/// longer exist (after an undo) are dropped.
fn current(lib: &mut MaterialLibrary, slots: &mut MaterialEditorSlots) -> (MaterialId, Vec<String>) {
    let active = slots.active;
    let top = top_id(lib, slots, active);
    let (level, n) = resolve_level(lib, top, &slots.path);
    slots.path.truncate(n);
    match level {
        Level::Material(id) => (id, Vec::new()),
        Level::Map { owner, maps } => (owner, maps),
    }
}

/// Runs `f` on a copy of the library and slots at the current level and
/// commits the result as one undo step (nothing when nothing changed).
fn edit_level(state: &mut AppState, label: &str, f: impl FnOnce(&mut MaterialLibrary, &mut MaterialEditorSlots, MaterialId, &[String]) -> Result<Value, String>) -> Result<Value, String> {
    let before = snapshot(state);
    let mut after = before.clone();
    let (lib, slots) = (&mut after.0, &mut after.1);
    let (id, maps) = current(lib, slots);
    let v = f(lib, slots, id, &maps)?;
    if after != before {
        commit(state, label, Change::SetMaterials { before, after })?;
    }
    Ok(v)
}

/// Edits a material: slot omitted (or the active slot) = the editor's
/// current material level, another slot = that slot's top material.
fn edit(state: &mut AppState, slot: Option<u32>, label: &str, f: impl FnOnce(&mut StandardMaterial) -> Result<(), String>) -> Result<Value, String> {
    let i = slot_index(state, slot)?;
    if i == state.scene.material_editor.active {
        return edit_level(state, label, |lib, _, id, _| {
            f(lib.get_mut(&id).ok_or("missing material")?)?;
            Ok(json!({ "slot": i, "material": id.0 }))
        });
    }
    let mut m = state.scene.slot_material(i);
    f(&mut m)?;
    let before = snapshot(state);
    let mut after = before.clone();
    let id = ensure_in_library(&mut after.0, &mut after.1, i, m);
    commit(state, label, Change::SetMaterials { before, after })?;
    Ok(json!({ "slot": i, "material": id.0 }))
}

/// Edits the map at the current level.
fn edit_map(state: &mut AppState, label: &str, f: impl FnOnce(&mut Map) -> Result<(), String>) -> Result<Value, String> {
    edit_level(state, label, |lib, _, id, maps| {
        if maps.is_empty() {
            return Err("the Material Editor is not at a map level".into());
        }
        let m = lib.get_mut(&id).ok_or("missing material")?;
        f(map_at_mut(m, maps).ok_or("no map at this level")?)?;
        Ok(json!({ "material": id.0, "map": maps }))
    })
}

/// "Map #N": one more than the maps the library holds.
fn next_map_name(lib: &MaterialLibrary) -> String {
    fn count(m: &Map) -> usize {
        1 + m.components().map(count).sum::<usize>()
    }
    let n: usize = lib.values().map(|m| m.map_slots().iter().filter_map(|s| m.map(s)).map(count).sum::<usize>()).sum();
    format!("Map #{}", n + 1)
}

/// A level's children in sibling order: sub-materials, then the maps present.
fn children(lib: &MaterialLibrary, id: MaterialId, maps: &[String]) -> Vec<NavStep> {
    let Some(m) = lib.get(&id) else { return Vec::new() };
    if maps.is_empty() {
        let mut out: Vec<NavStep> = m.children().iter().enumerate().filter(|(_, c)| c.is_some()).map(|(i, _)| NavStep::Sub(i as u32)).collect();
        out.extend(m.map_slots().into_iter().filter(|s| m.map(s).is_some()).map(|s| NavStep::Map(s.to_owned())));
        return out;
    }
    let Some(map) = map_at(m, maps) else { return Vec::new() };
    map.slot_names().into_iter().enumerate().filter(|(i, _)| map.sub_map(*i).is_some()).map(|(_, s)| NavStep::Map(s)).collect()
}

/// Changes the material at the current level to `kind`.
fn set_type(lib: &mut MaterialLibrary, id: MaterialId, kind: &str, keep_old: bool) -> Result<(), String> {
    let old = lib.get(&id).ok_or("missing material")?.clone();
    if old.kind.label() == kind {
        return Ok(());
    }
    let mut first = None;
    // Only a compound type has a sub-material to keep the old material in.
    if keep_old && !matches!(kind, "Standard" | "Raytrace" | "Architectural" | "Matte/Shadow" | "Ink 'n Paint") {
        let sub = next_material_id(lib);
        lib.insert(sub, old.clone());
        first = Some(sub);
    }
    let mut new = StandardMaterial::new(old.name.clone());
    new.kind = match kind {
        "Standard" => MaterialKind::Standard,
        "Multi/Sub-Object" => {
            // Set Number defaults to 10.
            let mut list = Vec::new();
            for n in 1..=10u16 {
                let material = match (n, first) {
                    (1, Some(f)) => f,
                    _ => new_material(lib),
                };
                list.push(SubMaterial { id: n, name: String::new(), material: Some(material), enabled: true });
            }
            MaterialKind::MultiSub(list)
        }
        "Blend" => {
            let a = first.unwrap_or_else(|| new_material(lib));
            let b = new_material(lib);
            MaterialKind::Blend(Box::new(Blend { materials: [Some(a), Some(b)], enabled: [true; 2], mask: None, mix_amount: Param::new(0.0), interactive: 0, use_curve: false, upper: 0.75, lower: 0.25 }))
        }
        "Shell" => {
            // Original Material (the old one when kept), Baked Material; viewports show the baked one.
            let a = first.unwrap_or_else(|| new_material(lib));
            let b = new_material(lib);
            MaterialKind::Shell(Box::new(loom_scene::material::Shell { materials: [Some(a), Some(b)], viewport: 1, render: 1 }))
        }
        "Raytrace" => {
            // Phong, Specular Level 50, Glossiness 40, as a new Raytrace material has them.
            new.shading.shader = loom_scene::material::Shader::Phong;
            new.specular_level.set(50.0);
            new.glossiness.set(40.0);
            MaterialKind::Raytrace(Box::default())
        }
        "Architectural" => {
            new.diffuse.set(glam::Vec3::splat(178.0 / 255.0));
            new.ambient.set(glam::Vec3::splat(178.0 / 255.0));
            MaterialKind::Architectural(Box::default())
        }
        "Matte/Shadow" => MaterialKind::MatteShadow(Box::default()),
        "Ink 'n Paint" => MaterialKind::InkPaint(Box::default()),
        "Double Sided" => {
            let a = first.unwrap_or_else(|| new_material(lib));
            let b = new_material(lib);
            MaterialKind::DoubleSided(Box::new(material_types::DoubleSided { materials: [Some(a), Some(b)], enabled: [true; 2], translucency: 0.0 }))
        }
        "Top/Bottom" => {
            let a = first.unwrap_or_else(|| new_material(lib));
            let b = new_material(lib);
            MaterialKind::TopBottom(Box::new(material_types::TopBottom { materials: [Some(a), Some(b)], enabled: [true; 2], local: false, blend: 0.0, position: 50.0 }))
        }
        "Shellac" => {
            let a = first.unwrap_or_else(|| new_material(lib));
            let b = new_material(lib);
            MaterialKind::Shellac(Box::new(material_types::Shellac { materials: [Some(a), Some(b)], blend: 0.0 }))
        }
        "Composite" => {
            // The Base material and nine empty, enabled slots (A, 100).
            let base = first.unwrap_or_else(|| new_material(lib));
            let layers = (0..9).map(|_| material_types::CompositeLayer { material: None, enabled: true, mode: 0, amount: 100.0 }).collect();
            MaterialKind::Composite(Box::new(material_types::Composite { base: Some(base), layers }))
        }
        other => return Err(format!("no material type \"{other}\" ({})", MaterialKind::TYPES.join(", "))),
    };
    lib.insert(id, new);
    Ok(())
}

fn multi_list(lib: &mut MaterialLibrary, id: MaterialId) -> Result<&mut Vec<SubMaterial>, String> {
    match &mut lib.get_mut(&id).ok_or("missing material")?.kind {
        MaterialKind::MultiSub(list) => Ok(list),
        _ => Err("the material at this level is not a Multi/Sub-Object material".into()),
    }
}

fn add_sub(lib: &mut MaterialLibrary, id: MaterialId) -> Result<u16, String> {
    let material = new_material(lib);
    let list = multi_list(lib, id)?;
    let next = list.iter().map(|s| s.id).max().unwrap_or(0) + 1;
    list.push(SubMaterial { id: next, name: String::new(), material: Some(material), enabled: true });
    Ok(next)
}

/// Gives `m`'s sub-materials (and theirs) copies of their own in `lib`.
/// Make Preview waiting for the UI to draw and save the samples.
#[derive(Debug, Clone, PartialEq)]
pub struct MaterialPreview {
    pub slot: usize,
    pub frames: Vec<i32>,
    pub size: u32,
    pub files: Vec<String>,
}

/// The Type button's clipboard: a material with the sub-materials under it
/// (as they were when copied), or a map.
#[derive(Debug, Clone, PartialEq)]
pub enum MaterialClip {
    Material { source: MaterialId, lib: MaterialLibrary },
    Map(Box<Map>),
}

/// Material `id` and every material under it.
fn tree_of(lib: &MaterialLibrary, id: MaterialId) -> MaterialLibrary {
    let mut out = MaterialLibrary::default();
    let mut stack = vec![id];
    while let Some(m) = stack.pop() {
        if let Some(x) = lib.get(&m) {
            if out.insert(m, x.clone()).is_none() {
                stack.extend(x.children().into_iter().flatten());
            }
        }
    }
    out
}

/// Copies material `id` of `from` with everything under it into `lib` under new ids.
fn copy_tree(from: &MaterialLibrary, id: MaterialId, lib: &mut MaterialLibrary) -> Option<MaterialId> {
    let mut m = from.get(&id)?.clone();
    for c in m.children_mut() {
        *c = c.and_then(|c| copy_tree(from, c, lib));
    }
    let new = next_material_id(lib);
    lib.insert(new, m);
    Some(new)
}

/// Points the current level (a slot's top material, or a sub-material
/// button) at material `id` (None clears a sub-material).
fn set_level_material(lib: &mut MaterialLibrary, slots: &mut MaterialEditorSlots, id: Option<MaterialId>) -> Result<(), String> {
    let path = slots.path.clone();
    match path.split_last() {
        None => {
            slots.slots[slots.active] = Some(id.ok_or("a slot's top material cannot be cleared")?);
            Ok(())
        }
        Some((NavStep::Sub(i), parent)) => {
            let top = slots.slots[slots.active].ok_or("missing material")?;
            let Level::Material(pid) = resolve_level(lib, top, parent).0 else { return Err("no parent material".into()) };
            let p = lib.get_mut(&pid).ok_or("missing material")?;
            let mut kids = p.children_mut();
            let slot = kids.get_mut(*i as usize).ok_or("no such sub-material button")?;
            **slot = id;
            Ok(())
        }
        Some(_) => Err("not at a material level".into()),
    }
}

/// The map slot at the current map level (`owner`, `maps`).
fn level_map_slot<'a>(lib: &'a mut MaterialLibrary, owner: MaterialId, maps: &[String]) -> Result<MapSlotMut<'a>, String> {
    let m = lib.get_mut(&owner).ok_or("missing material")?;
    let (last, parent) = maps.split_last().ok_or("not at a map level")?;
    if parent.is_empty() {
        Ok(MapSlotMut::Top(m.map_slot_mut(last)?))
    } else {
        Ok(MapSlotMut::Sub(map_slot_at_mut(m, parent, last)?))
    }
}

enum MapSlotMut<'a> {
    Top(&'a mut Option<Map>),
    Sub(&'a mut Option<Box<Map>>),
}

impl MapSlotMut<'_> {
    fn set(self, map: Option<Map>) {
        match self {
            MapSlotMut::Top(s) => *s = map,
            MapSlotMut::Sub(s) => *s = map.map(Box::new),
        }
    }
}

pub(crate) fn deep_copy(lib: &mut MaterialLibrary, m: &mut StandardMaterial) {
    for c in m.children_mut() {
        if let Some(src) = c.and_then(|c| lib.get(&c).cloned()) {
            let mut sub = src;
            deep_copy(lib, &mut sub);
            let id = next_material_id(lib);
            lib.insert(id, sub);
            *c = Some(id);
        }
    }
}

/// How many places use material `id`: objects, sample slots and other materials' sub-material buttons.
fn references(state: &AppState, lib: &MaterialLibrary, id: MaterialId) -> usize {
    let nodes = state.scene.nodes().filter(|n| n.material == Some(id)).count();
    let slots = state.scene.material_editor.slots.iter().filter(|s| **s == Some(id)).count();
    let parents: usize = lib.values().map(|m| m.children().iter().filter(|c| **c == Some(id)).count()).sum();
    nodes + slots + parents
}

/// The objects using material `id` itself or through a compound material.
pub fn users_of(state: &AppState, id: MaterialId) -> Vec<NodeId> {
    let lib = &state.scene.materials;
    let uses = |top: MaterialId| {
        let mut stack = vec![top];
        let mut seen = std::collections::BTreeSet::new();
        while let Some(m) = stack.pop() {
            if m == id {
                return true;
            }
            if seen.insert(m) {
                stack.extend(lib.get(&m).map(|x| x.children()).unwrap_or_default().into_iter().flatten());
            }
        }
        false
    };
    state.scene.nodes().filter(|n| n.material.is_some_and(uses)).map(|n| n.id).collect()
}

/// Missing Map Coordinates: (object, its name, channel) for each renderable
/// object whose material tree has an enabled 2D map on a channel other than
/// 1 that the object's mesh has no coordinates for.
pub fn missing_map_coords(state: &AppState) -> Vec<(NodeId, String, u32)> {
    fn channels(m: &Map, out: &mut std::collections::BTreeSet<u32>) {
        if m.kind.has_2d_coords() && m.coords.map_channel != 1 && m.kind != MapType::VertexColor {
            out.insert(m.coords.map_channel);
        }
        for c in m.components() {
            channels(c, out);
        }
    }
    let lib = &state.scene.materials;
    let mut out = Vec::new();
    for n in state.scene.nodes().filter(|n| state.scene.renders(n)) {
        let Some(top) = n.material else { continue };
        let mut used = std::collections::BTreeSet::new();
        let mut stack = vec![top];
        let mut seen = std::collections::BTreeSet::new();
        while let Some(id) = stack.pop() {
            let Some(m) = lib.get(&id).filter(|_| seen.insert(id)) else { continue };
            for slot in m.map_slots() {
                if let Some(map) = m.map(slot).filter(|x| x.enabled) {
                    channels(map, &mut used);
                }
            }
            stack.extend(m.children().into_iter().flatten());
        }
        if used.is_empty() {
            continue;
        }
        let eval = state.scene.eval_mesh(n.id);
        let mesh = &eval.value.mesh;
        for ch in used {
            if mesh.map(ch).is_none() {
                out.push((n.id, n.name.clone(), ch));
            }
        }
    }
    out
}

/// Every map of material `m` (its channels and their component maps), mutably.
fn for_each_map_mut(m: &mut StandardMaterial, f: &mut dyn FnMut(&mut Map)) {
    fn walk(map: &mut Map, f: &mut dyn FnMut(&mut Map)) {
        f(map);
        for s in map.sub_maps.iter_mut().chain(map.extra_maps.iter_mut()).flatten() {
            walk(s, f);
        }
    }
    for slot in m.map_slots() {
        if let Ok(Some(map)) = m.map_slot_mut(slot).map(|s| s.as_mut()) {
            walk(map, f);
        }
    }
}

/// A Select Bitmap Image File > Gamma choice: "own", "system" or
/// "override" with its value (0.1-5).
pub fn bitmap_gamma(gamma: &str, value: Option<f32>) -> Result<loom_scene::material::BitmapGamma, String> {
    Ok(match (gamma.to_ascii_lowercase().as_str(), value) {
        ("own", _) => loom_scene::material::BitmapGamma::Own,
        ("system", _) => loom_scene::material::BitmapGamma::System,
        ("override", Some(v)) if (0.1..=5.0).contains(&v) => loom_scene::material::BitmapGamma::Override(v),
        ("override", Some(v)) => return Err(format!("override gamma {v}: 0.1 to 5")),
        ("override", None) => return Err("override needs a value".into()),
        (other, _) => return Err(format!("gamma \"{other}\": own, system or override")),
    })
}

/// Reset (`condense` off) / Condense Material Editor Slots: every slot a
/// default material, or only the slots of materials objects use kept,
/// moved to the front; the slots before go to the Restore buffer.
fn clear_slots(state: &mut AppState, condense: bool) -> Result<Value, String> {
    let ed = &state.scene.material_editor;
    state.material_slots_buffer = Some((ed.slots.clone(), state.scene.materials.clone()));
    let mut slots: Vec<Option<MaterialId>> = Vec::new();
    if condense {
        // The materials objects use, in slot order, each once.
        for id in ed.slots.iter().flatten() {
            if !slots.contains(&Some(*id)) && !users_of(state, *id).is_empty() {
                slots.push(Some(*id));
            }
        }
    }
    slots.resize(ed.slots.len(), None);
    let ed = &mut state.scene.material_editor;
    ed.slots = slots;
    ed.active = 0;
    ed.path.clear();
    Ok(json!({ "slots": ed.slots.iter().flatten().count() }))
}

/// Every bitmap file the scene's materials use (with their sequences' files).
pub fn bitmap_files(state: &AppState) -> Vec<String> {
    fn walk(map: &Map, out: &mut Vec<String>) {
        if map.kind == MapType::Bitmap {
            for p in std::iter::once(&map.path).chain(map.time.files.iter()) {
                if !p.is_empty() && !out.contains(p) {
                    out.push(p.clone());
                }
            }
        }
        for c in map.components() {
            walk(c, out);
        }
    }
    let mut out = Vec::new();
    for m in state.scene.materials.values() {
        for slot in m.map_slots() {
            if let Some(map) = m.map(slot) {
                walk(map, &mut out);
            }
        }
    }
    out
}

/// Bitmap/Photometric Path Editor: each bitmap file the materials use,
/// whether it exists and how many maps use it.
pub fn bitmap_paths(state: &AppState) -> Vec<Value> {
    fn walk(map: &Map, out: &mut std::collections::BTreeMap<String, usize>) {
        if map.kind == MapType::Bitmap && !map.path.is_empty() {
            *out.entry(map.path.clone()).or_default() += 1;
        }
        for c in map.components() {
            walk(c, out);
        }
    }
    // Each file: how many maps use it and who (Resource Information): the
    // materials and the objects they are on, or the photometric lights.
    let mut paths: std::collections::BTreeMap<String, (usize, Vec<String>)> = std::collections::BTreeMap::new();
    for (id, m) in &state.scene.materials {
        let mut here = std::collections::BTreeMap::new();
        for slot in m.map_slots() {
            if let Some(map) = m.map(slot) {
                walk(map, &mut here);
            }
        }
        for (p, n) in here {
            let e = paths.entry(p).or_default();
            e.0 += n;
            e.1.push(format!("Material: {}", m.name));
            e.1.extend(state.scene.nodes().filter(|o| o.material == Some(*id)).map(|o| format!("Object: {}", o.name)));
        }
    }
    for n in state.scene.nodes() {
        if let Some(f) = n.object.light().and_then(|l| l.photometric.as_ref()).and_then(|ph| ph.web_file.clone()) {
            paths.entry(f).or_default().1.push(format!("Photometric light: {}", n.name));
        }
    }
    paths.into_iter().map(|(p, (n, users))| json!({ "path": p, "found": std::path::Path::new(&p).is_file(), "maps": n, "users": users })).collect()
}

/// Material Explorer's scene panel: every material objects use (top level),
/// by name, with its type and the objects using it.
pub fn scene_materials(state: &AppState) -> Vec<Value> {
    let mut used: std::collections::BTreeMap<MaterialId, Vec<u64>> = std::collections::BTreeMap::new();
    for n in state.scene.nodes() {
        if let Some(m) = n.material.filter(|m| state.scene.materials.contains_key(m)) {
            used.entry(m).or_default().push(n.id.0);
        }
    }
    let mut out: Vec<Value> = used
        .into_iter()
        .map(|(id, nodes)| {
            let m = &state.scene.materials[&id];
            json!({ "material": id.0, "name": m.name, "type": m.kind.label(), "nodes": nodes })
        })
        .collect();
    out.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    out
}

/// Clean MultiMaterial: each Multi/Sub-Object material in the library with
/// the IDs of its sub-materials that no face of an object using it has.
fn unused_sub_materials(state: &AppState) -> Vec<(MaterialId, Vec<u16>)> {
    let mut out = Vec::new();
    for (id, m) in state.scene.materials.iter() {
        let MaterialKind::MultiSub(list) = &m.kind else { continue };
        let mut used = std::collections::BTreeSet::new();
        for n in users_of(state, *id) {
            if let Some(node) = state.scene.node(n) {
                used.extend(node.cage_mesh().faces().iter().map(|f| f.material_id + 1));
            }
        }
        let unused: Vec<u16> = list.iter().map(|s| s.id).filter(|i| !used.contains(i)).collect();
        if !unused.is_empty() {
            out.push((*id, unused));
        }
    }
    out
}

/// `ids` and every instance of their objects (Propagate Materials to Instances).
fn with_instances(state: &AppState, ids: Vec<NodeId>) -> Vec<NodeId> {
    let roots: std::collections::BTreeSet<NodeId> = ids.iter().filter_map(|n| state.scene.node(*n)).map(|n| n.instance_of.unwrap_or(n.id)).collect();
    let mut out = ids;
    for n in state.scene.nodes() {
        if (roots.contains(&n.id) || n.instance_of.is_some_and(|r| roots.contains(&r))) && !out.contains(&n.id) {
            out.push(n.id);
        }
    }
    out
}

fn execute_select(state: &mut AppState, ids: Vec<u64>) -> Result<Value, String> {
    crate::execute::execute(state, C::SelectNodes { ids, op: crate::SelectOp::Replace })
}

/// How many nodes use material `id` directly.
fn users(state: &AppState, id: MaterialId) -> usize {
    state.scene.nodes().filter(|n| n.material == Some(id)).count()
}

/// Drag-and-drop of material `dropped` onto the selected polygons of `node`
/// (Drag and Drop Sub-Object Material Assignment): returns the node's new
/// material, the ID (1-based) the faces get and whether the other faces keep their IDs.
fn drop_on_faces(state: &AppState, lib: &mut MaterialLibrary, node: NodeId, faces: &[loom_mesh::FaceId], dropped: MaterialId) -> Result<(MaterialId, u16, bool), String> {
    let n = state.scene.node(node).ok_or("missing node")?;
    let mesh = n.cage_mesh();
    let selected: std::collections::BTreeSet<usize> = faces.iter().map(|f| f.0 as usize).collect();
    let ids_of = |pick: bool| -> std::collections::BTreeSet<u16> { mesh.faces().iter().enumerate().filter(|(i, _)| selected.contains(i) == pick).map(|(_, f)| f.material_id + 1).collect() };
    match n.material.and_then(|m| lib.get(&m).map(|mm| (m, mm.kind.clone()))) {
        None => {
            // No material: a new Multi/Sub with the dropped one at the faces' ID; existing IDs stay.
            let face_ids = ids_of(true);
            let id = if face_ids.len() == 1 { *face_ids.iter().next().expect("one") } else { 1 };
            let multi = next_material_id(lib);
            let mut m = StandardMaterial::new(format!("Material #{}", multi.0));
            m.kind = MaterialKind::MultiSub(vec![SubMaterial { id, name: String::new(), material: Some(dropped), enabled: true }]);
            lib.insert(multi, m);
            Ok((multi, id, true))
        }
        Some((old, MaterialKind::MultiSub(_))) => {
            // Shared by other objects: work on a copy.
            let multi = if users(state, old) > 1 {
                let copy = next_material_id(lib);
                let m = lib[&old].clone();
                lib.insert(copy, m);
                copy
            } else {
                old
            };
            let list = multi_list(lib, multi)?;
            if let Some(s) = list.iter().find(|s| s.material == Some(dropped)) {
                return Ok((multi, s.id, true));
            }
            let face_ids = ids_of(true);
            let others = ids_of(false);
            if face_ids.len() == 1 {
                let id = *face_ids.iter().next().expect("one");
                if !others.contains(&id) {
                    // The faces alone use this ID: the dropped material replaces its sub-material.
                    match list.iter_mut().find(|s| s.id == id) {
                        Some(s) => s.material = Some(dropped),
                        None => list.push(SubMaterial { id, name: String::new(), material: Some(dropped), enabled: true }),
                    }
                    return Ok((multi, id, false));
                }
            }
            let used: u16 = list.iter().map(|s| s.id).chain(face_ids).chain(others).max().unwrap_or(0);
            list.push(SubMaterial { id: used + 1, name: String::new(), material: Some(dropped), enabled: true });
            Ok((multi, used + 1, true))
        }
        Some((old, _)) => {
            // Another material: it becomes ID 1 (unselected faces), the dropped one ID 2.
            let multi = next_material_id(lib);
            let mut m = StandardMaterial::new(format!("Material #{}", multi.0));
            m.kind = MaterialKind::MultiSub(vec![
                SubMaterial { id: 1, name: String::new(), material: Some(old), enabled: true },
                SubMaterial { id: 2, name: String::new(), material: Some(dropped), enabled: true },
            ]);
            lib.insert(multi, m);
            Ok((multi, 2, false))
        }
    }
}

pub fn execute(state: &mut AppState, cmd: C) -> Result<Value, String> {
    match cmd {
        C::MaterialEditorToggle => {
            state.material_editor_open = !state.material_editor_open;
            Ok(json!({ "open": state.material_editor_open }))
        }
        C::MaterialMapNavigator => {
            state.material_navigator_open = !state.material_navigator_open;
            Ok(json!({ "open": state.material_navigator_open }))
        }
        C::MaterialEditorSlot { slot } => {
            let i = slot_index(state, Some(slot))?;
            if state.scene.material_editor.active != i {
                state.scene.material_editor.path.clear();
            }
            state.scene.material_editor.active = i;
            Ok(json!({ "slot": i }))
        }
        C::SetMaterialColor { slot, which, rgb } => edit(state, slot, "Material Color", |m| m.set_color(&which, rgb)),
        C::CopyMaterialColor { from, to, swap } => edit(state, None, if swap { "Swap Colors" } else { "Copy Color" }, |m| {
            let rgb = |c: glam::Vec3| [c.x, c.y, c.z].map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
            let (a, b) = (m.color(&from)?, m.color(&to)?);
            m.set_color(&to, rgb(a))?;
            if swap {
                m.set_color(&from, rgb(b))?;
            }
            Ok(())
        }),
        C::KeyMaterialParameter { slot, name } => edit(state, slot, "Set Key", |m| match loom_scene::tracks::key_params_named(m, &name)? {
            0 => Err(format!("no animatable material parameter {name:?}")),
            _ => Ok(()),
        }),
        C::SetMaterialParameter { slot, name, value } => edit(state, slot, "Material Parameter", |m| m.set_parameter(&name, value)),
        C::SetShader { shader } => {
            let sh = loom_scene::material::Shader::from_label(&shader).ok_or_else(|| format!("no shader \"{shader}\" ({})", loom_scene::material::Shader::ALL.map(|s| s.label()).join(", ")))?;
            edit(state, None, "Shader", |m| {
                use loom_scene::material::Shader;
                match m.kind {
                    MaterialKind::Standard => {}
                    // The Raytrace material's Shading list.
                    MaterialKind::Raytrace(_) if matches!(sh, Shader::Anisotropic | Shader::Blinn | Shader::Metal | Shader::OrenNayarBlinn | Shader::Phong) => {}
                    _ => return Err(format!("a {} material has no {} shader", m.kind.label(), sh.label())),
                }
                m.shading.shader = sh;
                Ok(())
            })
        }
        C::SetMaterialMap { slot, map, path, amount } => edit(state, slot, "Material Map", |m| {
            let range = if map == "Bump" { -999.0..=999.0 } else { 0.0..=100.0 };
            let channel = m.map_slot_mut(&map)?;
            match path.filter(|p| !p.trim().is_empty()) {
                None => *channel = None,
                Some(path) => {
                    let amount = amount.map(|a| a.clamp(*range.start(), *range.end()));
                    match channel {
                        // The same bitmap: only the Amount changes, its other settings stay.
                        Some(b) if b.kind == MapType::Bitmap && b.path == path => {
                            if let Some(a) = amount {
                                b.amount = a;
                            }
                        }
                        _ => *channel = Some(Map::bitmap(path, amount.unwrap_or(default_amount(&map)))),
                    }
                }
            }
            Ok(())
        }),
        C::SetMaterialMapAmount { map, amount } => edit(state, None, "Map Amount", |m| {
            let range = if map == "Bump" { -999.0..=999.0 } else { 0.0..=100.0 };
            let b = m.map_slot_mut(&map)?.as_mut().ok_or_else(|| format!("no map in {map}"))?;
            b.amount = amount.clamp(*range.start(), *range.end());
            Ok(())
        }),
        C::SetBitmapGamma { map, gamma, value } => {
            let g = bitmap_gamma(&gamma, value)?;
            let set = |b: &mut Map| -> Result<(), String> {
                if b.kind != MapType::Bitmap {
                    return Err("the map is not a Bitmap".into());
                }
                b.gamma = g;
                Ok(())
            };
            match map {
                Some(map) => edit(state, None, "Bitmap Gamma", |m| set(m.map_slot_mut(&map)?.as_mut().ok_or_else(|| format!("no map in {map}"))?)),
                None => edit_map(state, "Bitmap Gamma", set),
            }
        }
        C::SetMaterialMapEnabled { map, enabled } => edit(state, None, "Material Map", |m| {
            let b = m.map_slot_mut(&map)?.as_mut().ok_or_else(|| format!("no map in {map}"))?;
            b.enabled = enabled;
            Ok(())
        }),
        C::RenameMaterial { slot, name } => {
            let at_map = slot_index(state, slot)? == state.scene.material_editor.active && !state.scene.material_editor.path.iter().all(|s| matches!(s, NavStep::Sub(_)));
            if at_map {
                return edit_map(state, "Rename Map", |m| {
                    m.name = name;
                    Ok(())
                });
            }
            edit(state, slot, "Rename Material", |m| {
                m.name = name;
                Ok(())
            })
        }
        C::ResetMaterial { slot } => {
            let i = slot_index(state, slot)?;
            // At a map level the map goes back to its type's defaults (name, slot amount and on / off kept).
            if i == state.scene.material_editor.active {
                let (lib, slots) = (&mut state.scene.materials.clone(), &mut state.scene.material_editor.clone());
                if !current(lib, slots).1.is_empty() {
                    return edit_map(state, "Reset Map", |m| {
                        let mut new = Map::new(m.kind, m.amount);
                        new.enabled = m.enabled;
                        new.name = m.name.clone();
                        *m = new;
                        Ok(())
                    });
                }
            }
            let top = state.scene.material_editor.path.is_empty() || i != state.scene.material_editor.active;
            edit(state, Some(i as u32), "Reset Material", |m| {
                let name = m.name.clone();
                *m = if top { StandardMaterial::slot_default(i) } else { StandardMaterial::new("") };
                m.name = name;
                Ok(())
            })
        }
        C::SetMaterialType { kind, keep_old } => edit_level(state, "Material Type", |lib, _, id, maps| {
            if !maps.is_empty() {
                return Err("at a map level the Type button chooses a map type (Set Map Type)".into());
            }
            set_type(lib, id, &kind, keep_old.unwrap_or(false))?;
            Ok(json!({ "material": id.0, "type": kind }))
        }),
        C::MultiSubSetNumber { number } => edit_level(state, "Set Number", |lib, _, id, _| {
            let number = number.clamp(1, 1000) as usize;
            let len = multi_list(lib, id)?.len();
            if number < len {
                multi_list(lib, id)?.truncate(number);
            }
            for _ in len..number {
                add_sub(lib, id)?;
            }
            Ok(json!({ "number": number }))
        }),
        C::MultiSubAdd => edit_level(state, "Add Sub-Material", |lib, _, id, _| Ok(json!({ "id": add_sub(lib, id)? }))),
        C::MultiSubDelete { index } => edit_level(state, "Delete Sub-Material", |lib, _, id, _| {
            let list = multi_list(lib, id)?;
            if index as usize >= list.len() {
                return Err(format!("no sub-material row {index}"));
            }
            list.remove(index as usize);
            Ok(json!({ "number": list.len() }))
        }),
        C::MultiSubSetEntry { index, id: mat_id, name, enabled, color } => edit_level(state, "Sub-Material", |lib, _, id, _| {
            let list = multi_list(lib, id)?;
            let row = list.get_mut(index as usize).ok_or_else(|| format!("no sub-material row {index}"))?;
            if let Some(v) = mat_id {
                row.id = v.clamp(1, 65535) as u16;
            }
            if let Some(v) = name {
                row.name = v;
            }
            if let Some(v) = enabled {
                row.enabled = v;
            }
            let sub = row.material;
            let duplicate = list.iter().filter(|s| list.iter().filter(|o| o.id == s.id).count() > 1).count() > 0;
            if let Some(rgb) = color {
                let sub = match sub {
                    Some(s) => s,
                    None => {
                        let s = new_material(lib);
                        multi_list(lib, id)?[index as usize].material = Some(s);
                        s
                    }
                };
                lib.get_mut(&sub).ok_or("missing sub-material")?.set_color("Diffuse", rgb)?;
            }
            // The reference warns about two rows with one ID; it is allowed.
            Ok(json!({ "duplicate_ids": duplicate }))
        }),
        C::MaterialEditorGoToSub { index } => edit_level(state, "Sub-Material", |lib, slots, id, maps| {
            if !maps.is_empty() {
                return Err("a map has no sub-materials".into());
            }
            let children = lib.get(&id).ok_or("missing material")?.children();
            if index as usize >= children.len() {
                return Err(format!("no sub-material {index} at this level"));
            }
            if children[index as usize].is_none() {
                let sub = new_material(lib);
                *lib.get_mut(&id).ok_or("missing material")?.children_mut().swap_remove(index as usize) = Some(sub);
            }
            slots.path.push(NavStep::Sub(index));
            Ok(json!({ "path": slots.path.len() }))
        }),
        C::MaterialEditorGoToMap { map } => {
            let ed = &state.scene.material_editor;
            let top = ed.slots[ed.active].ok_or("this slot's material has no maps")?;
            let mut path = ed.path.clone();
            path.push(NavStep::Map(map.clone()));
            let (_, n) = resolve_level(&state.scene.materials, top, &path);
            if n != path.len() {
                return Err(format!("no map in {map} at this level"));
            }
            state.scene.material_editor.path = path;
            Ok(json!({ "map": map }))
        }
        C::NewMap { map, kind } => {
            let ty = MapType::from_label(&kind).ok_or_else(|| format!("no map type \"{kind}\" ({})", MapType::ALL.map(|t| t.label()).join(", ")))?;
            edit_level(state, "New Map", |lib, slots, id, maps| {
                let mut new = Map::new(ty, if maps.is_empty() { default_amount(&map) } else { 100.0 });
                new.name = next_map_name(lib);
                let m = lib.get_mut(&id).ok_or("missing material")?;
                if maps.is_empty() {
                    *m.map_slot_mut(&map)? = Some(new);
                } else {
                    *map_slot_at_mut(m, maps, &map)? = Some(Box::new(new));
                }
                slots.path.push(NavStep::Map(map.clone()));
                Ok(json!({ "map": map, "type": ty.label() }))
            })
        }
        C::SetMapType { kind, keep_old } => {
            let ty = MapType::from_label(&kind).ok_or_else(|| format!("no map type \"{kind}\""))?;
            edit_map(state, "Map Type", |m| {
                if m.kind == ty {
                    return Ok(());
                }
                let old = m.clone();
                let mut new = Map::new(ty, old.amount);
                new.enabled = old.enabled;
                new.name = old.name.clone();
                if keep_old.unwrap_or(false) {
                    if let Some(i) = new.keep_old_slot() {
                        *new.sub_map_slot_mut(i) = Some(Box::new(old));
                    }
                }
                *m = new;
                Ok(())
            })
        }
        C::MaterialEditorGoToParent => {
            let ed = &mut state.scene.material_editor;
            if ed.path.pop().is_none() {
                return Err("already at the top level".into());
            }
            Ok(json!({ "path": ed.path.len() }))
        }
        C::MaterialEditorGoForwardToSibling => {
            let ed = &state.scene.material_editor;
            let Some(last) = ed.path.last().cloned() else { return Err("Go Forward to Sibling works below the top level".into()) };
            let top = ed.slots[ed.active].ok_or("no material in this slot")?;
            let parent_path = &ed.path[..ed.path.len() - 1];
            let (level, _) = resolve_level(&state.scene.materials, top, parent_path);
            let (id, maps) = match level {
                Level::Material(id) => (id, Vec::new()),
                Level::Map { owner, maps } => (owner, maps),
            };
            let sibs = children(&state.scene.materials, id, &maps);
            if sibs.len() < 2 {
                return Err("no sibling at this level".into());
            }
            let i = sibs.iter().position(|s| *s == last).unwrap_or(0);
            let next = sibs[(i + 1) % sibs.len()].clone();
            let ed = &mut state.scene.material_editor;
            *ed.path.last_mut().expect("checked") = next;
            Ok(json!({ "path": ed.path.len() }))
        }
        C::MaterialEditorNavigate { path } => {
            let steps: Vec<NavStep> = path.iter().map(|s| s.parse::<u32>().map(NavStep::Sub).unwrap_or_else(|_| NavStep::Map(s.clone()))).collect();
            let ed = &state.scene.material_editor;
            if steps.is_empty() {
                state.scene.material_editor.path.clear();
                return Ok(json!({ "path": 0 }));
            }
            let top = ed.slots[ed.active].ok_or("no material in this slot")?;
            let (_, n) = resolve_level(&state.scene.materials, top, &steps);
            if n != steps.len() {
                return Err(format!("no level {path:?} in this material"));
            }
            state.scene.material_editor.path = steps;
            Ok(json!({ "path": n }))
        }
        C::SetMapParameter { name, value } => edit_map(state, "Map Parameter", |m| m.set_parameter(&name, value)),
        C::SetMapColor { which, rgb } => edit_map(state, "Map Color", |m| m.set_color(&which, rgb)),
        C::SwapMapColors => edit_map(state, "Swap", |m| {
            m.swap();
            Ok(())
        }),
        C::SetMapBitmap { path, sequence } => edit_map(state, "Bitmap", |m| {
            if m.kind != MapType::Bitmap {
                return Err("the map at this level is not a Bitmap".into());
            }
            // An .ifl, or Sequence on a numbered file: the Bitmap Time files.
            let ifl = path.to_ascii_lowercase().ends_with(".ifl");
            m.time.files = if ifl || sequence == Some(true) { crate::render_output::sequence_files(&path, true)?.0 } else { Vec::new() };
            if m.time.files.len() == 1 && !ifl {
                m.time.files.clear();
            }
            m.path = m.time.files.first().cloned().unwrap_or(path);
            Ok(())
        }),
        C::RenameCompositeLayer { layer, name } => edit_map(state, "Rename Layer", |m| {
            if m.kind != MapType::Composite {
                return Err("the map at this level is not a Composite".into());
            }
            let l = (layer as usize).checked_sub(1).and_then(|i| m.layers.get_mut(i)).ok_or_else(|| format!("no layer {layer}"))?;
            l.name = name.trim().to_owned();
            Ok(())
        }),
        C::ReloadBitmaps => {
            state.bitmap_generation += 1;
            state.mesh_dirty = true;
            Ok(json!({ "generation": state.bitmap_generation }))
        }
        C::CopyMap { from, to, swap } => edit_level(state, if swap { "Swap Maps" } else { "Copy Map" }, |lib, _, id, maps| {
            let m = lib.get_mut(&id).ok_or("missing material")?;
            if maps.is_empty() {
                let a = m.map_slot_mut(&from)?.clone();
                let b = m.map_slot_mut(&to)?.clone();
                if a.is_none() {
                    return Err(format!("no map in {from}"));
                }
                *m.map_slot_mut(&to)? = a;
                if swap {
                    *m.map_slot_mut(&from)? = b;
                }
            } else {
                let a = map_slot_at_mut(m, maps, &from)?.clone();
                let b = map_slot_at_mut(m, maps, &to)?.clone();
                if a.is_none() {
                    return Err(format!("no map in {from}"));
                }
                *map_slot_at_mut(m, maps, &to)? = a;
                if swap {
                    *map_slot_at_mut(m, maps, &from)? = b;
                }
            }
            Ok(json!({}))
        }),
        C::CopyMaterialToSlot { from, to } => {
            let (f, t) = (slot_index(state, Some(from))?, slot_index(state, Some(to))?);
            if f == t {
                return Ok(json!({}));
            }
            let before = snapshot(state);
            let mut after = before.clone();
            let mut m = state.scene.slot_material(f);
            // A dragged copy is a new material; a compound one copies its sub-materials too.
            deep_copy(&mut after.0, &mut m);
            let id = next_material_id(&after.0);
            after.0.insert(id, m);
            after.1.slots[t] = Some(id);
            commit(state, "Copy Material", Change::SetMaterials { before, after })?;
            Ok(json!({ "slot": t, "material": id.0 }))
        }
        // Preferences > Sub-Materials > Assign Automatically: with polygons
        // selected the material goes to them through a Multi/Sub-Object.
        C::AssignMaterialToSelection if state.prefs.sub_material_assign_auto && state.selection_mode.is_face_level() && selected_faces(state).iter().any(|(_, f)| !f.is_empty()) => execute(state, C::AssignMaterialToFaces { slot: None }),
        C::AssignMaterialToSelection | C::AssignMaterialToNode { .. } => {
            let (ids, slot) = match cmd {
                C::AssignMaterialToNode { node, slot } => {
                    state.scene.node(NodeId(node)).ok_or_else(|| format!("no node {node}"))?;
                    (vec![NodeId(node)], slot_index(state, slot)?)
                }
                _ => (state.selection.iter().copied().collect::<Vec<_>>(), state.scene.material_editor.active),
            };
            if ids.is_empty() {
                return Err("select the objects to assign the material to".into());
            }
            let ids = if state.scene.material_editor.options.propagate_to_instances { with_instances(state, ids) } else { ids };
            let before = snapshot(state);
            let mut after = before.clone();
            let id = top_id(&mut after.0, &mut after.1, slot);
            let mut changes = vec![Change::SetMaterials { before, after }];
            for n in &ids {
                let old = state.scene.node(*n).ok_or("missing node")?.material;
                changes.push(Change::SetMaterial { id: *n, before: old, after: Some(id) });
            }
            commit(state, "Assign Material", Change::Group(changes))?;
            state.mesh_dirty = true;
            Ok(json!({ "material": id.0, "nodes": ids.iter().map(|n| n.0).collect::<Vec<_>>() }))
        }
        C::AssignMaterialToFaces { slot } => {
            let slot = slot_index(state, slot)?;
            let faces = selected_faces(state);
            let Some((node, faces)) = faces.into_iter().find(|(_, f)| !f.is_empty()) else { return Err("select the polygons to drop the material on".into()) };
            let before = snapshot(state);
            let mut after = before.clone();
            let dropped = top_id(&mut after.0, &mut after.1, slot);
            let (multi, face_id, keep_ids) = drop_on_faces(state, &mut after.0, node, &faces, dropped)?;
            let old_material = state.scene.node(node).ok_or("missing node")?.material;
            state.undo.begin("Assign Material");
            let r = (|| {
                commit(state, "Assign Material", Change::Group(vec![Change::SetMaterials { before, after }, Change::SetMaterial { id: node, before: old_material, after: Some(multi) }]))?;
                let selected: std::collections::BTreeSet<u32> = faces.iter().map(|f| f.0).collect();
                edit_meshes(state, "Assign Material", vec![(node, vec![()])], |mesh, _, _| {
                    for (i, f) in mesh.faces_mut().iter_mut().enumerate() {
                        if selected.contains(&(i as u32)) {
                            f.material_id = face_id - 1;
                        } else if !keep_ids {
                            // An old material became ID 1: the other faces show it.
                            f.material_id = 0;
                        }
                    }
                    Ok(())
                })
            })();
            state.undo.end();
            r?;
            Ok(json!({ "material": multi.0, "id": face_id }))
        }
        C::DropBitmap { path, node } => {
            let node = match node {
                Some(n) => NodeId(n),
                None => *state.selection.iter().next().ok_or("drop the bitmap on an object")?,
            };
            state.scene.node(node).ok_or_else(|| format!("no node {}", node.0))?;
            let ed = &state.scene.material_editor;
            let slot = (0..SLOT_COUNT).find(|i| ed.slots[*i].is_none()).unwrap_or(ed.active);
            let name = std::path::Path::new(&path).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| path.clone());
            let on_faces = selected_faces(state).iter().any(|(n, f)| *n == node && !f.is_empty());
            state.undo.begin("Drop Bitmap");
            let r = (|| {
                let before = snapshot(state);
                let mut after = before.clone();
                let mut m = StandardMaterial::new(name);
                m.diffuse_map = Some(Map::bitmap(path, default_amount("Diffuse Color")));
                m.show_map_in_viewport = true;
                let id = next_material_id(&after.0);
                after.0.insert(id, m);
                after.1.slots[slot] = Some(id);
                commit(state, "Drop Bitmap", Change::SetMaterials { before, after })?;
                if on_faces {
                    execute(state, C::AssignMaterialToFaces { slot: Some(slot as u32) })
                } else {
                    execute(state, C::AssignMaterialToNode { node: node.0, slot: Some(slot as u32) })
                }
            })();
            state.undo.end();
            let v = r?;
            Ok(json!({ "slot": slot, "assigned": v }))
        }
        C::GetMaterial { material } => {
            let id = MaterialId(material);
            if !state.scene.materials.contains_key(&id) {
                return Err(format!("no material {material}"));
            }
            let before = snapshot(state);
            let mut after = before.clone();
            let i = after.1.active;
            after.1.slots[i] = Some(id);
            after.1.path.clear();
            commit(state, "Get Material", Change::SetMaterials { before, after })?;
            Ok(json!({ "slot": i, "material": material }))
        }
        C::GetMaterialFromObject { node } => {
            let id = match node {
                Some(n) => NodeId(n),
                None => *state.selection.iter().next().ok_or("select an object")?,
            };
            let n = state.scene.node(id).ok_or_else(|| format!("no node {}", id.0))?;
            let mut mat = n.material.ok_or("the object has no material")?;
            // Over selected polygons that all use one sub-material: that sub-material.
            if let Some(MaterialKind::MultiSub(list)) = state.scene.materials.get(&mat).map(|m| &m.kind) {
                let faces: Vec<loom_mesh::FaceId> = selected_faces(state).into_iter().filter(|(nn, _)| *nn == id).flat_map(|(_, f)| f).collect();
                let mesh = n.cage_mesh();
                let ids: std::collections::BTreeSet<u16> = faces.iter().filter_map(|f| mesh.faces().get(f.0 as usize)).map(|f| f.material_id + 1).collect();
                if ids.len() == 1 {
                    let fid = *ids.iter().next().expect("one");
                    if let Some(sub) = list.iter().find(|s| s.id == fid).and_then(|s| s.material) {
                        mat = sub;
                    }
                }
            }
            let i = state.scene.material_editor.active;
            if state.scene.material_editor.slots[i] == Some(mat) {
                // Already in the active slot: the eyedropper has no effect.
                return Ok(json!({ "slot": i, "material": mat.0 }));
            }
            let before = snapshot(state);
            let mut after = before.clone();
            after.1.slots[i] = Some(mat);
            after.1.path.clear();
            commit(state, "Get Material", Change::SetMaterials { before, after })?;
            Ok(json!({ "slot": i, "material": mat.0 }))
        }
        C::PickMaterialFromObject => {
            state.pick_mode = Some(crate::state::PickMode::PickMaterial);
            Ok(json!({}))
        }
        C::MakeMaterialCopy => {
            let i = state.scene.material_editor.active;
            let Some(old) = state.scene.material_editor.slots[i].filter(|id| state.scene.materials.contains_key(id)) else { return Err("the slot's material is not in the scene".into()) };
            let before = snapshot(state);
            let mut after = before.clone();
            let mut m = after.0[&old].clone();
            deep_copy(&mut after.0, &mut m);
            let id = next_material_id(&after.0);
            after.0.insert(id, m);
            after.1.slots[i] = Some(id);
            after.1.path.clear();
            commit(state, "Make Material Copy", Change::SetMaterials { before, after })?;
            Ok(json!({ "slot": i, "material": id.0 }))
        }
        C::MaterialMakeUnique => {
            let ed = state.scene.material_editor.clone();
            let Some(NavStep::Sub(index)) = ed.path.last().cloned() else {
                return Err(if ed.path.is_empty() { "Make Unique works on a sub-material level".into() } else { "maps are never shared: this map is already unique".into() });
            };
            let top = ed.slots[ed.active].ok_or("no material in this slot")?;
            let (parent, _) = resolve_level(&state.scene.materials, top, &ed.path[..ed.path.len() - 1]);
            let Level::Material(parent) = parent else { return Err("no parent material".into()) };
            let Some(sub) = state.scene.materials.get(&parent).and_then(|m| m.children().get(index as usize).copied().flatten()) else { return Err("no sub-material here".into()) };
            if references(state, &state.scene.materials, sub) < 2 {
                return Ok(json!({ "material": sub.0, "unique": true }));
            }
            let before = snapshot(state);
            let mut after = before.clone();
            let mut m = after.0[&sub].clone();
            deep_copy(&mut after.0, &mut m);
            let id = next_material_id(&after.0);
            after.0.insert(id, m);
            if let Some(slot) = after.0.get_mut(&parent).and_then(|p| p.children_mut().into_iter().nth(index as usize)) {
                *slot = Some(id);
            }
            commit(state, "Make Unique", Change::SetMaterials { before, after })?;
            Ok(json!({ "material": id.0 }))
        }
        C::PutMaterialToScene => {
            let i = state.scene.material_editor.active;
            let id = state.scene.material_editor.slots[i].filter(|id| state.scene.materials.contains_key(id)).ok_or("the slot holds no material yet")?;
            let name = state.scene.materials[&id].name.clone();
            let changes: Vec<Change> = state
                .scene
                .nodes()
                .filter(|n| n.material.is_some_and(|m| m != id && state.scene.materials.get(&m).is_some_and(|mm| mm.name == name)))
                .map(|n| Change::SetMaterial { id: n.id, before: n.material, after: Some(id) })
                .collect();
            if changes.is_empty() {
                return Err(format!("no material named \"{name}\" in the scene"));
            }
            let n = changes.len();
            commit(state, "Put Material to Scene", Change::Group(changes))?;
            state.mesh_dirty = true;
            Ok(json!({ "material": id.0, "objects": n }))
        }
        C::SelectByMaterial => {
            let i = state.scene.material_editor.active;
            let id = state.scene.material_editor.slots[i].ok_or("the slot's material is not in the scene")?;
            let ids: Vec<u64> = users_of(state, id).into_iter().map(|n| n.0).collect();
            if ids.is_empty() {
                return Err("no object uses this material".into());
            }
            execute_select(state, ids)
        }
        C::ResetMaterialEditorSlots => clear_slots(state, false),
        C::CondenseMaterialEditorSlots => clear_slots(state, true),
        C::RestoreMaterialEditorSlots => {
            let (slots, lib) = state.material_slots_buffer.clone().ok_or("nothing to restore: no Reset or Condense Material Editor Slots yet")?;
            // After File > Reset the buffered materials come back too.
            for (id, m) in lib.iter() {
                state.scene.materials.entry(*id).or_insert_with(|| m.clone());
            }
            let ed = &mut state.scene.material_editor;
            ed.slots = slots;
            ed.active = 0;
            ed.path.clear();
            Ok(json!({ "slots": ed.slots.iter().flatten().count() }))
        }
        C::RenderMap { width, height, path } => {
            if !(1..=8192).contains(&width) || !(1..=8192).contains(&height) {
                return Err(format!("Render Map size {width}x{height}: 1 to 8192 pixels"));
            }
            let (mut lib, mut slots) = (state.scene.materials.clone(), state.scene.material_editor.clone());
            let (owner, maps) = current(&mut lib, &mut slots);
            let map = lib.get(&owner).and_then(|m| map_at(m, &maps)).map(|m| m.at_time(loom_scene::anim::time())).ok_or("Render Map renders a map: go to a map level first")?;
            let mut images = loom_scene::maps::Images::default();
            loom_scene::maps::load_images(&map, &mut images, &mut |p| {
                image::open(p).ok().map(|i| {
                    let i = i.to_rgba8();
                    std::sync::Arc::new(loom_scene::maps::Image::new(i.width(), i.height(), i.into_raw()))
                })
            });
            let img = image::RgbaImage::from_fn(width, height, |x, y| {
                let uv = [(x as f32 + 0.5) / width as f32, 1.0 - (y as f32 + 0.5) / height as f32];
                let c = loom_scene::maps::eval(&map, uv, &images);
                // The map over black where it leaves the surface uncovered.
                image::Rgba([0, 1, 2].map(|k| ((c[k] * c[3]).clamp(0.0, 1.0) * 255.0).round() as u8).into_iter().chain([255]).collect::<Vec<_>>().try_into().expect("4 channels"))
            });
            if let Some(p) = &path {
                img.save(p).map_err(|e| format!("{p}: {e}"))?;
            }
            let r = &mut state.rendered;
            r.set_image(Some(std::sync::Arc::new(img)));
            r.title = format!("{}, {width}x{height}", map.name);
            r.open = true;
            r.gbuffer = None;
            r.gchannel = None;
            Ok(json!({ "width": width, "height": height, "path": path }))
        }
        C::TypeButtonCopy { cut } => {
            let (mut lib, mut slots) = (state.scene.materials.clone(), state.scene.material_editor.clone());
            let (owner, maps) = current(&mut lib, &mut slots);
            let clip = if maps.is_empty() {
                MaterialClip::Material { source: owner, lib: tree_of(&lib, owner) }
            } else {
                MaterialClip::Map(Box::new(lib.get(&owner).and_then(|m| map_at(m, &maps)).cloned().ok_or("no map at this level")?))
            };
            let what = if matches!(clip, MaterialClip::Map(_)) { "map" } else { "material" };
            state.material_clip = Some(clip);
            if cut {
                execute(state, C::TypeButtonClear)?;
            }
            Ok(json!({ "copied": what }))
        }
        C::TypeButtonClear => {
            let before = snapshot(state);
            let mut after = before.clone();
            let (owner, maps) = current(&mut after.0, &mut after.1);
            if maps.is_empty() {
                set_level_material(&mut after.0, &mut after.1, None)?;
            } else {
                level_map_slot(&mut after.0, owner, &maps)?.set(None);
            }
            after.1.path.pop();
            commit(state, "Clear", Change::SetMaterials { before, after })?;
            state.mesh_dirty = true;
            Ok(json!({ "cleared": true }))
        }
        C::TypeButtonPaste { instance } => {
            let clip = state.material_clip.clone().ok_or("nothing copied: Type button > Copy first")?;
            let before = snapshot(state);
            let mut after = before.clone();
            let (owner, maps) = current(&mut after.0, &mut after.1);
            match (clip, maps.is_empty()) {
                (MaterialClip::Material { source, lib }, true) => {
                    let id = if instance {
                        if !after.0.contains_key(&source) {
                            return Err("the copied material is no longer in the scene: Paste (Copy) instead".into());
                        }
                        source
                    } else {
                        copy_tree(&lib, source, &mut after.0).ok_or("the copied material is empty")?
                    };
                    set_level_material(&mut after.0, &mut after.1, Some(id))?;
                }
                (MaterialClip::Map(map), false) => {
                    if instance {
                        return Err("maps are pasted as copies (Paste (Copy))".into());
                    }
                    level_map_slot(&mut after.0, owner, &maps)?.set(Some(*map));
                }
                (MaterialClip::Material { .. }, false) => return Err("a material pastes at a material level".into()),
                (MaterialClip::Map(_), true) => return Err("a map pastes at a map level".into()),
            }
            commit(state, if instance { "Paste (Instance)" } else { "Paste (Copy)" }, Change::SetMaterials { before, after })?;
            state.mesh_dirty = true;
            Ok(json!({ "pasted": true }))
        }
        C::MaterialExplorer => {
            state.material_explorer_open = !state.material_explorer_open;
            Ok(json!({ "open": state.material_explorer_open, "materials": scene_materials(state) }))
        }
        C::AssignMaterialById { material, nodes } => {
            let id = MaterialId(material);
            if !state.scene.materials.contains_key(&id) {
                return Err(format!("no material {material}"));
            }
            let ids: Vec<NodeId> = match nodes {
                Some(n) => n.into_iter().map(NodeId).collect(),
                None => state.selection.iter().copied().collect(),
            };
            if ids.is_empty() {
                return Err("select the objects to assign the material to".into());
            }
            let mut changes = Vec::new();
            for n in &ids {
                let old = state.scene.node(*n).ok_or_else(|| format!("no node {}", n.0))?.material;
                if old != Some(id) {
                    changes.push(Change::SetMaterial { id: *n, before: old, after: Some(id) });
                }
            }
            if !changes.is_empty() {
                commit(state, "Assign Material", Change::Group(changes))?;
                state.mesh_dirty = true;
            }
            Ok(json!({ "material": material, "nodes": ids.iter().map(|n| n.0).collect::<Vec<_>>() }))
        }
        C::MissingMapCoordinates { proceed } => {
            let list: Vec<Value> = missing_map_coords(state).into_iter().map(|(n, name, ch)| json!({ "node": n.0, "name": name, "channel": ch })).collect();
            match proceed {
                None => Ok(json!({ "missing": list })),
                Some(go) => {
                    state.dialog = None;
                    let pending = state.coords_pending_render.take();
                    if go {
                        if let Some((path, width, height)) = pending {
                            state.missing_coords_continue = true;
                            let r = execute(state, C::Render { path, width, height });
                            state.missing_coords_continue = false;
                            return r;
                        }
                    }
                    Ok(json!({ "missing": list }))
                }
            }
        }
        C::MakeMaterialPreview { start, end, every, size, path } => {
            if end < start {
                return Err(format!("preview range {start} to {end}: the end is before the start"));
            }
            if !(16..=1024).contains(&size) {
                return Err(format!("preview size {size}: 16 to 1024 pixels"));
            }
            if path.trim().is_empty() {
                return Err("no preview file name".into());
            }
            let every = every.unwrap_or(1).max(1);
            let frames: Vec<i32> = (start..=end).step_by(every as usize).collect();
            let files: Vec<String> = (0..frames.len()).map(|i| loom_scene::render::numbered_path(&path, i as i32)).collect();
            state.material_preview_request = Some(MaterialPreview { slot: state.scene.material_editor.active, frames: frames.clone(), size, files: files.clone() });
            Ok(json!({ "frames": frames, "files": files }))
        }
        C::BitmapPathEditor => {
            state.bitmap_path_editor_open = !state.bitmap_path_editor_open;
            Ok(json!({ "open": state.bitmap_path_editor_open, "bitmaps": bitmap_paths(state) }))
        }
        C::BitmapPathSet { from, to } => {
            let name = std::path::Path::new(&from).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let new = if to.is_empty() {
                name
            } else if std::path::Path::new(&to).is_dir() || to.ends_with('/') || to.ends_with('\\') {
                std::path::Path::new(&to).join(&name).to_string_lossy().into_owned()
            } else {
                to
            };
            let before = snapshot(state);
            let mut after = before.clone();
            let mut n = 0;
            for m in after.0.values_mut() {
                for_each_map_mut(m, &mut |map| {
                    if map.kind == MapType::Bitmap && map.path == from {
                        map.path = new.clone();
                        n += 1;
                    }
                });
            }
            let mut changes = Vec::new();
            if n > 0 {
                changes.push(Change::SetMaterials { before, after });
            }
            // Photometric webs.
            for node in state.scene.nodes() {
                let mut object = node.object.clone();
                if let ObjectKind::Light(l) = &mut object {
                    if let Some(ph) = l.photometric.as_mut().filter(|ph| ph.web_file.as_deref() == Some(from.as_str())) {
                        ph.web_file = Some(new.clone());
                        n += 1;
                        changes.push(Change::ReplaceObject { id: node.id, before: Box::new(node.object.clone()), after: Box::new(object) });
                    }
                }
            }
            if n == 0 {
                return Err(format!("no map or light uses {from}"));
            }
            commit(state, "Set Path", Change::Group(changes))?;
            state.bitmap_generation += 1;
            state.mesh_dirty = true;
            Ok(json!({ "path": new, "maps": n }))
        }
        C::CleanMultiMaterial { materials, apply } => {
            let unused = unused_sub_materials(state);
            let picked: Vec<(MaterialId, Vec<u16>)> = unused.iter().filter(|(m, _)| materials.as_ref().is_none_or(|l| l.contains(&m.0))).cloned().collect();
            let list = |v: &[(MaterialId, Vec<u16>)]| -> Vec<Value> { v.iter().map(|(m, ids)| json!({ "material": m.0, "name": state.scene.materials.get(m).map(|x| x.name.clone()).unwrap_or_default(), "unused": ids })).collect() };
            if !apply || picked.is_empty() {
                return Ok(json!({ "materials": list(&unused) }));
            }
            let before = snapshot(state);
            let mut after = before.clone();
            for (m, ids) in &picked {
                multi_list(&mut after.0, *m)?.retain(|s| !ids.contains(&s.id));
            }
            let cleaned = list(&picked);
            commit(state, "Clean MultiMaterial", Change::SetMaterials { before, after })?;
            state.mesh_dirty = true;
            Ok(json!({ "cleaned": cleaned }))
        }
        C::MultiSubSort { by } => edit_level(state, "Sort", |lib, _, id, _| {
            let names: std::collections::BTreeMap<MaterialId, String> = lib.iter().map(|(k, m)| (*k, m.name.clone())).collect();
            let list = multi_list(lib, id)?;
            match by.as_str() {
                "ID" => list.sort_by_key(|s| s.id),
                "Name" => list.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then(a.id.cmp(&b.id))),
                "Sub" | "Sub-Material" => list.sort_by(|a, b| {
                    let n = |s: &SubMaterial| s.material.and_then(|m| names.get(&m)).map(|n| n.to_lowercase()).unwrap_or_default();
                    n(a).cmp(&n(b)).then(a.id.cmp(&b.id))
                }),
                other => return Err(format!("no sort \"{other}\" (ID, Name, Sub)")),
            }
            Ok(json!({ "by": by }))
        }),
        C::SetMaterialEditorOption { name, value } => {
            match state.scene.material_editor.set_slot_option(&name, value) {
                Some(r) => r?,
                None => state.scene.material_editor.options.set(&name, value)?,
            }
            Ok(json!({ "option": name, "value": value }))
        }
        C::SetMaterialEditorBackgroundFile { path } => {
            state.scene.material_editor.options.custom_background_file = path.trim().to_owned();
            Ok(json!({ "custom_background_file": path.trim() }))
        }
        C::SetMaterialEditorLightColor { which, rgb } => {
            state.scene.material_editor.options.set_color(&which, rgb)?;
            Ok(json!({ "light": which, "rgb": rgb }))
        }
        C::SetSampleType { kind } => {
            let t = match kind.as_str() {
                "Sphere" => SampleType::Sphere,
                "Cylinder" => SampleType::Cylinder,
                "Cube" => SampleType::Cube,
                other => return Err(format!("no sample type \"{other}\" (Sphere, Cylinder, Cube)")),
            };
            let ed = &mut state.scene.material_editor;
            ed.sample_types.insert(ed.active as u32, t);
            Ok(json!({ "slot": ed.active, "type": kind }))
        }
        _ => unreachable!("routed by handles()"),
    }
}
