//! Every animatable parameter of a node as a track: the transform's
//! Position / Rotation / Scale, and each `Param` found in the serialised
//! object and modifiers (a `Param` serialises as an object whose only key
//! is "controller"). Set Key filters, the track bar, Track View and the
//! Motion panel all reach parameters this way, without a hand-written
//! visitor per object type.

use crate::node::{Node, NodeId};
use crate::param::{KeyedTracks, Param, ParamType};
use crate::scene::Scene;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum TrackOwner {
    Transform,
    Object,
    Modifier(usize),
    /// Constraint parameters (% Along Path, target weights).
    Constraints,
    /// The node's visibility track.
    Visibility,
    /// Animation Layers: each layer's Weight and Position / Rotation /
    /// Scale offsets ("/layers/<i>/weight" …).
    Layers,
}

/// A track's identity, stable across edits (track sets, flags, key selection).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct TrackKey {
    pub node: NodeId,
    pub owner: TrackOwner,
    pub pointer: String,
}

impl TrackPath {
    pub fn key(&self) -> TrackKey {
        TrackKey { node: self.node, owner: self.owner, pointer: self.pointer.clone() }
    }
}

/// Track View > Controller > Keyable, and the track Lock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TrackFlags {
    pub not_keyable: bool,
    pub locked: bool,
}

/// A note key: text at a frame; a locked key ignores Move / Slide / Scale.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NoteKey {
    pub time: f32,
    pub text: String,
    #[serde(default)]
    pub locked: bool,
}

/// A note track under a Track View item (an object, or one of its tracks).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NoteTrack {
    pub node: NodeId,
    #[serde(default)]
    pub under: Option<TrackKey>,
    pub keys: Vec<NoteKey>,
}

/// Scene-wide Track View data saved with the file.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TrackData {
    pub note_tracks: Vec<NoteTrack>,
    /// Named track sets (case-sensitive), in creation order.
    pub track_sets: Vec<(String, Vec<TrackKey>)>,
    pub flags: Vec<(TrackKey, TrackFlags)>,
}

impl TrackData {
    pub fn flags_of(&self, k: &TrackKey) -> TrackFlags {
        self.flags.iter().find(|(x, _)| x == k).map(|(_, f)| *f).unwrap_or_default()
    }

    pub fn set_flags(&mut self, k: TrackKey, f: TrackFlags) {
        self.flags.retain(|(x, _)| *x != k);
        if f != TrackFlags::default() {
            self.flags.push((k, f));
        }
    }
}

/// One animatable parameter: its owner, a JSON pointer into the owner's
/// serialised form, a display name and its value type.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TrackPath {
    pub node: NodeId,
    pub owner: TrackOwner,
    pub pointer: String,
    pub name: String,
    pub ty: ParamType,
}

/// A parameter of any value type.
#[derive(Debug, Clone, PartialEq)]
pub enum AnyParam {
    F32(Param<f32>),
    U32(Param<u32>),
    Bool(Param<bool>),
    Vec3(Param<Vec3>),
}

macro_rules! each {
    ($self:expr, $p:ident => $e:expr) => {
        match $self {
            AnyParam::F32($p) => $e,
            AnyParam::U32($p) => $e,
            AnyParam::Bool($p) => $e,
            AnyParam::Vec3($p) => $e,
        }
    };
}

impl AnyParam {
    pub fn from_json(v: &Value, ty: ParamType) -> Option<Self> {
        let v = v.clone();
        Some(match ty {
            ParamType::F32 => AnyParam::F32(serde_json::from_value(v).ok()?),
            ParamType::U32 => AnyParam::U32(serde_json::from_value(v).ok()?),
            ParamType::Bool => AnyParam::Bool(serde_json::from_value(v).ok()?),
            ParamType::Vec3 => AnyParam::Vec3(serde_json::from_value(v).ok()?),
        })
    }

    pub fn to_json(&self) -> Value {
        each!(self, p => serde_json::to_value(p).expect("params serialise"))
    }

    pub fn is_animated(&self) -> bool {
        each!(self, p => p.is_animated())
    }

    pub fn keys(&self) -> Option<&KeyedTracks> {
        each!(self, p => p.keys())
    }

    pub fn ensure_keys(&mut self) -> Option<&mut KeyedTracks> {
        each!(self, p => p.ensure_keys())
    }

    /// The keyed tracks, when the parameter is animated (no keys made).
    pub fn keys_mut(&mut self) -> Option<&mut KeyedTracks> {
        each!(self, p => p.keys_mut())
    }

