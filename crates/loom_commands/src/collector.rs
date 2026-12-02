//! Animation > Parameter Collector (Alt+2): collections of rollouts of
//! parameters picked from any object's tracks, edited together (Multiple
//! Edits, Absolute / Relative), keyed (Key All / Key Selected), shown on the
//! track bar and stored on objects (Put / Link / Get from Object).

use crate::command::Command as C;
use crate::execute::{commit, commit_exact};
use crate::AppState;
use loom_scene::collector::{CollectedParam, ParamCollection, ParameterCollector};
use loom_scene::tracks::{self, TrackPath};
use loom_scene::{Change, Node, NodeId, ParamValue};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// A parameter to collect: node id and its track name ("Position X").
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParamArg {
    pub id: u64,
    pub param: String,
}

/// Collection menu > Show / Isolate (Selected) Keys in Track Bar.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CollectorTrackBar {
    pub show: bool,
    pub isolate: bool,
    pub show_selected: bool,
    pub isolate_selected: bool,
}

pub fn handles(c: &C) -> bool {
    matches!(
        c,
        C::CollectorNewCollection
            | C::CollectorDuplicateCollection
            | C::CollectorDeleteCollection
            | C::CollectorNameCollection { .. }
            | C::CollectorChooseCollection { .. }
            | C::CollectorAddParameters { .. }
            | C::CollectorSelectParameter { .. }
            | C::CollectorSelectRollout { .. }
            | C::CollectorSelect { .. }
            | C::CollectorDeleteSelected
            | C::CollectorDeleteAll
            | C::CollectorSetMode { .. }
            | C::CollectorSetValue { .. }
            | C::CollectorMoveParameters { .. }
            | C::CollectorKey { .. }
            | C::CollectorReset { .. }
            | C::CollectorNewRollout { .. }
            | C::CollectorRenameRollout { .. }
            | C::CollectorDeleteRollout { .. }
            | C::CollectorMoveRollout { .. }
            | C::CollectorRolloutOpen { .. }
            | C::CollectorSetNotes { .. }
            | C::CollectorTrackBarKeys { .. }
            | C::CollectorPutToObject { .. }
            | C::CollectorGetFromObject { .. }
            | C::CollectorRemoveFromObject { .. }
    )
}

const AXES: [(&str, &str); 3] = [("Position", "/position"), ("Rotation", "/rotation"), ("Scale", "/scale")];

/// "Position X" -> (transform pointer, component).
fn transform_axis(param: &str) -> Option<(&'static str, usize)> {
    let (track, axis) = param.rsplit_once([' ', '.'])?;
    let (_, pointer) = AXES.iter().find(|(n, _)| *n == track)?;
    let comp = ["X", "Y", "Z"].iter().position(|a| *a == axis)?;
    Some((pointer, comp))
}

/// The track (and component) a collected parameter keys on; None for a
/// parameter without an animation controller (a custom attribute).
pub fn key_track(n: &Node, param: &str) -> Option<(TrackPath, usize)> {
    let all = tracks::node_tracks(n);
    if let Some((pointer, comp)) = transform_axis(param) {
        return all.into_iter().find(|t| t.owner == tracks::TrackOwner::Transform && t.pointer == pointer).map(|t| (t, comp));
    }
    if n.custom_attributes.iter().any(|a| a.name.eq_ignore_ascii_case(param)) {
        return None;
    }
    all.into_iter().find(|t| t.ty == loom_scene::param::ParamType::F32 && t.name.eq_ignore_ascii_case(param)).map(|t| (t, 0))
}

/// Whether the parameter has a key at frame `t`.
pub fn keyed_at(n: &Node, param: &str, t: f32) -> bool {
    key_track(n, param)
        .and_then(|(tr, c)| tracks::read_node(n, &tr).and_then(|p| p.keys().map(|k| k.tracks.get(c).is_some_and(|x| x.key_at(t).is_some()))))
        .unwrap_or(false)
}

/// The key times of the parameter's own component.
pub fn key_times(n: &Node, param: &str) -> Vec<f32> {
    key_track(n, param)
        .and_then(|(tr, c)| tracks::read_node(n, &tr).and_then(|p| p.keys().and_then(|k| k.tracks.get(c).map(|x| x.keys.iter().map(|k| k.time).collect()))))
        .unwrap_or_default()
}

