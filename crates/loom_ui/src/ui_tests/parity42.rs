//! The parity42 round.

use super::*;
use egui::accesskit::Role;

/// Opens Preferences on tab `tab`.
fn prefs_tab(h: &mut Harness, tab: &str) {
    h.cmd(Command::Preferences);
    h.frames(2);
    let win = h.ctx.memory(|m| m.area_rect(egui::Id::new("Preference Settings"))).unwrap();
    h.click(h.text_rect(tab, win).unwrap_or_else(|| panic!("no {tab} tab")).center());
    h.frames(2);
}

/// Types `text` into the spinner at `r` (select all, type, Enter).
fn type_into(h: &mut Harness, r: egui::Rect, text: &str) {
    h.click(r.center());
    h.mods = egui::Modifiers::COMMAND;
    h.key(egui::Key::A);
    h.mods = egui::Modifiers::NONE;
    h.run(vec![egui::Event::Text(text.into())]);
    h.key(egui::Key::Enter);
    h.frames(2);
}

/// The widget of `role` nearest right of `rect` on its row.
fn right_of(h: &Harness, role: Role, rect: egui::Rect) -> egui::Rect {
    h.widgets
        .iter()
        .filter(|(r, _, w)| *r == role && w.min.x >= rect.max.x - 1.0 && (w.center().y - rect.center().y).abs() < rect.height())
        .min_by(|a, b| a.2.min.x.total_cmp(&b.2.min.x))
        .map(|w| w.2)
        .unwrap_or_else(|| panic!("no {role:?} right of {rect:?}"))
}

/// A folder of its own for a test's files.
fn tmp_dir(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("loom-parity42-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// The diffuse bitmap's resolved gamma power on the first selected object.
fn diffuse_power(h: &Harness) -> Option<f32> {
    let id = *h.app.state.selection.iter().next().expect("a selected object");
    match h.app.state.scene.node_surfaces(id) {
        Some(loom_scene::material::Surfaces::Single(s)) => s.diffuse_map.as_ref().expect("a diffuse bitmap").gamma_power,
        _ => panic!("one surface"),
    }
}

/// Preferences > Gamma and LUT > Bitmap Files > Input Gamma (default 2.2,
/// 0.1-5): with correction on, the objects' bitmaps are read with it; Cancel
/// puts it back.
#[test]
fn preferences_input_gamma_reads_the_bitmaps() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1000.0));
    let d = tmp_dir("input-gamma");
    let p = d.join("grey.png");
    image::RgbaImage::from_pixel(2, 2, image::Rgba([128, 128, 128, 255])).save(&p).unwrap();
    poly_box(&mut h);
    h.cmd(Command::SetMaterialMap { slot: None, map: "Diffuse Color".into(), path: Some(p.to_string_lossy().into_owned()), amount: None });
    h.cmd(Command::AssignMaterialToSelection);
    prefs_tab(&mut h, "Gamma and LUT");
    h.click(h.find(Role::CheckBox, "Enable Gamma/LUT Correction").center());
    h.frames(2);
    assert_eq!(h.app.state.scene.render.gamma.input, 2.2, "the reference's default");
    assert_eq!(diffuse_power(&h), None, "2.2 reads the bitmaps as stored");
    let r = h.spinner_after("Input Gamma:");
    type_into(&mut h, r, "1");
    assert!((h.app.state.scene.render.gamma.input - 1.0).abs() < 1e-4);
    let p = diffuse_power(&h).expect("read for an input gamma of 1.0");
    assert!((p - 1.0 / 2.2).abs() < 1e-4, "{p}");
    h.click(h.find(Role::Button, "Cancel").center());
    h.frames(2);
    let g = &h.app.state.scene.render.gamma;
    assert!(!g.enabled && g.input == 2.2, "Cancel: back to the settings at open");
    assert_eq!(diffuse_power(&h), None);
    let _ = std::fs::remove_dir_all(&d);
}

