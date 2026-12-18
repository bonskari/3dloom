//! Editable Patch / Edit Patch rollouts: Selection (Vertex, Handle, Edge,
//! Patch, Element), Geometry (Bind / Unbind, Subdivide / Propagate, Create,
//! Add Tri / Add Quad, Weld Selected / Target, Delete, Extrude & Bevel with
//! Bevel Smoothing, Tangent Copy / Paste, Attach, Patch Smooth, Create
//! Shape), Surface (View / Render Steps, Show Interior Edges, Use True Patch
//! Normals, Relax) and Surface Properties (Vertex: Edit Vertex Colors and
//! Select Vertex By; Patch: Flip, Unify, Flip Normal Mode, material IDs,
//! smoothing groups).

use crate::command_panel::modify_poly::action;
use crate::command_panel::rollout;
use crate::LoomApp;
use eframe::egui;
use loom_commands::mesh_edit::current_level;
use loom_commands::{Command, PickMode};

/// The five Editable Patch levels in order.
pub const LEVELS: [&str; 5] = ["Vertex", "Handle", "Edge", "Patch", "Element"];

/// `entry`: the active Edit Patch entry (its Surface settings are modifier parameters).
pub fn show(ui: &mut egui::Ui, app: &mut LoomApp, entry: Option<usize>) {
    selection(ui, app);
    geometry(ui, app);
    surface(ui, app, entry);
    surface_properties(ui, app);
}

/// Surface Properties (Patch / Element levels): Flip, Unify, Flip Normal
/// Mode; Set ID / Select ID with Clear Selection; the smoothing groups,
/// Select By SG and Clear All.
fn surface_properties(ui: &mut egui::Ui, app: &mut LoomApp) {
    let level = current_level(&app.state);
    if level == 1 {
        // The Vertex level: Edit Vertex Colors and Select Vertex By.
        crate::command_panel::modify_poly::vertex_properties::show_titled(ui, app, "Surface Properties", "Select Vertex By");
        return;
    }
    if !matches!(level, 4 | 5) {
        return;
    }
    let id = egui::Id::new("patch_surface_properties");
    // (Set ID / Select ID value, Clear Selection, Select By SG groups).
    let (mut mat, mut clear, mut sg_pick): (u32, bool, u32) = ui.ctx().data(|d| d.get_temp(id)).unwrap_or((1, true, 0));
    let has = !app.state.sub_selection.is_empty();
    rollout(ui, "Surface Properties", true, |ui| {
        ui.label("Normals");
        ui.horizontal(|ui| {
            ui.add_enabled_ui(has, |ui| action(ui, app, "Flip", "Flip the normals of the selected patches", Command::PatchFlipNormals));
            action(ui, app, "Unify", "Turn every patch of each element the same way, closed elements outward", Command::PatchUnify);
        });
        mode(ui, app, "Flip Normal Mode", "Click patches to flip them", PickMode::PatchFlipNormal, Command::PatchFlipNormalMode);
        ui.label("Material");
        ui.horizontal(|ui| {
            if ui.add_enabled(has, egui::Button::new("Set ID:")).clicked() {
                if let Err(e) = app.dispatch(Command::PatchSetId { id: mat }) {
                    app.state.status_prompt = e;
                }
            }
            ui.add(crate::spinner::spin(&mut mat, 1..=65535).speed(0.1));
        });
        ui.horizontal(|ui| {
            if ui.button("Select ID").on_hover_text("Select the patches with this material ID").clicked() {
                let op = if clear { loom_commands::SelectOp::Replace } else { loom_commands::SelectOp::Add };
                if let Err(e) = app.dispatch(Command::PatchSelectById { id: mat, op }) {
                    app.state.status_prompt = e;
                }
            }
            ui.checkbox(&mut clear, "Clear Selection");
        });
        ui.label("Smoothing Groups");
        let (any, all) = patch_groups(app);
        egui::Grid::new(id.with("sg")).num_columns(8).min_col_width(22.0).spacing(egui::vec2(2.0, 2.0)).show(ui, |ui| {
            for g in 0..32u32 {
                let bit = 1u32 << g;
                if ui.add_enabled(has, egui::SelectableLabel::new(all & bit != 0, format!("{}", g + 1))).on_hover_text(format!("Smoothing group {}", g + 1)).clicked() {
                    let cmd = if all & bit != 0 { Command::PatchSetSmoothing { bits: any & !bit, add: false } } else { Command::PatchSetSmoothing { bits: bit, add: true } };
                    let _ = app.dispatch(cmd);
                }
                if g % 8 == 7 {
                    ui.end_row();
                }
            }
        });
        ui.horizontal(|ui| {
            // Select By SG: the groups any patch uses, picked in a box, then OK.
            let used = app.state.selection.iter().filter_map(|n| app.state.scene.node(*n)?.edit_patch()).flat_map(|o| o.patch.patches.iter().map(|p| p.smoothing_groups)).fold(0u32, |a, b| a | b);
            ui.menu_button("Select By SG", |ui| {
                ui.label("Select By Smooth Group");
                egui::Grid::new(id.with("sg_pick")).num_columns(8).min_col_width(22.0).show(ui, |ui| {
                    for g in 0..32u32 {
                        let bit = 1u32 << g;
                        if ui.add_enabled(used & bit != 0, egui::SelectableLabel::new(sg_pick & bit != 0, format!("{}", g + 1))).clicked() {
                            sg_pick ^= bit;
                        }
                        if g % 8 == 7 {
                            ui.end_row();
                        }
                    }
                });
                ui.horizontal(|ui| {
                    if ui.add_enabled(sg_pick != 0, egui::Button::new("OK")).clicked() {
                        let _ = app.dispatch(Command::PatchSelectBySmoothing { bits: sg_pick, clear: clear });
                        sg_pick = 0;
                        ui.close_menu();
                    }
                    if ui.button("Cancel").clicked() {
                        sg_pick = 0;
                        ui.close_menu();
                    }
                });
            });
            ui.add_enabled_ui(has, |ui| action(ui, app, "Clear All", "Take the selected patches out of every smoothing group", Command::PatchSetSmoothing { bits: 0, add: false }));
        });
    });
    ui.ctx().data_mut(|d| d.insert_temp(id, (mat, clear, sg_pick)));
}