    /// The keyed track sets the track bar reaches (see `Controller::keyed_sets`).
    pub fn keyed_sets(&self, reach: crate::param::ListReach) -> Vec<&KeyedTracks> {
        let mut out = Vec::new();
        each!(self, p => p.controller.keyed_sets(reach, &mut out));
        out
    }

    pub fn keyed_sets_mut(&mut self, reach: crate::param::ListReach, f: &mut dyn FnMut(&mut KeyedTracks)) {
        each!(self, p => p.controller.keyed_sets_mut(reach, f))
    }

    pub fn key_now(&mut self) {
        each!(self, p => p.key_now())
    }

    /// Delete Selected Animation: a constant holding the value at `t`.
    pub fn freeze(&mut self, t: f32) {
        each!(self, p => p.controller = crate::param::Controller::Constant(p.get_at(t)))
    }

    pub fn key_comp(&mut self, i: usize) {
        each!(self, p => p.key_comp(i))
    }

    pub fn comps_at(&self, t: f32) -> Vec<f32> {
        each!(self, p => p.comps_at(t))
    }

    pub fn set_comps(&mut self, c: &[f32]) {
        each!(self, p => p.set_comps(c))
    }

    /// The controller as JSON (Copy / Paste Controller).
    pub fn controller_json(&self) -> Value {
        self.to_json()["controller"].clone()
    }

    /// Replaces the controller from JSON of the same value type.
    pub fn set_controller_json(&mut self, c: &Value) -> Result<(), String> {
        let ty = self.ty();
        *self = AnyParam::from_json(&serde_json::json!({ "controller": c }), ty).ok_or("controller of another value type")?;
        Ok(())
    }

    pub fn ty(&self) -> ParamType {
        match self {
            AnyParam::F32(_) => ParamType::F32,
            AnyParam::U32(_) => ParamType::U32,
            AnyParam::Bool(_) => ParamType::Bool,
            AnyParam::Vec3(_) => ParamType::Vec3,
        }
    }
}

const TRANSFORM_TRACKS: [(&str, &str); 3] = [("/position", "Position"), ("/rotation", "Rotation"), ("/scale", "Scale")];

/// The owner's serialised form.
pub fn owner_json(node: &Node, owner: TrackOwner) -> Option<Value> {
    match owner {
        TrackOwner::Transform => serde_json::to_value(&node.transform).ok(),
        TrackOwner::Object => serde_json::to_value(&node.object).ok(),
        TrackOwner::Modifier(i) => serde_json::to_value(&node.modifiers.get(i)?.modifier).ok(),
        TrackOwner::Constraints => serde_json::to_value(&node.constraints).ok(),
        TrackOwner::Visibility => serde_json::to_value(&node.visibility).ok(),
        TrackOwner::Layers => serde_json::to_value(node.anim_layers.as_ref()?).ok(),
    }
}

/// Writes the owner back from its edited serialised form.
pub fn set_owner_json(node: &mut Node, owner: TrackOwner, v: Value) -> Result<(), String> {
    match owner {
        TrackOwner::Transform => node.transform = serde_json::from_value(v).map_err(|e| e.to_string())?,
        TrackOwner::Object => node.object = serde_json::from_value(v).map_err(|e| e.to_string())?,
        TrackOwner::Modifier(i) => {
            let slot = node.modifiers.get_mut(i).ok_or("no such modifier")?;
            slot.modifier = serde_json::from_value(v).map_err(|e| e.to_string())?;
        }
        TrackOwner::Constraints => node.constraints = serde_json::from_value(v).map_err(|e| e.to_string())?,
        TrackOwner::Visibility => node.visibility = serde_json::from_value(v).map_err(|e| e.to_string())?,
        TrackOwner::Layers => node.anim_layers = Some(serde_json::from_value(v).map_err(|e| e.to_string())?),
    }
    Ok(())
}

fn controller_ty(c: &Value, in_transform: bool) -> Option<ParamType> {
    let (tag, body) = c.as_object()?.iter().next()?;
    match tag.as_str() {
        "Constant" => match body {
            Value::Bool(_) => Some(ParamType::Bool),
            Value::Number(n) if n.is_u64() => Some(ParamType::U32),
            Value::Number(_) => Some(ParamType::F32),
            Value::Array(a) if a.len() == 3 => Some(ParamType::Vec3),
            _ => None,
        },
        "Keys" => serde_json::from_value(body.get("ty")?.clone()).ok(),
        "List" => crate::param::list_items_json(body)?.first().and_then(|i| controller_ty(i.get("controller")?, in_transform)).or(Some(if in_transform { ParamType::Vec3 } else { ParamType::F32 })),
        _ => Some(if in_transform { ParamType::Vec3 } else { ParamType::F32 }),
    }
}

