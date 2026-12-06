//! The parity35 round.

use super::*;
use crate::dialogs::environment::TITLE as ENV_TITLE;
use loom_scene::environment::EffectKind;

fn window_rect(h: &Harness, id: egui::Id) -> egui::Rect {
    h.ctx.memory(|m| m.area_rect(id)).unwrap_or_else(|| panic!("window {id:?} is shown"))
}

/// Environment and Effects > Lens Effects > Ring Element: Size Curve opens
/// the Radial Size dialog, Insert and a click in its graph add a point, and
/// the Radial Color's Falloff Curve opens the Radial Falloff dialog.
#[test]
fn lens_ring_size_curve_dialog_adds_a_point() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600.0, 1400.0));
    h.cmd(Command::AddEffect { kind: "Lens Effects".into(), name: None });
    h.key(egui::Key::Num8);
    h.frames(2);
    let win = window_rect(&h, egui::Id::new(ENV_TITLE));
    click_text(&mut h, "Effects", win, 0.0);
    h.frames(4);
    let win = window_rect(&h, egui::Id::new(ENV_TITLE));
    click_text(&mut h, "Lens Effects", win, 0.0);
    h.frames(4);
    let win = window_rect(&h, egui::Id::new(ENV_TITLE));
    click_text(&mut h, "Glow Element", win, 0.0);
    h.frames(12);
    let win = window_rect(&h, egui::Id::new(ENV_TITLE));
    click_text(&mut h, "Ring Element", win, 0.0);
    h.frames(12);
    // The Ring rollout runs past the window's foot: scroll down to it.
    let win = window_rect(&h, egui::Id::new(ENV_TITLE));
    for _ in 0..20 {
        if h.text_rect("Size Curve", win).is_some() {
            break;
        }
        let m = h.mods;
        h.run(vec![egui::Event::PointerMoved(win.center()), egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, -120.0), modifiers: m }]);
        h.frames(20);
    }
    click_text(&mut h, "Size Curve", win, 0.0);
    h.frames(4);
    let cw = window_rect(&h, egui::Id::new("lens_curve_window"));
    assert!(h.text_rect("Radial Size", cw).is_some(), "the Radial Size dialog");
    click_text(&mut h, "Add Corner Point", cw, 0.0);
    let insert = h.text_rect("Add Corner Point", cw).unwrap();
    // The graph is under the toolbar row.
    h.click(egui::pos2(insert.left() + 20.0, insert.bottom() + 40.0));
    h.frames(2);
    let EffectKind::Glow(g) = &h.app.state.scene.environment.effects[0].kind else { panic!("Lens Effects") };
    let pts = g.ring.curves.radial_size.clone();
    assert_eq!(pts.len(), 3, "a point inserted: {pts:?}");
    assert!(pts[1][0] > 0.0 && pts[1][0] < 1.0 && pts[1][1] < 1.0, "{pts:?}");
    // Undo takes the point away again.
    h.cmd(Command::UndoSceneOperation);
    let EffectKind::Glow(g) = &h.app.state.scene.environment.effects[0].kind else { panic!("Lens Effects") };
    assert_eq!(g.ring.curves.radial_size.len(), 2);
    // The Radial Color's Falloff Curve (the first of the two) opens Radial Falloff.
    let win = window_rect(&h, egui::Id::new(ENV_TITLE));
    let first = h.find_all(egui::accesskit::Role::Button, "Falloff Curve").into_iter().filter(|r| win.contains(r.center())).min_by(|a, b| a.top().total_cmp(&b.top())).expect("Falloff Curve buttons");
    h.click(first.center());
    h.frames(4);
    let cw = window_rect(&h, egui::Id::new("lens_curve_window"));
    assert!(h.text_rect("Radial Falloff", cw).is_some(), "the Radial Falloff dialog");
}

