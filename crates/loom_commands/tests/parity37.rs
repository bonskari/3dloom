//! The parity37 round: command-level checks (Parameter Collector).

use loom_commands::collector::ParamArg;
use loom_commands::{execute, AppState, Command, PrimitiveKind};
use loom_scene::NodeId;

fn sphere(s: &mut AppState, x: f32) -> NodeId {
    execute(s, Command::CreatePrimitive { kind: PrimitiveKind::Sphere, position: [x, 0.0, 0.0], size: [10.0; 3] }).unwrap();
    *s.selection.iter().next().unwrap()
}

fn arg(id: NodeId, p: &str) -> ParamArg {
    ParamArg { id: id.0, param: p.into() }
}

fn pos(s: &AppState, id: NodeId) -> glam::Vec3 {
    s.scene.node(id).unwrap().transform.position.get()
}

fn names(s: &AppState, r: usize) -> Vec<String> {
    s.scene.collector.current().unwrap().rollouts[r].params.iter().map(|p| p.param.clone()).collect()
}

/// The reference's exercise: X Position to a new rollout ("Parameters 1"),
/// Y and Z added to it; Multiple Edits moves all three by the same amount,
/// Relative adds to each; Select Invert, Move Up / Down and Notes; one undo
/// step per edit.
#[test]
fn collector_exercise_multiple_edits_relative_and_notes() {
    let mut s = AppState::new();
    let a = sphere(&mut s, 0.0);
    execute(&mut s, Command::CollectorAddParameters { params: vec![arg(a, "Position X")], new_rollout: true }).unwrap();
    let c = s.scene.collector.current().unwrap();
    assert_eq!((c.rollouts[0].name.as_str(), c.selected_rollout), ("Parameters 1", Some(0)), "a new, selected rollout");
    execute(&mut s, Command::CollectorAddParameters { params: vec![arg(a, "Position Y"), arg(a, "Position Z"), arg(a, "Position X")], new_rollout: false }).unwrap();
    assert_eq!(names(&s, 0), ["Position X", "Position Y", "Position Z"], "a parameter is collected once per rollout");
    assert!(execute(&mut s, Command::CollectorAddParameters { params: vec![arg(a, "Position")], new_rollout: false }).is_err(), "a three-value track cannot be collected");
    for i in 0..3 {
        execute(&mut s, Command::CollectorSelectParameter { rollout: 0, index: i, on: None }).unwrap();
    }
    // The exercise sets all three to 0 first (Reset Selected).
    execute(&mut s, Command::CollectorReset { all: false }).unwrap();
    assert_eq!(pos(&s, a), glam::Vec3::ZERO);
    execute(&mut s, Command::CollectorSetMode { multiple_edits: Some(true), relative: None }).unwrap();
    execute(&mut s, Command::CollectorSetValue { rollout: 0, index: 1, value: 30.0 }).unwrap();
    assert_eq!(pos(&s, a), glam::Vec3::splat(30.0), "all three change by the same amount");
    execute(&mut s, Command::CollectorSetMode { multiple_edits: None, relative: Some(true) }).unwrap();
    execute(&mut s, Command::CollectorSetValue { rollout: 0, index: 1, value: 0.65 }).unwrap();
    assert!((pos(&s, a) - glam::Vec3::splat(30.65)).length() < 1e-4, "{}", pos(&s, a));
    execute(&mut s, Command::UndoSceneOperation).unwrap();
    assert_eq!(pos(&s, a), glam::Vec3::splat(30.0), "one undo step per edit");
    // Select Invert: only Y selected after deselecting it and inverting.
    execute(&mut s, Command::CollectorSelectParameter { rollout: 0, index: 1, on: None }).unwrap();
    execute(&mut s, Command::CollectorSelect { mode: "invert".into() }).unwrap();
    let sel: Vec<bool> = s.scene.collector.current().unwrap().rollouts[0].params.iter().map(|p| p.selected).collect();
    assert_eq!(sel, [false, true, false]);
    execute(&mut s, Command::CollectorMoveParameters { direction: "up".into() }).unwrap();
    assert_eq!(names(&s, 0), ["Position Y", "Position X", "Position Z"]);
    execute(&mut s, Command::CollectorMoveParameters { direction: "down".into() }).unwrap();
    assert_eq!(names(&s, 0), ["Position X", "Position Y", "Position Z"]);
    // Edit Notes on the selected parameter: the collector shows the new name.
    execute(&mut s, Command::CollectorSetNotes { rollout: None, index: None, display_name: Some("Sphere Y Loc.".into()), url: Some("https://example.org".into()), notes: None }).unwrap();
    let p = &s.scene.collector.current().unwrap().rollouts[0].params[1];
    assert_eq!((p.shown_name(), p.url.as_str()), ("Sphere Y Loc.", "https://example.org"));
    // Relative changes only numbers: Reset Selected sets the selected one to 0.
    execute(&mut s, Command::CollectorReset { all: false }).unwrap();
    assert_eq!(pos(&s, a), glam::Vec3::new(30.0, 0.0, 30.0));
}