/// Select Bitmap Image File > Gamma group (with Gamma/LUT Correction on):
/// Use image's own gamma, Use system default gamma (the default) or Override
/// with its value; the choice goes with the bitmap picked.
#[test]
fn select_bitmap_dialog_gamma_group() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1000.0));
    let d = tmp_dir("bitmap-gamma");
    image::RgbaImage::from_pixel(2, 2, image::Rgba([128, 128, 128, 255])).save(d.join("wood.png")).unwrap();
    material_editor(&mut h);
    h.cmd(Command::GammaSettings { enabled: Some(true), output_gamma: None, override_gamma: None, use_system: None, display_gamma: None, affect_color_selectors: None, affect_material_editor: None, input_gamma: None });
    let win = material_editor_rect(&h);
    click_text(&mut h, "Blinn Basic Parameters", win, 0.0);
    click_in_editor(&mut h, "Maps", 0.0);
    h.click(row_text(&h, "Diffuse Color", "None", material_editor_rect(&h)));
    h.frames(12);
    let bitmap = window_text(&h, "Material/Map Browser", "Bitmap");
    h.click(bitmap);
    h.click(bitmap);
    h.frames(2);
    assert_eq!(h.app.state.dialog, Some(loom_commands::Dialog::MaterialBitmap));
    assert!(h.has(Role::RadioButton, "Use image's own gamma") && h.has(Role::RadioButton, "Use system default gamma"));
    let over = h.find(Role::RadioButton, "Override");
    h.click(over.center());
    h.frames(2);
    let spin = right_of(&h, Role::SpinButton, over);
    type_into(&mut h, spin, "1.8");
    click_text(&mut h, "Look in:", SCREEN, 40.0);
    h.mods = egui::Modifiers::COMMAND;
    h.key(egui::Key::A);
    h.mods = egui::Modifiers::NONE;
    h.run(vec![egui::Event::Text(d.to_string_lossy().into_owned())]);
    h.key(egui::Key::Enter);
    h.frames(2);
    click_text(&mut h, "File name:", SCREEN, 40.0);
    h.run(vec![egui::Event::Text("wood.png".into())]);
    // The typed file's thumbnail shows from the next frame and moves Open down.
    h.frames(2);
    let undo = h.app.state.undo.len();
    let screen = h.screen;
    click_text(&mut h, "Open", screen, 0.0);
    assert_eq!(h.app.state.dialog, None);
    let map = editor_material(&h).map("Diffuse Color").cloned().unwrap();
    assert!(map.path.ends_with("wood.png"), "{}", map.path);
    assert_eq!(map.gamma, loom_scene::material::BitmapGamma::Override(1.8));
    assert_eq!(h.app.state.undo.len(), undo + 1, "the file and its gamma are one step");
    let _ = std::fs::remove_dir_all(&d);
}

/// Preferences > Files > Reload textures on change (default on) watches
/// every bitmap the scene's materials use, also one no viewport shows: its
/// new date reloads the bitmaps (the renderer's too); off, it is not looked at.
#[test]
fn reload_textures_on_change_watches_unshown_bitmaps() {
    let d = tmp_dir("reload-unshown");
    let file = d.join("unshown.png");
    let write = |secs: u64| {
        image::RgbaImage::from_pixel(4, 4, image::Rgba([200, 10, 10, 255])).save(&file).unwrap();
        let f = std::fs::File::options().write(true).open(&file).unwrap();
        f.set_modified(std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(secs)).unwrap();
    };
    write(1_000_000);
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1000.0));
    poly_box(&mut h);
    let path = file.to_string_lossy().into_owned();
    h.cmd(Command::SetMaterialMap { slot: None, map: "Diffuse Color".into(), path: Some(path.clone()), amount: None });
    h.cmd(Command::AssignMaterialToSelection);
    h.frames(40);
    assert!(!h.app.bitmap_cache.contains_key(&path), "no viewport shows the map (Show Map in Viewport is off)");
    let generation = h.app.state.bitmap_generation;
    write(2_000_000);
    h.frames(40);
    assert!(h.app.state.bitmap_generation > generation, "its new date reloads the bitmaps");
    prefs_tab(&mut h, "Files");
    h.click(h.find(Role::CheckBox, "Reload textures on change").center());
    h.click(h.find(Role::Button, "OK").center());
    assert!(!h.app.state.prefs.reload_textures_on_change);
    let generation = h.app.state.bitmap_generation;
    write(3_000_000);
    h.frames(40);
    assert_eq!(h.app.state.bitmap_generation, generation, "off: not reloaded");
    let _ = std::fs::remove_dir_all(&d);
}