fn walk(v: &Value, ptr: &mut String, out: &mut Vec<(String, ParamType)>) {
    match v {
        Value::Object(m) => {
            if m.len() == 1 {
                if let Some(c) = m.get("controller") {
                    if let Some(ty) = controller_ty(c, false) {
                        out.push((ptr.clone(), ty));
                    }
                    return;
                }
            }
            for (k, child) in m {
                if matches!(child, Value::Object(_) | Value::Array(_)) {
                    let len = ptr.len();
                    ptr.push('/');
                    ptr.push_str(&k.replace('~', "~0").replace('/', "~1"));
                    walk(child, ptr, out);
                    ptr.truncate(len);
                }
            }
        }
        Value::Array(a) => {
            for (i, child) in a.iter().enumerate() {
                if matches!(child, Value::Object(_) | Value::Array(_)) {
                    let len = ptr.len();
                    ptr.push('/');
                    ptr.push_str(&i.to_string());
                    walk(child, ptr, out);
                    ptr.truncate(len);
                }
            }
        }
        _ => {}
    }
}

fn pretty(seg: &str) -> String {
    seg.split('_').filter(|w| !w.is_empty()).map(|w| {
        let mut c = w.chars();
        c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
    }).collect::<Vec<_>>().join(" ")
}

/// "Height" from "/Box/height"; "Gizmo Position" from "/Bend/d/gizmo/position".
fn display_name(pointer: &str) -> String {
    let segs: Vec<&str> = pointer.split('/').filter(|s| !s.is_empty() && s.parse::<usize>().is_err()).collect();
    let Some(last) = segs.last() else { return String::new() };
    match segs.len() {
        n if n >= 3 && segs[n - 2].len() > 1 => format!("{} {}", pretty(segs[n - 2]), pretty(last)),
        _ => pretty(last),
    }
}

fn owner_tracks(node: &Node, owner: TrackOwner, v: &Value, out: &mut Vec<TrackPath>) {
    let mut found = Vec::new();
    walk(v, &mut String::new(), &mut found);
    for (pointer, ty) in found {
        let name = match owner {
            // An Attribute Holder's attributes go by their own names.
            TrackOwner::Modifier(i) if matches!(node.modifiers[i].modifier, crate::modifier::Modifier::AttributeHolder { .. }) => {
                let name = pointer.split('/').rev().nth(1).unwrap_or_default().replace("~1", "/").replace("~0", "~");
                format!("{} / {name}", node.modifiers[i].name)
            }
            TrackOwner::Modifier(i) => format!("{} / {}", node.modifiers[i].name, display_name(&pointer)),
            TrackOwner::Constraints => constraint_track_name(node, &pointer),
            TrackOwner::Layers => layer_track_name(node, &pointer),
            _ => display_name(&pointer),
        };
        out.push(TrackPath { node: node.id, owner, pointer, name, ty });
    }
}

/// Every track of a node: transform first, then the object, then the
/// modifiers bottom to top.
pub fn node_tracks(node: &Node) -> Vec<TrackPath> {
    let mut out: Vec<TrackPath> = TRANSFORM_TRACKS.iter().map(|(p, n)| TrackPath { node: node.id, owner: TrackOwner::Transform, pointer: (*p).into(), name: (*n).into(), ty: ParamType::Vec3 }).collect();
    if let Some(v) = owner_json(node, TrackOwner::Object) {
        owner_tracks(node, TrackOwner::Object, &v, &mut out);
    }
    for i in 0..node.modifiers.len() {
        if let Some(v) = owner_json(node, TrackOwner::Modifier(i)) {
            owner_tracks(node, TrackOwner::Modifier(i), &v, &mut out);
        }
    }
    if !node.constraints.is_empty() {
        if let Some(v) = owner_json(node, TrackOwner::Constraints) {
            owner_tracks(node, TrackOwner::Constraints, &v, &mut out);
        }
    }
    if node.anim_layers.is_some() {
        if let Some(v) = owner_json(node, TrackOwner::Layers) {
            owner_tracks(node, TrackOwner::Layers, &v, &mut out);
        }
    }
    if node.visibility.is_some() {
        out.push(TrackPath { node: node.id, owner: TrackOwner::Visibility, pointer: String::new(), name: "Visibility".into(), ty: ParamType::F32 });
    }
    out
}

