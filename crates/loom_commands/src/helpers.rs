//! Standard helpers beyond Dummy / Point: Tape, Protractor, Compass and Grid
//! (the active grid is the construction plane), the line art every helper
//! draws in the viewports, and Tools > Measure Distance.

use crate::execute::commit;
use crate::snap::Plane;
use crate::state::{AppState, PickMode};
use crate::Command;
use glam::{Mat4, Vec3};
use loom_scene::{Change, Node, NodeId, ObjectKind};
use serde_json::{json, Value};
use std::collections::BTreeSet;

/// Wire colour of new helpers.
pub const HELPER_COLOR: [u8; 3] = [120, 200, 120];
/// Size of a tape target's box.
pub const TAPE_TARGET_SIZE: f32 = 2.0;

fn missing(id: NodeId) -> String {
    format!("no node {}", id.0)
}

/// Creates Tape## at `position` and Tape##.Target at `target`; the tape
/// aims its -Z at the target through a LookAt constraint.
pub fn create_tape(state: &mut AppState, position: Vec3, target: Vec3) -> Result<Value, String> {
    let name = state.scene.next_name("Tape");
    let id = NodeId(state.scene.next_id());
    let tid = NodeId(id.0 + 1);
    let mut node = Node::new(&name, ObjectKind::tape(tid));
    node.transform.position.set(position);
    node.wire_color = HELPER_COLOR;
    node.constraints.rotation = Some(crate::camera::look_at_target(tid));
    let mut t = Node::new(&format!("{name}.Target"), ObjectKind::dummy(TAPE_TARGET_SIZE));
    t.transform.position.set(target);
    t.wire_color = HELPER_COLOR;
    commit(state, "Create Tape", Change::Group(vec![Change::AddNode(node), Change::AddNode(t)]))?;
    state.selection = BTreeSet::from([id]);
    state.sub_selection.clear();
    Ok(json!({ "id": id.0, "target": tid.0 }))
}

/// The other end of a tape: a tape's target, or the tape that targets `id`.
pub fn tape_partner(state: &AppState, id: NodeId) -> Option<NodeId> {
    if let Some(ObjectKind::Tape { target: Some(t), .. }) = state.scene.node(id).map(|n| &n.object) {
        return Some(*t);
    }
    state.scene.nodes().find(|n| matches!(n.object, ObjectKind::Tape { target: Some(t), .. } if t == id)).map(|n| n.id)
}

fn pivot(state: &AppState, id: NodeId) -> Vec3 {
    state.scene.world_matrix(id).w_axis.truncate()
}

/// A tape's start and the end of its line: the target, or Specify Length
/// along the direction to it.
pub fn tape_ends(state: &AppState, id: NodeId) -> Option<(Vec3, Vec3)> {
    let ObjectKind::Tape { target, specify_length, length } = &state.scene.node(id)?.object else { return None };
    let start = pivot(state, id);
    let end = match target.filter(|t| state.scene.node(*t).is_some()) {
        Some(t) => pivot(state, t),
        None => start - state.scene.world_matrix(id).z_axis.truncate().normalize_or_zero() * length.get(),
    };
    if specify_length.get() {
        let dir = (end - start).normalize_or(-state.scene.world_matrix(id).z_axis.truncate().normalize_or_zero());
        return Some((start, start + dir * length.get()));
    }
    Some((start, end))
}

/// The angle in degrees at the protractor between the pivots of its two
/// objects (None until both are picked).
pub fn protractor_angle(state: &AppState, id: NodeId) -> Option<f32> {
    let ObjectKind::Protractor { object1, object2 } = &state.scene.node(id)?.object else { return None };
    let (a, b) = (object1.filter(|n| state.scene.node(*n).is_some())?, object2.filter(|n| state.scene.node(*n).is_some())?);
    let at = pivot(state, id);
    let (u, v) = ((pivot(state, a) - at).normalize_or_zero(), (pivot(state, b) - at).normalize_or_zero());
    if u == Vec3::ZERO || v == Vec3::ZERO {
        return Some(0.0);
    }
    Some(u.dot(v).clamp(-1.0, 1.0).acos().to_degrees())
}

fn name_of(state: &AppState, id: Option<NodeId>) -> Value {
    id.and_then(|n| state.scene.node(n)).map(|n| Value::from(n.name.clone())).unwrap_or(Value::Null)
}