/// A container's Display rollout: Expand Bounding Box (off: the selected
/// container's box is its helper's) takes its contents into the box; Icon
/// sets the helper's size.
#[test]
fn container_expand_bounding_box_and_icon() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1000.0));
    // A box longer than the container's helper (Size 20) along X.
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [0.0; 3], size: [60.0, 10.0, 10.0] });
    h.cmd(Command::CreateContainer { name: None, path: None });
    let c = *h.app.state.selection.iter().next().unwrap();
    h.app.panel_tab = crate::Tab::Modify;
    h.frames(3);
    let reaches = |h: &Harness, x: f32| crate::viewport_widget::selection_bracket_boxes(&h.app).iter().any(|(mn, mx)| mn.x <= -9.9 && mx.x >= x);
    assert!(!h.app.state.scene.node(c).unwrap().container.as_ref().unwrap().expand_bounding_box, "off by default");
    assert!(reaches(&h, 9.9) && !reaches(&h, 29.0), "the helper's box only");
    h.click(h.find(Role::CheckBox, "Expand Bounding Box").center());
    h.frames(2);
    assert!(h.app.state.scene.node(c).unwrap().container.as_ref().unwrap().expand_bounding_box);
    assert!(crate::viewport_widget::selection_bracket_boxes(&h.app).iter().any(|(mn, mx)| mn.x <= -29.9 && mx.x >= 29.9), "the box takes in the contents");
    let r = h.spinner_after("Icon:");
    type_into(&mut h, r, "50");
    match &h.app.state.scene.node(c).unwrap().object {
        loom_scene::ObjectKind::Dummy { size, .. } => assert!((size.get() - 50.0).abs() < 1e-3, "{}", size.get()),
        _ => panic!("a container is a helper"),
    }
}

/// Spotlight Parameters > Bitmap Fit (with Rectangle): the light's Aspect
/// becomes an image file's width / height.
#[test]
fn light_bitmap_fit_takes_the_image_aspect() {
    let d = tmp_dir("light-fit");
    let path = d.join("wide.png");
    image::RgbaImage::from_pixel(8, 2, image::Rgba([255, 255, 255, 255])).save(&path).unwrap();
    let mut h = Harness::new();
    h.app.native_file_dialogs = false;
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 2400.0));
    let r = h.app.dispatch(Command::CreateLight { kind: loom_commands::light::LightKind::FreeSpot, position: [0.0, 0.0, 80.0], target: [0.0; 3] }).unwrap();
    let id = loom_scene::NodeId(r["id"].as_u64().unwrap());
    h.app.panel_tab = crate::Tab::Modify;
    h.frames(3);
    let aspect = |h: &Harness| match &h.app.state.scene.node(id).unwrap().object {
        loom_scene::ObjectKind::Light(l) => l.aspect.get(),
        _ => panic!("a light"),
    };
    assert_eq!(aspect(&h), 1.0, "the reference's default");
    h.click(h.find(Role::Button, "Bitmap Fit").center());
    h.frames(2);
    assert_eq!(h.app.state.dialog, None, "unavailable for a circular cone");
    h.cmd(Command::SetParameter { id: id.0, name: "Rectangle".into(), value: 1.0 });
    h.click(h.find(Role::Button, "Bitmap Fit").center());
    h.frames(2);
    assert_eq!(h.app.state.dialog, Some(loom_commands::Dialog::LightBitmapFit { light: id.0 }));
    super::choose_file(&mut h, &path, "Open");
    h.frames(2);
    assert!((aspect(&h) - 4.0).abs() < 1e-4, "8 x 2: {} {}", aspect(&h), h.app.state.status_prompt);
    let _ = std::fs::remove_dir_all(&d);
}

