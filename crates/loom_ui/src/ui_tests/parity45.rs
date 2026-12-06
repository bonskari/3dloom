//! The parity45 round: Patch Select, Delete Patch, PatchDeform, Welder,
//! Quadify Mesh, Channel Info's modifiers.

use super::*;
use egui::accesskit::Role;

/// Opens a menu bar menu and its submenus, then clicks the item.
fn menu_path(h: &mut Harness, path: &[&str]) {
    h.click(h.find(Role::Button, path[0]).center());
    let in_menu = |h: &Harness, label: &str| {
        let cp = egui::containers::panel::PanelState::load(&h.ctx, egui::Id::new("command_panel")).map(|p| p.rect);
        let all = h.find_all(Role::Button, label);
        all.iter().copied().find(|r| !cp.is_some_and(|c| c.contains(r.center()))).unwrap_or_else(|| panic!("no menu entry {label:?}: {all:?}")).center()
    };
    for sub in &path[1..path.len() - 1] {
        let p = in_menu(h, sub);
        h.run(vec![egui::Event::PointerMoved(p)]);
        h.frames(2);
    }
    let p = in_menu(h, path[path.len() - 1]);
    h.click(p);
}

/// A 30 × 30 Quad Patch of 2 × 2 patches at the origin, framed, Modify panel open.
fn patch_grid(h: &mut Harness) -> loom_scene::NodeId {
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1000.0));
    h.cmd(Command::CreatePatchGrid { quad: true, position: [0.0; 3], length: 30.0, width: 30.0 });
    let id = selected(h)[0];
    h.cmd(Command::SetParameter { id: id.0, name: "Length Segs".into(), value: 2.0 });
    h.cmd(Command::SetParameter { id: id.0, name: "Width Segs".into(), value: 2.0 });
    framed(h);
    h.app.panel_tab = crate::Tab::Modify;
    h.frames(2);
    id
}

fn world(h: &Harness, id: loom_scene::NodeId, p: Vec3) -> egui::Pos2 {
    h.screen_of(h.app.state.scene.world_matrix(id).transform_point3(p))
}

/// Modifiers > Selection Modifiers > Patch Select; 4 is its Patch level; a
/// click picks a patch and the rollout reads "Patch 1 Selected"; Modifiers >
/// Patch/Spline Editing > Delete Patch above deletes it.
#[test]
fn patch_select_picks_a_patch_and_delete_patch_removes_it() {
    let mut h = Harness::new();
    let id = patch_grid(&mut h);
    menu_path(&mut h, &["Modifiers", "Selection Modifiers", "Patch Select"]);
    h.frames(2);
    assert_eq!(h.app.state.scene.node(id).unwrap().modifiers.last().map(|m| m.name.as_str()), Some("Patch Select"));
    h.key(egui::Key::Num4);
    assert_eq!(h.app.state.level_label(h.app.state.selection_mode), "Patch");
    h.click(world(&h, id, Vec3::new(-7.0, -8.0, 0.0)));
    assert_eq!(h.sub_count(), 1, "a click on the surface picks one patch");
    h.frames(2);
    assert_eq!(h.text_rects("Patch 1 Selected").len(), 1, "the selection information line");
    // The Move tool moves nothing at a Patch Select level.
    let before = h.app.state.scene.eval_mesh(id).value.mesh.aabb();
    h.key(egui::Key::W);
    let c = world(&h, id, Vec3::new(-7.0, -8.0, 0.0));
    h.drag(c, c + egui::vec2(60.0, 0.0));
    assert_eq!(h.app.state.scene.eval_mesh(id).value.mesh.aabb(), before);
    menu_path(&mut h, &["Modifiers", "Patch/Spline Editing", "Delete Patch"]);
    h.frames(2);
    let e = h.app.state.scene.eval_mesh(id);
    assert_eq!(e.value.patch.as_ref().map(|p| p.patches.len()), Some(3), "{:?}", e.warnings);
}

