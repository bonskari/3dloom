//! Utilities > Follow/Bank: rotation keys that turn objects already moving
//! along a trajectory to follow it (the X axis along the motion, Z up) and,
//! with Bank, roll into its turns, as a Path constraint's Follow / Bank does.
//! Not live: each Apply Follow deletes the rotation keys in Start..End and
//! makes Samples new ones.

use crate::execute::commit;
use crate::{AppState, Command};
use glam::{EulerRot, Quat, Vec3};
use loom_scene::{Change, NodeId};
use serde_json::{json, Value};

pub fn handles(c: &Command) -> bool {
    matches!(c, Command::FollowBank { .. })
}

pub fn execute(state: &mut AppState, c: Command) -> Result<Value, String> {
    let Command::FollowBank { bank, bank_amount, smoothness, allow_upside_down, start, end, samples } = c else { unreachable!() };
    if end <= start {
        return Err("Follow/Bank: End comes before Start".into());
    }
    if samples < 2 {
        return Err("Follow/Bank: Samples is at least 2".into());
    }
    let ids: Vec<NodeId> = state.selection.iter().copied().collect();
    if ids.is_empty() {
        return Err("Follow/Bank: select the objects to follow / bank".into());
    }
    let (start, end) = (start as f32, end as f32);
    let times: Vec<f32> = (0..samples).map(|i| start + (end - start) * i as f32 / (samples - 1) as f32).collect();
    // The tangent window: one frame; the turn window grows with Smoothness.
    let turn_window = 1.0 + smoothness.clamp(0.0, 1.0) * (end - start) * 0.1;
    let mut changes = Vec::new();
    for id in ids {
        let scene = &state.scene;
        let Some(node) = scene.node(id) else { continue };
        let pos = |t: f32| scene.at_time(t, || scene.world_matrix(id).w_axis.truncate());
        let dir = |t: f32| {
            let d = pos(t + 0.5) - pos(t - 0.5);
            (d.length_squared() > 1e-12).then(|| d.normalize())
        };
        let parent_rot = |t: f32| node.parent.map_or(Quat::IDENTITY, |p| scene.at_time(t, || loom_scene::constraint::decompose(scene.world_matrix(p)).1));
        let mut eulers: Vec<(f32, Vec3)> = Vec::new();
        let mut last: Option<Vec3> = None;
        for &t in &times {
            let Some(tan) = dir(t) else { continue };
            let normal = match (dir(t - turn_window), dir(t + turn_window)) {
                (Some(a), Some(b)) => b - a,
                _ => Vec3::ZERO,
            };
            let up = if allow_upside_down && normal.length_squared() > 1e-10 { -normal.normalize() } else { Vec3::Z };
            let mut q = loom_scene::constraint::aim(tan, 0, false, up);
            if bank {
                // Roll into the turn: Bank Amount × the turn of the direction.
                let turn = Vec3::Z.cross(tan).dot(normal);
                let roll = (-bank_amount * turn * std::f32::consts::PI).clamp(-std::f32::consts::FRAC_PI_2, std::f32::consts::FRAC_PI_2);
                q = Quat::from_axis_angle(tan, roll) * q;
            }
            let local = parent_rot(t).inverse() * q;
            let (x, y, z) = local.to_euler(EulerRot::XYZ);
            let mut e = Vec3::new(x, y, z) * (180.0 / std::f32::consts::PI);
            // Keep each angle within half a turn of the previous key's.
            if let Some(p) = last {
                for k in 0..3 {
                    e[k] += ((p[k] - e[k]) / 360.0).round() * 360.0;
                }
            }
            last = Some(e);
            eulers.push((t, e));
        }
        if eulers.is_empty() {
            continue;
        }
        let mut after = node.clone();
        let tangents = loom_scene::anim::default_tangents();
        let keys = after.transform.rotation.ensure_keys().ok_or_else(|| format!("{}: its rotation controller takes no keys", node.name))?;
        for (k, tr) in keys.tracks.iter_mut().enumerate().take(3) {
            tr.keys.retain(|key| key.time < start - 1e-4 || key.time > end + 1e-4);
            for (t, e) in &eulers {
                tr.set_key(*t, e[k], tangents);
            }
        }
        if let Some(c) = crate::anim_cmds::node_change(node, &after) {
            changes.push(c);
        }
    }
    let n = changes.len();
    if n == 0 {
        return Err("Follow/Bank: the selected objects do not move over the range".into());
    }
    commit(state, "Follow/Bank", Change::Group(changes))?;
    Ok(json!({ "objects": n, "keys": samples }))
}
