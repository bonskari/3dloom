//! The parity35 round: lens element curves and Circular Color, the
//! Follow/Bank utility, Angle Snap on FOV / Roll and spotlight cones.

use loom_commands::{execute, execute_json, AppState, Command};
use loom_scene::environment::EffectKind;
use serde_json::json;

fn ok(s: &mut AppState, cmd: &str, args: serde_json::Value) -> serde_json::Value {
    let r = execute_json(s, &json!({ "cmd": cmd, "args": args }));
    assert_eq!(r["ok"], true, "{cmd}: {r}");
    r
}

fn err(s: &mut AppState, cmd: &str, args: serde_json::Value) -> String {
    let r = execute_json(s, &json!({ "cmd": cmd, "args": args }));
    assert_eq!(r["ok"], false, "{cmd} should fail: {r}");
    r["error"].as_str().unwrap_or_default().to_owned()
}

/// Lens Element Curves: the reference's default curves, edits checked and
/// kept per element, one undo step each, saved with the scene.
#[test]
fn lens_element_curves_are_kept_per_element_and_undo() {
    let mut s = AppState::new();
    ok(&mut s, "Add Effect", json!({ "kind": "Lens Effects" }));
    {
        let EffectKind::Glow(g) = &s.scene.environment.effects[0].kind else { panic!() };
        assert_eq!(g.ring.curves.radial_falloff, vec![[0.0, 1.0], [1.0, 0.0]], "a fade from 1 at the centre to 0 at the edge");
        assert_eq!(g.star.curves.radial_size, vec![[0.0, 1.0], [1.0, 1.0]], "the same size all round");
        assert_eq!(g.ring.curves.mix, 0.0);
    }
    ok(&mut s, "Lens Element Curves", json!({ "index": 0, "element": "Ring", "radial_size": [[0.0, 1.0], [0.5, 0.25], [1.0, 1.0]], "mix": 40.0, "circular": [[1, 0, 0], [0, 1, 0], [0, 0, 1], [1, 1, 1]] }));
    ok(&mut s, "Lens Element Curves", json!({ "index": 0, "element": "Ray", "radial_falloff": [[0.1, 1.0], [0.9, 1.0]] }));
    assert!(err(&mut s, "Lens Element Curves", json!({ "index": 0, "element": "Ring", "radial_size": [[0.0, 1.0]] })).contains("two points"));
    assert!(err(&mut s, "Lens Element Curves", json!({ "index": 0, "element": "Ring", "radial_size": [[0.0, 1.0], [0.6, 0.5], [0.4, 1.0]] })).contains("left to right"));
    assert!(err(&mut s, "Lens Element Curves", json!({ "index": 0, "element": "Ring", "radial_size": [[0.0, 1.5], [1.0, 1.0]] })).contains("0-1"));
    assert!(err(&mut s, "Lens Element Curves", json!({ "index": 0, "element": "Glow", "mix": 10.0 })).contains("unknown lens element"));
    {
        let EffectKind::Glow(g) = &s.scene.environment.effects[0].kind else { panic!() };
        assert_eq!(g.ring.curves.radial_size[1], [0.5, 0.25]);
        assert_eq!(g.ring.curves.mix, 40.0);
        assert_eq!(g.ring.curves.circular[2], glam::Vec3::Z);
        assert_eq!(g.ray.curves.radial_falloff, vec![[0.0, 1.0], [1.0, 1.0]], "the ends are moved to x 0 and 1");
        assert_eq!(g.star.curves, Default::default(), "other elements keep theirs");
    }
    execute(&mut s, Command::UndoSceneOperation).unwrap();
    let EffectKind::Glow(g) = &s.scene.environment.effects[0].kind else { panic!() };
    assert_eq!(g.ray.curves, Default::default(), "one undo step");
    assert_eq!(g.ring.curves.mix, 40.0);
}

/// A box keyed to run +X over frames 0-10, then +Y to 20.
fn moving_box(s: &mut AppState) -> u64 {
    let r = execute(s, Command::CreatePrimitive { kind: loom_commands::PrimitiveKind::Box, position: [0.0; 3], size: [4.0; 3] }).unwrap();
    let id = r["id"].as_u64().unwrap_or_else(|| s.selection.iter().next().unwrap().0);
    execute(s, Command::AutoKeyModeToggle).unwrap();
    for (f, p) in [(0, [0.0, 0.0, 0.0]), (10, [100.0, 0.0, 0.0]), (20, [100.0, 100.0, 0.0])] {
        execute(s, Command::SetFrame { frame: f }).unwrap();
        execute(s, Command::SetTransform { id, position: Some(p), rotation_deg: None, scale: None }).unwrap();
    }
    execute(s, Command::AutoKeyModeToggle).unwrap();
    id
}