/// "float", "integer" or "boolean": Multiple Edits changes parameters of the same kind.
pub fn kind(n: &Node, param: &str) -> &'static str {
    if let Some(a) = n.custom_attributes.iter().find(|a| a.name.eq_ignore_ascii_case(param)) {
        return match a.attr_type.as_str() {
            "integer" => "integer",
            "boolean" => "boolean",
            _ => "float",
        };
    }
    if transform_axis(param).is_none() {
        match n.object.parameters().into_iter().find(|(k, _)| k.eq_ignore_ascii_case(param)).map(|(_, v)| v) {
            Some(ParamValue::Int(_)) => return "integer",
            Some(ParamValue::Bool(_)) => return "boolean",
            _ => {}
        }
    }
    "float"
}

/// The parameter's value now (the custom attribute's range clamps it).
pub fn value(scene: &loom_scene::Scene, p: &CollectedParam) -> Option<f32> {
    crate::extras::read_node_wire_param(scene, p.node, &p.param)
}

/// Sets one parameter on a working copy of its node (under Auto Key, as the
/// spinner would).
fn set_on_node(m: &mut Node, param: &str, v: f32) {
    if let Some((pointer, c)) = transform_axis(param) {
        let p = match pointer {
            "/position" => &mut m.transform.position,
            "/rotation" => &mut m.transform.rotation,
            _ => &mut m.transform.scale,
        };
        let mut x = p.get();
        x[c] = v;
        if x != p.get() {
            p.set(x);
        }
        return;
    }
    if let Some(a) = m.custom_attributes.iter_mut().find(|a| a.name.eq_ignore_ascii_case(param)) {
        a.value = v.clamp(a.min.min(a.max), a.min.max(a.max));
        return;
    }
    if m.object.parameters().iter().any(|(k, _)| k.eq_ignore_ascii_case(param)) {
        let mut obj = m.object.clone();
        if obj.set_parameter(param, v as f64).is_ok() {
            m.object = obj;
            return;
        }
    }
    if let Some((t, _)) = key_track(m, param) {
        let _ = tracks::edit_node(m, std::slice::from_ref(&t), |_, a| {
            if let tracks::AnyParam::F32(p) = a {
                p.set(v);
            }
        });
    }
}

/// The changes that turn `before` into `after`.
fn node_diff(before: &Node, after: Node) -> Vec<Change> {
    let id = before.id;
    let mut out = Vec::new();
    if after.transform != before.transform {
        out.push(Change::SetTransform { id, before: before.transform.clone(), after: after.transform.clone() });
    }
    let props = after.props();
    if props != before.props() {
        out.push(Change::SetNodeProps { id, before: Box::new(before.props()), after: Box::new(props) });
    }
    if after.object != before.object {
        out.push(Change::ReplaceObject { id, before: Box::new(before.object.clone()), after: Box::new(after.object) });
    }
    if after.modifiers != before.modifiers {
        out.push(Change::SetStack { id, before: before.modifiers.clone(), after: after.modifiers });
    }
    if after.constraints != before.constraints {
        out.push(Change::SetConstraints { id, before: Box::new(before.constraints.clone()), after: Box::new(after.constraints) });
    }
    if after.visibility != before.visibility {
        out.push(Change::SetVisibility { id, before: before.visibility.clone(), after: after.visibility });
    }
    out
}

/// Sets several parameters (several may sit on one node) as one change.
fn write_values(state: &AppState, values: &[(CollectedParam, f32)]) -> Vec<Change> {
    let mut by_node: BTreeMap<NodeId, Vec<(&str, f32)>> = BTreeMap::new();
    for (p, v) in values {
        by_node.entry(p.node).or_default().push((&p.param, *v));
    }
    let mut out = Vec::new();
    for (id, list) in by_node {
        let Some(n) = state.scene.node(id) else { continue };
        let mut m = n.clone();
        for (param, v) in list {
            set_on_node(&mut m, param, v);
        }
        out.extend(node_diff(n, m));
    }
    out
}

