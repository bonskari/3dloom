//! Modify tab: name and colour, Modifier List, the modifier
//! button set, the stack list with lightbulbs and its five buttons, then
//! the rollouts of the active entry (base object parameters, Editable Poly
//! rollouts, or the modifier's parameters and sub-object levels).

use super::{create, rollout};
use crate::icons::{self, Icon};
use crate::shortcuts::HoverShortcut;
use crate::LoomApp;
use eframe::egui;
use loom_commands::{Command, SelectionMode};
use loom_scene::Modifier;

/// A stack entry being dragged: (node, entry index).
struct StackDrag(u64, usize);

/// A stack row: name, on, on in viewport, on in renderer, instance source, sub-object levels, current level.
type StackRow = (String, bool, bool, bool, Option<(loom_scene::NodeId, usize)>, &'static [&'static str], u32);

/// The named modifier sets (Configure Modifier Sets menu, Show All Sets in List).
pub(crate) const MODIFIER_SETS: [(&str, &[&str]); 6] = [
    ("Mesh Editing", &["Edit Poly", "Edit Mesh", "Cap Holes", "Normal", "Optimize", "Smooth", "STL Check", "Symmetry", "Tessellate", "VertexPaint"]),
    ("Animation Modifiers", &["Morpher", "Skin", "Flex", "Melt", "Linked XForm", "PatchDeform", "PathDeform", "Point Cache", "Spline IK Control", "SurfDeform"]),
    ("UV Coordinates", &["UVW Map", "Unwrap UVW", "MapScaler", "Projection", "UVW Mapping Add", "UVW Mapping Clear", "UVW XForm", "Camera Map"]),
    ("Subdivision Surfaces", &["TurboSmooth", "MeshSmooth", "HSDS", "Tessellate"]),
    ("Selection Modifiers", &["Mesh Select", "Poly Select", "Patch Select", "Spline Select", "Vol. Select", "Turn To Poly", "Turn To Mesh", "Turn To Patch"]),
    ("Parametric Modifiers", &["Bend", "Taper", "Twist", "Noise", "Stretch", "Squeeze", "Push", "Relax", "Ripple", "Wave", "Skew", "Slice", "Spherify", "Affect Region", "Lattice", "Mirror", "Displace", "XForm", "Preserve", "Shell"]),
];

/// The temp-data key holding the last pass the Modifier List was open in:
/// while it is open its keys (letters, arrows, Enter) are the list's, not shortcuts.
const MODIFIER_LIST_OPEN: &str = "modifier_list_open";

/// Whether the Modifier List was open in the last pass.
pub fn modifier_list_open(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<u64>(egui::Id::new(MODIFIER_LIST_OPEN))).is_some_and(|n| n + 1 >= ctx.cumulative_pass_nr())
}

