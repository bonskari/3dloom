//! The parity40 round.

use super::*;
use egui::accesskit::Role;

fn list_body(h: &Harness, id: loom_scene::NodeId, track: &str) -> serde_json::Value {
    let t = loom_commands::controllers::find_track(&h.app.state, id, track).unwrap();
    loom_scene::tracks::read(&h.app.state.scene, &t).unwrap().controller_json()["List"].clone()
}

/// The List controller dialog's Average Weights (Position and Scale Lists)
/// averages the weighted entries; Pose to Pose (Rotation Lists) blends each
/// entry from the result above it. Each is unavailable on the other kind.
#[test]
fn list_controller_average_weights_and_pose_to_pose() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1000.0));
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [10.0, 0.0, 0.0], size: [10.0; 3] });
    let id = *h.app.state.selection.iter().next().unwrap();
    h.cmd(Command::AssignController { id: id.0, track: "Position".into(), controller: "Position List".into() });
    h.cmd(Command::ListAddController { id: id.0, track: "Position".into(), controller: "Bezier Position".into() });
    let x = |h: &Harness| h.app.state.scene.world_matrix(id).w_axis.x;
    assert!((x(&h) - 10.0).abs() < 1e-4, "10 plus a zero entry");
    h.cmd(Command::ControllerProperties { id: id.0, track: "Position".into() });
    h.frames(2);
    assert_eq!(h.app.state.dialog, Some(loom_commands::Dialog::ListController));
    h.click(h.find(Role::CheckBox, "Pose to Pose").center());
    h.frames(2);
    assert_eq!(list_body(&h, id, "Position").get("pose_to_pose"), None, "Pose to Pose is for Rotation Lists");
    h.click(h.find(Role::CheckBox, "Average Weights").center());
    h.frames(2);
    assert_eq!(list_body(&h, id, "Position")["average"], serde_json::json!(true));
    assert!((x(&h) - 5.0).abs() < 1e-4, "the two entries averaged: {}", x(&h));
    // A move still lands where it is dragged: the active entry takes it.
    h.cmd(Command::MoveSelection { delta: [4.0, 0.0, 0.0], system: None });
    assert!((x(&h) - 9.0).abs() < 1e-3, "moved by 4: {}", x(&h));
    // Rotation List: the 40 degree pose, then a second entry turned 20 more at weight 50.
    let rot_z = |h: &mut Harness, d: f32| h.cmd(Command::RotateSelection { axis: loom_commands::Axis::Z, degrees: d, system: Some(loom_commands::state::CoordSystem::World) });
    rot_z(&mut h, 40.0);
    h.cmd(Command::AssignController { id: id.0, track: "Rotation".into(), controller: "Rotation List".into() });
    h.cmd(Command::ListAddController { id: id.0, track: "Rotation".into(), controller: "Euler XYZ".into() });
    h.cmd(Command::ListSetActive { id: id.0, track: "Rotation".into(), index: 1 });
    rot_z(&mut h, 20.0);
    h.cmd(Command::ListSetWeight { id: id.0, track: "Rotation".into(), index: 1, weight: 50.0 });
    let z = |h: &Harness| h.app.state.scene.node(id).unwrap().transform.rotation.get().z;
    assert!((z(&h) - 50.0).abs() < 1e-2, "additive: 40 plus half of 20: {}", z(&h));
    h.cmd(Command::ControllerProperties { id: id.0, track: "Rotation".into() });
    h.frames(2);
    h.click(h.find(Role::CheckBox, "Average Weights").center());
    h.frames(2);
    assert_eq!(list_body(&h, id, "Rotation").get("average"), None, "Average Weights is for Position and Scale Lists");
    h.click(h.find(Role::CheckBox, "Pose to Pose").center());
    h.frames(2);
    assert_eq!(list_body(&h, id, "Rotation")["pose_to_pose"], serde_json::json!(true));
    assert!((z(&h) - 30.0).abs() < 1e-2, "halfway from the 40 pose to the second entry's 20: {}", z(&h));
}

/// Opens Preferences on the Viewports tab and returns the window.
fn viewport_prefs(h: &mut Harness) -> egui::Rect {
    h.cmd(Command::Preferences);
    h.frames(2);
    let win = h.ctx.memory(|m| m.area_rect(egui::Id::new("Preference Settings"))).unwrap();
    h.click(h.text_rect("Viewports", win).unwrap().center());
    h.frames(2);
    h.ctx.memory(|m| m.area_rect(egui::Id::new("Preference Settings"))).unwrap()
}

