//! The parity43 round.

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

/// Types `text` into the field at `r` (select all, type, Enter).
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
    let d = std::env::temp_dir().join(format!("loom-parity43-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn gamma_on(h: &mut Harness) {
    h.cmd(Command::GammaSettings { enabled: Some(true), output_gamma: None, override_gamma: None, use_system: None, display_gamma: None, affect_color_selectors: None, affect_material_editor: None, input_gamma: None });
}

/// The pixel at (`x`, `y`) of what sample slot `slot` shows now.
fn slot_pixel(h: &Harness, slot: usize, x: usize, y: usize) -> egui::Color32 {
    let (_, tex) = h.ctx.data(|d| d.get_temp::<(String, egui::TextureHandle)>(egui::Id::new(("material_preview", slot)))).expect("the slot is shown");
    h.textures
        .iter()
        .rev()
        .find(|(id, _)| *id == tex.id())
        .and_then(|(_, d)| match &d.image {
            egui::ImageData::Color(c) => Some(c.pixels[y * c.size[0] + x]),
            _ => None,
        })
        .expect("the slot's picture was uploaded")
}

fn slot_size(h: &Harness, slot: usize) -> usize {
    let (_, tex) = h.ctx.data(|d| d.get_temp::<(String, egui::TextureHandle)>(egui::Id::new(("material_preview", slot)))).expect("the slot is shown");
    tex.size()[0]
}

/// Environment > Environment Map: the Select Bitmap Image File dialog's
/// Gamma group (with Gamma/LUT Correction on) sets how the map is read;
/// the renderer gets its colours raised by gamma / 2.2.
#[test]
fn environment_map_gamma_group() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1200.0));
    h.app.native_file_dialogs = false;
    let d = tmp_dir("env-gamma");
    let p = d.join("sky.png");
    image::RgbaImage::from_pixel(2, 2, image::Rgba([128, 128, 128, 255])).save(&p).unwrap();
    assert_eq!(h.app.state.scene.environment.map_gamma, loom_scene::material::BitmapGamma::System, "the system default");
    gamma_on(&mut h);
    h.cmd(Command::EnvironmentDialogToggle);
    h.frames(3);
    let label = h.text_rects("Environment Map:")[0];
    h.click(right_of(&h, Role::Button, label).center());
    h.frames(2);
    assert_eq!(h.app.state.dialog, Some(loom_commands::Dialog::EnvironmentMap));
    let over = h.find(Role::RadioButton, "Override");
    h.click(over.center());
    h.frames(2);
    let spin = right_of(&h, Role::SpinButton, over);
    type_into(&mut h, spin, "1");
    super::choose_file(&mut h, &p, "Open");
    h.frames(2);
    let e = &h.app.state.scene.environment;
    assert!(e.map().is_some_and(|m| m.ends_with("sky.png")), "{:?}", e.background_map);
    assert_eq!(e.map_gamma, loom_scene::material::BitmapGamma::Override(1.0));
    let power = h.app.state.scene.environment_map_power().expect("read for gamma 1.0");
    assert!((power - 1.0 / 2.2).abs() < 1e-4, "{power}");
    assert_eq!(h.app.environment().map_power, Some(power), "the renderer gets it");
    h.cmd(Command::GammaSettings { enabled: Some(false), output_gamma: None, override_gamma: None, use_system: None, display_gamma: None, affect_color_selectors: None, affect_material_editor: None, input_gamma: None });
    assert_eq!(h.app.environment().map_power, None, "correction off: as stored");
    let _ = std::fs::remove_dir_all(&d);
}

/// The Material Editor's sample slots read their bitmaps with the Input
/// Gamma too: Preferences > Gamma and LUT > Input Gamma 1.0 shows a grey
/// bitmap brighter on the sample sphere.
#[test]
fn sample_slots_read_bitmaps_with_the_input_gamma() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1200.0));
    let d = tmp_dir("slot-gamma");
    let p = d.join("grey.png");
    image::RgbaImage::from_pixel(4, 4, image::Rgba([128, 128, 128, 255])).save(&p).unwrap();
    material_editor(&mut h);
    h.cmd(Command::SetMaterialMap { slot: None, map: "Diffuse Color".into(), path: Some(p.to_string_lossy().into_owned()), amount: None });
    h.frames(3);
    let n = slot_size(&h, 0);
    let before = slot_pixel(&h, 0, n / 2, n / 2);
    prefs_tab(&mut h, "Gamma and LUT");
    h.click(h.find(Role::CheckBox, "Enable Gamma/LUT Correction").center());
    h.frames(2);
    let r = h.spinner_after("Input Gamma:");
    type_into(&mut h, r, "1");
    h.click(h.find(Role::Button, "OK").center());
    h.frames(3);
    let after = slot_pixel(&h, 0, n / 2, n / 2);
    assert!(after.r() as i32 > before.r() as i32 + 15, "brighter read with an input gamma of 1.0: {before:?} -> {after:?}");
    let _ = std::fs::remove_dir_all(&d);
}

