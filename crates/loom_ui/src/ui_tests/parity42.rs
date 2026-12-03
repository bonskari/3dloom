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
    let undo = h.app.state.undo.len();
    click_text(&mut h, "Open", SCREEN, 0.0);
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