pub fn show(ui: &mut egui::Ui, app: &mut LoomApp) {
    create::name_and_color(ui, app);
    let Some(id) = app.state.selection.iter().next().copied() else {
        return;
    };
    let Some(node) = app.state.scene.node(id) else { return };
    let stack_name = node.object.stack_name().to_owned();
    let is_poly = node.object.poly().is_some();
    let is_tri = matches!(node.object, loom_scene::ObjectKind::EditableMesh(_));
    let is_patch = matches!(node.object, loom_scene::ObjectKind::EditablePatch(_));
    let is_spline = node.object.spline().is_some();
    let is_group = matches!(node.object, loom_scene::ObjectKind::Group { .. });
    let node_instanced = node.instance_of.is_some();
    // The stack display's type: an instanced pipeline (the object and the
    // modifiers it shares, below a reference's bar) in boldface, a modifier
    // applied to two or more pipelines in italic.
    let pipeline_shared = node_instanced || app.state.scene.nodes().any(|n| n.instance_of == Some(id));
    let shared_mods: Vec<bool> = (0..node.modifiers.len())
        .map(|i| node.modifiers[i].instance_of.is_some() || app.state.scene.nodes().any(|n| n.modifiers.iter().any(|s| s.instance_of == Some((id, i)))))
        .collect();
    let ref_barrier = node.reference_barrier;
    let has_clip = app.state.modifier_clipboard.is_some();
    let entries: Vec<StackRow> =
        node.modifiers.iter().map(|s| (s.name.clone(), s.enabled, s.enabled_in_viewport, s.enabled_in_renderer, s.instance_of, s.modifier.sub_levels(), s.sub_level)).collect();
    let base_levels = loom_commands::base_sub_levels(&node.object);
    let base_object = node.object.clone();
    let active = node.active_entry;
    let warnings = app.state.scene.eval_mesh(id).warnings.clone();

    // Modifier List.
    ui.horizontal(|ui| {
        // `width` is the combo's text area: its padding and arrow come on top,
        // so they are reserved too (else the row outgrows the panel every frame).
        let sp = ui.spacing();
        let chrome = sp.button_padding.x * 2.0 + sp.icon_width + sp.icon_spacing + sp.item_spacing.x;
        let w = (ui.available_width() - 28.0 - chrome).max(40.0);
        // The list's entries top to bottom: (name, header, under MOST USED).
        let mut entries: Vec<(String, bool, bool)> = vec![("MOST USED".into(), true, true)];
        entries.extend(loom_commands::modifier_list::most_used(&app.state.modifier_usage, 8).into_iter().map(|n| (n, false, true)));
        if app.state.show_all_sets_in_list {
            // Show All Sets in List: each set's modifiers under its name.
            for (set_name, names) in MODIFIER_SETS {
                entries.push((set_name.to_uppercase(), true, false));
                entries.extend(names.iter().filter(|n| Modifier::LIST.contains(*n) || Modifier::WSM_LIST.contains(*n)).map(|n| ((*n).to_owned(), false, false)));
            }
        }
        entries.push(("WORLD-SPACE MODIFIERS".into(), true, false));
        entries.extend(Modifier::WSM_LIST.iter().map(|n| ((*n).to_owned(), false, false)));
        entries.push(("OBJECT-SPACE MODIFIERS".into(), true, false));
        entries.extend(Modifier::LIST.iter().map(|n| ((*n).to_owned(), false, false)));
        // The keyboard's highlighted entry, while the list is open; its name
        // shows at the top of the list.
        // As the ComboBox makes its id from the salt.
        let list_id = ui.make_persistent_id(egui::Id::new("modifier_list"));
        let open = egui::ComboBox::is_open(ui.ctx(), list_id);
        let hi_id = egui::Id::new("modifier_list_highlight");
        if open {
            let pass = ui.ctx().cumulative_pass_nr();
            ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new(MODIFIER_LIST_OPEN), pass));
        } else {
            // Opened again, the list starts with nothing highlighted.
            ui.ctx().data_mut(|d| d.remove::<Option<usize>>(hi_id));
        }
        let mut hi: Option<usize> = if open { ui.ctx().data(|d| d.get_temp::<Option<usize>>(hi_id)).flatten().filter(|i| entries.get(*i).is_some_and(|e| !e.1)) } else { None };
        let mut add: Option<String> = None;
        let mut moved = false;
        if open {
            let page = (480.0 / ui.spacing().interact_size.y) as usize;
            let items: Vec<usize> = (0..entries.len()).filter(|i| !entries[*i].1).collect();
            let at = hi.and_then(|h| items.iter().position(|i| *i == h));
            let step = |by: isize| -> Option<usize> {
                let pos = at.map_or(if by > 0 { -1 } else { items.len() as isize }, |p| p as isize);
                items.get((pos + by).clamp(0, items.len() as isize - 1) as usize).copied()
            };
            for e in ui.input(|i| i.events.clone()) {
                let to = match e {
                    egui::Event::Key { key, pressed: true, modifiers, .. } if modifiers.is_none() => match key {
                        egui::Key::ArrowDown => step(1),
                        egui::Key::ArrowUp => step(-1),
                        egui::Key::PageDown => step(page as isize),
                        egui::Key::PageUp => step(-(page as isize)),
                        egui::Key::Home => items.first().copied(),
                        egui::Key::End => items.last().copied(),
                        egui::Key::Enter => {
                            add = hi.map(|h| entries[h].0.clone());
                            None
                        }
                        _ => None,
                    },
                    // A letter jumps to the next modifier starting with it, the
                    // MOST USED entries aside; pressed again it cycles through them.
                    egui::Event::Text(t) => t.chars().next().and_then(|c| {
                        let c = c.to_lowercase().to_string();
                        let after = hi.unwrap_or(0);
                        let hit = |i: &usize| !entries[*i].2 && entries[*i].0.to_lowercase().starts_with(&c);
                        items.iter().copied().find(|i| *i > after && hit(i)).or_else(|| items.iter().copied().find(hit))
                    }),
                    _ => None,
                };
                if to.is_some() {
                    hi = to;
                    moved = true;
                }
            }
            ui.ctx().data_mut(|d| d.insert_temp(hi_id, hi));
        }
        let title = hi.map_or("Modifier List".to_owned(), |h| entries[h].0.clone());
        let several = app.state.selection.len() > 1;
        let mut pivots = app.state.use_pivot_points;
        let mut toggle_pivots = false;
        egui::ComboBox::from_id_salt("modifier_list").selected_text(title).width(w).height(480.0).show_ui(ui, |ui| {
            // The list's first item, available with several objects selected.
            if ui.add_enabled(several, egui::Checkbox::new(&mut pivots, "Use Pivot Points")).changed() {
                toggle_pivots = true;
            }
            for (i, (name, header, _)) in entries.iter().enumerate() {
                if *header {
                    ui.add_enabled(false, egui::Button::new(egui::RichText::new(name.as_str()).small()));
                    continue;
                }
                let r = ui.add_enabled(!is_group, egui::Button::new(name.as_str()).selected(hi == Some(i)));
                if moved && hi == Some(i) {
                    r.scroll_to_me(None);
                }
                if r.clicked() {
                    add = Some(name.clone());
                }
            }
        });
        if toggle_pivots {
            let _ = app.dispatch(Command::UsePivotPointsToggle);
        }
        if let Some(name) = add.filter(|_| !is_group) {
            let _ = app.dispatch(Command::AddModifier { name });
            ui.memory_mut(|m| m.close_popup());
        }
        if Icon::new(if app.state.show_modifier_set { icons::UP } else { icons::DOWN }, Command::ModifierSetButtonsToggle.name()).tip("Show / hide the modifier button set").show(ui, &app.state).clicked() {
            let _ = app.dispatch(Command::ModifierSetButtonsToggle);
        }
    });
    if app.state.show_modifier_set {
        let set = app.state.modifier_set.clone();
        egui::Grid::new("modifier_set").num_columns(2).spacing([4.0, 2.0]).show(ui, |ui| {
            for (i, name) in set.iter().enumerate() {
                if ui.add_sized([ui.available_width().max(100.0), 18.0], egui::Button::new(name)).clicked() {
                    let _ = app.dispatch(Command::AddModifier { name: name.clone() });
                }
                if i % 2 == 1 {
                    ui.end_row();
                }
            }
        });
    }

    // The stack: top entry first, the base object last.
    let mut select: Option<Option<usize>> = None;
    let mut toggle: Option<(usize, bool)> = None;
    let mut delete: Option<usize> = None;
    let mut collapse_to: Option<usize> = None;
    let mut dropped: Option<(usize, usize, Option<bool>)> = None;
    let mut rename: Option<(usize, String)> = None;
    // Several entries selected with Ctrl / Shift (besides the active one).
    let multi_id = egui::Id::new(("stack_multi", id.0));
    let mut multi: std::collections::BTreeSet<usize> = ui.ctx().data(|d| d.get_temp(multi_id)).unwrap_or_default();
    multi.retain(|k| *k < entries.len());
    let mut delete_many = false;
    let entries_len = entries.len();
    let stack_height = app.stack_height;
    let stack_frame = egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_min_height(stack_height);
        ui.set_min_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 1.0;
        // `+` / `−` in front of entries with sub-object levels. Entering a level
        // opens the entry; `−` closes it and, if one of its levels is active,
        // returns to the top level. Returns (open, closed while in a level).
        let expander = |ui: &mut egui::Ui, key: (u64, Option<usize>), has_levels: bool, in_level: bool| -> (bool, bool) {
            if !has_levels {
                ui.add_space(14.0);
                return (false, false);
            }
            let id = egui::Id::new(("stack_open", key));
            let stored = ui.ctx().data(|d| d.get_temp::<bool>(id));
            // A level entered elsewhere (hotkey, quad menu) opens the entry.
            let mut open = stored.unwrap_or(false) || (in_level && stored.is_none());
            if in_level && !open && stored == Some(false) {
                // Closed earlier, then a level was entered again: open it.
                open = ui.ctx().data(|d| d.get_temp::<bool>(id.with("was_in_level"))) == Some(false);
            }
            let mut leave = false;
            let r = ui.add(egui::Button::new(if open { icons::COLLAPSE } else { icons::EXPAND }).frame(false).min_size(egui::vec2(10.0, 0.0)));
            icons::named(&r, egui::WidgetType::Button, if open { "Collapse" } else { "Expand" });
            if r.clicked() {
                open = !open;
                leave = !open && in_level;
            }
            ui.ctx().data_mut(|d| {
                d.insert_temp(id, open);
                d.insert_temp(id.with("was_in_level"), in_level && !leave);
            });
            (open, leave)
        };
        let level_row = |ui: &mut egui::Ui, label: &str, current: bool, chord: Option<String>| -> bool {
            ui.horizontal(|ui| {
                ui.add_space(40.0);
                let r = ui.add(egui::SelectableLabel::new(current, label));
                match chord {
                    Some(c) => r.on_hover_text(format!("{label} ({c})")),
                    None => r,
                }
                .clicked()
            })
            .inner
        };
        if ref_barrier == Some(entries.len()) {
            ui.separator();
        }
        for (i, (name, enabled, in_vp, in_rnd, instance, levels, lvl)) in entries.iter().enumerate().rev() {
            let mut open = false;
            ui.horizontal(|ui| {
                let (o, leave) = expander(ui, (id.0, Some(i)), !levels.is_empty(), active == Some(i) && *lvl > 0);
                open = o;
                if leave {
                    let _ = app.dispatch(Command::ModifierSubobjectLevel { index: i as u32, level: 0 });
                }
                // The bulb is lit while the modifier is on.
                let bulb = egui::RichText::new(icons::MODIFIER_ON).color(if *enabled { egui::Color32::from_rgb(250, 235, 160) } else { egui::Color32::from_gray(90) });
                let r = ui.add(egui::Button::new(bulb).frame(false));
                icons::named(&r, egui::WidgetType::Button, "Modifier on / off");
                if r.on_hover_text("Modifier on / off").clicked() {
                    toggle = Some((i, !*enabled));
                }
                let mut text = egui::RichText::new(name);
                if pipeline_shared && ref_barrier.is_none_or(|b| i < b) {
                    text = text.strong();
                }
                if shared_mods[i] {
                    text = text.italics();
                }
                let r = ui.add(egui::SelectableLabel::new(active == Some(i) || multi.contains(&i), text)).interact(egui::Sense::click_and_drag());
                if r.clicked() {
                    // Ctrl adds / removes an entry, Shift adds the run from the
                    // active one; a plain click selects it alone.
                    let m = ui.input(|inp| inp.modifiers);
                    if m.ctrl || m.command {
                        if !multi.remove(&i) {
                            multi.insert(i);
                        }
                        if let Some(a) = active {
                            multi.insert(a);
                        }
                    } else if m.shift {
                        if let Some(a) = active {
                            multi.extend(a.min(i)..=a.max(i));
                        }
                    } else {
                        multi.clear();
                        select = Some(Some(i));
                    }
                }
                // Drag onto another row: moves the entry there; Shift copies it,
                // Ctrl instances it.
                r.dnd_set_drag_payload(StackDrag(id.0, i));
                if let Some(p) = r.dnd_release_payload::<StackDrag>() {
                    if p.0 == id.0 && p.1 != i {
                        let m = ui.input(|inp| inp.modifiers);
                        dropped = Some((p.1, i, if m.shift { Some(false) } else if m.ctrl || m.command { Some(true) } else { None }));
                    }
                }
                r.context_menu(|ui| {
                    if ui.button("Rename").clicked() {
                        ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new(("stack_rename", id.0)), (i, name.clone())));
                        ui.close_menu();
                    }
                    if ui.button("Delete").clicked() {
                        if multi.len() > 1 {
                            delete_many = true;
                        } else {
                            delete = Some(i);
                        }
                        ui.close_menu();
                    }
                    if ui.button("Cut").clicked() {
                        let _ = app.dispatch(Command::CutModifier { index: i as u32 });
                        ui.close_menu();
                    }
                    if ui.button("Copy").clicked() {
                        let _ = app.dispatch(Command::CopyModifierToClipboard { index: i as u32 });
                        ui.close_menu();
                    }
                    if ui.add_enabled(has_clip, egui::Button::new("Paste")).clicked() {
                        let _ = app.dispatch(Command::SelectStackEntry { index: Some(i as u32) });
                        let _ = app.dispatch(Command::PasteModifier { instance: false });
                        ui.close_menu();
                    }
                    if ui.add_enabled(has_clip, egui::Button::new("Paste Instanced")).clicked() {
                        let _ = app.dispatch(Command::SelectStackEntry { index: Some(i as u32) });
                        let _ = app.dispatch(Command::PasteModifier { instance: true });
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button(if *enabled { "Off" } else { "On" }).clicked() {
                        if multi.len() > 1 {
                            let _ = app.dispatch(Command::SetModifiersEnabled { indices: multi.iter().map(|k| *k as u32).collect(), on: !*enabled });
                        } else {
                            toggle = Some((i, !*enabled));
                        }
                        ui.close_menu();
                    }
                    if ui.button(if *in_vp { "Off in Viewport" } else { "On in Viewport" }).clicked() {
                        let _ = app.dispatch(Command::ToggleModifierInViewport { index: i as u32, on: !*in_vp });
                        ui.close_menu();
                    }
                    if ui.button(if *in_rnd { "Off in Renderer" } else { "On in Renderer" }).clicked() {
                        let _ = app.dispatch(Command::ToggleModifierInRenderer { index: i as u32, on: !*in_rnd });
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button("Collapse To").clicked() {
                        collapse_to = Some(i);
                        ui.close_menu();
                    }
                    if ui.button("Collapse All").clicked() {
                        let _ = app.dispatch(Command::CollapseAll);
                        ui.close_menu();
                    }
                    if ui.add_enabled(instance.is_some(), egui::Button::new("Make Unique")).clicked() {
                        let _ = app.dispatch(Command::SelectStackEntry { index: Some(i as u32) });
                        let _ = app.dispatch(Command::MakeUnique);
                        ui.close_menu();
                    }
                    if ui.add_enabled(node_instanced && ref_barrier.is_none(), egui::Button::new("Make Reference")).clicked() {
                        let _ = app.dispatch(Command::MakeReference);
                        ui.close_menu();
                    }
                    ui.separator();
                    // Every entry's sub-object levels shown / hidden.
                    for (label, open) in [("Show All Subtrees", true), ("Hide All Subtrees", false)] {
                        if ui.button(label).clicked() {
                            for k in 0..=entries_len {
                                let key = (id.0, if k == entries_len { None } else { Some(k) });
                                ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new(("stack_open", key)), open));
                            }
                            ui.close_menu();
                        }
                    }
                });
            });
            if open {
                for (j, l) in levels.iter().enumerate() {
                    let level = j as u32 + 1;
                    let current = active == Some(i) && *lvl == level;
                    if level_row(ui, l, current, None) {
                        let _ = app.dispatch(Command::ModifierSubobjectLevel { index: i as u32, level: if current { 0 } else { level } });
                    }
                }
            }
            if ref_barrier == Some(i) {
                ui.separator();
            }
        }
        let mode = app.state.selection_mode;
        let base_in_level = active.is_none() && mode != SelectionMode::Object;
        let mut base_open = false;
        ui.horizontal(|ui| {
            let (o, leave) = expander(ui, (id.0, None), !base_levels.is_empty(), base_in_level);
            base_open = o;
            if leave {
                let _ = app.dispatch(Command::SelectionMode { mode: SelectionMode::Object });
            }
            let base = if pipeline_shared { egui::RichText::new(&stack_name).strong() } else { egui::RichText::new(&stack_name) };
            let r = ui.add(egui::SelectableLabel::new(active.is_none(), base));
            if r.clicked() {
                select = Some(None);
            }
            // Right-click on the base object: Paste, Convert To, Collapse All.
            r.context_menu(|ui| {
                if ui.add_enabled(has_clip, egui::Button::new("Paste")).clicked() {
                    let _ = app.dispatch(Command::SelectStackEntry { index: None });
                    let _ = app.dispatch(Command::PasteModifier { instance: false });
                    ui.close_menu();
                }
                if ui.add_enabled(has_clip, egui::Button::new("Paste Instanced")).clicked() {
                    let _ = app.dispatch(Command::SelectStackEntry { index: None });
                    let _ = app.dispatch(Command::PasteModifier { instance: true });
                    ui.close_menu();
                }
                ui.separator();
                ui.menu_button("Convert To", |ui| {
                    for (label, cmd) in base_convert_entries(&base_object) {
                        if ui.button(label).clicked() {
                            let _ = app.dispatch(cmd);
                            ui.close_menu();
                        }
                    }
                });
                if ui.add_enabled(!entries.is_empty(), egui::Button::new("Collapse All")).clicked() {
                    let _ = app.dispatch(Command::CollapseAll);
                    ui.close_menu();
                }
                if ui.add_enabled(node_instanced && ref_barrier.is_none(), egui::Button::new("Make Reference")).clicked() {
                    let _ = app.dispatch(Command::MakeReference);
                    ui.close_menu();
                }
            });
        });
        if base_open && (is_tri || is_patch) {
            // Editable Mesh / Patch: two levels share a selection mode, so rows go by level number.
            let cur = if base_in_level { loom_commands::mesh_edit::current_level(&app.state) } else { 0 };
            for (i, (l, _)) in base_levels.iter().enumerate() {
                let lvl = i as u32 + 1;
                if level_row(ui, l, cur == lvl, None) {
                    if active.is_some() {
                        let _ = app.dispatch(Command::SelectStackEntry { index: None });
                    }
                    let _ = app.dispatch(Command::SubObjectLevel { level: if cur == lvl { 0 } else { lvl } });
                }
            }
        } else if base_open {
            for (l, m) in &base_levels {
                let current = base_in_level && mode == *m;
                if level_row(ui, l, current, crate::shortcuts::chord(&app.state, crate::shortcuts::level_action(*m))) {
                    if active.is_some() {
                        let _ = app.dispatch(Command::SelectStackEntry { index: None });
                    }
                    let _ = app.dispatch(Command::SelectionMode { mode: if current { SelectionMode::Object } else { *m } });
                }
            }
        }
    });
    if delete_many {
        let _ = app.dispatch(Command::DeleteModifiers { indices: multi.iter().map(|k| *k as u32).collect() });
        multi.clear();
    }
    ui.ctx().data_mut(|d| d.insert_temp(multi_id, multi.clone()));
    // The bar under the stack display: dragging it makes the display taller or shorter.
    let frame_rect = stack_frame.response.rect;
    let bar_rect = egui::Rect::from_min_max(egui::pos2(frame_rect.left(), frame_rect.bottom() - 3.0), egui::pos2(frame_rect.right(), frame_rect.bottom() + 2.0));
    let bar = ui.interact(bar_rect, egui::Id::new("stack_resize_bar"), egui::Sense::drag());
    icons::named(&bar, egui::WidgetType::Other, "Stack Resize Bar");
    if bar.hovered() || bar.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
    }
    if bar.dragged() {
        app.stack_height = (app.stack_height + bar.drag_delta().y).clamp(60.0, 1200.0);
    }
    // Inline rename box.
    let rename_id = egui::Id::new(("stack_rename", id.0));
    if let Some((i, mut name)) = ui.ctx().data(|d| d.get_temp::<(usize, String)>(rename_id)) {
        ui.horizontal(|ui| {
            let r = ui.text_edit_singleline(&mut name);
            if r.lost_focus() && ui.input(|inp| inp.key_pressed(egui::Key::Enter)) {
                rename = Some((i, name.clone()));
                ui.ctx().data_mut(|d| d.remove::<(usize, String)>(rename_id));
            } else if r.changed() {
                ui.ctx().data_mut(|d| d.insert_temp(rename_id, (i, name.clone())));
            }
            if ui.button("Cancel").clicked() {
                ui.ctx().data_mut(|d| d.remove::<(usize, String)>(rename_id));
            }
        });
    }
    // The five buttons under the stack.
    ui.horizontal(|ui| {
        if Icon::new(icons::PIN_STACK, Command::PinStackToggle.name()).tip("Pin Stack").on(app.state.pin_stack).show(ui, &app.state).clicked() {
            let _ = app.dispatch(Command::PinStackToggle);
        }
        if Icon::new(icons::SHOW_END_RESULT, Command::ShowEndResultToggle.name()).tip("Show End Result On/Off Toggle").on(app.state.show_end_result).show(ui, &app.state).clicked() {
            let _ = app.dispatch(Command::ShowEndResultToggle);
        }
        let instanced = active.and_then(|a| entries.get(a)).is_some_and(|e| e.4.is_some()) || node_instanced;
        if Icon::new(icons::MAKE_UNIQUE, Command::MakeUnique.name()).tip("Make Unique").enabled(instanced).show(ui, &app.state).clicked() {
            // Several selected: ask whether they become unique with respect to each other.
            let _ = app.dispatch(if app.state.selection.len() > 1 { Command::MakeUniqueDialog } else { Command::MakeUnique });
        }
        if Icon::new(icons::REMOVE_MODIFIER, "Remove modifier from the stack").enabled(active.is_some() || !multi.is_empty()).show(ui, &app.state).clicked() {
            if multi.len() > 1 {
                let _ = app.dispatch(Command::DeleteModifiers { indices: multi.iter().map(|k| *k as u32).collect() });
                ui.ctx().data_mut(|d| d.remove::<std::collections::BTreeSet<usize>>(multi_id));
            } else if let Some(a) = active {
                delete = Some(a);
            }
        }
        let cfg = Icon::new(icons::CONFIGURE_SETS, Command::ModifierSetButtonsToggle.name()).tip("Configure Modifier Sets").show(ui, &app.state);
        if cfg.clicked() {
            let _ = app.dispatch(Command::ModifierSetButtonsToggle);
        }
        cfg.context_menu(|ui| {
            if ui.button("Configure Modifier Sets...").clicked() {
                let _ = app.dispatch(Command::ConfigureModifierSetsDialog);
                ui.close_menu();
            }
            let mut show_btns = app.state.show_modifier_set;
            if ui.checkbox(&mut show_btns, "Show Buttons").changed() {
                let _ = app.dispatch(Command::ModifierSetButtonsToggle);
                ui.close_menu();
            }
            ui.separator();
            let mut all = app.state.show_all_sets_in_list;
            if ui.checkbox(&mut all, "Show All Sets in List").changed() {
                let _ = app.dispatch(Command::ShowAllSetsInListToggle);
                ui.close_menu();
            }
            ui.separator();
            for (set_name, names) in MODIFIER_SETS {
                if ui.button(set_name).clicked() {
                    let _ = app.dispatch(Command::ConfigureModifierSets { names: names.iter().map(|s| (*s).to_owned()).collect() });
                    ui.close_menu();
                }
            }
            // The sets saved in Configure Modifier Sets.
            for (set_name, names) in app.state.saved_modifier_sets.clone() {
                if ui.button(&set_name).clicked() {
                    let _ = app.dispatch(Command::ConfigureModifierSets { names });
                    ui.close_menu();
                }
            }
        });
    });
    if let Some(sel) = select {
        let _ = app.dispatch(Command::SelectStackEntry { index: sel.map(|i| i as u32) });
    }
    if let Some((i, on)) = toggle {
        let _ = app.dispatch(Command::ToggleModifier { index: i as u32, on });
    }
    if let Some(i) = delete {
        let _ = app.dispatch(Command::DeleteModifier { index: i as u32 });
    }
    if let Some(i) = collapse_to {
        let _ = app.dispatch(Command::CollapseTo { index: i as u32 });
    }
    match dropped {
        Some((from, to, None)) => {
            let _ = app.dispatch(Command::MoveModifier { from: from as u32, to: to as u32 });
        }
        Some((from, row, Some(instance))) => {
            // The copy lands on the far side of the row it is dropped on, as a move does.
            let to = if row > from { row + 1 } else { row };
            let _ = app.dispatch(Command::CopyModifier { from: from as u32, to: to as u32, instance });
        }
        None => {}
    }
    if let Some((i, name)) = rename {
        let _ = app.dispatch(Command::RenameModifier { index: i as u32, name });
    }
    for w in &warnings {
        ui.colored_label(egui::Color32::from_rgb(255, 180, 60), w);
    }

    // Rollouts of the active entry.
    custom_attributes_and_container_rollouts(ui, app, id);
    match active {
        None => {
            if is_patch {
                super::modify_patch::show(ui, app, None);
                return;
            }
            create::parameters(ui, app);
            if is_tri {
                super::modify_mesh::show(ui, app);
                return;
            }
            if is_spline {
                super::modify_spline::selection::show(ui, app);
                super::modify_poly::soft_selection::show(ui, app);
                super::modify_spline::geometry::show(ui, app);
                return;
            }
            if !is_poly {
                return;
            }
            poly_rollouts(ui, app);
        }
        Some(a) => modifier_rollouts(ui, app, id, a),
    }
}