/// Read-only values a helper's rollout shows: a tape's Length and World
/// Space Angles, a protractor's object names and Angle.
pub fn readout(state: &AppState, id: NodeId) -> Result<Value, String> {
    let node = state.scene.node(id).ok_or_else(|| missing(id))?;
    match &node.object {
        ObjectKind::Tape { .. } => {
            let (a, b) = tape_ends(state, id).ok_or("not a tape")?;
            let d = (b - a).normalize_or_zero();
            let to_axis = [Vec3::X, Vec3::Y, Vec3::Z].map(|ax| if d == Vec3::ZERO { 0.0 } else { d.dot(ax).clamp(-1.0, 1.0).acos().to_degrees() });
            // XY, YZ, ZX planes have normals Z, X, Y.
            let to_plane = [Vec3::Z, Vec3::X, Vec3::Y].map(|n| d.dot(n).abs().clamp(0.0, 1.0).asin().to_degrees());
            Ok(json!({ "length": (b - a).length(), "to_axis": to_axis, "to_plane": to_plane }))
        }
        ObjectKind::Protractor { object1, object2 } => Ok(json!({
            "angle": protractor_angle(state, id),
            "object1": name_of(state, *object1),
            "object2": name_of(state, *object2),
        })),
        _ => Err(format!("{} is not a Tape or Protractor", node.name)),
    }
}

/// Sets Pick Object 1 / 2 of a protractor (`object` None clears it).
pub fn set_protractor_object(state: &mut AppState, id: NodeId, which: u32, object: Option<NodeId>) -> Result<Value, String> {
    let node = state.scene.node(id).ok_or_else(|| missing(id))?;
    let mut after = node.object.clone();
    let ObjectKind::Protractor { object1, object2 } = &mut after else { return Err(format!("{} is not a Protractor", node.name)) };
    if let Some(o) = object {
        state.scene.node(o).ok_or_else(|| missing(o))?;
        if o == id {
            return Err("pick another object than the protractor".into());
        }
    }
    match which {
        1 => *object1 = object,
        2 => *object2 = object,
        _ => return Err("which is 1 or 2".into()),
    }
    let before = Box::new(node.object.clone());
    commit(state, &format!("Pick Object {which}"), Change::ReplaceObject { id, before, after: Box::new(after) })?;
    readout(state, id)
}

impl AppState {
    /// The activated grid object (None: the home grid), if it still exists.
    pub fn active_grid(&self) -> Option<NodeId> {
        self.active_grid.filter(|g| self.scene.node(*g).is_some_and(|n| matches!(n.object, ObjectKind::Grid { .. })))
    }

    /// The construction plane objects are built on and grid snaps use, as
    /// (origin, u, v, normal): the active grid's displayed plane in every
    /// viewport, else the home grid plane of the viewport's view.
    pub fn construction_plane(&self, viewport: usize) -> Plane {
        if let Some((o, u, v, n)) = self.active_grid().and_then(|g| grid_plane(self, g)) {
            return (o, u, v, n);
        }
        let kind = self.viewports[viewport.min(self.viewports.len().saturating_sub(1))].kind;
        let (u, v, n) = kind.construction_plane();
        (Vec3::ZERO, u, v, n)
    }

    /// Grid spacing of the active grid (the home grid's spacing without one).
    pub fn grid_spacing(&self) -> f32 {
        match self.active_grid().and_then(|g| self.scene.node(g)).map(|n| &n.object) {
            Some(ObjectKind::Grid { spacing, .. }) => spacing.get(),
            _ => self.home_grid.spacing,
        }
    }
}

/// A grid object's displayed plane in world space (origin, u, v, normal).
pub fn grid_plane(state: &AppState, id: NodeId) -> Option<Plane> {
    let ObjectKind::Grid { plane, .. } = &state.scene.node(id)?.object else { return None };
    let world = state.scene.world_matrix(id);
    let (lu, lv) = loom_scene::node::grid_plane_axes(plane.get());
    let u = world.transform_vector3(lu).normalize_or_zero();
    let v = world.transform_vector3(lv).normalize_or_zero();
    Some((world.w_axis.truncate(), u, v, u.cross(v).normalize_or_zero()))
}

/// How a helper line is coloured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineKind {
    /// The object (wire) colour; white when selected.
    Wire,
    /// The Target Line colour (Protractor's line to object 1).
    Target,
    /// Axis Tripod lines: X red, Y green, Z blue.
    Axis(u8),
    /// An active grid's lines and its main axes.
    GridMinor,
    GridMajor,
    /// A fixed sRGB colour (biped footsteps: left blue, right green).
    Rgb([u8; 3]),
}