/// Material Editor Options: Top Light / Back Light / Ambient Light colour
/// swatches beside the multipliers, and Default buttons back to the initial
/// settings (Background Intensity 0.2).
#[test]
fn material_editor_options_light_colours_and_defaults() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1000.0));
    h.cmd(Command::SetMaterialEditorLightColor { which: "Top Light".into(), rgb: [255, 0, 0] });
    h.cmd(Command::SetMaterialEditorLightColor { which: "Ambient Light".into(), rgb: [0, 0, 255] });
    h.cmd(Command::SetMaterialEditorOption { name: "Top Light Multiplier".into(), value: 3.0 });
    h.cmd(Command::SetMaterialEditorOption { name: "Background Intensity".into(), value: 0.7 });
    let o = &h.app.state.scene.material_editor.options;
    assert_eq!(o.top_light, Vec3::X);
    h.app.state.dialog = Some(loom_commands::Dialog::MaterialEditorOptions);
    h.frames(3);
    let win = h.ctx.memory(|m| m.area_rect(egui::Id::new("Material Editor Options"))).expect("the options window");
    let swatches = h.widgets.iter().filter(|(r, _, w)| *r == Role::ColorWell && win.contains(w.center())).count();
    assert_eq!(swatches, 3, "Top Light, Back Light and Ambient Light swatches");
    let defaults = h.find_all(Role::Button, "Default");
    assert_eq!(defaults.len(), 4);
    // Top Light's Default (the first row), Ambient Light's and Background Intensity's.
    h.click(defaults[0].center());
    h.click(defaults[2].center());
    h.click(defaults[3].center());
    h.click(h.find(Role::Button, "OK").center());
    h.frames(2);
    let o = &h.app.state.scene.material_editor.options;
    assert_eq!((o.top_light, o.top_multiplier), (Vec3::ONE, 1.0), "the initial top light");
    assert_eq!(o.ambient, Vec3::ZERO);
    assert_eq!(o.background_intensity, 0.2, "the reference's default");
}