/// The Editable Poly rollouts, for the base object or an active Edit Poly entry.
fn poly_rollouts(ui: &mut egui::Ui, app: &mut LoomApp) {
    super::modify_poly::selection::show(ui, app);
    super::modify_poly::soft_selection::show(ui, app);
    super::modify_poly::edit_vertices::show(ui, app);
    super::modify_poly::edit_edges::show(ui, app);
    super::modify_poly::edit_borders::show(ui, app);
    super::modify_poly::edit_polygons::show(ui, app);
    super::modify_poly::edit_elements::show(ui, app);
    super::modify_poly::edit_geometry::show(ui, app);
    super::modify_poly::vertex_properties::show(ui, app);
    super::modify_poly::polygon_properties::show(ui, app);
    super::modify_poly::subdivision_surface::show(ui, app);
    super::modify_poly::paint_deformation::show(ui, app);
}

/// A modifier's rollouts: its sub-object levels and its parameters.
/// Runs a rollout button's command; a refusal shows in the status bar prompt.
fn run_or_report(app: &mut LoomApp, cmd: Command) {
    if let Err(e) = app.dispatch(cmd) {
        app.state.status_prompt = e;
    }
}

fn custom_attributes_and_container_rollouts(ui: &mut egui::Ui, app: &mut LoomApp, id: loom_scene::NodeId) {
    let (attrs, container) = match app.state.scene.node(id) {
        Some(n) => (n.custom_attributes.clone(), n.container.clone()),
        None => return,
    };
    if let Some(c) = container {
        rollout(ui, "Container", true, |ui| {
            let mut path = c.path.clone();
            ui.horizontal(|ui| {
                ui.label("Definition:");
                if ui.text_edit_singleline(&mut path).lost_focus() && path != c.path {
                    let _ = app.dispatch(Command::SaveContainer { id: Some(id.0), path: Some(path) });
                }
            });
            ui.horizontal(|ui| {
                let open_label = if c.open { "Close" } else { "Open" };
                if ui.add_enabled(!c.unloaded, egui::Button::new(open_label)).clicked() {
                    let _ = app.dispatch(Command::SetContainerOpen { id: Some(id.0), open: !c.open });
                }
                if ui.button("Save").clicked() {
                    let _ = app.dispatch(Command::SaveContainer { id: Some(id.0), path: None });
                }
                if ui.add_enabled(!c.unloaded, egui::Button::new("Unload")).clicked() {
                    let _ = app.dispatch(Command::UnloadContainer { id: Some(id.0) });
                }
                // Reload: an unloaded container's contents back, a loaded one
                // back to its most recently saved definition.
                if ui.add_enabled(c.unloaded || !c.path.is_empty(), egui::Button::new("Reload")).clicked() {
                    let _ = app.dispatch(Command::ReloadContainer { id: Some(id.0) });
                }
            });
            // Display: the container's name and status in the viewports.
            ui.label(egui::RichText::new("Display").strong());
            ui.horizontal(|ui| {
                let show_name = app.state.scene.node(id).and_then(|n| n.object.parameters().into_iter().find(|(k, _)| *k == "Show Name").map(|(_, v)| v.as_f64() != 0.0)).unwrap_or(false);
                let mut name = show_name;
                if ui.checkbox(&mut name, "Name").changed() {
                    let _ = app.dispatch(Command::SetParameter { id: id.0, name: "Show Name".into(), value: if name { 1.0 } else { 0.0 } });
                }
                let mut status = c.display_status;
                if ui.checkbox(&mut status, "Status").changed() {
                    let _ = app.dispatch(Command::SetContainerDisplayStatus { id: Some(id.0), on: status });
                }
            });
            let mut expand = c.expand_bounding_box;
            if ui.checkbox(&mut expand, "Expand Bounding Box").changed() {
                let _ = app.dispatch(Command::SetContainerExpandBoundingBox { id: Some(id.0), on: expand });
            }
            // Icon: the size of the container's helper.
            if let Some(loom_scene::ObjectKind::Dummy { size, .. }) = app.state.scene.node(id).map(|n| &n.object) {
                let mut v = size.get();
                ui.horizontal(|ui| {
                    ui.label("Icon:");
                    let r = ui.add(crate::length_drag_value(&app.state.units, app.state.prefs.spinner_precision, &mut v, 0.001..=f32::MAX, 0.5));
                    if r.changed() {
                        let _ = app.dispatch(Command::SetParameter { id: id.0, name: "Size".into(), value: v as f64 });
                    }
                });
            }
            ui.label(egui::RichText::new("Contents").strong());
            let mut over = c.override_properties;
            if ui.checkbox(&mut over, "Override Obj Properties").changed() {
                let _ = app.dispatch(Command::SetContainerOverrideProperties { id: Some(id.0), on: over });
            }
            // Local Content: Add / Remove list the objects that can go in or out.
            let scene = &app.state.scene;
            let outside: Vec<(u64, String)> = scene.nodes().filter(|n| n.id != id && !scene.ancestors(n.id).contains(&id) && !scene.ancestors(id).contains(&n.id)).map(|n| (n.id.0, n.name.clone())).collect();
            let members: Vec<(u64, String)> = scene.nodes().filter(|n| n.parent == Some(id)).map(|n| (n.id.0, n.name.clone())).collect();
            let editable = c.open && !c.unloaded;
            ui.horizontal(|ui| {
                ui.add_enabled_ui(editable, |ui| {
                    ui.menu_button("Add", |ui| {
                        egui::ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
                            for (n, name) in &outside {
                                if ui.button(name).clicked() {
                                    let _ = app.dispatch(Command::AddToContainer { id: Some(id.0), nodes: Some(vec![*n]) });
                                    ui.close_menu();
                                }
                            }
                        });
                    });
                    ui.menu_button("Remove", |ui| {
                        egui::ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
                            for (n, name) in &members {
                                if ui.button(name).clicked() {
                                    let _ = app.dispatch(Command::RemoveFromContainer { nodes: Some(vec![*n]) });
                                    ui.close_menu();
                                }
                            }
                        });
                    });
                });
            });
        });
    }
    if !attrs.is_empty() {
        rollout(ui, "Custom Attributes", true, |ui| {
            let speed = app.spinner_speed(0.1);
            egui::Grid::new(("custom_attrs_grid", id.0)).num_columns(3).show(ui, |ui| {
                for a in attrs {
                    ui.label(&a.name);
                    let mut v = a.value;
                    let changed = match a.attr_type.as_str() {
                        "boolean" | "bool" => {
                            let mut b = v != 0.0;
                            let r = ui.checkbox(&mut b, "").changed();
                            v = if b { 1.0 } else { 0.0 };
                            r
                        }
                        "integer" | "int" => {
                            let mut iv = v.round() as i32;
                            let r = ui.add(crate::spinner::spin(&mut iv, ..).range((a.min as i32)..=(a.max as i32))).changed();
                            v = iv as f32;
                            r
                        }
                        _ => ui.add(crate::spinner::spin(&mut v, a.min..=a.max).speed(speed)).changed(),
                    };
                    if changed {
                        let _ = app.dispatch(Command::SetCustomAttribute { id: id.0, name: a.name.clone(), value: v });
                    }
                    if ui.small_button("×").on_hover_text("Delete Custom Attribute").clicked() {
                        let _ = app.dispatch(Command::DeleteCustomAttribute { id: id.0, name: a.name.clone() });
                    }
                    ui.end_row();
                }
            });
        });
    }
}

