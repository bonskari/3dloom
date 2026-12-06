//! Editable Patch / Edit Patch rollouts: Selection (Vertex, Handle, Edge,
//! Patch, Element), Geometry (Add Tri / Add Quad, Weld, Delete, Extrude &
//! Bevel, Flip) and Surface (View Steps, Show Interior Edges, Relax).

use crate::command_panel::modify_poly::action;
use crate::command_panel::rollout;
use crate::LoomApp;
use eframe::egui;
use loom_commands::mesh_edit::current_level;
use loom_commands::Command;

/// The five Editable Patch levels in order.
pub const LEVELS: [&str; 5] = ["Vertex", "Handle", "Edge", "Patch", "Element"];

/// `entry`: the active Edit Patch entry (its Surface settings are modifier parameters).
pub fn show(ui: &mut egui::Ui, app: &mut LoomApp, entry: Option<usize>) {
    selection(ui, app);
    geometry(ui, app);
    surface(ui, app, entry);
}

fn selection(ui: &mut egui::Ui, app: &mut LoomApp) {
    rollout(ui, "Selection", true, |ui| {
        let level = current_level(&app.state);
        ui.horizontal_wrapped(|ui| {
            for (i, l) in LEVELS.iter().enumerate() {
                let lvl = i as u32 + 1;
                if ui.selectable_label(level == lvl, *l).on_hover_text(format!("{l} ({lvl})")).clicked() {
                    let _ = app.dispatch(Command::SubObjectLevel { level: if level == lvl { 0 } else { lvl } });
                }
            }
        });
        named_selections(ui, app, level);
        // Filter (Vertex level): what a pick can take; one always stays on.
        ui.label("Filter");
        ui.add_enabled_ui(level == 1, |ui| {
            ui.horizontal(|ui| {
                let (mut v, mut h) = (app.state.mesh_patch.filter_vertices, app.state.mesh_patch.filter_vectors);
                if ui.add_enabled(h, egui::Checkbox::new(&mut v, "Vertices")).changed() {
                    let _ = app.dispatch(Command::MeshPatchSetting { name: "Filter Vertices".into(), value: v as u8 as f64 });
                }
                if ui.add_enabled(app.state.mesh_patch.filter_vertices, egui::Checkbox::new(&mut h, "Vectors")).changed() {
                    let _ = app.dispatch(Command::MeshPatchSetting { name: "Filter Vectors".into(), value: h as u8 as f64 });
                }
            });
        });
        by_vertex_and_backfacing(ui, app, level, "By Vertex", "Ignore Backfacing", matches!(level, 2..=4));
        // Shrink / Grow (not at the Handle level), Ring / Loop (Edge level).
        ui.horizontal(|ui| {
            ui.add_enabled_ui(level > 0 && level != 2, |ui| {
                action(ui, app, "Shrink", "Deselect the outermost sub-objects", Command::ShrinkSelection);
                action(ui, app, "Grow", "Expand the selection outward", Command::GrowSelection);
            });
        });
        ui.horizontal(|ui| {
            ui.add_enabled_ui(level == 3, |ui| {
                action(ui, app, "Ring", "Add the edges parallel to the selected edges", Command::SelectEdgeRing);
                action(ui, app, "Loop", "Add the edges in line with the selected edges", Command::SelectEdgeLoop);
            });
        });
        ui.add_enabled_ui(level == 3, |ui| action(ui, app, "Select Open Edges", "Select the edges used by one patch only", Command::PatchSelectOpenEdges));
        selection_info(ui, app, level, None);
    });
}

/// Named Selections: Copy puts one of the object's named sub-object sets
/// (chosen from a list, as the Copy Named Selection dialog) in the copy
/// buffer; Paste gives it to the selected objects at the same level.
pub fn named_selections(ui: &mut egui::Ui, app: &mut LoomApp, level: u32) {
    ui.label("Named Selections");
    ui.horizontal(|ui| {
        let names = loom_commands::poly::named_sub_sets(&app.state);
        ui.add_enabled_ui(level > 0 && !names.is_empty(), |ui| {
            ui.menu_button("Copy", |ui| {
                ui.label("Copy Named Selection");
                for n in names {
                    if ui.button(&n).clicked() {
                        if let Err(e) = app.dispatch(Command::NamedSubSelectionBufferCopy { name: n }) {
                            app.state.status_prompt = e;
                        }
                        ui.close_menu();
                    }
                }
            })
            .response
            .on_hover_text("Copy a named sub-object selection to the copy buffer");
        });
        let can_paste = level > 0 && app.state.named_sub_buffer.is_some();
        if ui.add_enabled(can_paste, egui::Button::new("Paste")).on_hover_text("Paste the named sub-object selection from the copy buffer").clicked() {
            if let Err(e) = app.dispatch(Command::NamedSubSelectionBufferPaste) {
                app.state.status_prompt = e;
            }
        }
    });
}