fn current(state: &AppState) -> Result<&ParamCollection, String> {
    state.scene.collector.current().ok_or_else(|| "no collection".into())
}

fn param_at(state: &AppState, rollout: u32, index: u32) -> Result<CollectedParam, String> {
    current(state)?.rollouts.get(rollout as usize).and_then(|r| r.params.get(index as usize)).cloned().ok_or_else(|| "no such parameter".into())
}

/// Commits a new collector; Link to Object keeps the linked object's copy current.
fn commit_collector(state: &mut AppState, label: &str, after: ParameterCollector) -> Result<Value, String> {
    if after == state.scene.collector {
        return Ok(json!({ "changed": false }));
    }
    let mut changes = vec![Change::SetCollector { before: Box::new(state.scene.collector.clone()), after: Box::new(after.clone()) }];
    if let (Some(link), Some(c)) = (after.link, after.current()) {
        if let Some(n) = state.scene.node(link) {
            let before = n.props();
            let mut props = before.clone();
            store_on(&state.scene, &mut props.collections, c);
            if props != before {
                changes.push(Change::SetNodeProps { id: link, before: Box::new(before), after: Box::new(props) });
            }
        }
    }
    commit(state, label, Change::Group(changes))?;
    Ok(json!({ "changed": true }))
}

/// Stores a copy of `c` in an object's collections (replacing the copy of
/// the same name, an unnamed one the unnamed copy), naming each parameter's object for Get from Object.
fn store_on(scene: &loom_scene::Scene, stored: &mut Vec<ParamCollection>, c: &ParamCollection) {
    let mut copy = c.clone();
    for p in copy.params_mut() {
        p.object = scene.node(p.node).map(|n| n.name.clone()).unwrap_or_default();
    }
    match stored.iter().position(|s| s.name == copy.name) {
        Some(i) => stored[i] = copy,
        None => stored.push(copy),
    }
}

/// Edits the current collection and commits it.
fn edit(state: &mut AppState, label: &str, f: impl FnOnce(&mut ParamCollection) -> Result<(), String>) -> Result<Value, String> {
    let mut after = state.scene.collector.clone();
    f(after.current_mut())?;
    commit_collector(state, label, after)
}

/// The parameters an operation covers: all, or the selected ones.
fn targets(state: &AppState, all: bool) -> Vec<CollectedParam> {
    state.scene.collector.current().map(|c| c.params().filter(|p| all || p.selected).filter(|p| state.scene.node(p.node).is_some()).cloned().collect()).unwrap_or_default()
}

fn named(state: &AppState) -> Result<(), String> {
    if state.scene.collector.current().is_none_or(|c| c.name.is_empty()) {
        return Err("enter a name for the collection first".into());
    }
    Ok(())
}