fn modifier_rollouts(ui: &mut egui::Ui, app: &mut LoomApp, id: loom_scene::NodeId, index: usize) {
    let Some(node) = app.state.scene.node(id) else { return };
    let Some(slot) = node.modifiers.get(index) else { return };
    let modifier = app.state.scene.resolved_modifier(id, index).unwrap_or_else(|| slot.modifier.clone());
    let levels = modifier.sub_levels();
    let name = slot.name.clone();
    let sub_level = slot.sub_level;
    if matches!(modifier, Modifier::EditSpline { .. }) {
        // Edit Spline: the Editable Spline rollouts work on the entry's data.
        super::modify_spline::selection::show(ui, app);
        super::modify_poly::soft_selection::show(ui, app);
        super::modify_spline::geometry::show(ui, app);
        return;
    }
    if matches!(modifier, Modifier::EditMesh { .. }) {
        // Edit Mesh: the Editable Mesh rollouts work on the entry's data.
        super::modify_mesh::show(ui, app);
        return;
    }
    if matches!(modifier, Modifier::EditPatch { .. }) {
        super::modify_patch::show(ui, app, Some(index));
        return;
    }
    if matches!(modifier, Modifier::EditPoly { .. }) {
        // Edit Poly: the Editable Poly rollouts work on the entry's data.
        if name == "Edit Mesh" {
            ui.label(egui::RichText::new("Edit Mesh is edited as Edit Poly.").small());
        }
        poly_rollouts(ui, app);
        return;
    }
    if !levels.is_empty() {
        rollout(ui, &format!("{name}: Sub-object"), true, |ui| {
            ui.horizontal_wrapped(|ui| {
                for (i, l) in levels.iter().enumerate() {
                    let lvl = i as u32 + 1;
                    if ui.selectable_label(sub_level == lvl, *l).clicked() {
                        let _ = app.dispatch(Command::ModifierSubobjectLevel { index: index as u32, level: if sub_level == lvl { 0 } else { lvl } });
                    }
                }
            });
        });
    }
    let sweep_custom = matches!(&modifier, Modifier::Sweep { section, .. } if section.get() == 10);
    let vol_mesh = matches!(&modifier, Modifier::VolSelect(d) if d.volume == 3);
    if modifier.picked_node().is_some() || matches!(modifier, Modifier::LinkedXForm { .. } | Modifier::Preserve { .. }) || sweep_custom || vol_mesh {
        rollout(ui, "Parameters", true, |ui| {
            let label = match modifier.picked_node().and_then(|n| app.state.scene.node(n)) {
                Some(n) => n.name.clone(),
                None => "None".to_owned(),
            };
            let what = if matches!(modifier, Modifier::LinkedXForm { .. }) { "Control Object" } else if sweep_custom { "Section Shape" } else if matches!(modifier, Modifier::VolSelect(_)) { "Mesh Object" } else if matches!(modifier, Modifier::BevelProfile { .. }) { "Profile" } else if matches!(modifier, Modifier::PathDeform(_)) { "Path" } else if matches!(modifier, Modifier::PatchDeform(_)) { "Patch" } else if matches!(modifier, Modifier::Substitute { .. }) { "Scene Object" } else if matches!(modifier, Modifier::CameraMap(_)) { "Camera" } else if matches!(modifier, Modifier::Shell { .. }) { "Bevel Spline" } else { "Original" };
            ui.label(format!("{what}: {label}"));
            let picking = app.state.pick_mode == Some(loom_commands::PickMode::ModifierNode);
            if ui.selectable_label(picking, format!("Pick {what}")).clicked() {
                app.state.pick_mode = if picking { None } else { Some(loom_commands::PickMode::ModifierNode) };
            }
            // The world-space versions move the object to the path / patch.
            let move_to = match &modifier {
                Modifier::PathDeform(d) if d.world => Some("Move to Path"),
                Modifier::PatchDeform(d) if d.world => Some("Move To Patch"),
                _ => None,
            };
            if let Some(label) = move_to {
                if ui.button(label).clicked() {
                    run_or_report(app, Command::ModifierMoveTo { index: index as u32 });
                }
            }
        });
    }
    let unpicked = match &modifier {
        Modifier::BevelProfile { profile: None, .. } => Some("Profile"),
        Modifier::PathDeform(d) if d.path.is_none() => Some("Path"),
        Modifier::PatchDeform(d) if d.patch.is_none() => Some("Patch"),
        Modifier::Substitute { node: None } => Some("Scene Object"),
        Modifier::CameraMap(d) if d.camera.is_none() => Some("Camera"),
        Modifier::Shell { bevel_spline: None, .. } => Some("Bevel Spline"),
        _ => None,
    };
    if let Some(what) = unpicked {
        rollout(ui, "Parameters", true, |ui| {
            ui.label(format!("{what}: None"));
            let picking = app.state.pick_mode == Some(loom_commands::PickMode::ModifierNode);
            if ui.selectable_label(picking, format!("Pick {what}")).clicked() {
                app.state.pick_mode = if picking { None } else { Some(loom_commands::PickMode::ModifierNode) };
            }
        });
    }
    if matches!(modifier, Modifier::PatchSelect { .. }) {
        patch_select_parameters(ui, app, sub_level);
    }
    if let Modifier::AttributeHolder { attributes } = &modifier {
        held_attributes(ui, app, index, attributes);
    }
    if let Modifier::Hsds(d) = &modifier {
        let levels = d.levels.len();
        let (edited, shown) = (d.edited_level(), d.displayed_levels());
        let sub = app.state.scene.node(id).and_then(|n| n.modifiers.get(index)).map(|s| s.sub_level).unwrap_or(0);
        rollout(ui, "HSDS Parameters", true, |ui| {
            // The sub-object level buttons (the same levels as the stack's).
            ui.horizontal(|ui| {
                for (i, l) in ["Vertex", "Edge", "Polygon", "Element"].iter().enumerate() {
                    let lvl = i as u32 + 1;
                    if ui.selectable_label(sub == lvl, *l).clicked() {
                        let _ = app.dispatch(Command::ModifierSubobjectLevel { index: index as u32, level: if sub == lvl { 0 } else { lvl } });
                    }
                }
            });
            // Level of detail list: pick the level to edit; Display shows the result up to that level.
            ui.group(|ui| {
                for k in 0..=levels {
                    ui.horizontal(|ui| {
                        let name = if k == 0 { "Base Level".to_owned() } else { format!("Level {k}") };
                        if ui.selectable_label(edited == k, name).clicked() {
                            run_or_report(app, Command::HsdsSelectLevel { level: k as u32 });
                        }
                        if ui.selectable_label(shown == k, "Display").on_hover_text("Show the result only up to this level").clicked() {
                            run_or_report(app, Command::HsdsDisplay { level: k as u32 });
                        }
                    });
                }
            });
            if ui.button("Subdivide").on_hover_text("Split the selected polygons of the finest level into a new level").clicked() {
                run_or_report(app, Command::HsdsSubdivide { faces: None });
            }
            let id = egui::Id::new("hsds_adaptive");
            let (mut lvl, mut ang): (u32, f32) = ui.ctx().data(|m| m.get_temp(id)).unwrap_or((2, 30.0));
            ui.horizontal(|ui| {
                if ui.button("Adaptive Subdivision").on_hover_text("Split polygons with an edge sharper than Max Angle, up to Max Level").clicked() {
                    let _ = app.dispatch(Command::HsdsAdaptiveSubdivide { max_level: lvl, max_angle: ang });
                }
            });
            egui::Grid::new("hsds_adaptive_grid").num_columns(2).show(ui, |ui| {
                ui.label("Max Level:");
                ui.add(crate::spinner::spin(&mut lvl, 1..=8));
                ui.end_row();
                ui.label("Max Angle:");
                ui.add(crate::spinner::spin(&mut ang, 0.0..=180.0).speed(0.5));
                ui.end_row();
            });
            ui.ctx().data_mut(|m| m.insert_temp(id, (lvl, ang)));
        });
    }
    if let Modifier::PointCache(d) = &modifier {
        let file = if d.path.is_empty() { "None".to_string() } else { std::path::Path::new(&d.path).file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default() };
        let loaded = !d.path.is_empty();
        rollout(ui, "Point Cache Parameters", true, |ui| {
            ui.label(format!("Cache File: {file}"));
            ui.horizontal(|ui| {
                if ui.button("Record").on_hover_text("Record the stack below over the active time segment into a .pc2 file").clicked() {
                    let (start, end) = app.state.frame_range;
                    app.state.dialog = Some(loom_commands::Dialog::PointCacheRecord { index: index as u32, start, end });
                }
                if ui.button("Load").clicked() {
                    app.state.dialog = Some(loom_commands::Dialog::PointCacheLoad { index: index as u32 });
                }
                if ui.add_enabled(loaded, egui::Button::new("Unload")).clicked() {
                    let _ = app.dispatch(Command::PointCacheUnload { index: index as u32 });
                }
            });
        });
    }
    if let Modifier::SplineIkControl(d) = &modifier {
        let made = d.helpers.iter().filter(|h| h.is_some()).count();
        rollout(ui, "Spline IK Control Parameters", true, |ui| {
            if ui.add_enabled(made == 0, egui::Button::new("Create Helpers")).on_hover_text("A Point helper at every knot; the knots follow them").clicked() {
                let _ = app.dispatch(Command::SplineIkControlCreateHelpers);
            }
            ui.label(format!("Helper Count: {made}"));
        });
    }
    if let Modifier::FilletChamfer(d) = &modifier {
        let has = !d.ids.is_empty();
        rollout(ui, "Edit Vertex", true, |ui| {
            ui.label(format!("{} vertices selected, {} operations", d.ids.len(), d.ops.len()));
            ui.horizontal(|ui| {
                if ui.add_enabled(has && d.radius > 0.0, egui::Button::new("Apply Fillet")).on_hover_text("Fillet the selected vertices by Radius").clicked() {
                    let _ = app.dispatch(Command::FilletChamferApply { fillet: true });
                }
                if ui.add_enabled(has && d.distance > 0.0, egui::Button::new("Apply Chamfer")).on_hover_text("Chamfer the selected vertices by Distance").clicked() {
                    let _ = app.dispatch(Command::FilletChamferApply { fillet: false });
                }
            });
        });
    }
    if let Modifier::TrimExtend { picks } = &modifier {
        let n = picks.len();
        rollout(ui, "Pick Locations", true, |ui| {
            let picking = app.state.pick_mode == Some(loom_commands::PickMode::TrimExtendModifier);
            if ui.selectable_label(picking, "Pick Locations").on_hover_text("Click the spline where it should be trimmed or extended").clicked() {
                app.state.pick_mode = if picking { None } else { Some(loom_commands::PickMode::TrimExtendModifier) };
            }
            ui.label(format!("{n} locations"));
            ui.label("Operation:");
            let op = app.state.spline_settings.trim_extend_op;
            for (i, l) in ["Auto", "Trim Only", "Extend Only"].iter().enumerate() {
                if ui.radio(op == i as u32, *l).clicked() {
                    let _ = app.dispatch(Command::SplineSettings { name: "Trim/Extend Operation".into(), value: i as f64 });
                }
            }
        });
    }
    if let Modifier::STLCheck { check, test, .. } = &modifier {
        let input = match index.checked_sub(1) {
            Some(prev) => app.state.scene.evaluated(id, Some(prev)).value.mesh.clone(),
            None => app.state.scene.node(id).map(|n| n.object.display_output()).unwrap_or_default(),
        };
        let (check, test) = (check.get(), test.get());
        rollout(ui, "STL Check Status", true, |ui| {
            if !check {
                ui.label("Check is off.");
                return;
            }
            // The report is memoised per node version (the check is a full mesh walk).
            let key = egui::Id::new(("stl_report", id.0, index));
            let version = app.state.scene.node(id).map(|n| n.geom_version).unwrap_or(0);
            let cached: Option<(u64, loom_mesh::mesh_mods::StlReport)> = ui.ctx().data(|d| d.get_temp(key));
            let r = match cached {
                Some((v, r)) if v == version => r,
                _ => {
                    let r = loom_mesh::mesh_mods::stl_check(&input);
                    ui.ctx().data_mut(|d| d.insert_temp(key, (version, r.clone())));
                    r
                }
            };
            let rows = [("Open Edges", r.open_edges), ("Double Faces", r.double_faces), ("Spikes", r.spikes), ("Multiple Edges", r.multiple_edges)];
            for (i, (label, n)) in rows.iter().enumerate() {
                if test == 4 || test as usize == i {
                    ui.label(format!("{label}: {n}"));
                }
            }
        });
    }
    if let Modifier::ProOptimizer { calculated, .. } | Modifier::MultiRes { generated: calculated, .. } = &modifier {
        let (button, pname) = if matches!(modifier, Modifier::ProOptimizer { .. }) { ("Calculate", "Calculate") } else { ("Generate", "Generate") };
        let done = calculated.get();
        rollout(ui, "Optimization Level", true, |ui| {
            if ui.add_enabled(!done, egui::Button::new(button)).clicked() {
                let _ = app.dispatch(Command::SetModifierParameter { index: index as u32, name: pname.into(), value: 1.0 });
            }
            let stats = app.state.scene.evaluated(id, Some(index)).value.mesh.clone();
            ui.label(format!("Vertices: {}  Faces: {}", loom_mesh::optimize::triangle_vertex_count(&stats), stats.face_count()));
        });
    }
    if let Modifier::VertexPaint { color, .. } = &modifier {
        let mut rgb = [color[0].get(), color[1].get(), color[2].get()];
        rollout(ui, "VertexPaint", true, |ui| {
            ui.horizontal(|ui| {
                let painting = app.state.vertex_paint_brush;
                if ui.selectable_label(painting, "Paint").on_hover_text("Paint vertex colours in the viewports").clicked() {
                    let _ = app.dispatch(Command::VertexPaintBrushToggle);
                }
                if crate::color_selector::rgb(ui, &mut rgb).changed() {
                    for (i, n) in ["Color R", "Color G", "Color B"].iter().enumerate() {
                        let _ = app.dispatch(Command::SetModifierParameter { index: index as u32, name: (*n).into(), value: rgb[i] as f64 });
                    }
                }
                if ui.button("Edit").on_hover_text("Open the VertexPaint dialog").clicked() {
                    crate::dialogs::vertex_paint::set_hidden(ui.ctx(), false);
                }
            });
        });
        rollout(ui, "Assign Vertex Colors", false, |ui| super::utilities::assign_vertex_colors(ui, app, true));
    }
    if matches!(modifier, Modifier::Skin(_)) {
        super::skin_rollouts::show(ui, app, id, index);
    }
    if matches!(modifier, Modifier::Morpher(_)) {
        super::morph_rollouts::morpher(ui, app, id, index);
    }
    if matches!(modifier, Modifier::SkinMorph(_)) {
        super::morph_rollouts::skin_morph(ui, app, id, index);
    }
    if matches!(modifier, Modifier::SkinWrap(_)) {
        super::morph_rollouts::skin_wrap(ui, app, id, index);
    }
    if matches!(modifier, Modifier::SkinWrapPatch(_)) {
        super::morph_rollouts::skin_wrap_patch(ui, app, id, index);
    }
    if matches!(modifier, Modifier::EditNormals(_)) {
        super::normals_rollout::show(ui, app);
    }
    if let Modifier::UnwrapUVW(u) = &modifier {
        let u = (**u).clone();
        let set = |app: &mut LoomApp, name: &str, value: f64| {
            let _ = app.dispatch(Command::SetModifierParameter { index: index as u32, name: name.into(), value });
        };
        rollout(ui, "Selection Parameters", true, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui.button("+").on_hover_text("Expand Geom. Polygons").clicked() {
                    let _ = app.dispatch(Command::ExpandGeomPolygons);
                }
                if ui.button("-").on_hover_text("Contract Geom. Polygons").clicked() {
                    let _ = app.dispatch(Command::ContractGeomPolygons);
                }
                if ui.button("Ring").clicked() {
                    let _ = app.dispatch(Command::GeomEdgeRingSelection);
                }
                if ui.button("Loop").clicked() {
                    let _ = app.dispatch(Command::GeomEdgeLoopSelection);
                }
            });
            let mut ib = u.ignore_backfacing.get();
            if ui.checkbox(&mut ib, "Ignore Backfacing").changed() {
                let _ = app.dispatch(Command::IgnoreBackPolygons);
            }
            let mut se = u.select_by_element.get();
            if ui.checkbox(&mut se, "Select By Element").changed() {
                let _ = app.dispatch(Command::GeomElementSelectMode);
            }
            ui.horizontal(|ui| {
                let mut a = u.planar_angle.get();
                if ui.button("Planar Angle").clicked() {
                    let _ = app.dispatch(Command::PlanarThreshold);
                }
                if ui.add(crate::spinner::spin(&mut a, 0.0..=180.0).speed(0.5).fixed_decimals(1)).changed() {
                    set(app, "Planar Angle", a as f64);
                }
            });
            ui.horizontal(|ui| {
                let mut m = u.select_matid.get();
                if ui.button("Select MatID").clicked() {
                    let _ = app.dispatch(Command::SelectByMaterialIdUnwrap);
                }
                if ui.add(crate::spinner::spin(&mut m, 1..=65535)).changed() {
                    set(app, "Select MatID", m as f64);
                }
            });
            ui.horizontal(|ui| {
                let mut g = u.select_sg.get();
                if ui.button("Select SG").clicked() {
                    let _ = app.dispatch(Command::SelectBySmoothingGroupUnwrap);
                }
                if ui.add(crate::spinner::spin(&mut g, 1..=32)).changed() {
                    set(app, "Select SG", g as f64);
                }
            });
        });
        rollout(ui, "Parameters", true, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui.button("Edit...").on_hover_cmd(&app.state, "Open the Edit UVWs window", Command::EditUvws.name()).clicked() {
                    let _ = app.dispatch(Command::EditUvws);
                }
                if ui.button("Reset UVWs").clicked() {
                    let _ = app.dispatch(Command::ResetUvws);
                }
                if ui.button("Save...").clicked() {
                    let _ = app.dispatch(Command::SaveUvw { path: None });
                }
                if ui.button("Load...").with_shortcut(&app.state, Command::LoadUvw { path: None }.name()).clicked() {
                    let _ = app.dispatch(Command::LoadUvw { path: None });
                }
            });
            ui.label(egui::RichText::new("Channel:").strong());
            ui.horizontal(|ui| {
                let ch = u.channel.get();
                if ui.radio(ch > 0, "Map Channel").clicked() && ch == 0 {
                    let _ = app.dispatch(Command::UnwrapMapChannel { channel: 1 });
                }
                let mut c = ch.max(1);
                if ui.add_enabled(ch > 0, crate::spinner::spin(&mut c, 1..=99)).changed() {
                    let _ = app.dispatch(Command::UnwrapMapChannel { channel: c });
                }
                if ui.radio(ch == 0, "Vertex Color Channel").clicked() && ch != 0 {
                    let _ = app.dispatch(Command::UnwrapMapChannel { channel: 0 });
                }
            });
            ui.label(egui::RichText::new("Display:").strong());
            let mut ss = u.show_seams.get();
            if ui.checkbox(&mut ss, "Show Seams").with_shortcut(&app.state, Command::ShowSeamsInViewport.name()).changed() {
                let _ = app.dispatch(Command::ShowSeamsInViewport);
            }
            ui.horizontal(|ui| {
                let thin = u.thin_seams.get();
                if ui.radio(thin, "Thin Seam Display").clicked() && !thin {
                    set(app, "Thin Seam Display", 1.0);
                }
                if ui.radio(!thin, "Thick Seam Display").clicked() && thin {
                    set(app, "Thin Seam Display", 0.0);
                }
            });
            let mut ap = u.always_show_pelt_seam.get();
            if ui.checkbox(&mut ap, "Always Show Pelt Seam").changed() {
                let _ = app.dispatch(Command::PeltAlwaysShowSeams);
            }
            let mut pr = u.prevent_reflattening.get();
            if ui.checkbox(&mut pr, "Prevent Reflattening").changed() {
                let _ = app.dispatch(Command::PreventReflattening);
            }
        });
        rollout(ui, "Map Parameters", true, |ui| {
            ui.horizontal_wrapped(|ui| {
                for (label, cmd) in [("Planar", Command::PlanarMapFaces), ("Pelt", Command::PeltDialog), ("Cylindrical", Command::CylindricalMap), ("Spherical", Command::SphericalMap), ("Box", Command::BoxMap)] {
                    if ui.button(label).with_shortcut(&app.state, cmd.name()).clicked() {
                        let _ = app.dispatch(cmd);
                    }
                }
                let picking = app.state.pick_mode == Some(loom_commands::PickMode::UnwrapSplineMap);
                if ui.selectable_label(picking, "Spline").on_hover_text("Spline Map: pick a shape; the selected faces map along it").clicked() {
                    let _ = app.dispatch(Command::SplineMap);
                }
            });
            ui.horizontal(|ui| {
                ui.label("Spline:");
                let m = app.state.uv_editor.spline_map_mapping;
                for (i, l) in ["Circular", "Planar"].iter().enumerate() {
                    if ui.radio(m == i as u32, *l).clicked() {
                        let _ = app.dispatch(Command::SetUnwrapOption { name: "Spline Map Mapping".into(), value: i as f64 });
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                for (label, cmd) in [("Align X", Command::MappingAlignX), ("Align Y", Command::MappingAlignY), ("Align Z", Command::MappingAlignZ), ("Best Align", Command::MappingAlignNormal), ("Fit", Command::MappingFit), ("Align To View", Command::MappingAlignToView), ("Center", Command::MappingCenter), ("Reset", Command::MappingReset)] {
                    if ui.button(label).clicked() {
                        let _ = app.dispatch(cmd);
                    }
                }
            });
            let mut nm = u.normalize_map.get();
            if ui.checkbox(&mut nm, "Normalize Map").changed() {
                set(app, "Normalize Map", if nm { 1.0 } else { 0.0 });
            }
            ui.horizontal_wrapped(|ui| {
                let es = app.state.uv_editor.edit_seams;
                if ui.selectable_label(es, "Edit Seams").clicked() {
                    let _ = app.dispatch(Command::PeltEditSeams);
                }
                let p2p = matches!(app.state.pick_mode, Some(loom_commands::PickMode::SeamPointA | loom_commands::PickMode::SeamPointB));
                if ui.selectable_label(p2p, "Point To Point Seam").clicked() {
                    if p2p {
                        app.state.pick_mode = None;
                    } else {
                        let _ = app.dispatch(Command::PointToPointEdgeSelection);
                    }
                }
                if ui.button("Edge Sel To Seams").clicked() {
                    let _ = app.dispatch(Command::EdgeSelToPeltSeamAdd);
                }
                if ui.button("Exp. Face Sel To Seams").clicked() {
                    let _ = app.dispatch(Command::PeltExpandSelectionToSeams);
                }
                if ui.button("Clear Seams").clicked() {
                    let _ = app.dispatch(Command::ClearSeams);
                }
            });
            if ui.button("Quick Planar Map").clicked() {
                let _ = app.dispatch(Command::QuickPlanarMap);
            }
        });
        return;
    }
    if let Modifier::UVWMap { .. } = &modifier {
        rollout(ui, "Alignment", true, |ui| {
            let pick = app.state.pick_mode;
            ui.horizontal_wrapped(|ui| {
                if ui.button("Fit").clicked() {
                    let _ = app.dispatch(Command::UvwMapFit);
                }
                if ui.button("Center").clicked() {
                    let _ = app.dispatch(Command::UvwMapCenter);
                }
                if ui.button("Bitmap Fit...").clicked() {
                    app.state.dialog = Some(loom_commands::Dialog::BitmapFit);
                }
                if ui.selectable_label(pick == Some(loom_commands::PickMode::UvwMapNormal), "Normal Align").clicked() {
                    if pick == Some(loom_commands::PickMode::UvwMapNormal) {
                        app.state.pick_mode = None;
                    } else {
                        let _ = app.dispatch(Command::UvwMapNormalAlign);
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                if ui.button("View Align").clicked() {
                    let _ = app.dispatch(Command::UvwMapViewAlign);
                }
                let region = matches!(pick, Some(loom_commands::PickMode::UvwMapRegionA | loom_commands::PickMode::UvwMapRegionB));
                if ui.selectable_label(region, "Region Fit").on_hover_text("Click two corners in a viewport").clicked() {
                    app.state.pick_mode = if region { None } else { Some(loom_commands::PickMode::UvwMapRegionA) };
                }
                if ui.button("Reset").clicked() {
                    let _ = app.dispatch(Command::UvwMapReset);
                }
                let acquire = pick == Some(loom_commands::PickMode::UvwMapAcquire);
                if ui.selectable_label(acquire, "Acquire").on_hover_text("Click the object whose UVW Map to copy").clicked() {
                    app.state.pick_mode = if acquire { None } else { Some(loom_commands::PickMode::UvwMapAcquire) };
                }
            });
        });
    }
    if let Modifier::FFD { kind, dims, .. } = &modifier {
        let (kind, dims) = (*kind, *dims);
        rollout(ui, "FFD Parameters", true, |ui| {
            ui.label(format!("Lattice: {} x {} x {} points", dims[0], dims[1], dims[2]));
            if kind >= 3 {
                let key = egui::Id::new(("ffd_dims", id.0, index));
                let mut d: [u32; 3] = ui.ctx().data(|m| m.get_temp(key)).unwrap_or(dims);
                ui.horizontal(|ui| {
                    for (i, label) in (if kind == 4 { ["Side", "Radial", "Height"] } else { ["Length", "Width", "Height"] }).iter().enumerate() {
                        ui.label(*label);
                        ui.add(crate::spinner::spin(&mut d[i], 2..=32));
                    }
                });
                ui.ctx().data_mut(|m| m.insert_temp(key, d));
                if ui.button("Set Number of Points").clicked() {
                    let _ = app.dispatch(Command::SetNumberOfPoints { length: d[0], width: d[1], height: d[2] });
                }
            }
            ui.horizontal(|ui| {
                if ui.button("Reset Lattice").clicked() {
                    let _ = app.dispatch(Command::ResetLattice);
                }
                if ui.button("Conform To Shape").clicked() {
                    let _ = app.dispatch(Command::ConformToShape);
                }
            });
        });
    }
    if let Modifier::CameraCorrection { amount, direction } = &modifier {
        // Camera Correction: Amount, Direction and Guess.
        let (amount, direction) = (amount.get(), direction.get());
        rollout(ui, "2-Point Perspective Correction", true, |ui| {
            egui::Grid::new(("camera_correction", id.0, index)).num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                for (pname, f) in [("Amount", amount), ("Direction", direction)] {
                    ui.label(pname);
                    let mut v = f;
                    let r = ui.add(crate::spinner::spin(&mut v, ..).speed(app.spinner_speed(0.05)).fixed_decimals(app.state.prefs.spinner_precision));
                    if r.drag_started() {
                        app.state.undo.begin(pname);
                    }
                    if r.changed() && (v - f).abs() > 1e-9 {
                        let _ = app.dispatch(Command::SetModifierParameter { index: index as u32, name: pname.into(), value: v as f64 });
                    }
                    if r.drag_stopped() {
                        app.state.undo.end();
                    }
                    ui.end_row();
                }
            });
            if ui.button("Guess").clicked() {
                let guess = loom_scene::camera::correction_guess(app.state.scene.world_matrix(id));
                let _ = app.dispatch(Command::SetModifierParameter { index: index as u32, name: "Amount".into(), value: guess as f64 });
            }
        });
        return;
    }
    let params = modifier.parameters();
    // Skin, Morpher and Skin Morph draw their own rollouts.
    if params.is_empty() || matches!(modifier, Modifier::Skin(_) | Modifier::Morpher(_) | Modifier::SkinMorph(_) | Modifier::SkinWrap(_) | Modifier::SkinWrapPatch(_) | Modifier::EditNormals(_)) {
        return;
    }
    // Smooth: the smoothing groups are 32 buttons under the other parameters.
    let smooth_groups = match &modifier {
        Modifier::Smooth { groups, .. } => Some(groups.get()),
        _ => None,
    };
    rollout(ui, "Parameters", true, |ui| {
        egui::Grid::new(("modifier_params", id.0, index)).num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
            for (pname, value) in params {
                if smooth_groups.is_some() && pname == "Smoothing Groups" {
                    continue;
                }
                ui.label(pname);
                match value {
                    loom_scene::ParamValue::Float(f) => {
                        let mut v = f;
                        let r = ui.add(crate::spinner::spin(&mut v, ..).speed(app.spinner_speed(0.05)).fixed_decimals(app.state.prefs.spinner_precision));
                        if r.secondary_clicked() && ui.input(|i| i.modifiers.shift) {
                            let _ = app.dispatch(Command::KeyParameter { id: id.0, name: pname.into(), modifier: Some(index as u32) });
                        }
                        if r.drag_started() {
                            app.state.undo.begin(pname);
                        }
                        if r.changed() && (v - f).abs() > 1e-9 {
                            let _ = app.dispatch(Command::SetModifierParameter { index: index as u32, name: pname.into(), value: v as f64 });
                        }
                        if r.drag_stopped() {
                            app.state.undo.end();
                        }
                    }
                    loom_scene::ParamValue::Int(i) if modifier.choices(pname).is_some() => {
                        let choices = modifier.choices(pname).unwrap();
                        ui.horizontal_wrapped(|ui| {
                            for (ci, c) in choices.iter().enumerate() {
                                if ui.radio(i as usize == ci, *c).clicked() && i as usize != ci {
                                    let _ = app.dispatch(Command::SetModifierParameter { index: index as u32, name: pname.into(), value: ci as f64 });
                                }
                            }
                        });
                    }
                    loom_scene::ParamValue::Int(i) => {
                        let mut v = i;
                        let r = ui.add(crate::spinner::spin(&mut v, ..).speed(app.spinner_speed(0.1)));
                        if r.secondary_clicked() && ui.input(|i| i.modifiers.shift) {
                            let _ = app.dispatch(Command::KeyParameter { id: id.0, name: pname.into(), modifier: Some(index as u32) });
                        }
                        if r.drag_started() {
                            app.state.undo.begin(pname);
                        }
                        if r.changed() && v != i {
                            let _ = app.dispatch(Command::SetModifierParameter { index: index as u32, name: pname.into(), value: v as f64 });
                        }
                        if r.drag_stopped() {
                            app.state.undo.end();
                        }
                    }
                    loom_scene::ParamValue::Bool(b) => {
                        let mut v = b;
                        if ui.checkbox(&mut v, "").changed() {
                            let _ = app.dispatch(Command::SetModifierParameter { index: index as u32, name: pname.into(), value: if v { 1.0 } else { 0.0 } });
                        }
                    }
                }
                ui.end_row();
            }
        });
        if let Some(bits) = smooth_groups {
            ui.label("Smoothing Groups:");
            // 8 to a row; a click toggles that group.
            egui::Grid::new(("smooth_groups", id.0, index)).spacing([2.0, 2.0]).show(ui, |ui| {
                for g in 0..32u32 {
                    if ui.add(egui::SelectableLabel::new(bits & (1 << g) != 0, (g + 1).to_string())).clicked() {
                        let _ = app.dispatch(Command::SetModifierParameter { index: index as u32, name: "Smoothing Groups".into(), value: (bits ^ (1 << g)) as f64 });
                    }
                    if g % 8 == 7 {
                        ui.end_row();
                    }
                }
            });
        }
    });
}