/// Key Selected keys only the selected parameters' own components, at the
/// current frame, and needs Auto Key; Key All keys every parameter.
#[test]
fn collector_key_selected_keys_one_axis() {
    let mut s = AppState::new();
    s.prefs.auto_key_default_frame = false;
    let a = sphere(&mut s, 0.0);
    execute(&mut s, Command::CollectorAddParameters { params: vec![arg(a, "Position X"), arg(a, "Position Y"), arg(a, "Radius")], new_rollout: true }).unwrap();
    execute(&mut s, Command::CollectorSelectParameter { rollout: 0, index: 1, on: Some(true) }).unwrap();
    assert!(execute(&mut s, Command::CollectorKey { all: false }).is_err(), "Auto Key off");
    s.auto_key = true;
    execute(&mut s, Command::SetFrame { frame: 10 }).unwrap();
    execute(&mut s, Command::CollectorKey { all: false }).unwrap();
    let n = s.scene.node(a).unwrap();
    let k = n.transform.position.keys().expect("keyed");
    assert!(k.tracks[1].key_at(10.0).is_some() && k.tracks[0].keys.is_empty() && k.tracks[2].keys.is_empty(), "only Y keyed");
    // Changing Y under Auto Key keys Y only.
    execute(&mut s, Command::SetFrame { frame: 20 }).unwrap();
    execute(&mut s, Command::CollectorSetValue { rollout: 0, index: 1, value: 30.0 }).unwrap();
    let k = s.scene.node(a).unwrap().transform.position.keys().unwrap().clone();
    assert!(k.tracks[1].key_at(20.0).is_some() && k.tracks[0].keys.is_empty(), "Y keyed at 20, X still not");
    execute(&mut s, Command::CollectorKey { all: true }).unwrap();
    let n = s.scene.node(a).unwrap();
    assert!(n.transform.position.keys().unwrap().tracks[0].key_at(20.0).is_some(), "Key All keys X too");
    assert!(loom_commands::collector::keyed_at(n, "Radius", 20.0), "and the radius");
    assert!(!loom_commands::collector::keyed_at(n, "Position Z", 20.0), "Z is not collected");
}