/// The lines a helper draws in the viewports (world space). `units_per_px`
/// gives world units per pixel at a point (Point > Constant Screen Size).
pub fn helper_lines(state: &AppState, id: NodeId, units_per_px: &dyn Fn(Vec3) -> f32) -> Vec<(Vec3, Vec3, LineKind)> {
    let Some(node) = state.scene.node(id) else { return Vec::new() };
    let world = state.scene.world_matrix(id);
    let mut out = Vec::new();
    match &node.object {
        ObjectKind::Point { size, axis_tripod, cross, box_, center_marker, constant_screen_size, .. } => {
            let origin = world.w_axis.truncate();
            // Unscaled axes: the point keeps its size under object scale.
            let (_, rot, _) = world.to_scale_rotation_translation();
            let s = if constant_screen_size.get() { size.get() * units_per_px(origin) } else { size.get() };
            let h = s * 0.5;
            let at = |p: Vec3| origin + rot * p;
            let mut seg = |a: Vec3, b: Vec3, k: LineKind| out.push((at(a), at(b), k));
            if center_marker.get() {
                let m = h * 0.2;
                seg(Vec3::new(-m, -m, 0.0), Vec3::new(m, m, 0.0), LineKind::Wire);
                seg(Vec3::new(-m, m, 0.0), Vec3::new(m, -m, 0.0), LineKind::Wire);
            }
            if axis_tripod.get() {
                for (i, ax) in [Vec3::X, Vec3::Y, Vec3::Z].into_iter().enumerate() {
                    seg(Vec3::ZERO, ax * h, LineKind::Axis(i as u8));
                }
            }
            if cross.get() {
                for ax in [Vec3::X, Vec3::Y, Vec3::Z] {
                    seg(-ax * h, ax * h, LineKind::Wire);
                }
            }
            if box_.get() {
                let c = |i: u32| Vec3::new(if i & 1 == 0 { -h } else { h }, if i & 2 == 0 { -h } else { h }, if i & 4 == 0 { -h } else { h });
                for i in 0..8u32 {
                    for bit in [1u32, 2, 4] {
                        if i & bit == 0 {
                            seg(c(i), c(i | bit), LineKind::Wire);
                        }
                    }
                }
            }
        }
        // Atmospheric apparatus: the volume's outline in its own frame.
        ObjectKind::AtmosApparatus { shape, length, width, height, radius, hemisphere, .. } => {
            let at = |p: Vec3| world.transform_point3(p);
            let mut seg = |a: Vec3, b: Vec3| out.push((at(a), at(b), LineKind::Wire));
            let ring = |seg: &mut dyn FnMut(Vec3, Vec3), r: f32, z: f32| {
                let n = 24;
                for i in 0..n {
                    let a = |k: u32| std::f32::consts::TAU * k as f32 / n as f32;
                    seg(Vec3::new(r * a(i).cos(), r * a(i).sin(), z), Vec3::new(r * a(i + 1).cos(), r * a(i + 1).sin(), z));
                }
            };
            match shape {
                0 => {
                    let (hx, hy, h) = (width.get() * 0.5, length.get() * 0.5, height.get());
                    let c = |i: u32| Vec3::new(if i & 1 == 0 { -hx } else { hx }, if i & 2 == 0 { -hy } else { hy }, if i & 4 == 0 { 0.0 } else { h });
                    for i in 0..8u32 {
                        for bit in [1u32, 2, 4] {
                            if i & bit == 0 {
                                seg(c(i), c(i | bit));
                            }
                        }
                    }
                }
                1 => {
                    // Parallels and meridians (the hemisphere: its upper half and base ring).
                    let r = radius.get();
                    let half = hemisphere.get();
                    let lat0 = if half { 0 } else { -2 };
                    for k in lat0..=2 {
                        let phi = k as f32 * std::f32::consts::FRAC_PI_6;
                        ring(&mut seg, r * phi.cos(), r * phi.sin());
                    }
                    let n = 12;
                    for m in 0..4u32 {
                        let th = std::f32::consts::FRAC_PI_4 * m as f32;
                        let lo = if half { 0 } else { -n };
                        for k in lo..n {
                            let p = |k: i32| {
                                let phi = std::f32::consts::FRAC_PI_2 * k as f32 / n as f32;
                                Vec3::new(r * phi.cos() * th.cos(), r * phi.cos() * th.sin(), r * phi.sin())
                            };
                            seg(p(k), p(k + 1));
                            seg(p(k) * Vec3::new(-1.0, -1.0, 1.0), p(k + 1) * Vec3::new(-1.0, -1.0, 1.0));
                        }
                    }
                }
                _ => {
                    let (r, h) = (radius.get(), height.get());
                    ring(&mut seg, r, 0.0);
                    ring(&mut seg, r, h);
                    for k in 0..4 {
                        let a = std::f32::consts::FRAC_PI_2 * k as f32;
                        let p = Vec3::new(r * a.cos(), r * a.sin(), 0.0);
                        seg(p, p + Vec3::Z * h);
                    }
                }
            }
        }
        // Luminaire: a box of its Size with a lamp below it (a cone down -Z).
        ObjectKind::Luminaire { size, .. } => {
            let h = size.get() * 0.5;
            let at = |p: Vec3| world.transform_point3(p);
            let c = |i: u32| Vec3::new(if i & 1 == 0 { -h } else { h }, if i & 2 == 0 { -h } else { h }, if i & 4 == 0 { -h * 0.4 } else { h * 0.4 });
            for i in 0..8u32 {
                for bit in [1u32, 2, 4] {
                    if i & bit == 0 {
                        out.push((at(c(i)), at(c(i | bit)), LineKind::Wire));
                    }
                }
            }
            let apex = Vec3::new(0.0, 0.0, -h * 0.4);
            for k in 0..8 {
                let a = k as f32 / 8.0 * std::f32::consts::TAU;
                let rim = Vec3::new(h * 0.6 * a.cos(), h * 0.6 * a.sin(), -h * 1.2);
                let next = Vec3::new(h * 0.6 * (a + std::f32::consts::TAU / 8.0).cos(), h * 0.6 * (a + std::f32::consts::TAU / 8.0).sin(), -h * 1.2);
                out.push((at(apex), at(rim), LineKind::Wire));
                out.push((at(rim), at(next), LineKind::Wire));
            }
        }
        // CamPoint: a small cross at the point and, with Show Axis Tripod, the tripod at Axis Length.
        ObjectKind::CamPoint { show_axis_tripod, axis_length, .. } => {
            let origin = world.w_axis.truncate();
            let (_, rot, _) = world.to_scale_rotation_translation();
            let m = 2.0 * units_per_px(origin);
            for ax in [Vec3::X, Vec3::Y, Vec3::Z] {
                out.push((origin - rot * ax * m, origin + rot * ax * m, LineKind::Wire));
            }
            if show_axis_tripod.get() {
                for (i, ax) in [Vec3::X, Vec3::Y, Vec3::Z].into_iter().enumerate() {
                    out.push((origin, origin + rot * ax * axis_length.get(), LineKind::Axis(i as u8)));
                }
            }
        }
        ObjectKind::Dummy { display, constant_screen_size, axis_tripod, .. } => {
            let h = node.object.dummy_extents().unwrap_or(Vec3::ONE) * 0.5;
            let origin = world.w_axis.truncate();
            let (_, rot, _) = world.to_scale_rotation_translation();
            // Constant Screen Size: Size is pixels, the marker ignores object scale.
            let screen = constant_screen_size.get().then(|| units_per_px(origin));
            let at = |p: Vec3| match screen {
                Some(px) => origin + rot * (p * px),
                None => world.transform_point3(p),
            };
            let mut local = dummy_lines(display.get(), h, screen.is_some());
            if axis_tripod.get() && display.get() != 3 {
                local.extend([Vec3::X, Vec3::Y, Vec3::Z].into_iter().enumerate().map(|(i, ax)| (Vec3::ZERO, ax * h, LineKind::Axis(i as u8))));
            }
            out.extend(local.into_iter().map(|(a, b, k)| (at(a), at(b), k)));
        }
        // Plane Angle: the lever from the pivot (Angle from local +Y in the
        // XY plane) with a square handle of Size at its end.
        ObjectKind::Manipulator(m) if m.kind == loom_scene::ManipKind::PlaneAngle => {
            let a = m.value.get().to_radians();
            let dir = Vec3::new(-a.sin(), a.cos(), 0.0);
            let end = dir * m.distance.get();
            let side = Vec3::new(dir.y, -dir.x, 0.0) * (m.size.get() * 0.5);
            let fwd = dir * m.size.get();
            let at = |p: Vec3| world.transform_point3(p);
            out.push((at(Vec3::ZERO), at(end), LineKind::Wire));
            let c = [end - side, end + side, end + side + fwd, end - side + fwd];
            for i in 0..4 {
                out.push((at(c[i]), at(c[(i + 1) % 4]), LineKind::Wire));
            }
        }
        // Cone Angle: from the pivot down local -Z to its base at Distance
        // (a circle, or a rectangle of Aspect with Use Square).
        ObjectKind::Manipulator(m) if m.kind == loom_scene::ManipKind::ConeAngle => {
            let d = m.distance.get();
            let r = d * (m.value.get().min(179.0) * 0.5).to_radians().tan();
            let at = |p: Vec3| world.transform_point3(p);
            let base: Vec<Vec3> = if m.use_square.get() {
                let (hx, hy) = (r, r / m.aspect.get().max(1e-3));
                vec![Vec3::new(-hx, hy, -d), Vec3::new(hx, hy, -d), Vec3::new(hx, -hy, -d), Vec3::new(-hx, -hy, -d)]
            } else {
                (0..32).map(|i| {
                    let t = i as f32 / 32.0 * std::f32::consts::TAU;
                    Vec3::new(r * t.cos(), r * t.sin(), -d)
                }).collect()
            };
            for i in 0..base.len() {
                out.push((at(base[i]), at(base[(i + 1) % base.len()]), LineKind::Wire));
            }
            let step = (base.len() / 4).max(1);
            for p in base.iter().step_by(step) {
                out.push((at(Vec3::ZERO), at(*p), LineKind::Wire));
            }
        }
        ObjectKind::Tape { .. } => {
            if let Some((a, b)) = tape_ends(state, id) {
                out.push((a, b, LineKind::Wire));
            }
        }
        ObjectKind::Protractor { object1, object2 } => {
            let at = world.w_axis.truncate();
            if let Some(o) = object1.filter(|n| state.scene.node(*n).is_some()) {
                out.push((at, pivot(state, o), LineKind::Target));
            }
            if let Some(o) = object2.filter(|n| state.scene.node(*n).is_some()) {
                out.push((at, pivot(state, o), LineKind::Wire));
            }
        }
        ObjectKind::Grid { length, width, spacing, plane, .. } => {
            let (lu, lv) = loom_scene::node::grid_plane_axes(plane.get());
            let (hw, hl) = (width.get() * 0.5, length.get() * 0.5);
            let p = |a: f32, b: f32| world.transform_point3(lu * a + lv * b);
            // Outline and the main axes dividing it into quadrants.
            for (a, b) in [((-hw, -hl), (hw, -hl)), ((hw, -hl), (hw, hl)), ((hw, hl), (-hw, hl)), ((-hw, hl), (-hw, -hl))] {
                out.push((p(a.0, a.1), p(b.0, b.1), LineKind::Wire));
            }
            let active = state.active_grid() == Some(id);
            let axis = if active { LineKind::GridMajor } else { LineKind::Wire };
            out.push((p(-hw, 0.0), p(hw, 0.0), axis));
            out.push((p(0.0, -hl), p(0.0, hl), axis));
            if active {
                // The internal grid structure shows while the grid is active.
                let s = spacing.get().max(1e-3);
                let lines = |half: f32| (1..=((half / s).floor() as i32).min(2000)).map(move |i| i as f32 * s);
                for x in lines(hw) {
                    for x in [x, -x] {
                        if x.abs() < hw {
                            out.push((p(x, -hl), p(x, hl), LineKind::GridMinor));
                        }
                    }
                }
                for y in lines(hl) {
                    for y in [y, -y] {
                        if y.abs() < hl {
                            out.push((p(-hw, y), p(hw, y), LineKind::GridMinor));
                        }
                    }
                }
            }
        }
        ObjectKind::Biped(b) => out.extend(crate::biped_footsteps::footprint_lines(b)),
        _ => {}
    }
    out
}

