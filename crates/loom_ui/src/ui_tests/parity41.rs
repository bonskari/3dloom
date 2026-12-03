//! The parity41 round.

use super::*;
use egui::accesskit::Role;

/// Opens Preferences on tab `tab` and returns the window.
fn prefs_tab(h: &mut Harness, tab: &str) -> egui::Rect {
    h.cmd(Command::Preferences);
    h.frames(2);
    let win = h.ctx.memory(|m| m.area_rect(egui::Id::new("Preference Settings"))).unwrap();
    h.click(h.text_rect(tab, win).unwrap_or_else(|| panic!("no {tab} tab")).center());
    h.frames(2);
    h.ctx.memory(|m| m.area_rect(egui::Id::new("Preference Settings"))).unwrap()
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

/// The first colour of the last texture upload named `name` part.
fn uploaded_first_pixel(h: &Harness, tex: egui::TextureId) -> Option<egui::Color32> {
    h.textures.iter().rev().find(|(id, _)| *id == tex).and_then(|(_, d)| match &d.image {
        egui::ImageData::Color(c) => c.pixels.first().copied(),
        _ => None,
    })
}

/// Preferences > Gamma and LUT: Enable Gamma/LUT Correction (default off)
/// makes the Display Gamma (default 2.2) apply; a Display Gamma of 1.0
/// shows the Rendered Frame Window's mid grey darker (128 -> 56) and gives
/// the viewports a 2.2 power; Output Gamma is the Bitmap Files group's.
/// Cancel puts the settings back.
#[test]
fn preferences_gamma_and_lut_display_gamma() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1000.0));
    let grey = image::RgbaImage::from_pixel(8, 8, image::Rgba([128, 128, 128, 255]));
    {
        let r = &mut h.app.state.rendered;
        r.image = Some(std::sync::Arc::new(grey));
        r.version += 1;
        r.dirty = None;
        r.open = true;
    }
    h.frames(2);
    let tex = h.app.rfw.main.texture_id().expect("the rendered frame shows");
    assert_eq!(uploaded_first_pixel(&h, tex), Some(egui::Color32::from_gray(128)), "as rendered");
    let g = &h.app.state.scene.render.gamma;
    assert!(!g.enabled && g.display == 2.2 && !g.affect_color_selectors && !g.affect_material_editor, "the reference's defaults");
    prefs_tab(&mut h, "Gamma and LUT");
    h.click(h.find(Role::CheckBox, "Enable Gamma/LUT Correction").center());
    h.frames(2);
    assert!(h.app.state.scene.render.gamma.enabled);
    assert_eq!(h.app.state.scene.render.gamma.display_power(), None, "2.2: shown as drawn");
    let r = h.spinner_after("Gamma:");
    type_into(&mut h, r, "1");
    assert!((h.app.state.scene.render.gamma.display - 1.0).abs() < 1e-4);
    let p = h.app.state.scene.render.gamma.display_power().expect("a display gamma applies");
    assert!((p - 2.2).abs() < 1e-4, "the viewports' power: {p}");
    h.frames(2);
    assert_eq!(uploaded_first_pixel(&h, tex), Some(egui::Color32::from_gray(56)), "mid grey shown for a gamma of 1.0");
    let r = h.spinner_after("Output Gamma:");
    type_into(&mut h, r, "1.8");
    assert!((h.app.state.scene.render.gamma.output - 1.8).abs() < 1e-4);
    assert_eq!(h.app.state.scene.render.gamma.output_gamma(), Some(1.8), "saved renders use it");
    h.click(h.find(Role::Button, "Cancel").center());
    h.frames(2);
    let g = &h.app.state.scene.render.gamma;
    assert!(!g.enabled && g.display == 2.2 && g.output == 2.2, "Cancel: back to the settings at open");
}

/// Gamma and LUT > Affect Color Selectors (default off): the colour
/// swatches and the Color Selector show the display gamma; Affect Material
/// Editor does the same for the sample slots.
#[test]
fn preferences_gamma_affect_color_selectors_and_material_editor() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1000.0));
    prefs_tab(&mut h, "Gamma and LUT");
    h.click(h.find(Role::CheckBox, "Enable Gamma/LUT Correction").center());
    let r = h.spinner_after("Gamma:");
    type_into(&mut h, r, "1");
    assert_eq!(crate::color_selector::shown(&h.ctx, [128; 3]), egui::Color32::from_gray(128), "the swatches are not changed by default");
    h.click(h.find(Role::CheckBox, "Affect Color Selectors").center());
    h.frames(2);
    assert!(h.app.state.scene.render.gamma.affect_color_selectors);
    assert_eq!(crate::color_selector::shown(&h.ctx, [128; 3]), egui::Color32::from_gray(56), "a swatch's mid grey for a gamma of 1.0");
    h.click(h.find(Role::CheckBox, "Affect Material Editor").center());
    h.frames(2);
    assert!(h.app.state.scene.render.gamma.affect_material_editor);
    h.click(h.find(Role::Button, "OK").center());
    h.frames(2);
    assert!(h.app.state.scene.render.gamma.affect_material_editor, "OK keeps them");
    // Correction off: nothing is changed whatever the switches say.
    h.cmd(Command::GammaSettings { enabled: Some(false), output_gamma: None, override_gamma: None, use_system: None, display_gamma: None, affect_color_selectors: None, affect_material_editor: None, input_gamma: None });
    assert_eq!(crate::color_selector::shown(&h.ctx, [128; 3]), egui::Color32::from_gray(128));
}