/// Utilities > More... > Follow/Bank: Apply Follow keys the selected box's
/// rotation so it turns with its motion; Bank ticks; Close ends it.
#[test]
fn follow_bank_utility_applies_follow_to_the_selection() {
    use egui::accesskit::Role;
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1000.0));
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [0.0; 3], size: [4.0; 3] });
    let id = *h.app.state.selection.iter().next().unwrap();
    h.cmd(Command::AutoKeyModeToggle);
    for (f, p) in [(0, [0.0, 0.0, 0.0]), (10, [100.0, 0.0, 0.0]), (20, [100.0, 100.0, 0.0])] {
        h.cmd(Command::SetFrame { frame: f });
        h.cmd(Command::SetTransform { id: id.0, position: Some(p), rotation_deg: None, scale: None });
    }
    h.cmd(Command::AutoKeyModeToggle);
    h.cmd(Command::SetFrame { frame: 0 });
    h.app.panel_tab = crate::Tab::Utilities;
    h.frames(2);
    h.click(h.find(Role::Button, "More...").center());
    let win = h.ctx.memory(|m| m.area_rect(egui::Id::new("utilities_more"))).expect("the Utilities list");
    h.frames(30);
    h.click(h.text_rect("Follow/Bank", win).expect("Follow/Bank in the list").center());
    let win = h.ctx.memory(|m| m.area_rect(egui::Id::new("utilities_more"))).unwrap();
    h.click(h.text_rect("OK", win).unwrap().center());
    h.frames(2);
    assert_eq!(h.app.utility, crate::command_panel::utilities::Utility::FollowBank);
    let name = h.app.state.scene.node(id).unwrap().name.clone();
    assert!(!h.text_rects(&name).is_empty(), "the Selected Object's name {name}");
    h.click(h.find(Role::CheckBox, "Bank").center());
    assert!(h.app.follow_bank.bank);
    h.click(h.find(Role::Button, "Apply Follow").center());
    h.frames(2);
    let rot = &h.app.state.scene.node(id).unwrap().transform.rotation;
    assert!(rot.is_animated(), "rotation keys made");
    assert!(rot.get_at(0.0).z.abs() < 30.0 && rot.get_at(18.0).z > 45.0, "heading +X, then turned towards +Y: {:?} {:?}", rot.get_at(0.0), rot.get_at(18.0));
    h.click(h.find(Role::Button, "Close").center());
    assert_eq!(h.app.utility, crate::command_panel::utilities::Utility::None);
}