/// Exclude/Include: the search field takes wildcards (Case Sensitive off by
/// default), Display Subtree indents children under their parents, and a
/// Selection Set highlights its objects for the arrow.
#[test]
fn exclude_include_search_subtree_and_selection_sets() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1000.0));
    let make = |h: &mut Harness, name: &str, x: f32| {
        h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [x, 0.0, 0.0], size: [5.0; 3] });
        let id = *h.app.state.selection.iter().next().unwrap();
        h.cmd(Command::Rename { id: id.0, name: name.into() });
        id
    };
    let base = make(&mut h, "Base", 0.0);
    let arm = make(&mut h, "Arm", 10.0);
    make(&mut h, "ball", 20.0);
    h.cmd(Command::SetParent { id: arm.0, parent: Some(base.0) });
    h.cmd(Command::SelectNodes { ids: vec![arm.0], op: loom_commands::SelectOp::Replace });
    h.cmd(Command::NamedSelectionSet { name: "Arms".into() });
    let r = h.app.dispatch(Command::CreateLight { kind: loom_commands::light::LightKind::Omni, position: [0.0, 0.0, 50.0], target: [0.0; 3] }).unwrap();
    let light = r["id"].as_u64().unwrap();
    h.app.state.dialog = Some(loom_commands::Dialog::LightExclude { light });
    h.frames(3);
    assert!(!h.text_rects("Arm").is_empty() && h.text_rects("    Arm").is_empty(), "flat by default");
    h.click(h.find(Role::CheckBox, "Display Subtree").center());
    h.frames(2);
    assert!(!h.text_rects("    Arm").is_empty(), "Arm indented under Base");
    h.click(h.find(Role::CheckBox, "Display Subtree").center());
    // Search: "b*" finds Base and ball; Case Sensitive keeps Base only.
    let field = h.widgets.iter().find(|(r, t, _)| *r == Role::TextInput && t.is_empty()).map(|w| w.2).expect("the search field");
    h.click(field.center());
    h.run(vec![egui::Event::Text("b*".into())]);
    h.frames(2);
    assert!(h.text_rects("Arm").is_empty() && !h.text_rects("Base").is_empty() && !h.text_rects("ball").is_empty(), "b* finds Base and ball");
    h.click(h.find(Role::CheckBox, "Case Sensitive").center());
    h.frames(2);
    assert!(h.text_rects("Base").is_empty() && !h.text_rects("ball").is_empty(), "case: lowercase b only");
    h.click(field.center());
    h.mods = egui::Modifiers::COMMAND;
    h.key(egui::Key::A);
    h.mods = egui::Modifiers::NONE;
    h.key(egui::Key::Backspace);
    h.frames(2);
    // Selection Sets: Arms highlights Arm; the arrow excludes it.
    h.click(h.text_rects("Selection Sets")[0].center());
    h.frames(2);
    h.click(*h.text_centers("Arms").last().expect("the set in the list"));
    h.frames(2);
    h.click(h.find(Role::Button, ">>").center());
    h.click(h.find(Role::Button, "OK").center());
    h.frames(2);
    let l = h.app.state.scene.node(loom_scene::NodeId(light)).unwrap().object.light().unwrap().exclusion.clone();
    assert_eq!(l.nodes, vec![arm]);
}

/// Container rollout > Reload on a loaded container: its contents go back
/// to the most recently saved definition (unsaved: unavailable).
#[test]
fn container_reload_restores_the_saved_definition() {
    let d = tmp_dir("container-reload");
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1000.0));
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [0.0; 3], size: [10.0; 3] });
    let b = *h.app.state.selection.iter().next().unwrap();
    h.cmd(Command::CreateContainer { name: None, path: None });
    let c = *h.app.state.selection.iter().next().unwrap();
    h.app.panel_tab = crate::Tab::Modify;
    h.frames(3);
    h.click(h.find(Role::Button, "Reload").center());
    h.frames(2);
    assert_eq!(h.app.state.scene.descendants(c), vec![b], "unsaved: nothing to reload");
    let path = d.join("c.loomc").to_string_lossy().into_owned();
    h.cmd(Command::SaveContainer { id: Some(c.0), path: Some(path) });
    h.cmd(Command::SetTransform { id: b.0, position: Some([30.0, 0.0, 0.0]), rotation_deg: None, scale: None });
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Sphere, position: [0.0; 3], size: [5.0; 3] });
    let extra = *h.app.state.selection.iter().next().unwrap();
    h.cmd(Command::AddToContainer { id: Some(c.0), nodes: Some(vec![extra.0]) });
    h.cmd(Command::SelectNodes { ids: vec![c.0], op: loom_commands::SelectOp::Replace });
    h.click(h.find(Role::Button, "Reload").center());
    h.frames(2);
    assert_eq!(h.app.state.scene.descendants(c), vec![b], "the saved contents only");
    let x = h.app.state.scene.world_matrix(b).w_axis.x;
    assert!(x.abs() < 1e-3, "the box back where it was saved: {x}");
    assert!(h.app.state.scene.node(extra).is_none());
    h.cmd(Command::UndoSceneOperation);
    assert!(h.app.state.scene.node(extra).is_some(), "one undo step");
    let _ = std::fs::remove_dir_all(&d);
}