/// "Layer01 / Weight", "Layer01 / Position".
fn layer_track_name(node: &Node, pointer: &str) -> String {
    let segs: Vec<&str> = pointer.split('/').collect();
    let layer = segs.get(2).and_then(|i| i.parse::<usize>().ok()).and_then(|i| node.anim_layers.as_ref()?.layers.get(i)).map(|l| l.name.as_str()).unwrap_or("Layer");
    format!("{layer} / {}", pretty(segs.last().copied().unwrap_or_default()))
}

/// The layer index (into `AnimLayers::layers`) of an Animation Layers track
/// and whether it is the layer's weight.
pub fn layer_of(t: &TrackPath) -> Option<(usize, bool)> {
    if t.owner != TrackOwner::Layers {
        return None;
    }
    let segs: Vec<&str> = t.pointer.split('/').collect();
    Some((segs.get(2)?.parse().ok()?, segs.get(3) == Some(&"weight")))
}

/// "Path Constraint / Percent", "LookAt Constraint / Weight 2".
fn constraint_track_name(node: &Node, pointer: &str) -> String {
    let c = &node.constraints;
    let kind = if pointer.starts_with("/position") { c.position_name() } else { c.rotation_name() }.unwrap_or("Constraint");
    let segs: Vec<&str> = pointer.split('/').collect();
    match segs.iter().position(|s| *s == "targets") {
        Some(i) => format!("{kind} / Weight {}", segs.get(i + 1).and_then(|n| n.parse::<usize>().ok()).map(|n| n + 1).unwrap_or(1)),
        None => format!("{kind} / {}", pretty(pointer.rsplit('/').next().unwrap_or_default())),
    }
}

pub fn list_tracks(scene: &Scene, id: NodeId) -> Vec<TrackPath> {
    scene.node(id).map(node_tracks).unwrap_or_default()
}

/// The tracks inside a List controller track `t`: each entry's controller
/// ("Position / Bezier Position", pointer `<t's>#<i>`) and its weight
/// ("Position / Bezier Position Weight", `<t's>#<i>/weight`), as `reach`
/// lets through (Active Only: the active entry's; Hide Weights: no weights).
/// They are not among `node_tracks`, so edits of a whole node do not reach
/// a List's keys twice; Track View key edits and the track bar menus use them.
pub fn list_entry_tracks(node: &Node, t: &TrackPath, reach: crate::param::ListReach) -> Vec<TrackPath> {
    let Some(p) = read_node(node, t) else { return Vec::new() };
    let c = p.controller_json();
    let Some(items) = c.get("List").and_then(crate::param::list_items_json) else { return Vec::new() };
    let active = items.iter().position(|i| i["active"].as_bool() == Some(true)).unwrap_or(0);
    let mut out = Vec::new();
    for (i, it) in items.iter().enumerate() {
        if reach.active_only && i != active {
            continue;
        }
        let name = it["name"].as_str().map(str::to_owned).unwrap_or_else(|| controller_name_json(&it["controller"], Role::of(t)));
        out.push(TrackPath { node: t.node, owner: t.owner, pointer: format!("{}#{i}", t.pointer), name: format!("{} / {name}", t.name), ty: t.ty });
        if !reach.hide_weights {
            out.push(TrackPath { node: t.node, owner: t.owner, pointer: format!("{}#{i}/weight", t.pointer), name: format!("{} / {name} Weight", t.name), ty: ParamType::F32 });
        }
    }
    out
}

/// A node's tracks with the List entries' tracks after their List.
pub fn node_tracks_deep(node: &Node) -> Vec<TrackPath> {
    let mut out = Vec::new();
    for t in node_tracks(node) {
        let entries = list_entry_tracks(node, &t, crate::param::ListReach::default());
        out.push(t);
        out.extend(entries);
    }
    out
}

/// A List entry track's List track (its pointer before `#`), the entry and
/// whether it is the entry's weight.
fn split_entry(t: &TrackPath) -> Option<(TrackPath, usize, bool)> {
    let (base, rest) = t.pointer.split_once('#')?;
    let (i, weight) = match rest.split_once('/') {
        Some((i, "weight")) => (i, true),
        Some(_) => return None,
        None => (rest, false),
    };
    Some((TrackPath { node: t.node, owner: t.owner, pointer: base.to_owned(), name: String::new(), ty: t.ty }, i.parse().ok()?, weight))
}

/// The List track of `base` as a parameter (its value type from the owner).
fn base_param(node: &Node, base: &TrackPath) -> Option<AnyParam> {
    if base.owner == TrackOwner::Transform || base.owner == TrackOwner::Visibility {
        return read_node(node, base);
    }
    let v = owner_json(node, base.owner)?;
    let v = v.pointer(&base.pointer)?;
    let ty = controller_ty(v.get("controller")?, false)?;
    AnyParam::from_json(v, ty)
}