/// Tools > Containers: Select Content's Container selects the container of
/// the selected object; Make All Content Unique opens a closed container
/// and leaves its definition file; Inherited Content > Merge Container
/// Source takes the file's saved contents and leaves it too. One undo step each.
#[test]
fn containers_menu_select_unique_and_merge() {
    let d = tmp_dir("containers");
    let path = d.join("c.loomc");
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1000.0));
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [0.0; 3], size: [10.0; 3] });
    let b = *h.app.state.selection.iter().next().unwrap();
    let r = h.app.dispatch(Command::CreateContainer { name: None, path: Some(path.to_string_lossy().into_owned()) }).unwrap();
    let c = loom_scene::NodeId(r["container"].as_u64().unwrap());
    h.cmd(Command::SelectNodes { ids: vec![b.0], op: loom_commands::SelectOp::Replace });
    super::widgets::menu_path(&mut h, &["Tools", "Containers", "Select Content's Container"]);
    h.frames(2);
    assert_eq!(h.app.state.selection.iter().copied().collect::<Vec<_>>(), vec![c], "the box's container");
    let info = |h: &Harness| h.app.state.scene.node(c).unwrap().container.clone().unwrap();
    // Closed (its definition saved), then made unique: open, no file.
    h.cmd(Command::SetContainerOpen { id: Some(c.0), open: false });
    assert!(path.is_file() && !info(&h).open);
    h.cmd(Command::SelectNodes { ids: vec![c.0], op: loom_commands::SelectOp::Replace });
    super::widgets::menu_path(&mut h, &["Tools", "Containers", "Make All Content Unique"]);
    h.frames(2);
    assert!(info(&h).open && info(&h).path.is_empty(), "{:?}", info(&h).status());
    assert_eq!(h.app.state.scene.descendants(c), vec![b], "its contents stay, now local");
    h.cmd(Command::UndoSceneOperation);
    assert!(!info(&h).open && !info(&h).path.is_empty(), "one undo step");
    // Open, the box moved: Merge Container Source takes the saved box back.
    h.cmd(Command::SetContainerOpen { id: Some(c.0), open: true });
    h.cmd(Command::SetTransform { id: b.0, position: Some([30.0, 0.0, 0.0]), rotation_deg: None, scale: None });
    h.cmd(Command::SelectNodes { ids: vec![c.0], op: loom_commands::SelectOp::Replace });
    super::widgets::menu_path(&mut h, &["Tools", "Containers", "Inherited Content", "Merge Container Source"]);
    h.frames(2);
    assert!(info(&h).open && info(&h).path.is_empty());
    let x = h.app.state.scene.world_matrix(b).w_axis.x;
    assert!(x.abs() < 1e-3, "the saved contents: {x}");
    h.cmd(Command::UndoSceneOperation);
    assert!((h.app.state.scene.world_matrix(b).w_axis.x - 30.0).abs() < 1e-3 && !info(&h).path.is_empty(), "one undo step");
    let _ = std::fs::remove_dir_all(&d);
}