/// Patch Select Parameters: Get Vertex Selection at the Patch level takes
/// the patches using the picked vertex; Select Open Edges at the Edge level
/// takes the eight outline edges.
#[test]
fn patch_select_get_vertex_selection_and_select_open_edges() {
    let mut h = Harness::new();
    let id = patch_grid(&mut h);
    menu_path(&mut h, &["Modifiers", "Selection Modifiers", "Patch Select"]);
    h.frames(2);
    h.key(egui::Key::Num1);
    // The grid's middle vertex: all four patches use it.
    h.click(world(&h, id, Vec3::ZERO));
    assert_eq!(h.sub_count(), 1, "the vertex");
    h.key(egui::Key::Num4);
    h.frames(1);
    h.click(h.find(Role::Button, "Get Vertex Selection").center());
    assert_eq!(h.sub_count(), 4);
    h.key(egui::Key::Num3);
    h.frames(1);
    h.click(h.find(Role::Button, "Select Open Edges").center());
    assert_eq!(h.sub_count(), 8);
    h.frames(2);
    assert_eq!(h.text_rects("8 Edges Selected").len(), 1);
}

/// Modifiers > Animation Modifiers > PatchDeform on a plane, Pick Patch,
/// then a click on the patch object: the plane lies on the patch.
#[test]
fn patch_deform_picks_a_patch_in_the_viewport() {
    let mut h = Harness::new();
    let patch = patch_grid(&mut h);
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Plane, position: [40.0, 0.0, 0.0], size: [10.0, 10.0, 0.0] });
    let plane = selected(&h)[0];
    framed(&mut h);
    menu_path(&mut h, &["Modifiers", "Animation Modifiers", "PatchDeform"]);
    h.frames(2);
    assert_eq!(h.app.state.scene.node(plane).unwrap().modifiers[0].name, "PatchDeform");
    h.click_widget("Pick Patch");
    assert_eq!(h.app.state.pick_mode, Some(loom_commands::PickMode::ModifierNode));
    h.click(world(&h, patch, Vec3::new(7.0, 8.0, 0.0)));
    match &h.app.state.scene.node(plane).unwrap().modifiers[0].modifier {
        loom_scene::Modifier::PatchDeform(d) => assert_eq!(d.patch, Some(patch)),
        m => panic!("{m:?}"),
    }
    let e = h.app.state.scene.eval_mesh(plane);
    assert!(e.warnings.is_empty(), "{:?}", e.warnings);
    h.frames(2);
    let name = h.app.state.scene.node(patch).unwrap().name.clone();
    assert_eq!(h.text_rects(&format!("Patch: {name}")).len(), 1, "the rollout names the patch");
    // The Patch Deform Plane radio buttons: YZ lays the plane's Y and Z on the patch.
    h.click(h.find(Role::RadioButton, "YZ").center());
    match &h.app.state.scene.node(plane).unwrap().modifiers[0].modifier {
        loom_scene::Modifier::PatchDeform(d) => assert_eq!(d.plane.get(), 1),
        m => panic!("{m:?}"),
    }
}

/// Modifiers > Cloth > Welder on a box torn into its six sides: Normals
/// (the default) keeps the 24 vertices; the Verts radio button welds them
/// into 8.
#[test]
fn welder_from_the_menu_and_its_verts_button() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1000.0));
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [0.0; 3], size: [20.0; 3] });
    let id = selected(&h)[0];
    h.cmd(Command::ConvertToEditableMesh);
    h.cmd(Command::SubObjectLevel { level: 3 });
    h.cmd(Command::MeshPatchSetting { name: "Explode To Objects".into(), value: 0.0 });
    h.cmd(Command::MeshExplode { name: None });
    h.cmd(Command::SubObjectLevel { level: 0 });
    h.app.panel_tab = crate::Tab::Modify;
    h.frames(2);
    menu_path(&mut h, &["Modifiers", "Cloth", "Welder"]);
    h.frames(2);
    assert_eq!(h.app.state.scene.eval_mesh(id).value.mesh.vertex_count(), 24);
    h.click(h.find(Role::RadioButton, "Verts").center());
    assert_eq!(h.app.state.scene.eval_mesh(id).value.mesh.vertex_count(), 8);
}