/// A Dummy's lines in its own frame for Display Type `display` with half
/// extents `h`. The Box type draws as its mesh unless `screen_sized`.
fn dummy_lines(display: u32, h: Vec3, screen_sized: bool) -> Vec<(Vec3, Vec3, LineKind)> {
    let w = LineKind::Wire;
    let mut out = Vec::new();
    let poly = |out: &mut Vec<(Vec3, Vec3, LineKind)>, pts: &[Vec3]| {
        for i in 0..pts.len() {
            out.push((pts[i], pts[(i + 1) % pts.len()], w));
        }
    };
    let ring = |a: Vec3, b: Vec3| (0..32).map(move |i| {
        let t = i as f32 / 32.0 * std::f32::consts::TAU;
        a * t.cos() + b * t.sin()
    });
    match display {
        0 if screen_sized => {
            let c = |i: u32| Vec3::new(if i & 1 == 0 { -h.x } else { h.x }, if i & 2 == 0 { -h.y } else { h.y }, if i & 4 == 0 { -h.z } else { h.z });
            for i in 0..8u32 {
                for bit in [1u32, 2, 4] {
                    if i & bit == 0 {
                        out.push((c(i), c(i | bit), w));
                    }
                }
            }
        }
        0 => {}
        // Sphere: the three great circles.
        1 => {
            for (a, b) in [(Vec3::X * h.x, Vec3::Y * h.y), (Vec3::Y * h.y, Vec3::Z * h.z), (Vec3::Z * h.z, Vec3::X * h.x)] {
                poly(&mut out, &ring(a, b).collect::<Vec<_>>());
            }
        }
        2 => {
            for ax in [Vec3::X, Vec3::Y, Vec3::Z] {
                out.push((-ax * h, ax * h, w));
            }
        }
        // Axis: an RGB tripod (labelled X / Y / Z).
        3 => out.extend([Vec3::X, Vec3::Y, Vec3::Z].into_iter().enumerate().map(|(i, ax)| (Vec3::ZERO, ax * h, LineKind::Axis(i as u8)))),
        4 => poly(&mut out, &ring(Vec3::X * h.x, Vec3::Y * h.y).collect::<Vec<_>>()),
        // Diamond: an octahedron.
        5 => {
            let tips = [Vec3::X * h.x, Vec3::Y * h.y, -Vec3::X * h.x, -Vec3::Y * h.y];
            poly(&mut out, &tips);
            for t in tips {
                out.push((t, Vec3::Z * h.z, w));
                out.push((t, -Vec3::Z * h.z, w));
            }
        }
        // Arrow: a flat arrow along +X.
        6 => {
            let (x, y) = (h.x, h.y);
            poly(&mut out, &[Vec3::new(-x, -y * 0.3, 0.0), Vec3::new(x * 0.2, -y * 0.3, 0.0), Vec3::new(x * 0.2, -y, 0.0), Vec3::new(x, 0.0, 0.0), Vec3::new(x * 0.2, y, 0.0), Vec3::new(x * 0.2, y * 0.3, 0.0), Vec3::new(-x, y * 0.3, 0.0)]);
        }
        7 => poly(&mut out, &[Vec3::new(-h.x, -h.y, 0.0), Vec3::new(h.x, -h.y, 0.0), Vec3::new(h.x, h.y, 0.0), Vec3::new(-h.x, h.y, 0.0)]),
        _ => poly(&mut out, &[Vec3::new(-h.x, -h.y, 0.0), Vec3::new(h.x, -h.y, 0.0), Vec3::new(0.0, h.y, 0.0)]),
    }
    out
}