/// The stack's base-object Convert To entries for this object.
pub(crate) fn base_convert_entries(object: &loom_scene::ObjectKind) -> Vec<(&'static str, Command)> {
    let mut v = Vec::new();
    if !matches!(object, loom_scene::ObjectKind::EditableMesh(_)) {
        v.push(("Editable Mesh", Command::ConvertToEditableMesh));
    }
    if object.poly().is_none() {
        v.push(("Editable Poly", Command::ConvertToEditablePoly));
    }
    if object.patch().is_none() {
        v.push(("Editable Patch", Command::ConvertToEditablePatch));
    }
    if object.shape().is_some() && object.spline().is_none() {
        v.push(("Editable Spline", Command::ConvertToEditableSpline));
    }
    v
}

#[cfg(test)]
mod convert_tests {
    use super::*;

    #[test]
    fn a_primitive_converts_to_editable_poly_from_the_stack() {
        let mut s = loom_commands::AppState::new();
        loom_commands::execute(&mut s, Command::CreatePrimitive { kind: loom_commands::PrimitiveKind::Box, position: [0.0; 3], size: [10.0; 3] }).unwrap();
        let id = *s.selection.iter().next().unwrap();
        let entries = base_convert_entries(&s.scene.node(id).unwrap().object);
        assert_eq!(entries.iter().map(|(l, _)| *l).collect::<Vec<_>>(), ["Editable Mesh", "Editable Poly", "Editable Patch"]);
        loom_commands::execute(&mut s, entries[1].1.clone()).unwrap();
        assert!(s.scene.node(id).unwrap().object.poly().is_some());
        let left: Vec<&str> = base_convert_entries(&s.scene.node(id).unwrap().object).iter().map(|(l, _)| *l).collect();
        assert_eq!(left, ["Editable Mesh", "Editable Patch"], "already Editable Poly");
    }
}