/// Modifiers > Mesh Editing > Quadify Mesh: a box's six sides cut into
/// quads; a larger Quad Size % typed in gives fewer.
#[test]
fn quadify_mesh_from_the_menu() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1000.0));
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [0.0; 3], size: [20.0; 3] });
    let id = selected(&h)[0];
    h.app.panel_tab = crate::Tab::Modify;
    h.frames(2);
    menu_path(&mut h, &["Modifiers", "Mesh Editing", "Quadify Mesh"]);
    h.frames(2);
    assert_eq!(h.app.state.scene.eval_mesh(id).value.mesh.face_count(), 6 * 4usize.pow(5));
    let sp = h.spinner_after("Quad Size %");
    h.click(sp.center());
    h.mods = egui::Modifiers::COMMAND;
    h.key(egui::Key::A);
    h.mods = egui::Modifiers::NONE;
    h.run(vec![egui::Event::Text("30".into())]);
    h.key(egui::Key::Enter);
    h.frames(1);
    assert_eq!(h.app.state.scene.eval_mesh(id).value.mesh.face_count(), 6 * 4usize.pow(2));
}

/// Utilities > Channel Info > Clear on Map Channel 1 puts a UVW Mapping
/// Clear modifier on the box (it stays a Box); deleting the modifier brings
/// the channel back.
#[test]
fn channel_info_clear_adds_a_uvw_mapping_clear_modifier() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1000.0));
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [0.0; 3], size: [20.0; 3] });
    let id = selected(&h)[0];
    h.app.panel_tab = crate::Tab::Utilities;
    h.app.utility = crate::command_panel::utilities::Utility::ChannelInfo;
    h.frames(2);
    let cid = h.text_rects("1:map");
    assert_eq!(cid.len(), 1, "{cid:?}");
    let name = h.app.state.scene.node(id).unwrap().name.clone();
    let cell = h.text_rects(&name).into_iter().find(|r| (r.center().y - cid[0].center().y).abs() < 4.0).expect("the row's object cell");
    h.click(cell.center());
    h.click(h.find(Role::Button, "Clear").center());
    let n = h.app.state.scene.node(id).unwrap();
    assert!(matches!(n.object, loom_scene::ObjectKind::Box { .. }), "still a Box");
    assert_eq!(n.modifiers.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), ["UVW Mapping Clear"]);
    assert!(h.app.state.scene.eval_mesh(id).value.mesh.map(1).is_none());
    h.frames(2);
    assert!(h.text_rects("1:map").is_empty(), "the table no longer lists the channel");
    h.cmd(Command::DeleteModifier { index: 0 });
    assert!(h.app.state.scene.eval_mesh(id).value.mesh.map(1).is_some());
}

/// Animation > Parameter Editor with Add to Type "Selected Object's Current
/// Modifier" adds the attribute to the current Attribute Holder; its
/// Custom Attributes rollout spinner, wired to the box's Height, drives it.
#[test]
fn attribute_holder_holds_attributes_that_drive_wired_parameters() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1000.0));
    h.cmd(Command::CreatePrimitive { kind: PrimitiveKind::Box, position: [0.0; 3], size: [20.0; 3] });
    let id = selected(&h)[0];
    h.app.panel_tab = crate::Tab::Modify;
    h.frames(2);
    menu_path(&mut h, &["Modifiers", "Animation Modifiers", "Attribute Holder"]);
    h.frames(2);
    assert_eq!(h.app.state.scene.node(id).unwrap().active_entry, Some(0));
    menu_path(&mut h, &["Animation", "Parameter Editor..."]);
    h.frames(2);
    let label = h.text_rects("Add to Type:");
    assert_eq!(label.len(), 1, "the Add Parameter dialog is open");
    let combo = h
        .widgets
        .iter()
        .filter(|(r, _, w)| *r == Role::ComboBox && w.min.x >= label[0].max.x - 1.0 && (w.center().y - label[0].center().y).abs() < label[0].height())
        .min_by(|a, b| a.2.min.x.total_cmp(&b.2.min.x))
        .map(|w| w.2)
        .expect("the Add to Type list");
    h.click(combo.center());
    h.frames(1);
    let item = h.find_all(Role::Button, "Selected Object's Current Modifier").into_iter().find(|r| r.min.y >= combo.max.y - 1.0).expect("the Add to Type entry");
    h.click(item.center());
    h.frames(1);
    let name_field = h.widgets.iter().find(|w| w.0 == Role::TextInput).expect("the Name field").2;
    h.click(name_field.center());
    h.mods = egui::Modifiers::COMMAND;
    h.key(egui::Key::A);
    h.mods = egui::Modifiers::NONE;
    h.run(vec![egui::Event::Text("Box Height".into())]);
    h.click(h.find(Role::Button, "Add").center());
    h.frames(2);
    match &h.app.state.scene.node(id).unwrap().modifiers[0].modifier {
        loom_scene::Modifier::AttributeHolder { attributes } => assert!(attributes.contains_key("Box Height"), "{attributes:?}"),
        m => panic!("{m:?}"),
    }
    assert!(h.app.state.scene.node(id).unwrap().custom_attributes.is_empty(), "not on the object");
    h.cmd(Command::WireParameter { source_node: id.0, source_param: "Attribute Holder / Box Height".into(), target_node: id.0, target_param: "Height".into(), two_way: None, scale: None, offset: None, expression: None });
    h.app.state.dialog = None;
    h.frames(2);
    let sp = h.spinner_after("Box Height");
    h.click(sp.center());
    h.mods = egui::Modifiers::COMMAND;
    h.key(egui::Key::A);
    h.mods = egui::Modifiers::NONE;
    h.run(vec![egui::Event::Text("42".into())]);
    h.key(egui::Key::Enter);
    h.frames(1);
    let height = h.app.state.scene.node(id).unwrap().object.parameters().into_iter().find(|(k, _)| *k == "Height").map(|(_, v)| v.as_f64()).unwrap();
    assert!((height - 42.0).abs() < 1e-3, "the wired Height follows: {height}");
}