/// Material Editor Options > Custom Background (default off): its file
/// button picks a bitmap, and with Background on the slot shows it behind
/// the sample instead of the checker.
#[test]
fn material_editor_options_custom_background() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1600.0));
    let d = tmp_dir("custom-bg");
    let bg = d.join("red.png");
    image::RgbaImage::from_pixel(4, 4, image::Rgba([255, 0, 0, 255])).save(&bg).unwrap();
    material_editor(&mut h);
    h.cmd(Command::SetMaterialEditorOption { name: "Background".into(), value: 1.0 });
    h.frames(3);
    let corner = slot_pixel(&h, 0, 1, 1);
    assert!(corner.r() < 160 && corner.r() == corner.g(), "the checker: {corner:?}");
    assert!(!h.app.state.scene.material_editor.options.custom_background, "off by default");
    h.app.state.dialog = Some(loom_commands::Dialog::MaterialEditorOptions);
    h.frames(3);
    h.click(h.find(Role::CheckBox, "Custom Background").center());
    let cb = h.find(Role::CheckBox, "Custom Background");
    h.click(right_of(&h, Role::Button, cb).center());
    h.frames(2);
    assert_eq!(h.app.state.dialog, Some(loom_commands::Dialog::MaterialEditorBackgroundFile));
    super::choose_file(&mut h, &bg, "Open");
    h.frames(2);
    assert_eq!(h.app.state.dialog, Some(loom_commands::Dialog::MaterialEditorOptions), "back to the options");
    assert!(h.find(Role::CheckBox, "Custom Background").is_positive(), "the window is shown");
    h.click(h.find(Role::Button, "OK").center());
    h.frames(3);
    let o = &h.app.state.scene.material_editor.options;
    assert!(o.custom_background && o.custom_background_file.ends_with("red.png"), "{o:?}");
    let corner = slot_pixel(&h, 0, 1, 1);
    assert!(corner.r() > 240 && corner.g() < 15 && corner.b() < 15, "the custom background: {corner:?}");
    let _ = std::fs::remove_dir_all(&d);
}

/// Select Bitmap Image File: Preview (default on) shows the picked file's
/// thumbnail, Statistics its resolution and colour depth, Location its
/// path; Sequence (default off) on a numbered file makes the Bitmap play
/// the numbered files.
#[test]
fn select_bitmap_dialog_preview_statistics_and_sequence() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1200.0));
    let d = tmp_dir("select-bitmap");
    for i in 1..=3 {
        image::RgbaImage::from_pixel(6, 4, image::Rgba([40 * i, 80, 120, 255])).save(d.join(format!("seq000{i}.png"))).unwrap();
    }
    material_editor(&mut h);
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
    click_text(&mut h, "Look in:", SCREEN, 40.0);
    h.mods = egui::Modifiers::COMMAND;
    h.key(egui::Key::A);
    h.mods = egui::Modifiers::NONE;
    h.run(vec![egui::Event::Text(d.to_string_lossy().into_owned())]);
    h.key(egui::Key::Enter);
    h.frames(2);
    let uploads = h.textures.len();
    click_text(&mut h, "File name:", SCREEN, 40.0);
    h.run(vec![egui::Event::Text("seq0001.png".into())]);
    h.frames(3);
    let lines: Vec<String> = h.widgets.iter().filter(|(_, t, _)| t.starts_with("Statistics") || t.starts_with("Location")).map(|w| format!("{} {:?}", w.1, w.2)).collect();
    assert!(h.widgets.iter().any(|(_, t, _)| t == "Statistics: 6x4, RGBA Color 8 Bits/Channel, Single Image"), "the statistics line: {lines:?}");
    let location = format!("Location: {}", d.join("seq0001.png").display());
    assert!(h.widgets.iter().any(|(_, t, _)| *t == location), "the location line: {lines:?}");
    let thumb = |h: &Harness, from: usize| h.textures[from..].iter().any(|(_, t)| matches!(&t.image, egui::ImageData::Color(c) if t.pos.is_none() && (c.size[0] as i64 * 2 - c.size[1] as i64 * 3).abs() <= 3));
    assert!(thumb(&h, uploads), "Preview: the 6 x 4 image's thumbnail");
    h.click(h.find(Role::CheckBox, "Sequence").center());
    // (below SCREEN: the dialog is taller with the thumbnail)
    let screen = h.screen;
    click_text(&mut h, "Open", screen, 0.0);
    assert_eq!(h.app.state.dialog, None);
    let map = editor_material(&h).map("Diffuse Color").cloned().unwrap();
    assert_eq!(map.time.files.len(), 3, "the numbered files: {:?}", map.time.files);
    assert!(map.path.ends_with("seq0001.png"), "{}", map.path);
    let _ = std::fs::remove_dir_all(&d);
}