/// The By Vertex and Ignore Backfacing checkboxes (the selection toggles
/// the viewport picks with), By Vertex available when `by_vertex_on`.
pub fn by_vertex_and_backfacing(ui: &mut egui::Ui, app: &mut LoomApp, level: u32, by_vertex: &str, backfacing: &str, by_vertex_on: bool) {
    let mut bv = app.state.select_by_vertex;
    if ui.add_enabled(level > 0 && by_vertex_on, egui::Checkbox::new(&mut bv, by_vertex)).changed() {
        let _ = app.dispatch(Command::SelectByVertex);
    }
    let mut ib = app.state.ignore_backfacing;
    if ui.checkbox(&mut ib, backfacing).changed() {
        let _ = app.dispatch(Command::IgnoreBackfacingInSelections);
    }
}

/// Selection information: the number selected, or the one sub-object's
/// number and type (`stored`: Patch Select's stored ids instead of the
/// sub-object selection).
pub fn selection_info(ui: &mut egui::Ui, app: &LoomApp, level: u32, stored: Option<Vec<u32>>) {
    if level == 0 {
        return;
    }
    let what = ["Vertices", "Handles", "Edges", "Patches", "Patches"][level as usize - 1];
    let one = ["Vertex", "Handle", "Edge", "Patch", "Patch"][level as usize - 1];
    let ids: Vec<u32> = stored.unwrap_or_else(|| app.state.selection.iter().flat_map(|id| loom_commands::patch_edit::selected_lattice_ids(&app.state, *id)).collect());
    let text = match ids.as_slice() {
        [only] => format!("{one} {} Selected", only + 1),
        _ => format!("{} {what} Selected", ids.len()),
    };
    ui.label(text);
}

fn geometry(ui: &mut egui::Ui, app: &mut LoomApp) {
    rollout(ui, "Geometry", true, |ui| {
        let level = current_level(&app.state);
        let has = level > 0 && !app.state.sub_selection.is_empty();
        let mp = app.state.mesh_patch.clone();
        ui.horizontal(|ui| {
            ui.add_enabled_ui(has && level == 3, |ui| {
                action(ui, app, "Add Tri", "Add a tri patch on each selected open edge", Command::PatchAddTri);
                action(ui, app, "Add Quad", "Add a quad patch on each selected open edge", Command::PatchAddQuad);
            });
        });
        ui.horizontal(|ui| {
            ui.add_enabled_ui(has && level == 1, |ui| action(ui, app, "Weld Selected", "Weld the selected vertices within the threshold", Command::PatchWeld));
            let mut t = mp.patch_weld_threshold;
            if ui.add(crate::spinner::spin(&mut t, 0.0..=f32::MAX).speed(app.spinner_speed(0.01))).changed() {
                let _ = app.dispatch(Command::MeshPatchSetting { name: "Patch Weld Threshold".into(), value: t as f64 });
            }
        });
        ui.horizontal(|ui| {
            ui.add_enabled_ui(has && level != 2, |ui| action(ui, app, "Delete", "Delete the patches of the selection", Command::PatchDelete));
            ui.add_enabled_ui(has && level == 1, |ui| action(ui, app, "Break", "Split each selected vertex into one per patch using it", Command::PatchBreak));
        });
        ui.horizontal(|ui| {
            ui.add_enabled_ui(has && level != 2, |ui| action(ui, app, "Hide", "Hide the selected patches (or those of the selected vertices / edges)", Command::PatchHide));
            ui.add_enabled_ui(level > 0, |ui| action(ui, app, "Unhide All", "Show every hidden patch", Command::PatchUnhideAll));
        });
        // Detach (Patch / Element levels) with Copy.
        let copy_id = egui::Id::new("patch_detach_copy");
        let mut copy: bool = ui.ctx().data(|d| d.get_temp(copy_id)).unwrap_or(false);
        ui.add_enabled_ui(matches!(level, 4 | 5), |ui| {
            ui.horizontal(|ui| {
                if ui.add_enabled(has, egui::Button::new("Detach")).on_hover_text("Detach the selected patches as a new patch object").clicked() {
                    if let Err(e) = app.dispatch(Command::PatchDetach { name: None, copy }) {
                        app.state.status_prompt = e;
                    }
                }
                ui.checkbox(&mut copy, "Copy");
            });
        });
        ui.ctx().data_mut(|d| d.insert_temp(copy_id, copy));
        ui.label("Extrude & Bevel");
        ui.add_enabled_ui(matches!(level, 4 | 5), |ui| {
            ui.horizontal(|ui| {
                if ui.add_enabled(has, egui::Button::new("Extrude")).on_hover_text("Extrude the selected patches by Extrusion, then Outlining").clicked() {
                    let _ = app.dispatch(Command::PatchExtrude { amount: mp.patch_extrude, outline: mp.patch_outline });
                }
            });
            ui.horizontal(|ui| {
                ui.label("Extrusion:");
                let mut e = mp.patch_extrude;
                if ui.add(crate::spinner::spin(&mut e, f32::MIN..=f32::MAX).speed(app.spinner_speed(0.1))).changed() {
                    let _ = app.dispatch(Command::MeshPatchSetting { name: "Patch Extrude".into(), value: e as f64 });
                }
            });
            ui.horizontal(|ui| {
                ui.label("Outlining:");
                let mut o = mp.patch_outline;
                if ui.add(crate::spinner::spin(&mut o, f32::MIN..=f32::MAX).speed(app.spinner_speed(0.1))).changed() {
                    let _ = app.dispatch(Command::MeshPatchSetting { name: "Patch Outline".into(), value: o as f64 });
                }
            });
            ui.add_enabled_ui(has, |ui| action(ui, app, "Flip", "Flip the normals of the selected patches", Command::PatchFlipNormals));
        });
    });
}