/// The smoothing groups of the selected patches: (any, all) bits.
fn patch_groups(app: &LoomApp) -> (u32, u32) {
    let (mut any, mut all, mut seen) = (0u32, u32::MAX, false);
    for id in &app.state.selection {
        let Some(obj) = app.state.scene.node(*id).and_then(|n| n.edit_patch()) else { continue };
        for p in loom_commands::patch_edit::selected_lattice_ids(&app.state, *id) {
            if let Some(q) = obj.patch.patches.get(p as usize) {
                any |= q.smoothing_groups;
                all &= q.smoothing_groups;
                seen = true;
            }
        }
    }
    if seen { (any, all) } else { (0, 0) }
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
        // Lock Handles (Vertex level): Corner vertices' handles move together.
        let mut lock = app.state.selection.iter().find_map(|n| app.state.scene.node(*n)?.edit_patch()).is_some_and(|o| o.patch.lock_handles);
        if ui.add_enabled(level == 1, egui::Checkbox::new(&mut lock, "Lock Handles")).on_hover_text("Moving one handle of a Corner vertex moves all of its handles").changed() {
            let _ = app.dispatch(Command::PatchLockHandles { on: lock });
        }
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
        // Bind / Unbind (Vertex level).
        ui.horizontal(|ui| {
            ui.add_enabled_ui(level == 1, |ui| {
                mode(ui, app, "Bind", "Drag from an edge-based vertex to an open edge of another patch to bind it there", PickMode::PatchBind, Command::PatchBindMode);
            });
            ui.add_enabled_ui(has && level == 1, |ui| action(ui, app, "Unbind", "Let the selected bound vertices go", Command::PatchUnbind));
        });
        // Subdivide (Edge / Patch / Element levels) with Propagate.
        ui.horizontal(|ui| {
            ui.add_enabled_ui(has && matches!(level, 3..=5), |ui| action(ui, app, "Subdivide", "Subdivide the selected patches (or the patches along the selected edges)", Command::PatchSubdivide));
            let mut pr = mp.patch_propagate;
            if ui.add_enabled(matches!(level, 3..=5), egui::Checkbox::new(&mut pr, "Propagate")).on_hover_text("Subdivide the neighbouring patches too, so no crack opens").changed() {
                let _ = app.dispatch(Command::MeshPatchSetting { name: "Propagate".into(), value: pr as u8 as f64 });
            }
        });
        // Create (Vertex level: click to add vertices; Patch / Element levels: click three or four corners).
        ui.add_enabled_ui(matches!(level, 1 | 4 | 5), |ui| {
            let hover = if level == 1 { "Click anywhere to add vertices" } else { "Click three or four corners (vertices or free space) for a new patch" };
            mode(ui, app, "Create", hover, PickMode::PatchCreate, Command::PatchCreateMode);
        });
        ui.horizontal(|ui| {
            ui.add_enabled_ui(has && level == 1, |ui| action(ui, app, "Weld Selected", "Weld the selected vertices within the threshold", Command::PatchWeld));
            let mut t = mp.patch_weld_threshold;
            if ui.add(crate::spinner::spin(&mut t, 0.0..=f32::MAX).speed(app.spinner_speed(0.01))).changed() {
                let _ = app.dispatch(Command::MeshPatchSetting { name: "Patch Weld Threshold".into(), value: t as f64 });
            }
        });
        // Weld > Target (Vertex level) and its pixels spinner.
        ui.horizontal(|ui| {
            ui.add_enabled_ui(level == 1, |ui| {
                mode(ui, app, "Target", "Drag from one vertex to another to weld it there", PickMode::PatchWeldTarget, Command::PatchWeldTargetMode);
            });
            let mut px = mp.patch_target_pixels;
            if ui.add(crate::spinner::spin(&mut px, 1.0..=100.0).speed(app.spinner_speed(1.0))).on_hover_text("Weld Target: pixels from the target vertex").changed() {
                let _ = app.dispatch(Command::MeshPatchSetting { name: "Weld Target Pixels".into(), value: px as f64 });
            }
            ui.label("pixels");
        });
        ui.horizontal(|ui| {
            ui.add_enabled_ui(has && level != 2, |ui| action(ui, app, "Delete", "Delete the patches of the selection", Command::PatchDelete));
            ui.add_enabled_ui(has && level == 1, |ui| action(ui, app, "Break", "Split each selected vertex into one per patch using it", Command::PatchBreak));
        });
        ui.horizontal(|ui| {
            ui.add_enabled_ui(has && level != 2, |ui| action(ui, app, "Hide", "Hide the selected patches (or those of the selected vertices / edges)", Command::PatchHide));
            action(ui, app, "Unhide All", "Show every hidden patch", Command::PatchUnhideAll);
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
                let mut re = mp.patch_detach_reorient;
                if ui.checkbox(&mut re, "Reorient").on_hover_text("The detached object goes to the active grid's origin in its own frame").changed() {
                    let _ = app.dispatch(Command::MeshPatchSetting { name: "Detach Reorient".into(), value: re as u8 as f64 });
                }
            });
        });
        ui.ctx().data_mut(|d| d.insert_temp(copy_id, copy));
        // Attach (any level): click an object; Reorient keeps it in its own frame.
        ui.horizontal(|ui| {
            if ui.selectable_label(app.state.pick_mode == Some(PickMode::AttachObject), "Attach").on_hover_text("Click an object to attach it as patches").clicked() {
                let _ = app.dispatch(Command::Attach);
            }
            let mut re = mp.patch_attach_reorient;
            if ui.checkbox(&mut re, "Reorient").on_hover_text("The attached object keeps its own frame, aligned with this one").changed() {
                let _ = app.dispatch(Command::MeshPatchSetting { name: "Attach Reorient".into(), value: re as u8 as f64 });
            }
        });
        ui.horizontal(|ui| {
            action(ui, app, "Patch Smooth", "Smooth the handles of the selected sub-objects' vertices (all at the object level)", Command::PatchSmooth);
            ui.add_enabled_ui(level == 3, |ui| {
                if ui.button("Create Shape").on_hover_text("A spline for each selected edge (every edge when none is selected)").clicked() {
                    if let Err(e) = app.dispatch(Command::PatchCreateShape { name: None }) {
                        app.state.status_prompt = e;
                    }
                }
            });
        });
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
            // Bevel: drag the Extrusion, release, move for the Outlining, click.
            let bevel = app.state.poly_drag == Some(loom_commands::PolyDrag::Bevel);
            if ui.selectable_label(bevel, "Bevel").on_hover_text("Drag the selected patches out, release, then move to outline them and click").clicked() {
                let _ = app.dispatch(Command::BevelMode);
            }
            // Bevel Smoothing: set before the bevel; it shapes the sides where they meet.
            ui.label("Bevel Smoothing");
            use loom_mesh::patch::BevelSmoothing as B;
            for (title, name, cur) in [("Start:", "Bevel Smoothing Start", mp.patch_bevel_start), ("Finish:", "Bevel Smoothing Finish", mp.patch_bevel_finish)] {
                ui.horizontal(|ui| {
                    ui.label(title);
                    for (i, (label, m)) in [("Smooth", B::Smooth), ("Linear", B::Linear), ("None", B::None)].into_iter().enumerate() {
                        if ui.radio(cur == m, label).on_hover_text(format!("{title} {label}")).clicked() {
                            let _ = app.dispatch(Command::MeshPatchSetting { name: name.into(), value: i as f64 });
                        }
                    }
                });
            }
        });
        // Tangent (Vertex / Handle levels): copy a handle's direction, paste it on others.
        ui.label("Tangent");
        ui.add_enabled_ui(matches!(level, 1 | 2), |ui| {
            ui.horizontal(|ui| {
                mode(ui, app, "Copy", "Click a handle end to copy its direction", PickMode::PatchTangentCopy, Command::PatchTangentCopyMode);
                ui.add_enabled_ui(mp.patch_tangent.is_some(), |ui| {
                    mode(ui, app, "Paste", "Click handle ends to paste the copied direction", PickMode::PatchTangentPaste, Command::PatchTangentPasteMode);
                });
            });
            let mut len = mp.patch_tangent_length;
            if ui.checkbox(&mut len, "Copy Length").on_hover_text("Copy and paste the handle's length too").changed() {
                let _ = app.dispatch(Command::MeshPatchSetting { name: "Tangent Length".into(), value: len as u8 as f64 });
            }
        });
    });
}

/// A mode button, drawn pressed while its pick mode is on.
fn mode(ui: &mut egui::Ui, app: &mut LoomApp, label: &str, hover: &str, pick: PickMode, cmd: Command) {
    if ui.selectable_label(app.state.pick_mode == Some(pick), label).on_hover_text(hover).clicked() {
        if let Err(e) = app.dispatch(cmd) {
            app.state.status_prompt = e;
        }
    }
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
        ui.horizontal(|ui| {
            ui.label("Render Steps:");
            let mut steps = obj.render_steps.get();
            if ui.add(crate::spinner::spin(&mut steps, 0..=100)).changed() {
                set(app, "Render Steps", steps as f64);
            }
        });
        let mut interior = obj.show_interior;
        if ui.checkbox(&mut interior, "Show Interior Edges").changed() {
            set(app, "Show Interior Edges", interior as u8 as f64);
        }
        let mut normals = obj.true_normals;
        if ui.checkbox(&mut normals, "Use True Patch Normals").on_hover_text("Shade with the normals of the patch surface itself, not the smoothing groups").changed() {
            set(app, "Use True Patch Normals", normals as u8 as f64);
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