/// Text labels a helper draws: the compass rose's N / E / S / W, a biped's
/// footstep numbers, a Dummy's name (Show Name) and its axis letters.
pub fn helper_labels(state: &AppState, id: NodeId) -> Vec<(Vec3, String)> {
    let Some(node) = state.scene.node(id) else { return Vec::new() };
    match &node.object {
        ObjectKind::Dummy { display, show_name, constant_screen_size, .. } => {
            let world = state.scene.world_matrix(id);
            let mut out = Vec::new();
            // A container's status (Display > Status, or Preferences >
            // Containers > Display Status in Viewports: Always / Never).
            let status = node.container.as_ref().filter(|c| match state.prefs.container_status_display {
                0 => true,
                1 => false,
                _ => c.display_status,
            });
            match (show_name.get(), status) {
                (true, Some(c)) => out.push((world.w_axis.truncate(), format!("{}\n{}", node.name, c.status()))),
                (true, None) => out.push((world.w_axis.truncate(), node.name.clone())),
                (false, Some(c)) => out.push((world.w_axis.truncate(), c.status().to_owned())),
                (false, None) => {}
            }
            // Axis letters at the tripod tips (a screen-sized tripod has no fixed world tips).
            if display.get() == 3 && !constant_screen_size.get() {
                let h = node.object.dummy_extents().unwrap_or(Vec3::ONE) * 0.5;
                out.extend([(Vec3::X * h.x, "X"), (Vec3::Y * h.y, "Y"), (Vec3::Z * h.z, "Z")].map(|(p, l)| (world.transform_point3(p * 1.1), l.to_owned())));
            }
            out
        }
        ObjectKind::Compass { show_rose, radius } if show_rose.get() => {
            let world = state.scene.world_matrix(id);
            let r = radius.get() * 1.15;
            [(Vec3::Y, "N"), (Vec3::X, "E"), (-Vec3::Y, "S"), (-Vec3::X, "W")].map(|(d, l)| (world.transform_point3(d * r), l.to_owned())).to_vec()
        }
        ObjectKind::Biped(b) => crate::biped_footsteps::footstep_labels(b),
        _ => Vec::new(),
    }
}