/// Viewport Configuration > Lighting and Shadows > Enable Exposure Control
/// in Viewport (default off) is available with Enable Hardware Shading and
/// is what the Realistic view tells the renderer.
#[test]
fn lighting_enable_exposure_control_in_viewport() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1000.0));
    let i = h.app.state.active_viewport;
    assert!(!h.app.state.active().exposure_in_viewport, "off by default");
    h.cmd(Command::ConfigureViewports { panel: Some("Lighting and Shadows".into()) });
    h.frames(2);
    h.click(h.find(Role::CheckBox, "Enable Exposure Control in Viewport").center());
    h.frames(2);
    assert!(!h.app.state.active().exposure_in_viewport, "unavailable without hardware shading");
    h.click(h.find(Role::CheckBox, "Enable Hardware Shading").center());
    h.frames(2);
    h.click(h.find(Role::CheckBox, "Enable Exposure Control in Viewport").center());
    h.frames(2);
    assert!(h.app.state.active().exposure_in_viewport);
    assert!(h.app.view_env(i).exposure, "the Realistic view asks for the exposure control");
}

/// The viewport mesh shader (with its display gamma) builds on the GPU.
#[test]
fn viewport_shader_builds() {
    let Some(h) = Harness::with_gpu() else {
        eprintln!("no GPU adapter: skipped");
        return;
    };
    let crate::realistic::Gpu::Ready(rs) = &h.app.gpu else { panic!("the GPU is ready") };
    let _ = loom_render::ViewportRenderer::new(&rs.device, rs.target_format, 1);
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

/// Configure Button Sets: a set saved under a name (Sets field, Save) is
/// kept in the settings and listed in the Utilities panel's Sets list, which
/// switches between it and the built-in Default; Delete removes it.
#[test]
fn utilities_named_button_sets() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1000.0));
    h.app.panel_tab = crate::Tab::Utilities;
    h.frames(2);
    assert_eq!(h.app.state.utility_set, "Default");
    h.click(h.find(Role::Button, "Configure Button Sets").center());
    let win = || egui::Id::new("Configure Button Sets");
    let rect = |h: &Harness| h.ctx.memory(|m| m.area_rect(win())).expect("the dialog");
    // Total Buttons down, then Panorama Exporter onto the first button.
    let spin = h.spinner_after("Total Buttons:");
    h.drag(spin.center(), spin.center() + egui::vec2(0.0, 200.0));
    h.click(h.text_rect("Panorama Exporter", rect(&h)).unwrap().center());
    let first = h.find_all(Role::Button, "Measure").into_iter().filter(|r| rect(&h).contains_rect(*r)).max_by(|a, b| a.min.x.total_cmp(&b.min.x)).expect("the first button");
    h.click(first.center());
    // Name it in the Sets field and Save.
    let field = right_of(&h, Role::TextInput, h.find_all(Role::Label, "Sets:").into_iter().find(|r| rect(&h).contains_rect(*r)).expect("the dialog's Sets field"));
    type_into(&mut h, field, "Rendering");
    h.click(h.find(Role::Button, "Save").center());
    h.frames(2);
    let saved = h.app.state.prefs.utility_sets.iter().find(|s| s.name == "Rendering").expect("saved").clone();
    assert_eq!(saved.buttons.first().map(String::as_str), Some("Panorama Exporter"));
    assert_eq!(h.app.state.utility_set, "Rendering");
    assert_eq!(h.app.state.utility_buttons, saved.buttons, "the panel shows it");
    h.click(h.text_rect("OK", rect(&h)).unwrap().center());
    // The panel's Sets list goes back to Default and again to the saved set.
    let sets = h.find_all(Role::Label, "Sets:")[0];
    // An entry of the open list, below the combo box (the menu bar has a Rendering menu too).
    let pick = |h: &mut Harness, entry: &str| {
        let combo = right_of(h, Role::ComboBox, sets);
        h.click(combo.center());
        let item = h.find_all(Role::Button, entry).into_iter().find(|r| r.min.y >= combo.max.y - 1.0 && (r.min.x - combo.min.x).abs() < 40.0).unwrap_or_else(|| panic!("{entry} in the Sets list"));
        h.click(item.center());
    };
    pick(&mut h, "Default");
    assert_eq!(h.app.state.utility_set, "Default");
    assert_eq!(h.app.state.utility_buttons, loom_commands::state::default_utility_buttons());
    pick(&mut h, "Rendering");
    assert_eq!(h.app.state.utility_buttons, saved.buttons);
    // Delete it in the dialog: the panel is back on Default.
    h.click(h.find(Role::Button, "Configure Button Sets").center());
    h.click(h.find(Role::Button, "Delete").center());
    h.frames(2);
    assert!(h.app.state.prefs.utility_sets.is_empty(), "deleted");
    assert_eq!(h.app.state.utility_set, "Default");
    assert_eq!(h.app.state.utility_buttons, loom_commands::state::default_utility_buttons());
}