/// Follow/Bank: rotation keys turn the box's X axis along its motion; a
/// second Apply replaces the keys in the range; Bank rolls it into the turn.
#[test]
fn follow_bank_keys_rotation_along_the_motion() {
    let mut s = AppState::new();
    let id = moving_box(&mut s);
    let node = loom_scene::NodeId(id);
    ok(&mut s, "Follow Bank", json!({ "bank": false, "bank_amount": 0.5, "smoothness": 0.5, "allow_upside_down": false, "start": 2, "end": 18, "samples": 3 }));
    let rot_at = |s: &AppState, t: f32| s.scene.node(node).unwrap().transform.rotation.get_at(t);
    let keys = |s: &AppState| s.scene.node(node).unwrap().transform.rotation.keys().map(|k| k.tracks[2].keys.iter().map(|k| k.time).collect::<Vec<_>>()).unwrap_or_default();
    assert_eq!(keys(&s), vec![2.0, 10.0, 18.0]);
    // The heading is the trajectory's own (the position keys' curve, so not
    // exactly +X / +Y near the corner): within a degree of it at each key.
    let heading = |s: &AppState, t: f32| {
        let p = |t: f32| s.scene.at_time(t, || s.scene.world_matrix(node).w_axis.truncate());
        let d = p(t + 0.5) - p(t - 0.5);
        d.y.atan2(d.x).to_degrees()
    };
    for t in [2.0, 10.0, 18.0] {
        let (got, want) = (rot_at(&s, t).z, heading(&s, t));
        assert!((got - want).abs() < 1.0, "frame {t}: heading {got} along the motion {want}");
    }
    assert!(rot_at(&s, 2.0).z.abs() < 30.0 && (rot_at(&s, 18.0).z - 90.0).abs() < 30.0, "mostly +X, then +Y: {:?} {:?}", rot_at(&s, 2.0), rot_at(&s, 18.0));
    // Again with more samples: the old keys in the range are replaced.
    ok(&mut s, "Follow Bank", json!({ "bank": false, "bank_amount": 0.5, "smoothness": 0.5, "allow_upside_down": false, "start": 2, "end": 18, "samples": 5 }));
    assert_eq!(keys(&s), vec![2.0, 6.0, 10.0, 14.0, 18.0]);
    // Bank: rolled about X at the corner (a left turn rolls one way).
    ok(&mut s, "Follow Bank", json!({ "bank": true, "bank_amount": 0.5, "smoothness": 0.5, "allow_upside_down": false, "start": 2, "end": 18, "samples": 5 }));
    let corner = rot_at(&s, 10.0);
    assert!(corner.x.abs() > 5.0, "banked at the corner: {corner:?}");
    assert!(rot_at(&s, 2.0).x.abs() < corner.x.abs(), "less on the straight");
    assert!(err(&mut s, "Follow Bank", json!({ "bank": false, "bank_amount": 0.5, "smoothness": 0.5, "allow_upside_down": false, "start": 5, "end": 5, "samples": 3 })).contains("End"));
    execute(&mut s, Command::UndoSceneOperation).unwrap();
    assert!(rot_at(&s, 10.0).x.abs() < 1.0, "one undo step takes the bank away");
}

/// Parameter Collector Notes: kept on the custom attribute, through a save,
/// and when the attribute is added again.
#[test]
fn parameter_notes_are_kept_with_the_attribute() {
    let mut s = AppState::new();
    let id = execute(&mut s, Command::CreatePrimitive { kind: loom_commands::PrimitiveKind::Box, position: [0.0; 3], size: [4.0; 3] }).unwrap()["id"].as_u64().unwrap_or_else(|| s.selection.iter().next().unwrap().0);
    ok(&mut s, "Add Custom Attribute", json!({ "id": id, "name": "Wiggle", "attr_type": "float", "value": 1.0, "min": 0.0, "max": 5.0 }));
    ok(&mut s, "Set Parameter Notes", json!({ "id": id, "name": "Wiggle", "display_name": " Shake ", "url": "https://example.org/rig", "notes": "drives the jitter" }));
    assert!(err(&mut s, "Set Parameter Notes", json!({ "id": id, "name": "Nope", "notes": "x" })).contains("no custom attribute"));
    // Added again (new range): the notes stay.
    ok(&mut s, "Add Custom Attribute", json!({ "id": id, "name": "Wiggle", "attr_type": "float", "value": 2.0, "min": 0.0, "max": 9.0 }));
    let path = std::env::temp_dir().join(format!("loom-p35-notes-{}.loom", std::process::id()));
    execute(&mut s, Command::SaveFileAs { path: Some(path.to_string_lossy().into()) }).unwrap();
    let mut t = AppState::new();
    execute(&mut t, Command::OpenFile { path: Some(path.to_string_lossy().into()) }).unwrap();
    let _ = std::fs::remove_file(&path);
    let n = t.scene.nodes().find(|n| !n.custom_attributes.is_empty()).expect("the box");
    let a = &n.custom_attributes[0];
    assert_eq!((a.display_name.as_str(), a.url.as_str(), a.notes.as_str(), a.max), ("Shake", "https://example.org/rig", "drives the jitter", 9.0));
}

