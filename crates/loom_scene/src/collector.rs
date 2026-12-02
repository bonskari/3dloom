//! Animation > Parameter Collector: named collections of rollouts holding
//! parameters picked from any object's tracks, saved with the scene. A
//! collection can also be stored on an object (Put / Link to Object) so it
//! travels with the object into other scenes.

use crate::node::NodeId;
use serde::{Deserialize, Serialize};

fn yes() -> bool {
    true
}

/// One collected parameter: a node's track by its name ("Position X",
/// "Bend / Angle", a custom attribute), with the Notes dialog's texts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CollectedParam {
    pub node: NodeId,
    pub param: String,
    /// The object's name when the collection was put to an object; Get
    /// from Object finds the object by it (ids differ in another scene).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub object: String,
    /// Notes > Parameter Name: the name shown instead of `param` (empty: `param`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub display_name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub url: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notes: String,
    /// The Select Parameter check button.
    #[serde(default)]
    pub selected: bool,
}

impl CollectedParam {
    pub fn new(node: NodeId, param: impl Into<String>) -> Self {
        Self { node, param: param.into(), object: String::new(), display_name: String::new(), url: String::new(), notes: String::new(), selected: false }
    }

    /// The name the collector shows.
    pub fn shown_name(&self) -> &str {
        if self.display_name.is_empty() {
            &self.param
        } else {
            &self.display_name
        }
    }

    fn same(&self, o: &Self) -> bool {
        self.node == o.node && self.param == o.param
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CollectorRollout {
    pub name: String,
    /// Expanded (a click on the title bar collapses it).
    #[serde(default = "yes")]
    pub open: bool,
    #[serde(default)]
    pub params: Vec<CollectedParam>,
}

impl CollectorRollout {
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into(), open: true, params: Vec::new() }
    }

    /// Adds `p` unless the rollout already holds the same parameter.
    pub fn add(&mut self, p: CollectedParam) {
        if !self.params.iter().any(|x| x.same(&p)) {
            self.params.push(p);
        }
    }
}

/// A collection: its name (empty until one is entered) and rollouts.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ParamCollection {
    pub name: String,
    pub rollouts: Vec<CollectorRollout>,
    /// The one selected rollout (its bar under the title).
    pub selected_rollout: Option<usize>,
}

impl ParamCollection {
    /// "Parameters N" for a new rollout: the first N from the rollout count
    /// up that no rollout uses.
    pub fn next_rollout_name(&self) -> String {
        let mut n = self.rollouts.len() + 1;
        loop {
            let name = format!("Parameters {n}");
            if !self.rollouts.iter().any(|r| r.name == name) {
                return name;
            }
            n += 1;
        }
    }

    /// Adds a new empty rollout, selected; returns its index.
    pub fn new_rollout(&mut self) -> usize {
        let name = self.next_rollout_name();
        self.rollouts.push(CollectorRollout::new(name));
        let i = self.rollouts.len() - 1;
        self.selected_rollout = Some(i);
        i
    }

    pub fn params(&self) -> impl Iterator<Item = &CollectedParam> {
        self.rollouts.iter().flat_map(|r| r.params.iter())
    }

    pub fn params_mut(&mut self) -> impl Iterator<Item = &mut CollectedParam> {
        self.rollouts.iter_mut().flat_map(|r| r.params.iter_mut())
    }

    pub fn selected(&self) -> impl Iterator<Item = &CollectedParam> {
        self.params().filter(|p| p.selected)
    }

    pub fn delete_selected(&mut self) {
        for r in &mut self.rollouts {
            r.params.retain(|p| !p.selected);
        }
    }

    pub fn delete_all(&mut self) {
        self.rollouts.clear();
        self.selected_rollout = None;
    }