/// Rollout menu: New Rollout Selected Parameters copies them; Move Down By
/// Rollout drops a parameter the next rollout already has; Delete Rollout
/// Move Up hands its parameters up; rollouts drag to a new place.
#[test]
fn collector_rollout_menu() {
    let mut s = AppState::new();
    let a = sphere(&mut s, 0.0);
    execute(&mut s, Command::CollectorAddParameters { params: vec![arg(a, "Position X"), arg(a, "Position Y")], new_rollout: true }).unwrap();
    execute(&mut s, Command::CollectorSelectParameter { rollout: 0, index: 0, on: Some(true) }).unwrap();
    execute(&mut s, Command::CollectorNewRollout { selected_parameters: true }).unwrap();
    assert_eq!(names(&s, 1), ["Position X"]);
    assert_eq!(s.scene.collector.current().unwrap().rollouts[1].name, "Parameters 2");
    execute(&mut s, Command::CollectorMoveParameters { direction: "down_rollout".into() }).unwrap();
    assert_eq!((names(&s, 0), names(&s, 1)), (vec!["Position Y".to_string()], vec!["Position X".to_string()]), "already there: just deleted");
    execute(&mut s, Command::CollectorRenameRollout { name: "Hand".into() }).unwrap();
    execute(&mut s, Command::CollectorMoveRollout { from: 1, to: 0 }).unwrap();
    let c = s.scene.collector.current().unwrap();
    assert_eq!((c.rollouts[0].name.as_str(), c.selected_rollout), ("Hand", Some(0)), "the selection follows the dragged rollout");
    execute(&mut s, Command::CollectorSelectRollout { rollout: 1 }).unwrap();
    execute(&mut s, Command::CollectorDeleteRollout { move_to: Some("up".into()) }).unwrap();
    let c = s.scene.collector.current().unwrap();
    assert_eq!(c.rollouts.len(), 1);
    assert_eq!(names(&s, 0), ["Position X", "Position Y"]);
    execute(&mut s, Command::UndoSceneOperation).unwrap();
    assert_eq!(s.scene.collector.current().unwrap().rollouts.len(), 2, "one undo step");
}

/// Collections: a name typed names the collection; typing another name
/// duplicates it; New starts an empty one; the list brings one back;
/// Delete removes it. Saved with the scene.
#[test]
fn collector_collections_and_save() {
    let mut s = AppState::new();
    let a = sphere(&mut s, 0.0);
    assert!(execute(&mut s, Command::CollectorNewCollection).is_err(), "needs a name first");
    execute(&mut s, Command::CollectorAddParameters { params: vec![arg(a, "Position X")], new_rollout: true }).unwrap();
    execute(&mut s, Command::CollectorNameCollection { name: "Hand".into() }).unwrap();
    execute(&mut s, Command::CollectorNameCollection { name: "Fist".into() }).unwrap();
    let names: Vec<&str> = s.scene.collector.collections.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["Hand", "Fist"]);
    assert_eq!(s.scene.collector.current().unwrap().name, "Fist");
    execute(&mut s, Command::CollectorNewCollection).unwrap();
    assert!(s.scene.collector.current().unwrap().rollouts.is_empty());
    execute(&mut s, Command::CollectorChooseCollection { index: 0 }).unwrap();
    assert_eq!(s.scene.collector.collections.len(), 2, "the unnamed empty one is dropped");
    assert_eq!(s.scene.collector.current().unwrap().name, "Hand");
    execute(&mut s, Command::CollectorDeleteCollection).unwrap();
    assert!(s.scene.collector.collections.iter().all(|c| c.name != "Hand"));
    let path = std::env::temp_dir().join(format!("loom-p37-collector-{}.loom", std::process::id()));
    execute(&mut s, Command::SaveFileAs { path: Some(path.to_string_lossy().into()) }).unwrap();
    let mut t = AppState::new();
    execute(&mut t, Command::OpenFile { path: Some(path.to_string_lossy().into()) }).unwrap();
    let _ = std::fs::remove_file(&path);
    let fist = t.scene.collector.collections.iter().find(|c| c.name == "Fist").expect("saved with the scene");
    assert_eq!(fist.rollouts[0].params[0].param, "Position X");
}