pub fn execute(state: &mut AppState, cmd: Command) -> Result<Value, String> {
    use Command as C;
    match cmd {
        C::CreateTape { position, target } => create_tape(state, Vec3::from(position), Vec3::from(target)),
        C::HelperReadout { id } => readout(state, NodeId(id)),
        C::CreateManipulator { kind, position, view_rotation, distance, screen } => {
            let k = match kind.to_lowercase().replace([' ', '_'], "").as_str() {
                "slider" => loom_scene::ManipKind::Slider,
                "planeangle" => loom_scene::ManipKind::PlaneAngle,
                "coneangle" => loom_scene::ManipKind::ConeAngle,
                other => return Err(format!("unknown manipulator {other:?} (slider, plane angle, cone angle)")),
            };
            let m = loom_scene::ManipHelper::new(k, distance.max(0.0), screen[0].clamp(0.0, 1.0), screen[1].clamp(0.0, 1.0));
            let base = m.label().replace(' ', "");
            let mut node = Node::new(&state.scene.next_name(&base), ObjectKind::Manipulator(Box::new(m)));
            node.transform.position.set(Vec3::from(position));
            if k != loom_scene::ManipKind::Slider {
                node.transform.set_rotation_quat(glam::Quat::from_array(view_rotation).normalize());
            }
            node.wire_color = [0, 200, 90];
            let id = NodeId(state.scene.next_id());
            commit(state, &format!("Create {}", node.name), Change::AddNode(node))?;
            state.selection = BTreeSet::from([id]);
            state.sub_selection.clear();
            Ok(json!({ "node": id.0 }))
        }
        C::SetManipulatorLabel { id, label } => {
            let id = NodeId(id);
            let node = state.scene.node(id).ok_or_else(|| missing(id))?;
            let ObjectKind::Manipulator(m) = &node.object else { return Err(format!("{} is not a manipulator", node.name)) };
            let mut after = m.clone();
            after.label = label;
            commit(state, "Manipulator Label", Change::ReplaceObject { id, before: Box::new(node.object.clone()), after: Box::new(ObjectKind::Manipulator(after)) })?;
            Ok(json!({}))
        }
        C::ProtractorPickObject { which } => {
            if !(1..=2).contains(&which) {
                return Err("which is 1 or 2".into());
            }
            let ok = state.selection.len() == 1 && state.selection.iter().all(|id| state.scene.node(*id).is_some_and(|n| matches!(n.object, ObjectKind::Protractor { .. })));
            if !ok {
                return Err("select one protractor first".into());
            }
            state.pick_mode = Some(PickMode::ProtractorObject(which as u8));
            state.status_prompt = format!("Pick Object {which}");
            Ok(json!({}))
        }
        C::SetProtractorObject { id, which, object } => set_protractor_object(state, NodeId(id), which, object.map(NodeId)),
        C::ActivateGridObject => {
            let grid = state.selection.iter().copied().find(|id| state.scene.node(*id).is_some_and(|n| matches!(n.object, ObjectKind::Grid { .. })));
            let grid = grid.ok_or("select a grid object first")?;
            state.active_grid = Some(grid);
            state.mesh_dirty = true;
            Ok(json!({ "grid": grid.0 }))
        }
        C::ActivateHomeGrid => {
            state.active_grid = None;
            state.mesh_dirty = true;
            Ok(json!({}))
        }
        C::AlignGridToView => {
            let g = state.active_grid().ok_or("activate a grid object first")?;
            // The displayed plane faces the viewer: X right, Y up, Z toward the eye.
            let view = crate::transform::screen_axes(state, state.active_viewport);
            let (lu, lv) = loom_scene::node::grid_plane_axes(match &state.scene.node(g).map(|n| &n.object) {
                Some(ObjectKind::Grid { plane, .. }) => plane.get(),
                _ => 0,
            });
            let local = glam::Mat3::from_cols(lu, lv, lu.cross(lv));
            let rot = glam::Quat::from_mat3(&(view * local.transpose())).normalize();
            let world = state.scene.world_matrix(g);
            let (scale, _, at) = world.to_scale_rotation_translation();
            let local_m = state.scene.parent_frame(g).inverse() * Mat4::from_scale_rotation_translation(scale, rot, at);
            let node = state.scene.node(g).ok_or_else(|| missing(g))?;
            commit(state, "Align Grid to View", Change::SetTransform { id: g, before: node.transform.clone(), after: loom_scene::Transform::from_matrix(local_m) })?;
            Ok(json!({}))
        }
        C::NudgeGridUp => nudge_grid(state, 1.0),
        C::NudgeGridDown => nudge_grid(state, -1.0),
        C::MeasureDistance => {
            state.pick_mode = Some(PickMode::MeasureDistanceA);
            state.measure_from = None;
            state.status_prompt = "Click the first point".into();
            Ok(json!({}))
        }
        _ => Err("not a helper command".into()),
    }
}