/// A viewport's Use Environment Background shows the Environment Map read
/// with its gamma, as renders read it: Preferences > Gamma and LUT with
/// Input Gamma 1.0 shows a 128 grey map brighter (128 ^ (1 / 2.2)).
#[test]
fn environment_background_honours_the_input_gamma() {
    let mut h = Harness::new();
    h.screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 1200.0));
    let d = std::env::temp_dir().join(format!("loom-parity45-envbg-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let p = d.join("grey.png");
    image::RgbaImage::from_pixel(4, 4, image::Rgba([128, 128, 128, 255])).save(&p).unwrap();
    h.cmd(Command::EnvironmentSettings { background: None, map: Some(p.to_string_lossy().into_owned()), use_map: Some(true), mapping: None, tint: None, level: None, ambient: None });
    h.cmd(Command::SetViewportBackground { path: None, use_environment: Some(true), aspect: None, lock: None, display: Some(true), all_views: Some(true) });
    h.frames(2);
    let uploaded = |h: &Harness, from: usize| -> Vec<u8> {
        h.textures[from..].iter().filter_map(|(_, t)| match &t.image {
            // Low Res Environment Background (on by default) halves it to 2 x 2.
            egui::ImageData::Color(c) if t.pos.is_none() && c.size == [2, 2] => Some(c.pixels[0].r()),
            _ => None,
        }).collect()
    };
    assert!(uploaded(&h, 0).contains(&128), "as stored while correction is off: {:?}", uploaded(&h, 0));
    h.cmd(Command::Preferences);
    h.frames(2);
    let win = h.ctx.memory(|m| m.area_rect(egui::Id::new("Preference Settings"))).unwrap();
    h.click(h.text_rect("Gamma and LUT", win).expect("the tab").center());
    h.frames(2);
    h.click(h.find(Role::CheckBox, "Enable Gamma/LUT Correction").center());
    h.frames(2);
    let r = h.spinner_after("Input Gamma:");
    h.click(r.center());
    h.mods = egui::Modifiers::COMMAND;
    h.key(egui::Key::A);
    h.mods = egui::Modifiers::NONE;
    h.run(vec![egui::Event::Text("1".into())]);
    h.key(egui::Key::Enter);
    h.frames(2);
    h.click(h.find(Role::Button, "OK").center());
    h.frames(3);
    let want = ((128.0f32 / 255.0).powf(1.0 / 2.2) * 255.0).round() as u8;
    assert!(uploaded(&h, 0).contains(&want), "read with gamma 1.0: {:?} (want {want})", uploaded(&h, 0));
    let _ = std::fs::remove_dir_all(&d);
}