/// Preferences > Viewports > Attenuate Lights (default off): off, a light's
/// far attenuation leaves the shaded viewports' lighting; on, it is in it.
#[test]
fn preferences_attenuate_lights() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1400.0));
    let light = h.app.dispatch(Command::CreateLight { kind: loom_commands::light::LightKind::Omni, position: [0.0, 0.0, 50.0], target: [0.0; 3] }).unwrap()["id"].as_u64().unwrap();
    for (name, value) in [("Far Use", 1.0), ("Far Start", 20.0), ("Far End", 80.0)] {
        h.cmd(Command::SetParameter { id: light, name: name.into(), value });
    }
    let far = |h: &Harness| {
        let mut vp = h.app.state.active().clone();
        vp.scene_lights = true;
        let s = crate::light_overlay::view_lighting(&h.app, &vp, glam::Mat4::IDENTITY, loom_render::ViewShading::default());
        s.lights[0].expect("the omni lights the view").far
    };
    assert!(!h.app.state.prefs.attenuate_lights, "off by default");
    assert_eq!(far(&h), None, "lit as though unattenuated");
    let win = viewport_prefs(&mut h);
    h.click(h.text_rect("Attenuate Lights", win).expect("the checkbox").center());
    h.frames(2);
    assert!(h.app.state.prefs.attenuate_lights);
    assert_eq!(far(&h), Some((20.0, 80.0)), "the far attenuation shows");
}

/// Preferences > Viewports > Non Scaling Object Size (default 1) sizes the
/// camera and light icons the viewports draw and pick; a box keeps its size.
#[test]
fn preferences_non_scaling_object_size() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1400.0));
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [0.0, 0.0, 0.0], size: [10.0; 3] });
    let bx = *h.app.state.selection.iter().next().unwrap();
    let cam = loom_scene::NodeId(h.app.dispatch(Command::CreateCameraAt { target: false, position: [0.0, -100.0, 20.0], look_at: [0.0, 0.0, 20.0] }).unwrap()["id"].as_u64().unwrap());
    let light = loom_scene::NodeId(h.app.dispatch(Command::CreateLight { kind: loom_commands::light::LightKind::Omni, position: [60.0, 0.0, 50.0], target: [0.0; 3] }).unwrap()["id"].as_u64().unwrap());
    h.frames(2);
    let size = |h: &Harness, id: loom_scene::NodeId| {
        let i = h.app.world_meshes().iter().position(|(n, _)| *n == id).expect("drawn");
        let (a, b) = h.app.drawn_mesh(i).aabb();
        (b - a).length()
    };
    let before = [size(&h, bx), size(&h, cam), size(&h, light)];
    assert_eq!(h.app.state.prefs.non_scaling_size, 1.0, "default 1");
    viewport_prefs(&mut h);
    let spin = h.spinner_after("Non Scaling Object Size:");
    h.drag(spin.center(), spin.center() + egui::vec2(0.0, -60.0));
    h.frames(2);
    let s = h.app.state.prefs.non_scaling_size;
    assert!(s > 1.5, "dragging up raises it: {s}");
    assert!((size(&h, bx) - before[0]).abs() < 1e-3, "the box keeps its size");
    for (i, id) in [(1, cam), (2, light)] {
        assert!((size(&h, id) - before[i] * s).abs() < 1e-2 * before[i] * s, "icon {i} sized by {s}: {} -> {}", before[i], size(&h, id));
    }
}

/// Preferences > Viewports > Filter Environment Backgrounds (off) and Low Res
/// Environment Background (on): a viewport showing the environment map
/// shows it unfiltered at half size; turning Low Res off loads it whole,
/// Filter on smooths it.
#[test]
fn preferences_environment_background_filter_and_low_res() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1400.0));
    let dir = std::env::temp_dir().join(format!("loom_env_bg_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("env.png").to_string_lossy().into_owned();
    // The map: a 64 x 64 sample slot picture the Material Editor renders.
    h.cmd(Command::MakeMaterialPreview { start: 0, end: 0, every: None, size: 64, path: path.clone() });
    let map = loom_scene::render::numbered_path(&path, 0);
    assert!(std::path::Path::new(&map).exists(), "the preview wrote {map}");
    h.cmd(Command::EnvironmentSettings { background: None, map: Some(map.clone()), use_map: Some(true), mapping: None, tint: None, level: None, ambient: None });
    h.cmd(Command::SetViewportBackground { path: None, use_environment: Some(true), aspect: None, lock: None, display: Some(true), all_views: Some(true) });
    let uploads = |h: &Harness, from: usize| -> Vec<([usize; 2], egui::TextureOptions)> {
        h.textures[from..].iter().filter(|(_, d)| d.pos.is_none()).map(|(_, d)| (d.image.size(), d.options)).collect()
    };
    let n0 = h.textures.len();
    h.frames(2);
    let up = uploads(&h, n0);
    assert!(up.contains(&([32, 32], egui::TextureOptions::NEAREST)), "half size, unfiltered: {up:?}");
    let win = viewport_prefs(&mut h);
    let n1 = h.textures.len();
    h.click(h.text_rect("Low Res Environment Background", win).expect("the checkbox").center());
    h.frames(2);
    assert!(!h.app.state.prefs.low_res_env_background);
    assert!(uploads(&h, n1).contains(&([64, 64], egui::TextureOptions::NEAREST)), "whole: {:?}", uploads(&h, n1));
    let n2 = h.textures.len();
    h.click(h.text_rect("Filter Environment Backgrounds", win).expect("the checkbox").center());
    h.frames(2);
    assert!(h.app.state.prefs.filter_env_background);
    assert!(uploads(&h, n2).contains(&([64, 64], egui::TextureOptions::LINEAR)), "filtered: {:?}", uploads(&h, n2));
    let _ = std::fs::remove_dir_all(&dir);
}