/// Put to Object stores a copy; Link to Object keeps it current; Get from
/// Object finds the parameters' objects by name; Remove from Object drops it.
#[test]
fn collector_put_link_get_remove() {
    let mut s = AppState::new();
    let a = sphere(&mut s, 0.0);
    let holder = sphere(&mut s, 50.0);
    execute(&mut s, Command::CollectorAddParameters { params: vec![arg(a, "Position X")], new_rollout: true }).unwrap();
    execute(&mut s, Command::CollectorNameCollection { name: "Rig".into() }).unwrap();
    execute(&mut s, Command::CollectorPutToObject { id: holder.0, link: true }).unwrap();
    execute(&mut s, Command::CollectorAddParameters { params: vec![arg(a, "Position Y")], new_rollout: false }).unwrap();
    let stored = &s.scene.node(holder).unwrap().collections;
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].rollouts[0].params.len(), 2, "the linked copy follows the change");
    assert_eq!(stored[0].rollouts[0].params[0].object, s.scene.node(a).unwrap().name);
    execute(&mut s, Command::CollectorDeleteAll).unwrap();
    execute(&mut s, Command::CollectorGetFromObject { id: holder.0, index: 0 }).unwrap();
    let c = s.scene.collector.current().unwrap();
    assert_eq!(c.name, "Rig");
    assert!(c.rollouts.is_empty(), "the linked copy was emptied with the collection");
    execute(&mut s, Command::CollectorRemoveFromObject { id: holder.0, index: 0 }).unwrap();
    assert!(s.scene.collector.link.is_none() && s.scene.node(holder).unwrap().collections.is_empty());
    // Put (no link): later changes leave the stored copy alone; Get restores it.
    execute(&mut s, Command::CollectorAddParameters { params: vec![arg(a, "Position Z")], new_rollout: true }).unwrap();
    execute(&mut s, Command::CollectorPutToObject { id: holder.0, link: false }).unwrap();
    execute(&mut s, Command::CollectorDeleteAll).unwrap();
    execute(&mut s, Command::CollectorGetFromObject { id: holder.0, index: 0 }).unwrap();
    let p = &s.scene.collector.current().unwrap().rollouts[0].params[0];
    assert_eq!((p.node, p.param.as_str()), (a, "Position Z"));
}

/// Show Keys in Track Bar adds the collected objects' keys though they are
/// not selected; Isolate Selected Keys shows only the selected parameters'.
#[test]
fn collector_track_bar_keys() {
    let mut s = AppState::new();
    s.prefs.auto_key_default_frame = false;
    let a = sphere(&mut s, 0.0);
    s.auto_key = true;
    execute(&mut s, Command::SetFrame { frame: 10 }).unwrap();
    execute(&mut s, Command::CollectorAddParameters { params: vec![arg(a, "Position X"), arg(a, "Position Y")], new_rollout: true }).unwrap();
    execute(&mut s, Command::CollectorSetValue { rollout: 0, index: 0, value: 5.0 }).unwrap();
    execute(&mut s, Command::SetFrame { frame: 30 }).unwrap();
    execute(&mut s, Command::CollectorSetValue { rollout: 0, index: 1, value: 5.0 }).unwrap();
    execute(&mut s, Command::SelectNodes { ids: vec![], op: loom_commands::SelectOp::Replace }).unwrap();
    assert!(loom_commands::anim_cmds::selection_key_times(&s).is_empty(), "nothing selected");
    execute(&mut s, Command::CollectorTrackBarKeys { option: "show".into(), on: true }).unwrap();
    assert_eq!(loom_commands::anim_cmds::selection_key_times(&s), [10.0, 30.0]);
    execute(&mut s, Command::CollectorSelectParameter { rollout: 0, index: 1, on: Some(true) }).unwrap();
    execute(&mut s, Command::CollectorTrackBarKeys { option: "isolate_selected".into(), on: true }).unwrap();
    assert_eq!(loom_commands::anim_cmds::selection_key_times(&s), [30.0], "only Y's keys");
}

/// The selection keeps its pick order: Collapse with Boolean Subtraction
/// subtracts the later picks from the first, whatever their creation order.
#[test]
fn collapse_boolean_follows_the_pick_order() {
    let mut s = AppState::new();
    execute(&mut s, Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [0.0; 3], size: [10.0; 3] }).unwrap();
    let a = *s.selection.iter().next().unwrap();
    execute(&mut s, Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [5.0, 0.0, 0.0], size: [10.0; 3] }).unwrap();
    let b = *s.selection.iter().next().unwrap();
    execute(&mut s, Command::SelectNodes { ids: vec![b.0], op: loom_commands::SelectOp::Replace }).unwrap();
    execute(&mut s, Command::SelectNodes { ids: vec![a.0], op: loom_commands::SelectOp::Add }).unwrap();
    assert_eq!(s.picked(), [b, a]);
    let r = execute(&mut s, Command::CollapseSelected { output: 1, collapse_to: 2, boolean: 2 }).unwrap();
    assert_eq!(r["ids"], serde_json::json!([b.0]), "B is kept");
    assert!(s.scene.node(a).is_none());
}