/// The entry's parameter inside the List's serialised parameter.
fn entry_of(list: &Value, i: usize, weight: bool, ty: ParamType) -> Option<AnyParam> {
    let it = crate::param::list_items_json(list.get("controller")?.get("List")?)?.get(i)?;
    if weight {
        Some(AnyParam::F32(crate::param::list_weight(&it["weight"])))
    } else {
        AnyParam::from_json(&serde_json::json!({ "controller": it["controller"] }), ty)
    }
}

pub fn read_node(node: &Node, track: &TrackPath) -> Option<AnyParam> {
    if let Some((base, i, weight)) = split_entry(track) {
        let list = base_param(node, &base)?.to_json();
        return entry_of(&list, i, weight, track.ty);
    }
    if track.owner == TrackOwner::Visibility {
        return node.visibility.clone().map(AnyParam::F32);
    }
    if track.owner == TrackOwner::Transform {
        return Some(AnyParam::Vec3(match track.pointer.as_str() {
            "/position" => node.transform.position.clone(),
            "/rotation" => node.transform.rotation.clone(),
            "/scale" => node.transform.scale.clone(),
            _ => return None,
        }));
    }
    let v = owner_json(node, track.owner)?;
    AnyParam::from_json(v.pointer(&track.pointer)?, track.ty)
}

pub fn read(scene: &Scene, track: &TrackPath) -> Option<AnyParam> {
    read_node(scene.node(track.node)?, track)
}

/// Edits several tracks of one node, serialising each owner once.
pub fn edit_node(node: &mut Node, tracks: &[TrackPath], mut f: impl FnMut(&TrackPath, &mut AnyParam)) -> Result<(), String> {
    // List entry tracks: edited inside their List, which is written back.
    for t in tracks {
        let Some((base, i, weight)) = split_entry(t) else { continue };
        let Some(list) = base_param(node, &base) else { continue };
        let mut j = list.to_json();
        let Some(mut a) = entry_of(&j, i, weight, t.ty) else { continue };
        f(t, &mut a);
        let Some(it) = j.get_mut("controller").and_then(|c| c.get_mut("List")).and_then(crate::param::list_items_json_mut).and_then(|items| items.get_mut(i)) else { continue };
        if weight {
            it["weight"] = a.to_json();
        } else {
            it["controller"] = a.controller_json();
        }
        let Some(new) = AnyParam::from_json(&j, list.ty()) else { continue };
        let base = TrackPath { ty: list.ty(), ..base };
        // Through a trait object, so the generic function does not instantiate itself without end.
        let mut put = |_: &TrackPath, p: &mut AnyParam| *p = new.clone();
        let put: &mut dyn FnMut(&TrackPath, &mut AnyParam) = &mut put;
        edit_node(node, std::slice::from_ref(&base), put)?;
    }
    let tracks: Vec<TrackPath> = tracks.iter().filter(|t| split_entry(t).is_none()).cloned().collect();
    let tracks = tracks.as_slice();
    let mut owners: Vec<TrackOwner> = tracks.iter().map(|t| t.owner).collect();
    owners.sort();
    owners.dedup();
    for owner in owners {
        let mine = tracks.iter().filter(|t| t.owner == owner);
        if owner == TrackOwner::Visibility {
            for t in mine {
                if let Some(v) = node.visibility.as_mut() {
                    let mut a = AnyParam::F32(v.clone());
                    f(t, &mut a);
                    if let AnyParam::F32(n) = a {
                        *v = n;
                    }
                }
            }
            continue;
        }
        if owner == TrackOwner::Transform {
            for t in mine {
                let p = match t.pointer.as_str() {
                    "/position" => &mut node.transform.position,
                    "/rotation" => &mut node.transform.rotation,
                    "/scale" => &mut node.transform.scale,
                    _ => continue,
                };
                let mut a = AnyParam::Vec3(p.clone());
                f(t, &mut a);
                if let AnyParam::Vec3(n) = a {
                    *p = n;
                }
            }
            continue;
        }
        let mut v = owner_json(node, owner).ok_or("no such owner")?;
        for t in mine {
            let Some(slot) = v.pointer_mut(&t.pointer) else { continue };
            let Some(mut a) = AnyParam::from_json(slot, t.ty) else { continue };
            f(t, &mut a);
            *slot = a.to_json();
        }
        set_owner_json(node, owner, v)?;
    }
    Ok(())
}

/// What a track animates, for controller names and Assign Controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Position,
    Rotation,
    Scale,
    Float,
    OnOff,
}