/// FBX Export > Advanced Options > UI: the Warning manager lists the
/// conversions (a collapsed stack, an object with nothing to write, the
/// axis); Generate log data writes them to the log after the file name and
/// time, which are logged either way.
#[test]
fn fbx_export_warning_manager_and_log() {
    let dir = std::env::temp_dir().join(format!("loom-p35-fbxlog-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::env::set_var("LOOM_CONFIG_DIR", &dir);
    let mut s = AppState::new();
    execute(&mut s, Command::CreatePrimitive { kind: loom_commands::PrimitiveKind::Box, position: [0.0; 3], size: [10.0; 3] }).unwrap();
    let box_name = s.scene.node(*s.selection.iter().next().unwrap()).unwrap().name.clone();
    ok(&mut s, "Add Modifier", json!({ "name": "Bend" }));
    let line = execute(&mut s, Command::LineStart { point: [30.0, 0.0, 0.0] }).unwrap()["id"].as_u64().unwrap();
    execute(&mut s, Command::LineAddKnot { node: line, point: [40.0, 10.0, 0.0], smooth: false }).unwrap();
    execute(&mut s, Command::LineEnd { node: line }).unwrap();
    let line_name = s.scene.node(loom_scene::NodeId(line)).unwrap().name.clone();
    let file = dir.join("scene.fbx");
    let r = ok(&mut s, "Export File", json!({ "path": file.to_string_lossy() }));
    let warnings: Vec<String> = r["warnings"].as_array().unwrap().iter().map(|w| w.as_str().unwrap().to_owned()).collect();
    assert!(warnings.contains(&format!("{box_name}: modifier stack collapsed into the mesh")), "{warnings:?}");
    assert!(warnings.contains(&format!("{line_name}: no geometry to write; not exported")), "{warnings:?}");
    assert!(warnings.iter().any(|w| w.contains("Y-up")), "{warnings:?}");
    let (shown_path, shown) = s.export_warnings.clone().expect("the Warning manager shows them");
    assert_eq!((shown_path, shown), (file.to_string_lossy().into_owned(), warnings.clone()));
    let log = std::fs::read_to_string(dir.join("FBX").join("Logs").join("FbxExport.log")).unwrap();
    assert!(log.contains(&format!("Export {}", file.display())) && log.contains("Warning: ") && log.contains(&box_name), "{log}");
    // Both off: nothing shown, the log gets the file name and time only.
    s.export_warnings = None;
    ok(&mut s, "Set Exchange Option", json!({ "dialog": "FBX Export", "name": "warning_manager", "value": false }));
    ok(&mut s, "Set Exchange Option", json!({ "dialog": "FBX Export", "name": "generate_log", "value": false }));
    let second = dir.join("again.fbx");
    ok(&mut s, "Export File", json!({ "path": second.to_string_lossy() }));
    assert!(s.export_warnings.is_none());
    let log = std::fs::read_to_string(dir.join("FBX").join("Logs").join("FbxExport.log")).unwrap();
    let tail = &log[log.find("again.fbx").expect("the second export logged")..];
    assert!(!tail.contains("Warning: "), "{log}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Pseudo Color Exposure Control: chosen like the others; its Display Type
/// and Display Range keep their values with undo; Max must stay above Min.
#[test]
fn pseudo_color_exposure_parameters() {
    let mut s = AppState::new();
    ok(&mut s, "Exposure Control", json!({ "kind": "PseudoColor" }));
    let x = &s.scene.environment.exposure;
    assert_eq!(x.kind, loom_scene::environment::ExposureKind::PseudoColor);
    assert!(!x.pseudo.luminance && !x.pseudo.grayscale && !x.pseudo.linear, "Illuminance, Colored, Logarithmic by default");
    ok(&mut s, "Pseudo Color Parameters", json!({ "luminance": true, "linear": true, "min": 5.0, "max": 500.0 }));
    let p = &s.scene.environment.exposure.pseudo;
    assert!(p.luminance && p.linear && !p.grayscale);
    assert_eq!((p.min.get(), p.max.get()), (5.0, 500.0));
    assert!(execute(&mut s, Command::PseudoColorParameters { luminance: None, grayscale: None, linear: None, min: Some(600.0), max: None }).is_err());
    assert_eq!(s.scene.environment.exposure.pseudo.min.get(), 5.0, "a refused change keeps the old values");
    execute(&mut s, Command::UndoSceneOperation).unwrap();
    assert!(!s.scene.environment.exposure.pseudo.luminance);
}