/// Preferences > Files: Save Schematic View and Save File Properties
/// (both default on); off, a saved scene file keeps none of them.
#[test]
fn files_prefs_save_schematic_view_and_file_properties() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1200.0));
    let d = tmp_dir("files-prefs");
    h.app.state.file_properties.title = "Harbour".into();
    h.app.state.schematics.create();
    let saved = |h: &mut Harness, name: &str| {
        let p = d.join(name);
        h.cmd(Command::SaveFileAs { path: Some(p.to_string_lossy().into_owned()) });
        loom_commands::file::read(&p).expect("the saved scene").settings
    };
    let s = saved(&mut h, "on.loom");
    assert_eq!(s.file_properties.title, "Harbour", "on by default: saved");
    assert_eq!(s.schematic_views.list.len(), 1);
    prefs_tab(&mut h, "Files");
    h.click(h.find(Role::CheckBox, "Save Schematic View").center());
    h.click(h.find(Role::CheckBox, "Save File Properties").center());
    h.click(h.find(Role::Button, "OK").center());
    h.frames(2);
    assert!(!h.app.state.prefs.save_schematic_view && !h.app.state.prefs.save_file_properties);
    let s = saved(&mut h, "off.loom");
    assert!(s.file_properties.title.is_empty() && s.schematic_views.list.is_empty(), "off: not saved");
    assert_eq!(h.app.state.file_properties.title, "Harbour", "the scene keeps them");
    let _ = std::fs::remove_dir_all(&d);
}

/// A camera's Depth of Field Parameters: Use Original Location (default
/// on), Sample Bias (default 0.5) and the Scanline Renderer Params Disable
/// Filtering / Disable Antialiasing (default off), set in the Modify panel.
#[test]
fn camera_depth_of_field_sampling_parameters() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 2400.0));
    let r = h.app.dispatch(Command::CreateCameraAt { target: false, position: [0.0, -100.0, 20.0], look_at: [0.0, 0.0, 20.0] }).unwrap();
    let id = loom_scene::NodeId(r["id"].as_u64().unwrap());
    h.cmd(Command::SetParameter { id: id.0, name: "Multi-Pass Enable".into(), value: 1.0 });
    h.app.panel_tab = crate::Tab::Modify;
    h.frames(3);
    let dof = |h: &Harness| match &h.app.state.scene.node(id).unwrap().object {
        loom_scene::ObjectKind::Camera { mp_dof, .. } => mp_dof.clone(),
        _ => panic!("a camera"),
    };
    let o = dof(&h);
    assert!(o.use_original_location.get() && o.sample_bias.get() == 0.5 && !o.disable_filtering.get() && !o.disable_antialiasing.get(), "the reference's defaults");
    h.click(h.find(Role::CheckBox, "Use Original Location").center());
    h.click(h.find(Role::CheckBox, "Disable Antialiasing").center());
    let r = h.spinner_after("Sample Bias:");
    type_into(&mut h, r, "0.8");
    let o = dof(&h);
    assert!(!o.use_original_location.get() && o.disable_antialiasing.get() && !o.disable_filtering.get(), "{o:?}");
    assert!((o.sample_bias.get() - 0.8).abs() < 1e-4, "{}", o.sample_bias.get());
}

/// Material Editor > Utilities: Condense Material Editor Slots keeps the
/// slots of materials objects use (moved to the front), Reset Material
/// Editor Slots gives every slot a default material, and Restore Material
/// Editor Slots brings back the slots before either.
#[test]
fn material_editor_utilities_reset_condense_restore_slots() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1600.0));
    material_editor(&mut h);
    // Slot 2 on the box; slot 1 edited but on no object.
    h.cmd(Command::MaterialEditorSlot { slot: 0 });
    h.cmd(Command::SetMaterialColor { slot: Some(0), which: "Diffuse".into(), rgb: [255, 0, 0] });
    h.cmd(Command::MaterialEditorSlot { slot: 1 });
    h.cmd(Command::SetMaterialColor { slot: Some(1), which: "Diffuse".into(), rgb: [0, 255, 0] });
    h.cmd(Command::AssignMaterialToSelection);
    h.frames(2);
    let before = h.app.state.scene.material_editor.slots.clone();
    let used = before[1].expect("slot 2's material");
    assert!(before[0].is_some());
    let utility = |h: &mut Harness, label: &str| {
        let win = material_editor_rect(h);
        click_text(h, "Utilities", win, 0.0);
        h.click(h.find(Role::Button, label).center());
        h.frames(2);
    };
    utility(&mut h, "Condense Material Editor Slots");
    let slots = &h.app.state.scene.material_editor.slots;
    assert_eq!(slots[0], Some(used), "the used material first");
    assert!(slots[1..].iter().all(|s| s.is_none()), "the rest default: {slots:?}");
    utility(&mut h, "Restore Material Editor Slots");
    assert_eq!(h.app.state.scene.material_editor.slots, before, "restored");
    utility(&mut h, "Reset Material Editor Slots");
    assert!(h.app.state.scene.material_editor.slots.iter().all(|s| s.is_none()));
    utility(&mut h, "Restore Material Editor Slots");
    assert_eq!(h.app.state.scene.material_editor.slots, before);
}