impl Role {
    pub fn of(t: &TrackPath) -> Role {
        // A List entry has its List's role; an entry's weight is a float.
        let (pointer, weight) = match split_entry(t) {
            Some((base, _, weight)) => (base.pointer, weight),
            None => (t.pointer.clone(), false),
        };
        if weight {
            return Role::Float;
        }
        match (t.owner, pointer.as_str(), t.ty) {
            (TrackOwner::Visibility, _, _) => Role::Float,
            (TrackOwner::Transform, "/position", _) => Role::Position,
            (TrackOwner::Transform, "/rotation", _) => Role::Rotation,
            (TrackOwner::Transform, _, _) => Role::Scale,
            (TrackOwner::Layers, p, _) if p.ends_with("/position") => Role::Position,
            (TrackOwner::Layers, p, _) if p.ends_with("/rotation") => Role::Rotation,
            (TrackOwner::Layers, p, _) if p.ends_with("/scale") => Role::Scale,
            (_, _, ParamType::Bool) => Role::OnOff,
            _ => Role::Float,
        }
    }

    fn word(self) -> &'static str {
        match self {
            Role::Position => "Position",
            Role::Rotation => "Rotation",
            Role::Scale => "Scale",
            Role::Float | Role::OnOff => "Float",
        }
    }

    /// The controllers Assign Controller offers for this track.
    pub fn choices(self) -> Vec<String> {
        let w = self.word();
        match self {
            Role::OnOff => vec!["On Off".into()],
            Role::Float => vec!["Bezier Float".into(), "TCB Float".into(), "Linear Float".into(), "Noise Float".into(), "Float List".into(), "Float Expression".into(), "Audio Float".into()],
            Role::Position => vec![
                "Position XYZ".into(), "Bezier Position".into(), "TCB Position".into(), "Linear Position".into(), "Noise Position".into(), "Position List".into(), "Path Constraint".into(), "Position Constraint".into(), "Attachment".into(),
                "Position Expression".into(), "Spring".into(), "Audio Position".into(),
            ],
            Role::Rotation => vec!["Euler XYZ".into(), format!("Bezier {w}"), format!("TCB {w}"), format!("Linear {w}"), format!("Noise {w}"), format!("{w} List"), "LookAt Constraint".into(), "Orientation Constraint".into(), "Smooth Rotation".into(), "Rotation Expression".into(), "Audio Rotation".into()],
            Role::Scale => vec!["ScaleXYZ".into(), format!("Bezier {w}"), format!("TCB {w}"), format!("Linear {w}"), format!("Noise {w}"), format!("{w} List"), "Scale Expression".into(), "Audio Scale".into()],
        }
    }
}

fn interp_word(i: crate::anim::Interp) -> &'static str {
    match i {
        crate::anim::Interp::Bezier => "Bezier",
        crate::anim::Interp::Tcb => "TCB",
        crate::anim::Interp::Linear => "Linear",
    }
}

fn controller_name_json(c: &Value, role: Role) -> String {
    let Some((tag, body)) = c.as_object().and_then(|m| m.iter().next()) else { return String::new() };
    let w = role.word();
    let xyz = match role {
        Role::Position => "Position XYZ",
        Role::Rotation => "Euler XYZ",
        Role::Scale => "ScaleXYZ",
        _ => "",
    };
    match tag.as_str() {
        "Noise" => format!("Noise {w}"),
        "List" => format!("{w} List"),
        "Expression" => format!("{w} Expression"),
        "Audio" => format!("Audio {w}"),
        "Spring" => "Spring".into(),
        "Ring" => "Ring Array".into(),
        _ if role == Role::OnOff => "On Off".into(),
        "Constant" if !xyz.is_empty() => xyz.into(),
        "Constant" => "Bezier Float".into(),
        _ => {
            let k: Option<KeyedTracks> = serde_json::from_value(body.clone()).ok();
            match k {
                Some(k) if k.smooth => "Smooth Rotation".into(),
                Some(k) if k.linked || xyz.is_empty() => format!("{} {w}", interp_word(k.tracks.first().map(|t| t.interp).unwrap_or_default())),
                _ => xyz.into(),
            }
        }
    }
}

impl AnyParam {
    /// The controller name ("Position XYZ", "TCB Float", "Noise Rotation"…).
    pub fn controller_name(&self, role: Role) -> String {
        controller_name_json(&self.controller_json(), role)
    }

    /// The names of a List controller's entries with their weights.
    pub fn list_entries(&self, role: Role) -> Vec<(String, f32)> {
        let c = self.controller_json();
        c.get("List").and_then(crate::param::list_items_json).map(|items| items.iter().map(|i| (i["name"].as_str().map(str::to_owned).unwrap_or_else(|| controller_name_json(&i["controller"], role)), crate::param::list_weight(&i["weight"]).get())).collect()).unwrap_or_default()
    }
}