fn surface(ui: &mut egui::Ui, app: &mut LoomApp, entry: Option<usize>) {
    let Some(id) = app.state.selection.iter().next().copied() else { return };
    let Some(obj) = app.state.scene.node(id).and_then(|n| n.edit_patch()).cloned() else { return };
    rollout(ui, "Surface", true, |ui| {
        let set = |app: &mut LoomApp, name: &str, value: f64| {
            let cmd = match entry {
                Some(i) => Command::SetModifierParameter { index: i as u32, name: name.into(), value },
                None => Command::SetParameter { id: id.0, name: name.into(), value },
            };
            let _ = app.dispatch(cmd);
        };
        ui.horizontal(|ui| {
            ui.label("View Steps:");
            let mut steps = obj.steps.get();
            if ui.add(crate::spinner::spin(&mut steps, 0..=100)).changed() {
                set(app, "View Steps", steps as f64);
            }
        });
        let mut interior = obj.show_interior;
        if ui.checkbox(&mut interior, "Show Interior Edges").changed() {
            set(app, "Show Interior Edges", interior as u8 as f64);
        }
        let mp = app.state.mesh_patch.clone();
        ui.separator();
        ui.horizontal(|ui| {
            action(ui, app, "Relax", "Relax the selected vertices (all when none)", Command::PatchRelax);
        });
        ui.horizontal(|ui| {
            ui.label("Relax Value:");
            let mut v = mp.relax_amount;
            if ui.add(crate::spinner::spin(&mut v, -1.0..=1.0).speed(app.spinner_speed(0.01))).changed() {
                let _ = app.dispatch(Command::MeshPatchSetting { name: "Relax Value".into(), value: v as f64 });
            }
        });
        ui.horizontal(|ui| {
            ui.label("Iterations:");
            let mut it = mp.relax_iterations;
            if ui.add(crate::spinner::spin(&mut it, 0..=1000)).changed() {
                let _ = app.dispatch(Command::MeshPatchSetting { name: "Relax Iterations".into(), value: it as f64 });
            }
        });
        let mut keep = mp.relax_keep_boundary;
        if ui.checkbox(&mut keep, "Keep Boundary Points Fixed").changed() {
            let _ = app.dispatch(Command::MeshPatchSetting { name: "Keep Boundary Points Fixed".into(), value: keep as u8 as f64 });
        }
    });
}