pub fn execute(state: &mut AppState, cmd: C) -> Result<Value, String> {
    match cmd {
        C::CollectorNewCollection => {
            named(state)?;
            let mut after = state.scene.collector.clone();
            after.switch_to(ParamCollection::default());
            commit_collector(state, "New Collection", after)
        }
        C::CollectorDuplicateCollection => {
            named(state)?;
            let mut after = state.scene.collector.clone();
            let copy = ParamCollection { name: String::new(), ..after.current_mut().clone() };
            after.switch_to(copy);
            commit_collector(state, "Duplicate Collection", after)
        }
        C::CollectorDeleteCollection => {
            named(state)?;
            let mut after = state.scene.collector.clone();
            after.collections.remove(after.current);
            after.current = after.collections.len();
            after.current_mut();
            commit_collector(state, "Delete Collection", after)
        }
        C::CollectorNameCollection { name } => {
            let name = name.trim().to_owned();
            if name.is_empty() {
                return Err("the name is empty".into());
            }
            let mut after = state.scene.collector.clone();
            let cur = after.current_mut();
            if cur.name.is_empty() {
                cur.name = name;
            } else if cur.name != name {
                // Editing a shown name and pressing Enter duplicates the collection under it.
                let copy = ParamCollection { name, ..cur.clone() };
                after.collections.push(copy);
                after.current = after.collections.len() - 1;
            }
            commit_collector(state, "Collection Name", after)
        }
        C::CollectorChooseCollection { index } => {
            let mut after = state.scene.collector.clone();
            after.choose(index as usize)?;
            commit_collector(state, "Choose Collection", after)
        }
        C::CollectorAddParameters { params, new_rollout } => {
            for p in &params {
                let n = state.scene.node(NodeId(p.id)).ok_or_else(|| format!("no node {}", p.id))?;
                if !crate::extras::reaction_parameters(n).iter().any(|x| *x == p.param) {
                    return Err(format!("{} has no single-value parameter {:?}", n.name, p.param));
                }
            }
            if params.is_empty() {
                return Err("pick parameters to add".into());
            }
            edit(state, "Add Parameters", |c| {
                let r = if new_rollout { c.new_rollout() } else { c.selected_rollout.filter(|r| *r < c.rollouts.len()).ok_or("select a rollout first")? };
                for p in params {
                    c.rollouts[r].add(CollectedParam::new(NodeId(p.id), p.param));
                }
                Ok(())
            })
        }
        // Selecting is not an undo step.
        C::CollectorSelectParameter { rollout, index, on } => {
            let c = state.scene.collector.current_mut();
            let p = c.rollouts.get_mut(rollout as usize).and_then(|r| r.params.get_mut(index as usize)).ok_or("no such parameter")?;
            p.selected = on.unwrap_or(!p.selected);
            Ok(json!({ "selected": p.selected }))
        }
        C::CollectorSelectRollout { rollout } => {
            let c = state.scene.collector.current_mut();
            if rollout as usize >= c.rollouts.len() {
                return Err("no such rollout".into());
            }
            c.selected_rollout = if c.selected_rollout == Some(rollout as usize) { None } else { Some(rollout as usize) };
            Ok(json!({ "selected_rollout": c.selected_rollout }))
        }
        C::CollectorSelect { mode } => {
            let c = state.scene.collector.current_mut();
            match mode.as_str() {
                "all" => c.params_mut().for_each(|p| p.selected = true),
                "rollout" => {
                    let r = c.selected_rollout.and_then(|r| c.rollouts.get_mut(r)).ok_or("select a rollout first")?;
                    r.params.iter_mut().for_each(|p| p.selected = true);
                }
                "none" => c.params_mut().for_each(|p| p.selected = false),
                "invert" => c.params_mut().for_each(|p| p.selected = !p.selected),
                _ => return Err("mode is all, rollout, none or invert".into()),
            }
            Ok(json!({ "selected": c.selected().count() }))
        }
        C::CollectorDeleteSelected => edit(state, "Delete Selected", |c| {
            c.delete_selected();
            Ok(())
        }),
        C::CollectorDeleteAll => edit(state, "Delete All", |c| {
            c.delete_all();
            Ok(())
        }),
        C::CollectorSetMode { multiple_edits, relative } => {
            if let Some(m) = multiple_edits {
                state.collector_multiple_edits = m;
            }
            if let Some(r) = relative {
                state.collector_relative = r;
            }
            Ok(json!({ "multiple_edits": state.collector_multiple_edits, "relative": state.collector_relative }))
        }
        C::CollectorSetValue { rollout, index, value: v } => {
            let p = param_at(state, rollout, index)?;
            let n = state.scene.node(p.node).ok_or("the parameter's object is gone")?;
            let k = kind(n, &p.param);
            let old = value(&state.scene, &p).ok_or("the parameter is gone")?;
            // Relative: the value typed is added; other value types are always absolute.
            let rel = state.collector_relative && k != "boolean";
            let new = if rel { old + v } else { v };
            let delta = new - old;
            let mut values = vec![(p.clone(), new)];
            // Multiple Edits: the selected parameters of the same kind change by the same amount.
            if state.collector_multiple_edits {
                for q in targets(state, false) {
                    if q.node == p.node && q.param == p.param {
                        continue;
                    }
                    let Some(qn) = state.scene.node(q.node) else { continue };
                    if kind(qn, &q.param) != k {
                        continue;
                    }
                    let Some(qv) = value(&state.scene, &q) else { continue };
                    values.push((q, if k == "boolean" { new } else { qv + delta }));
                }
            }
            let changes = write_values(state, &values);
            if changes.is_empty() {
                return Ok(json!({ "changed": false }));
            }
            commit(state, "Parameter Collector", Change::Group(changes))?;
            Ok(json!({ "value": value(&state.scene, &p) }))
        }
        C::CollectorMoveParameters { direction } => {
            let label = match direction.as_str() {
                "up" | "down" => "Move Parameters",
                "up_rollout" | "down_rollout" => "Move By Rollout",
                _ => return Err("direction is up, down, up_rollout or down_rollout".into()),
            };
            edit(state, label, |c| {
                match direction.as_str() {
                    "up" => c.move_selected(true),
                    "down" => c.move_selected(false),
                    "up_rollout" => c.move_selected_by_rollout(true),
                    _ => c.move_selected_by_rollout(false),
                }
                Ok(())
            })
        }
        C::CollectorKey { all } => {
            if !state.auto_key {
                return Err("Key All / Key Selected need Auto Key on".into());
            }
            let mut by_node: BTreeMap<NodeId, Vec<String>> = BTreeMap::new();
            for p in targets(state, all) {
                by_node.entry(p.node).or_default().push(p.param);
            }
            let mut changes = Vec::new();
            for (id, params) in by_node {
                let Some(n) = state.scene.node(id) else { continue };
                let mut m = n.clone();
                for param in params {
                    if let Some((t, c)) = key_track(&m, &param) {
                        let _ = tracks::edit_node(&mut m, std::slice::from_ref(&t), |_, a| a.key_comp(c));
                    }
                }
                changes.extend(node_diff(n, m));
            }
            if changes.is_empty() {
                return Ok(json!({ "keyed": 0 }));
            }
            let count = changes.len();
            commit_exact(state, if all { "Key All" } else { "Key Selected" }, Change::Group(changes))?;
            Ok(json!({ "keyed": count }))
        }
        C::CollectorReset { all } => {
            // Numeric parameters go to 0; a check box keeps its value.
            let values: Vec<(CollectedParam, f32)> = targets(state, all).into_iter().filter(|p| state.scene.node(p.node).is_some_and(|n| kind(n, &p.param) != "boolean")).map(|p| (p, 0.0)).collect();
            let changes = write_values(state, &values);
            if changes.is_empty() {
                return Ok(json!({ "changed": false }));
            }
            commit(state, if all { "Reset All" } else { "Reset Selected" }, Change::Group(changes))?;
            Ok(json!({ "changed": true }))
        }
        C::CollectorNewRollout { selected_parameters } => edit(state, "New Rollout", |c| {
            let copies: Vec<CollectedParam> = if selected_parameters { c.selected().cloned().collect() } else { Vec::new() };
            let r = c.new_rollout();
            for p in copies {
                c.rollouts[r].add(p);
            }
            Ok(())
        }),
        C::CollectorRenameRollout { name } => edit(state, "Rename Rollout", |c| {
            let r = c.selected_rollout.and_then(|r| c.rollouts.get_mut(r)).ok_or("select a rollout first")?;
            r.name = name;
            Ok(())
        }),
        C::CollectorDeleteRollout { move_to } => {
            let to = match move_to.as_deref() {
                None => None,
                Some("up") => Some(true),
                Some("down") => Some(false),
                Some(_) => return Err("move_to is up or down".into()),
            };
            edit(state, "Delete Rollout", |c| {
                let r = c.selected_rollout.ok_or("select a rollout first")?;
                c.delete_rollout(r, to)
            })
        }
        C::CollectorMoveRollout { from, to } => edit(state, "Move Rollout", |c| c.move_rollout(from as usize, to as usize)),
        C::CollectorRolloutOpen { rollout, open } => {
            let c = state.scene.collector.current_mut();
            c.rollouts.get_mut(rollout as usize).ok_or("no such rollout")?.open = open;
            Ok(json!({ "open": open }))
        }
        C::CollectorSetNotes { rollout, index, display_name, url, notes } => {
            let one = match (rollout, index) {
                (Some(r), Some(i)) => Some((r as usize, i as usize)),
                (None, None) => None,
                _ => return Err("give both rollout and index, or neither for the selected parameters".into()),
            };
            edit(state, "Parameter Notes", |c| {
                let mut hit = false;
                for (ri, r) in c.rollouts.iter_mut().enumerate() {
                    for (pi, p) in r.params.iter_mut().enumerate() {
                        if one.map_or(p.selected, |o| o == (ri, pi)) {
                            hit = true;
                            if let Some(d) = &display_name {
                                p.display_name = d.trim().to_owned();
                            }
                            if let Some(u) = &url {
                                p.url = u.clone();
                            }
                            if let Some(n) = &notes {
                                p.notes = n.clone();
                            }
                        }
                    }
                }
                if hit {
                    Ok(())
                } else {
                    Err("no parameter to take the notes".into())
                }
            })
        }
        C::CollectorTrackBarKeys { option, on } => {
            let t = &mut state.collector_track_bar;
            match option.as_str() {
                "show" => t.show = on,
                "isolate" => t.isolate = on,
                "show_selected" => t.show_selected = on,
                "isolate_selected" => t.isolate_selected = on,
                _ => return Err("option is show, isolate, show_selected or isolate_selected".into()),
            }
            Ok(json!({ "option": option, "on": on }))
        }
        C::CollectorPutToObject { id, link } => {
            let id = NodeId(id);
            let n = state.scene.node(id).ok_or("no such object")?;
            let c = state.scene.collector.current().filter(|c| !c.rollouts.is_empty()).ok_or("the collection is empty")?.clone();
            let before = n.props();
            let mut props = before.clone();
            store_on(&state.scene, &mut props.collections, &c);
            let mut changes = Vec::new();
            if props != before {
                changes.push(Change::SetNodeProps { id, before: Box::new(before), after: Box::new(props) });
            }
            // Only one object holds the live link.
            if link && state.scene.collector.link != Some(id) {
                let mut after = state.scene.collector.clone();
                after.link = Some(id);
                changes.push(Change::SetCollector { before: Box::new(state.scene.collector.clone()), after: Box::new(after) });
            }
            if changes.is_empty() {
                return Ok(json!({ "changed": false }));
            }
            commit(state, if link { "Link to Object" } else { "Put to Object" }, Change::Group(changes))?;
            Ok(json!({ "stored": state.scene.node(id).map(|n| n.collections.len()) }))
        }
        C::CollectorGetFromObject { id, index } => {
            let n = state.scene.node(NodeId(id)).ok_or("no such object")?;
            let mut c = n.collections.get(index as usize).ok_or("the object holds no such collection")?.clone();
            // The objects are found by name: their ids differ in a merged scene.
            for p in c.params_mut() {
                if let Some(found) = state.scene.nodes().find(|x| !p.object.is_empty() && x.name == p.object) {
                    p.node = found.id;
                }
                p.object.clear();
            }
            let mut after = state.scene.collector.clone();
            match after.collections.iter().position(|x| !c.name.is_empty() && x.name == c.name) {
                Some(i) => {
                    after.collections[i] = c;
                    after.choose(i)?;
                }
                None => after.switch_to(c),
            }
            commit_collector(state, "Get from Object", after)
        }
        C::CollectorRemoveFromObject { id, index } => {
            let id = NodeId(id);
            let n = state.scene.node(id).ok_or("no such object")?;
            if index as usize >= n.collections.len() {
                return Err("the object holds no such collection".into());
            }
            let before = n.props();
            let mut props = before.clone();
            props.collections.remove(index as usize);
            let mut changes = vec![Change::SetNodeProps { id, before: Box::new(before), after: Box::new(props) }];
            if state.scene.collector.link == Some(id) {
                let mut after = state.scene.collector.clone();
                after.link = None;
                changes.push(Change::SetCollector { before: Box::new(state.scene.collector.clone()), after: Box::new(after) });
            }
            commit(state, "Remove from Object", Change::Group(changes))?;
            Ok(json!({ "removed": index }))
        }
        _ => Err("not a Parameter Collector command".into()),
    }
}