/// Preferences > Files > Reload textures on change (default on): a shown
/// bitmap whose file date changes is read again; off, it is kept.
#[test]
fn preferences_reload_textures_on_change() {
    let dir = std::env::temp_dir().join(format!("loom-ui-reload-textures-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("swatch.png");
    let write = |c: [u8; 3], secs: u64| {
        image::RgbaImage::from_pixel(4, 4, image::Rgba([c[0], c[1], c[2], 255])).save(&file).unwrap();
        let f = std::fs::File::options().write(true).open(&file).unwrap();
        f.set_modified(std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(secs)).unwrap();
    };
    write([255, 0, 0], 1_000_000);
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1000.0));
    assert!(h.app.state.prefs.reload_textures_on_change, "on by default");
    let map = loom_scene::Map::bitmap(file.to_string_lossy().into_owned(), 1.0);
    let colour = |h: &mut Harness| {
        let images = h.app.map_images(&map);
        loom_scene::maps::eval(&map, [0.5, 0.5], &images)
    };
    assert!(colour(&mut h)[0] > 0.9, "red at first");
    h.frames(40);
    write([0, 0, 255], 2_000_000);
    h.frames(40);
    let c = colour(&mut h);
    assert!(c[2] > 0.9 && c[0] < 0.1, "read again when its date changed: {c:?}");
    // Off in Preferences > Files: the file is kept as read.
    prefs_tab(&mut h, "Files");
    h.click(h.find(Role::CheckBox, "Reload textures on change").center());
    h.click(h.find(Role::Button, "OK").center());
    assert!(!h.app.state.prefs.reload_textures_on_change);
    let generation = h.app.state.bitmap_generation;
    write([0, 255, 0], 3_000_000);
    h.frames(40);
    assert_eq!(h.app.state.bitmap_generation, generation, "not reloaded");
    // The file's date is not looked at (the colour itself can be dropped
    // from the cache by a viewport that does not show this map).
    let seen = h.app.bitmap_dates.get(&file.to_string_lossy().into_owned()).copied().flatten();
    assert_eq!(seen, Some(std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(2_000_000)), "the date seen before it was turned off");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A container's Display group (Modify panel): Name and Status show its
/// name and status (Unsaved, Open, Closed, Unloaded) in the viewports;
/// Preferences > Containers > Display Status in Viewports shows every
/// container's status (Always), none (Never) or each one's own (Per Container).
#[test]
fn container_display_status_and_its_preference() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1000.0));
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [0.0; 3], size: [10.0; 3] });
    h.cmd(Command::CreateContainer { name: None, path: None });
    let c = *h.app.state.selection.iter().next().unwrap();
    let name = h.app.state.scene.node(c).unwrap().name.clone();
    let labels = |h: &Harness| loom_commands::helpers::helper_labels(&h.app.state, c).into_iter().map(|(_, t)| t).collect::<Vec<_>>();
    assert!(labels(&h).is_empty(), "no label by default");
    assert_eq!(h.app.state.prefs.container_status_display, 2, "Per Container");
    h.app.panel_tab = crate::Tab::Modify;
    h.frames(2);
    h.click(h.find(Role::CheckBox, "Status").center());
    h.frames(2);
    assert!(h.app.state.scene.node(c).unwrap().container.as_ref().unwrap().display_status);
    assert_eq!(labels(&h), vec!["Unsaved".to_owned()]);
    h.click(h.find(Role::CheckBox, "Name").center());
    h.frames(2);
    assert_eq!(labels(&h), vec![format!("{name}\nUnsaved")]);
    assert!(!h.text_rects(&format!("{name}\nUnsaved")).is_empty(), "drawn in the viewports");
    prefs_tab(&mut h, "Containers");
    h.click(h.find(Role::RadioButton, "Never").center());
    h.frames(2);
    assert_eq!(h.app.state.prefs.container_status_display, 1);
    assert_eq!(labels(&h), vec![name.clone()], "Never: the name only");
    h.click(h.find(Role::RadioButton, "Always").center());
    h.click(h.find(Role::Button, "OK").center());
    h.cmd(Command::SetContainerDisplayStatus { id: Some(c.0), on: false });
    h.cmd(Command::SetParameter { id: c.0, name: "Show Name".into(), value: 0.0 });
    assert_eq!(labels(&h), vec!["Unsaved".to_owned()], "Always: shown whatever the container says");
}
