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
    type_into(&mut h, h.spinner_after("Gamma:"), "1");
    assert!((h.app.state.scene.render.gamma.display - 1.0).abs() < 1e-4);
    let p = h.app.state.scene.render.gamma.display_power().expect("a display gamma applies");
    assert!((p - 2.2).abs() < 1e-4, "the viewports' power: {p}");
    h.frames(2);
    assert_eq!(uploaded_first_pixel(&h, tex), Some(egui::Color32::from_gray(56)), "mid grey shown for a gamma of 1.0");
    type_into(&mut h, h.spinner_after("Output Gamma:"), "1.8");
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
    type_into(&mut h, h.spinner_after("Gamma:"), "1");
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
    h.cmd(Command::GammaSettings { enabled: Some(false), output_gamma: None, override_gamma: None, use_system: None, display_gamma: None, affect_color_selectors: None, affect_material_editor: None });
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