/// Nudge Grid Up / Down: the active grid moves along its normal by the
/// Grid Nudge Distance (`sign` +1 up, -1 down).
fn nudge_grid(state: &mut AppState, sign: f32) -> Result<Value, String> {
    let g = state.active_grid().ok_or("activate a grid object first")?;
    let (_, _, _, n) = grid_plane(state, g).ok_or("not a grid")?;
    let world = state.scene.world_matrix(g);
    let local_m = state.scene.parent_frame(g).inverse() * Mat4::from_translation(n * state.prefs.grid_nudge_distance * sign) * world;
    let node = state.scene.node(g).ok_or_else(|| missing(g))?;
    commit(state, "Nudge Grid", Change::SetTransform { id: g, before: node.transform.clone(), after: loom_scene::Transform::from_matrix(local_m) })?;
    Ok(json!({}))
}

/// Tools > Measure Distance: a point pick; the second one reports the
/// distance and the X / Y / Z deltas in the status bar.
pub fn measure_pick(state: &mut AppState, point: Vec3) -> Result<Value, String> {
    match (state.pick_mode, state.measure_from) {
        (Some(PickMode::MeasureDistanceA), _) | (Some(PickMode::MeasureDistanceB), None) => {
            state.measure_from = Some(point);
            state.pick_mode = Some(PickMode::MeasureDistanceB);
            state.status_prompt = "Click the second point".into();
            Ok(json!({ "stage": "B" }))
        }
        (Some(PickMode::MeasureDistanceB), Some(from)) => {
            state.pick_mode = None;
            state.measure_from = None;
            let d = point - from;
            let f = |v: f32| state.format_units(v);
            state.status_prompt = format!("Distance: {}   Delta X: {}   Delta Y: {}   Delta Z: {}", f(d.length()), f(d.x), f(d.y), f(d.z));
            Ok(json!({ "distance": d.length(), "delta": [d.x, d.y, d.z] }))
        }
        _ => Err("Measure Distance is not picking".into()),
    }
}