/// Customize > Configure User Paths: the Images entry sets the folder the
/// bitmap file dialogs start in, Render Presets the presets' one.
#[test]
fn configure_user_paths_images_and_render_presets_folders() {
    let mut h = Harness::new();
    let dir = std::env::temp_dir().join(format!("loom-p35-images-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    h.cmd(Command::ConfigureUserPaths);
    h.frames(2);
    let win = window_rect(&h, egui::Id::new("Configure User Paths"));
    for entry in ["Images", "Render Presets"] {
        h.click(h.text_rect(entry, win).unwrap_or_else(|| panic!("{entry} listed")).center());
        let field = h.text_rect("folder", window_rect(&h, egui::Id::new("Configure User Paths"))).expect("the folder field");
        h.click(field.center());
        h.run(vec![egui::Event::Text(dir.to_string_lossy().into_owned())]);
        h.click(h.text_rect("Modify", window_rect(&h, egui::Id::new("Configure User Paths"))).unwrap().center());
        assert_eq!(h.app.state.paths.dir(entry), Some(dir.as_path()), "{entry}");
    }
    for d in [loom_commands::Dialog::BackgroundFile, loom_commands::Dialog::MaterialBitmap, loom_commands::Dialog::LoadRenderPreset] {
        assert_eq!(crate::dialogs::file_dialog::defaults(&h.app, d, "png").0, dir, "{d:?} starts in the folder");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Parameter Collector: a right-click on a parameter's select button opens
/// its Notes; a Parameter Name typed there becomes the name the collector
/// shows (one undo step), the URL and Notes are kept.
#[test]
fn parameter_collector_notes_rename_the_parameter() {
    let mut h = Harness::new();
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [0.0; 3], size: [10.0; 3] });
    let id = *h.app.state.selection.iter().next().unwrap();
    h.cmd(Command::AddCustomAttribute { id: Some(id.0), name: "Wiggle".into(), attr_type: Some("float".into()), value: Some(1.0), min: Some(0.0), max: Some(10.0), current_modifier: None });
    h.cmd(Command::CollectorAddParameters { params: vec![loom_commands::collector::ParamArg { id: id.0, param: "Wiggle".into() }], new_rollout: true });
    h.cmd(Command::ParameterCollector);
    h.frames(2);
    let pc = window_rect(&h, egui::Id::new("Parameter Collector"));
    let label = h.text_rect("Wiggle", pc).expect("the parameter in the collector");
    let button = h
        .widgets
        .iter()
        .filter(|(r, _, b)| *r == egui::accesskit::Role::Button && b.max.x <= label.min.x + 1.0 && (b.center().y - label.center().y).abs() < label.height())
        .max_by(|a, b| a.2.min.x.total_cmp(&b.2.min.x))
        .map(|w| w.2)
        .expect("the Select Parameter button");
    right_click(&mut h, button.center());
    h.frames(2);
    let notes = window_rect(&h, egui::Id::new("parameter_collector_notes"));
    let name_label = h.text_rect("Parameter Name:", notes).expect("the Parameter Name field's label");
    h.click(egui::pos2(name_label.left() + 40.0, name_label.bottom() + 12.0));
    h.run(vec![egui::Event::Text("Shake".into())]);
    // The Notes box below takes the focus: the name is kept.
    let notes_label = h.text_rect("Notes:", notes).unwrap();
    h.click(egui::pos2(notes_label.left() + 40.0, notes_label.bottom() + 20.0));
    h.run(vec![egui::Event::Text("drives the jitter".into())]);
    h.frames(2);
    let param = |h: &Harness| h.app.state.scene.collector.current().unwrap().rollouts[0].params[0].clone();
    assert_eq!(param(&h).display_name, "Shake");
    assert!(h.text_rect("Shake", window_rect(&h, egui::Id::new("Parameter Collector"))).is_some(), "the collector shows the new name");
    // Back to the name field: the Notes text is kept.
    h.click(egui::pos2(name_label.left() + 40.0, name_label.bottom() + 12.0));
    h.frames(2);
    assert_eq!(param(&h).notes, "drives the jitter");
    h.cmd(Command::UndoSceneOperation);
    assert_eq!(param(&h).notes, "", "one undo step for the notes");
}

/// FBX Export: with Show Warning Manager on (the default) OK shows the
/// export's warnings (a Bend collapsed into the mesh) and OK there closes
/// them; with it clicked off, another export shows nothing.
#[test]
fn fbx_export_shows_the_warning_manager() {
    let mut h = Harness::new();
    h.app.native_file_dialogs = false;
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [0.0; 3], size: [10.0; 3] });
    h.cmd(Command::AddModifier { name: "Bend".into() });
    let dir = exchange_dir("p35_warnings");
    h.cmd(Command::ExportFile { path: None });
    choose_file(&mut h, &dir.join("bent.fbx"), "Save");
    click_option(&mut h, "OK", "fbx_export_options");
    h.frames(2);
    let win = options_rect(&h, "fbx_export_warnings");
    assert!(texts_in(&h, win).iter().any(|(t, _)| t.contains("modifier stack collapsed")), "{:?}", texts_in(&h, win));
    click_text(&mut h, "OK", win, 0.0);
    assert!(h.app.state.export_warnings.is_none(), "OK closes the warnings");
    h.cmd(Command::ExportFile { path: None });
    choose_file(&mut h, &dir.join("again.fbx"), "Save");
    click_option(&mut h, "Show Warning Manager", "fbx_export_options");
    assert!(!h.app.state.exchange.fbx_export.warning_manager);
    click_option(&mut h, "OK", "fbx_export_options");
    h.frames(2);
    assert!(dir.join("again.fbx").exists());
    assert!(h.app.state.export_warnings.is_none(), "nothing to show with the Warning manager off");
}