/// Patch Select > Parameters: Get from Other Levels, Select by Material ID,
/// Select Open Edges and the selection information line.
fn patch_select_parameters(ui: &mut egui::Ui, app: &mut LoomApp, level: u32) {
    rollout(ui, "Patch Select Parameters", true, |ui| {
        ui.label("Get from Other Levels");
        ui.horizontal_wrapped(|ui| {
            for (from, label) in [(1, "Get Vertex Selection"), (3, "Get Edge Selection"), (4, "Get Patch Selection")] {
                if ui.add_enabled(level > 0 && level != from, egui::Button::new(label)).clicked() {
                    run_or_report(app, Command::PatchGetSelection { from });
                }
            }
        });
        ui.label("Select by Material ID");
        let id_key = egui::Id::new("patch_select_material_id");
        let mut mat: u32 = ui.ctx().data(|d| d.get_temp(id_key)).unwrap_or(1);
        ui.add_enabled_ui(matches!(level, 4 | 5), |ui| {
            ui.horizontal(|ui| {
                ui.label("ID:");
                ui.add(crate::spinner::spin(&mut mat, 1..=65535));
                let select = ui.button("Select").on_hover_text("Select the patches with this material ID (Ctrl adds, Alt removes)");
                if select.clicked() {
                    let m = ui.input(|i| i.modifiers);
                    let op = if m.ctrl { loom_commands::SelectOp::Add } else if m.alt { loom_commands::SelectOp::Subtract } else { loom_commands::SelectOp::Replace };
                    run_or_report(app, Command::PatchSelectById { id: mat, op });
                }
            });
        });
        ui.ctx().data_mut(|d| d.insert_temp(id_key, mat));
        super::modify_patch::by_vertex_and_backfacing(ui, app, level, "Select By Vertex", "Ignore Backfaces", level > 1);
        super::modify_patch::named_selections(ui, app, level);
        if ui.add_enabled(level == 3, egui::Button::new("Select Open Edges")).clicked() {
            run_or_report(app, Command::PatchSelectOpenEdges);
        }
        // Selection information: the count, or the one sub-object's number.
        if level > 0 {
            let stored: Vec<u32> = app
                .state
                .selection
                .iter()
                .filter_map(|id| app.state.scene.node(*id))
                .filter_map(|n| match n.active_entry.and_then(|a| n.modifiers.get(a)).map(|s| &s.modifier) {
                    Some(Modifier::PatchSelect { selection, .. }) if selection.level == level => Some(selection.ids.clone()),
                    _ => None,
                })
                .flatten()
                .collect();
            super::modify_patch::selection_info(ui, app, level, Some(stored));
        }
    });
}