/// Utilities > Measure over `ids`: the name (or "Multiple Objects Selected"),
/// world dimensions, surface area, volume (with `volume_open` when a mesh
/// has holes), the solid's centre of mass, and the summed shape length.
pub fn measure(state: &AppState, ids: &[NodeId]) -> Value {
    use glam::DVec3;
    let ids: Vec<NodeId> = ids.iter().copied().filter(|id| state.scene.node(*id).is_some()).collect();
    let name = match ids.as_slice() {
        [] => Value::Null,
        [one] => Value::from(state.scene.node(*one).map(|n| n.name.clone()).unwrap_or_default()),
        _ => Value::from("Multiple Objects Selected"),
    };
    let (mut area, mut volume, mut moment) = (0.0f64, 0.0f64, DVec3::ZERO);
    let (mut vsum, mut n_pts) = (DVec3::ZERO, 0usize);
    let (mut min, mut max) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    let (mut open, mut shape_length) = (false, 0.0f64);
    for id in &ids {
        let Some(node) = state.scene.node(*id) else { continue };
        let world = state.scene.object_matrix(*id);
        if let Some(shape) = node.object.shape() {
            shape_length += shape.transformed(world).splines.iter().map(|sp| sp.length() as f64).sum::<f64>();
        }
        let mesh = node.cage_mesh();
        for v in mesh.vertices() {
            let p = world.transform_point3(v.position);
            min = min.min(p);
            max = max.max(p);
            vsum += p.as_dvec3();
            n_pts += 1;
        }
        if mesh.face_count() > 0 && !loom_mesh::select_ops::border_edges(&mesh).is_empty() {
            open = true;
        }
        for f in 0..mesh.face_count() as u32 {
            let Some(pts) = mesh.face_positions(loom_mesh::FaceId(f)) else { continue };
            let pts: Vec<DVec3> = pts.iter().map(|p| world.transform_point3(*p).as_dvec3()).collect();
            for i in 1..pts.len().saturating_sub(1) {
                let (a, b, c) = (pts[0], pts[i], pts[i + 1]);
                area += (b - a).cross(c - a).length() * 0.5;
                // Signed tetrahedron with the origin: its volume and centroid.
                let v = a.dot(b.cross(c)) / 6.0;
                volume += v;
                moment += (a + b + c) * (v / 4.0);
            }
        }
    }
    if n_pts == 0 {
        return json!({ "name": name, "dimensions": Value::Null, "surface_area": 0.0, "volume": 0.0, "volume_open": false, "center_of_mass": Value::Null, "shape_length": shape_length });
    }
    let d = max - min;
    // The solid's centroid; open or flat meshes (no volume) use the vertex average.
    let c = if volume.abs() > 1e-9 && !open { moment / volume } else { vsum / n_pts as f64 };
    json!({
        "name": name,
        "dimensions": [d.x, d.y, d.z],
        "surface_area": area,
        "volume": volume.abs(),
        "volume_open": open,
        "center_of_mass": [c.x, c.y, c.z],
        "shape_length": shape_length,
    })
}

/// `ids` plus the other end of every tape among them.
pub fn with_tape_partners(state: &AppState, ids: Vec<NodeId>) -> Vec<NodeId> {
    let mut out = ids.clone();
    for id in ids {
        if let Some(p) = tape_partner(state, id) {
            if !out.contains(&p) {
                out.push(p);
            }
        }
    }
    out
}

/// World units per pixel of a viewport at `p` (for Constant Screen Size):
/// `view_proj` maps world to clip space of a `height_px` tall viewport.
pub fn units_per_pixel(view_proj: Mat4, height_px: f32, p: Vec3, up: Vec3) -> f32 {
    let a = view_proj * p.extend(1.0);
    let b = view_proj * (p + up).extend(1.0);
    if a.w <= 1e-6 || b.w <= 1e-6 {
        return 1.0;
    }
    let dy = (b.y / b.w - a.y / a.w).abs() * 0.5 * height_px;
    if dy <= 1e-9 { 1.0 } else { 1.0 / dy }
}