/// Container rollout > Contents > Override Obj Properties (off by
/// default): the objects in the container take the container helper's
/// display colour, hidden state and Renderable.
#[test]
fn container_override_object_properties() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1000.0));
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [0.0; 3], size: [10.0; 3] });
    let b = *h.app.state.selection.iter().next().unwrap();
    h.cmd(Command::CreateContainer { name: None, path: None });
    let c = *h.app.state.selection.iter().next().unwrap();
    h.app.panel_tab = crate::Tab::Modify;
    h.frames(3);
    let (scene, bn, cn) = (&h.app.state.scene, h.app.state.scene.node(b).unwrap(), h.app.state.scene.node(c).unwrap());
    assert!(!cn.container.as_ref().unwrap().override_properties, "off by default");
    assert_ne!(scene.display_color(bn), scene.display_color(cn));
    h.cmd(Command::SetNodesProperty { ids: vec![c.0], name: "Renderable".into(), value: false });
    assert!(h.app.state.scene.renders(h.app.state.scene.node(b).unwrap()), "the box renders by its own");
    h.click(h.find(Role::CheckBox, "Override Obj Properties").center());
    h.frames(2);
    let (scene, bn, cn) = (&h.app.state.scene, h.app.state.scene.node(b).unwrap(), h.app.state.scene.node(c).unwrap());
    assert!(cn.container.as_ref().unwrap().override_properties);
    assert_eq!(scene.display_color(bn), scene.display_color(cn), "the container's colour");
    assert!(!scene.renders(bn), "the container's Renderable");
    h.cmd(Command::SetNodesProperty { ids: vec![c.0], name: "Hidden".into(), value: true });
    assert!(!h.app.state.is_visible(h.app.state.scene.node(b).unwrap()), "hidden with the container");
    h.cmd(Command::SetNodesProperty { ids: vec![c.0], name: "Hidden".into(), value: false });
    h.cmd(Command::SelectNodes { ids: vec![c.0], op: loom_commands::SelectOp::Replace });
    // Tools > Containers > Override Object Properties turns it off again.
    super::widgets::menu_path(&mut h, &["Tools", "Containers", "Override Object Properties"]);
    h.frames(2);
    let (scene, bn, cn) = (&h.app.state.scene, h.app.state.scene.node(b).unwrap(), h.app.state.scene.node(c).unwrap());
    assert!(!cn.container.as_ref().unwrap().override_properties);
    assert!(scene.renders(bn) && scene.display_color(bn) != scene.display_color(cn), "off: the box's own");
}

/// Material Editor Options > Manual Update (default off): a sample slot
/// keeps showing what it showed until it is clicked.
#[test]
fn material_editor_manual_update() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1600.0));
    material_editor(&mut h);
    h.frames(2);
    assert!(!h.app.state.scene.material_editor.options.manual_update, "off by default");
    h.app.state.dialog = Some(loom_commands::Dialog::MaterialEditorOptions);
    h.frames(3);
    h.click(h.find(Role::CheckBox, "Manual Update").center());
    h.click(h.find(Role::Button, "OK").center());
    h.frames(2);
    assert!(h.app.state.scene.material_editor.options.manual_update);
    let key = |h: &Harness| h.ctx.data(|d| d.get_temp::<(String, egui::TextureHandle)>(egui::Id::new(("material_preview", 0usize)))).map(|(k, _)| k).expect("slot 1 shown");
    let shown = key(&h);
    h.cmd(Command::SetMaterialColor { slot: Some(0), which: "Diffuse".into(), rgb: [255, 0, 0] });
    h.frames(2);
    assert_eq!(key(&h), shown, "not updated by the change");
    let win = material_editor_rect(&h);
    let slot = h.widgets.iter().filter(|(_, _, r)| win.contains_rect(*r) && r.width() > 40.0 && (r.width() - r.height()).abs() < 1.0).map(|w| w.2).min_by(|a, b| (a.min.y, a.min.x).partial_cmp(&(b.min.y, b.min.x)).unwrap()).expect("the sample slots");
    h.click(slot.center());
    h.frames(2);
    assert_ne!(key(&h), shown, "a click shows the change");
}