/// Attribute Holder > Custom Attributes: a spinner per number, a checkbox per
/// boolean, in name order.
fn held_attributes(ui: &mut egui::Ui, app: &mut LoomApp, index: usize, attributes: &std::collections::BTreeMap<String, loom_scene::HeldAttribute>) {
    if attributes.is_empty() {
        return;
    }
    rollout(ui, "Custom Attributes", true, |ui| {
        egui::Grid::new(("held_attributes", index)).num_columns(2).show(ui, |ui| {
            for (name, a) in attributes {
                ui.label(name.as_str());
                let v = a.value.get();
                let mut set = None;
                match a.attr_type.as_str() {
                    "boolean" => {
                        let mut b = v != 0.0;
                        if ui.checkbox(&mut b, "").changed() {
                            set = Some(if b { 1.0 } else { 0.0 });
                        }
                    }
                    "integer" => {
                        let mut i = v.round() as i64;
                        if ui.add(crate::spinner::spin(&mut i, (a.min as i64)..=(a.max as i64))).changed() {
                            set = Some(i as f64);
                        }
                    }
                    _ => {
                        let mut x = v;
                        if ui.add(crate::spinner::spin(&mut x, a.min..=a.max).speed(app.spinner_speed(0.05))).changed() {
                            set = Some(x as f64);
                        }
                    }
                }
                if let Some(value) = set {
                    let _ = app.dispatch(Command::SetModifierParameter { index: index as u32, name: name.clone(), value });
                }
                ui.end_row();
            }
        });
    });
}