/// A fresh controller of type `name` for a track, built from the
/// current one: keys are kept when the new type is keyed, a constant holds
/// the current value otherwise. Constraint names are not controllers here.
pub fn convert_controller(cur: &AnyParam, role: Role, name: &str, seed: u32) -> Result<Value, String> {
    if !role.choices().iter().any(|c| c == name) {
        return Err(format!("{name} cannot drive a {} track", role.word()));
    }
    let t = crate::anim::time();
    let comps = cur.comps_at(t);
    let dims = comps.len();
    let constant = |c: &[f32]| -> Value {
        let v: Value = match (cur.ty(), c) {
            (ParamType::Vec3, c) => serde_json::json!([c[0], c[1], c[2]]),
            (ParamType::Bool, c) => Value::Bool(c[0] > 0.5),
            (ParamType::U32, c) => serde_json::json!(c[0].round().max(0.0) as u32),
            (ParamType::F32, c) => serde_json::json!(c[0]),
        };
        serde_json::json!({ "Constant": v })
    };
    let w = role.word();
    let keyed = |interp: crate::anim::Interp, linked: bool| -> Value {
        let mut k = cur.keys().cloned().unwrap_or_else(|| KeyedTracks::from_rest(cur.ty(), comps.clone()));
        if cur.keys().is_none() && !cur.is_animated() {
            k.rest = comps.clone();
        }
        for tr in &mut k.tracks {
            tr.interp = interp;
        }
        if linked {
            // Every component gets a key wherever any has one.
            let mut times: Vec<f32> = k.tracks.iter().flat_map(|t| t.keys.iter().map(|k| k.time)).collect();
            times.sort_by(f32::total_cmp);
            times.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
            let values: Vec<Vec<f32>> = times.iter().map(|tm| k.comps_at(*tm)).collect();
            let tangents = crate::anim::default_tangents();
            for (tm, v) in times.iter().zip(values) {
                for (i, tr) in k.tracks.iter_mut().enumerate() {
                    if tr.key_at(*tm).is_none() {
                        tr.set_key(*tm, v[i], tangents);
                    }
                }
            }
        }
        k.linked = linked;
        k.smooth = false;
        serde_json::json!({ "Keys": k })
    };
    let interp = |s: &str| match s {
        "TCB" => crate::anim::Interp::Tcb,
        "Linear" => crate::anim::Interp::Linear,
        _ => crate::anim::Interp::Bezier,
    };
    let cur_c = cur.controller_json();
    let is_keys = cur_c.get("Keys").is_some();
    Ok(match name {
        "Position XYZ" | "Euler XYZ" | "ScaleXYZ" => {
            if is_keys { keyed(crate::anim::Interp::Bezier, false) } else { constant(&comps) }
        }
        "On Off" => {
            if is_keys { keyed(crate::anim::Interp::Bezier, false) } else { constant(&comps) }
        }
        n if n.ends_with(" Expression") => serde_json::json!({ "Expression": crate::expr::ExprCtrl::holding(&comps) }),
        n if n.starts_with("Audio ") => {
            // Base and Target start at the current value: no change until set.
            serde_json::json!({ "Audio": crate::audio::AudioCtrl::new(comps.clone(), comps.clone()) })
        }
        "Spring" => {
            if cur_c.get("Spring").is_some() {
                return Ok(cur_c);
            }
            let AnyParam::Vec3(p) = cur else { return Err("Spring drives a position".into()) };
            serde_json::json!({ "Spring": crate::param::SpringCtrl::new(p.controller.clone()) })
        }
        "Smooth Rotation" => {
            let mut v = keyed(crate::anim::Interp::Bezier, true);
            let mut k: KeyedTracks = serde_json::from_value(v["Keys"].take()).map_err(|e| e.to_string())?;
            k.smooth = true;
            for tr in &mut k.tracks {
                for key in &mut tr.keys {
                    key.in_type = crate::anim::TangentType::Auto;
                    key.out_type = crate::anim::TangentType::Auto;
                }
            }
            serde_json::json!({ "Keys": k })
        }
        n if n.starts_with("Noise") => {
            let mut nc = crate::param::NoiseCtrl::new(seed);
            nc.strength = vec![if role == Role::Scale { 0.5 } else { 50.0 }; dims];
            if role == Role::Scale {
                // Scale noise varies around the current scale (a List entry,
                // added from zero, stays an offset).
                nc.center = comps.clone();
            }
            serde_json::json!({ "Noise": nc })
        }
        n if n.ends_with(" List") => {
            let first = controller_name_json(&cur_c, role);
            serde_json::json!({ "List": [ { "name": first, "weight": 100.0, "controller": cur_c } ] })
        }
        n => {
            let (word, _) = n.split_once(' ').unwrap_or((n, ""));
            let linked = role != Role::Float && n.ends_with(w);
            if is_keys || !cur.is_animated() {
                keyed(interp(word), linked)
            } else {
                // From Noise / List: start keyed from the current value.
                let mut k = KeyedTracks::from_rest(cur.ty(), comps.clone());
                for tr in &mut k.tracks {
                    tr.interp = interp(word);
                }
                k.linked = linked;
                k.smooth = false;
                serde_json::json!({ "Keys": k })
            }
        }
    })
}