    /// Move Up / Move Down: each selected parameter one place within its rollout.
    pub fn move_selected(&mut self, up: bool) {
        for r in &mut self.rollouts {
            let n = r.params.len();
            let order: Vec<usize> = if up { (1..n).collect() } else { (0..n.saturating_sub(1)).rev().collect() };
            for i in order {
                let j = if up { i - 1 } else { i + 1 };
                if r.params[i].selected && !r.params[j].selected {
                    r.params.swap(i, j);
                }
            }
        }
    }

    /// Move Up / Down By Rollout: the selected parameters go to the end of
    /// the rollout above / below; one that is already there is just deleted.
    pub fn move_selected_by_rollout(&mut self, up: bool) {
        let n = self.rollouts.len();
        let order: Vec<usize> = if up { (1..n).collect() } else { (0..n.saturating_sub(1)).rev().collect() };
        for i in order {
            let j = if up { i - 1 } else { i + 1 };
            let moving: Vec<CollectedParam> = self.rollouts[i].params.iter().filter(|p| p.selected).cloned().collect();
            self.rollouts[i].params.retain(|p| !p.selected);
            for p in moving {
                self.rollouts[j].add(p);
            }
        }
    }

    /// Delete Rollout (Move Up / Move Down: its parameters go to the
    /// rollout above / below first).
    pub fn delete_rollout(&mut self, i: usize, move_to: Option<bool>) -> Result<(), String> {
        if i >= self.rollouts.len() {
            return Err("no such rollout".into());
        }
        let r = self.rollouts.remove(i);
        if let Some(up) = move_to {
            let j = if up { i.checked_sub(1) } else { (i < self.rollouts.len()).then_some(i) };
            let j = j.ok_or(if up { "no rollout above" } else { "no rollout below" })?;
            for p in r.params {
                self.rollouts[j].add(p);
            }
        }
        self.selected_rollout = match self.selected_rollout {
            Some(s) if s == i => None,
            Some(s) if s > i => Some(s - 1),
            s => s,
        };
        Ok(())
    }

    /// Drags rollout `from` to position `to`.
    pub fn move_rollout(&mut self, from: usize, to: usize) -> Result<(), String> {
        if from >= self.rollouts.len() {
            return Err("no such rollout".into());
        }
        let to = to.min(self.rollouts.len() - 1);
        let mut order: Vec<usize> = (0..self.rollouts.len()).collect();
        let x = order.remove(from);
        order.insert(to, x);
        let r = self.rollouts.remove(from);
        self.rollouts.insert(to, r);
        self.selected_rollout = self.selected_rollout.and_then(|s| order.iter().position(|k| *k == s));
        Ok(())
    }
}

/// The scene's collections, the current one, and the object a collection
/// is linked to (Link to Object keeps its stored copy up to date).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ParameterCollector {
    pub collections: Vec<ParamCollection>,
    pub current: usize,
    pub link: Option<NodeId>,
}

impl ParameterCollector {
    pub fn current(&self) -> Option<&ParamCollection> {
        self.collections.get(self.current)
    }

    /// The current collection (an empty unnamed one when there is none).
    pub fn current_mut(&mut self) -> &mut ParamCollection {
        if self.current >= self.collections.len() {
            self.collections.push(ParamCollection::default());
            self.current = self.collections.len() - 1;
        }
        &mut self.collections[self.current]
    }

    /// Makes `c` current. An unnamed current collection is dropped (only
    /// named ones can be chosen again from the list).
    pub fn switch_to(&mut self, c: ParamCollection) {
        if self.current().is_some_and(|x| x.name.is_empty()) {
            self.collections.remove(self.current);
        }
        self.collections.push(c);
        self.current = self.collections.len() - 1;
    }

    /// Chooses the existing collection `i` from the list.
    pub fn choose(&mut self, i: usize) -> Result<(), String> {
        if i >= self.collections.len() {
            return Err("no such collection".into());
        }
        if i != self.current && self.current().is_some_and(|x| x.name.is_empty()) {
            self.collections.remove(self.current);
            self.current = if i > self.current { i - 1 } else { i };
        } else {
            self.current = i;
        }
        Ok(())
    }
}