/// Keys, at the current time, every animatable parameter of `v` whose
/// display name (as Track View lists it, e.g. "Glossiness", "Specular
/// Level") is `name`; returns how many were keyed.
pub fn key_params_named<T: serde::Serialize + serde::de::DeserializeOwned>(v: &mut T, name: &str) -> Result<usize, String> {
    let mut json = serde_json::to_value(&*v).map_err(|e| e.to_string())?;
    let mut found = Vec::new();
    walk(&json, &mut String::new(), &mut found);
    let mut n = 0;
    for (pointer, ty) in found {
        if !display_name(&pointer).eq_ignore_ascii_case(name) {
            continue;
        }
        let Some(slot) = json.pointer_mut(&pointer) else { continue };
        let Some(mut a) = AnyParam::from_json(slot, ty) else { continue };
        a.key_now();
        *slot = a.to_json();
        n += 1;
    }
    if n > 0 {
        *v = serde_json::from_value(json).map_err(|e| e.to_string())?;
    }
    Ok(n)
}

/// The value an Expression variable or Spring link reads from `track`: its
/// controller, tagged by value type (float and vector tracks only).
pub fn source_copy(scene: &Scene, track: &TrackPath) -> Option<Value> {
    let p = read(scene, track)?;
    match p {
        AnyParam::F32(_) => Some(serde_json::json!({ "F32": p.controller_json() })),
        AnyParam::Vec3(_) => Some(serde_json::json!({ "Vec3": p.controller_json() })),
        _ => None,
    }
}

/// Refreshes the source copies in a controller's JSON; true when one changed.
fn refresh_sources(scene: &Scene, v: &mut Value) -> bool {
    let mut changed = false;
    match v {
        Value::Object(m) => {
            if m.contains_key("pointer") && m.contains_key("owner") && m.contains_key("label") {
                let node = m.get("node").and_then(Value::as_u64).unwrap_or(0);
                let owner: Option<TrackOwner> = m.get("owner").and_then(|o| serde_json::from_value(o.clone()).ok());
                let pointer = m.get("pointer").and_then(Value::as_str).unwrap_or_default().to_owned();
                let copy = owner
                    .and_then(|o| list_tracks(scene, NodeId(node)).into_iter().find(|t| t.owner == o && t.pointer == pointer))
                    .and_then(|t| source_copy(scene, &t))
                    .unwrap_or(Value::Null);
                if m.get("copy") != Some(&copy) {
                    m.insert("copy".into(), copy);
                    changed = true;
                }
                return changed;
            }
            for x in m.values_mut() {
                changed |= refresh_sources(scene, x);
            }
        }
        Value::Array(a) => {
            for x in a {
                changed |= refresh_sources(scene, x);
            }
        }
        _ => {}
    }
    changed
}

/// Keeps every Expression variable and Spring link that reads another track
/// current with that track (a few passes, so chains of them settle). Costs
/// nothing while no variable reads a track. True when anything changed.
pub fn sync_sources(scene: &mut Scene) -> bool {
    if !crate::expr::any_links() {
        return false;
    }
    let mut any = false;
    for _ in 0..4 {
        let mut edits: Vec<(NodeId, TrackPath, Value)> = Vec::new();
        for node in scene.nodes() {
            for t in node_tracks(node) {
                let Some(p) = read_node(node, &t) else { continue };
                let mut c = p.controller_json();
                if refresh_sources(scene, &mut c) {
                    edits.push((node.id, t, c));
                }
            }
        }
        if edits.is_empty() {
            break;
        }
        any = true;
        for (id, t, c) in edits {
            if let Some(n) = scene.node_mut(id) {
                let _ = edit_node(n, std::slice::from_ref(&t), |_, p| {
                    let _ = p.set_controller_json(&c);
                });
            }
        }
    }
    any
}
