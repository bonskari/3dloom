use eframe::egui;
use egui_wgpu::{CallbackResources, CallbackTrait, ScreenDescriptor};
use glam::{Mat4, Vec2, Vec3};
use loom_input::{InputEvent, Modifiers, MouseButton};
use loom_mesh::{FaceId, HalfEdgeId, Mesh, VertexId};
use loom_render::{MeshBuffer, ViewportRenderer};

use crate::gizmo::{self, DragState, Projection};
use loom_commands::{Axis, Command, SelectOp, SelectionMode, SubObjectId, Tool};
use loom_scene::NodeId;
use crate::LoomApp;

// ---------------------------------------------------------------------------
// Resource stored permanently in egui-wgpu's CallbackResources TypeMap
// ---------------------------------------------------------------------------

/// Persistent GPU-side state shared across all frames.
pub struct ViewportResources {
    pub renderer: ViewportRenderer,
    pub mesh_buffers: Vec<MeshBuffer>,
    /// The world mesh each of `mesh_buffers` was made from: a rebuild that
    /// hands over the same mesh with the same style keeps its buffers.
    pub mesh_sources: Vec<std::sync::Arc<loom_mesh::Mesh>>,
    /// Built on the first frame (needs the queue) and whenever bitmaps change.
    pub textures: Option<loom_render::TextureSet>,
    /// GPU bitmaps by path: uploaded once, reused across scene rebuilds.
    pub bitmap_cache: std::collections::HashMap<String, std::sync::Arc<wgpu::BindGroup>>,
    pub base_textures: Option<(std::sync::Arc<wgpu::BindGroup>, std::sync::Arc<wgpu::BindGroup>)>,
    /// Each viewport's helper lines (they depend on the view: Constant Screen Size).
    pub helper_lines: Vec<Option<loom_render::LineBuffer>>,
}

/// Called once during `LoomApp::new` to install `ViewportResources` into the
/// egui-wgpu resource map.
pub fn init_render_resources(wgpu: &egui_wgpu::RenderState) {
    let renderer = ViewportRenderer::new(&wgpu.device, wgpu.target_format, crate::viewport_msaa());
    wgpu.renderer
        .write()
        .callback_resources
        .insert(ViewportResources {
            renderer,
            mesh_buffers: Vec::new(),
            mesh_sources: Vec::new(),
            textures: None,
            bitmap_cache: std::collections::HashMap::new(),
            base_textures: None,
            helper_lines: Vec::new(),
        });
}

/// What a click or marquee hit, by index into `LoomApp::world_meshes`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Pick {
    Object(usize),
    SubObject { mesh: usize, id: SubObjectId },
}

/// Applies picks with modifiers: Ctrl adds, Alt subtracts, plain
/// replaces. An empty plain click deselects.
fn apply_picks(app: &mut LoomApp, picks: Vec<Pick>, mods: Modifiers) {
    let op = if mods.ctrl { SelectOp::Add } else if mods.alt { SelectOp::Subtract } else { SelectOp::Replace };
    if picks.is_empty() {
        if op == SelectOp::Replace {
            // At a sub-object level the first empty click clears the
            // sub-objects; one with none selected lets go of the object too,
            // which ends the level.
            if app.state.selection_mode != loom_commands::SelectionMode::Object && app.state.sub_selection.is_empty() {
                let _ = app.dispatch(Command::SelectionMode { mode: loom_commands::SelectionMode::Object });
            }
            let _ = app.dispatch(Command::SelectNone);
        }
        return;
    }
    let world: Vec<NodeId> = app.world_meshes().iter().map(|(id, _)| *id).collect();
    let mut objects: Vec<u64> = Vec::new();
    let mut subs: std::collections::BTreeMap<u64, Vec<u32>> = Default::default();
    for p in picks {
        match p {
            Pick::Object(i) => objects.push(world[i].0),
            Pick::SubObject { mesh, id } => {
                let raw = match id {
                    SubObjectId::Vertex(v) => v.0,
                    SubObjectId::Edge(e) => e.0,
                    SubObjectId::Face(f) => f.0,
                };
                subs.entry(world[mesh].0).or_default().push(raw);
            }
        }
    }
    if !objects.is_empty() {
        let _ = app.dispatch(Command::SelectNodes { ids: objects, op });
    }
    // By Angle: a clicked polygon brings its neighbours within the angle.
    if let Some(angle) = app.by_angle.filter(|_| app.state.selection_mode.is_face_level()) {
        let cos_t = angle.to_radians().cos();
        for (node, ids) in subs.iter_mut() {
            let Some((_, mesh)) = app.world_meshes().iter().find(|(n, _)| n.0 == *node) else { continue };
            let mut queue: Vec<u32> = ids.clone();
            let mut seen: std::collections::BTreeSet<u32> = ids.iter().copied().collect();
            while let Some(f) = queue.pop() {
                let n0 = mesh.face_normal(FaceId(f));
                for v in mesh.face_vertex_ids(FaceId(f)).unwrap_or_default() {
                    for nb in mesh.faces_around_vertex(v) {
                        if seen.contains(&nb.0) {
                            continue;
                        }
                        if mesh.face_normal(nb).dot(n0) >= cos_t {
                            seen.insert(nb.0);
                            queue.push(nb.0);
                        }
                    }
                }
            }
            *ids = seen.into_iter().collect();
        }
    }
    let mut first = true;
    for (node, ids) in subs {
        let op = if first { op } else if op == SelectOp::Replace { SelectOp::Add } else { op };
        first = false;
        let _ = app.dispatch(Command::SelectSub { node: Some(node), ids, op });
    }
}

/// A click's picks: Ctrl toggles what it hits (the reference before its
/// 2011 change) — selected items leave the selection, the others join it.
/// Without Ctrl (or with Alt) it is `apply_picks`.
fn apply_click_picks(app: &mut LoomApp, picks: Vec<Pick>, mods: Modifiers) {
    if !mods.ctrl || mods.alt || picks.is_empty() {
        return apply_picks(app, picks, mods);
    }
    let world: Vec<NodeId> = app.world_meshes().iter().map(|(id, _)| *id).collect();
    let (on, off): (Vec<Pick>, Vec<Pick>) = picks.into_iter().partition(|p| match *p {
        Pick::Object(i) => app.state.selection.contains(&world[i]),
        Pick::SubObject { mesh, id } => app.state.sub_selection.contains(world[mesh], id),
    });
    if !on.is_empty() {
        apply_picks(app, on, Modifiers { ctrl: false, alt: true, ..mods });
    }
    if !off.is_empty() {
        apply_picks(app, off, mods);
    }
}

// ---------------------------------------------------------------------------
// Per-frame paint callback
// ---------------------------------------------------------------------------

/// Data captured from LoomApp each frame and passed into the callback.
struct ViewportCallback {
    slot: usize,
    view_proj: Mat4,
    camera_pos: Vec3,
    upload: crate::PendingUpload,
    shading: loom_render::ViewShading,
    selected: Vec<usize>,
    show_edges: bool,
    shaded: bool,
    /// Views > Shade Selected in a wireframe view: these meshes are shaded.
    shade_only: Vec<usize>,
    /// The home grid's lines, when the view shows it.
    grid: Option<loom_render::GridParams>,
    /// Helper line art drawn with depth (see `helper_overlay`).
    helper_lines: Vec<(Vec3, Vec3, [f32; 3])>,
    /// The meshes that cast viewport shadows.
    casters: Vec<usize>,
}

impl CallbackTrait for ViewportCallback {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _screen_descriptor: &ScreenDescriptor,
        _egui_encoder: &mut wgpu::CommandEncoder,
        callback_resources: &mut CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        let res: &mut ViewportResources = callback_resources.get_mut().unwrap();
        if let Some(grid) = self.grid {
            res.renderer.set_grid_params(device, self.slot, grid);
        }

        let pending = self.upload.lock().ok().and_then(|mut slot| slot.take());
        if let Some((meshes, styles, bitmaps)) = pending {
            let mut old: std::collections::HashMap<*const loom_mesh::Mesh, Vec<MeshBuffer>> = std::collections::HashMap::new();
            // The old sources stay alive (their addresses unique) until the new list is made.
            let sources = std::mem::take(&mut res.mesh_sources);
            for (src, mb) in sources.iter().zip(std::mem::take(&mut res.mesh_buffers)) {
                old.entry(std::sync::Arc::as_ptr(src)).or_default().push(mb);
            }
            res.mesh_buffers = meshes
                .iter()
                .enumerate()
                .map(|(i, m)| {
                    let style = styles.get(i).cloned().unwrap_or_default();
                    let kept = old.get_mut(&std::sync::Arc::as_ptr(m)).and_then(|v| v.iter().position(|mb| mb.style == style).map(|j| v.swap_remove(j)));
                    kept.unwrap_or_else(|| MeshBuffer::from_mesh(device, m, style))
                })
                .collect();
            drop(sources);
            res.mesh_sources = meshes.iter().cloned().collect();
            // The clear and checker textures are made once; bitmaps once per path.
            let (none, checker) = res.base_textures.get_or_insert_with(|| res.renderer.base_textures(device, queue)).clone();
            let mut groups = Vec::with_capacity(bitmaps.len());
            for (path, bm) in &bitmaps {
                let bg = res.bitmap_cache.entry(path.clone()).or_insert_with(|| res.renderer.bitmap_texture(device, queue, bm, path)).clone();
                groups.push(bg);
            }
            res.bitmap_cache.retain(|p, _| bitmaps.iter().any(|(q, _)| q == p));
            res.textures = Some(loom_render::TextureSet { none, checker, bitmaps: groups });
        }
        if res.textures.is_none() {
            let (none, checker) = res.base_textures.get_or_insert_with(|| res.renderer.base_textures(device, queue)).clone();
            res.textures = Some(loom_render::TextureSet { none, checker, bitmaps: Vec::new() });
        }
        res.renderer
            .update_view(queue, self.slot, self.view_proj, self.camera_pos, self.shading);
        if let Some(set) = self.shading.shadow {
            let refs: Vec<&MeshBuffer> = self.casters.iter().filter_map(|i| res.mesh_buffers.get(*i)).collect();
            res.renderer.render_shadows(device, queue, _egui_encoder, self.slot, &refs, &set);
        }
        if self.shading.ao.is_some() {
            let refs: Vec<&MeshBuffer> = self.casters.iter().filter_map(|i| res.mesh_buffers.get(*i)).collect();
            let size = [self.shading.viewport_px[2].round() as u32, self.shading.viewport_px[3].round() as u32];
            let ao_vp = self.shading.ao.map_or(self.view_proj, |a| a.2);
            res.renderer.render_ao_depth(device, queue, _egui_encoder, self.slot, &refs, ao_vp, size);
        }
        if self.shading.shadow.is_some() || self.shading.ao.is_some() {
            res.renderer.bind_extras(device, self.slot);
        }
        if res.helper_lines.len() <= self.slot {
            res.helper_lines.resize_with(self.slot + 1, || None);
        }
        res.helper_lines[self.slot] = loom_render::LineBuffer::new(device, &self.helper_lines);

        Vec::new()
    }

    fn paint(
        &self,
        _info: egui::epaint::PaintCallbackInfo,
        pass: &mut wgpu::RenderPass<'static>,
        callback_resources: &CallbackResources,
    ) {
        if let Some(res) = callback_resources.get::<ViewportResources>() {
            let Some(textures) = res.textures.as_ref() else { return };
            let refs: Vec<&MeshBuffer> = res.mesh_buffers.iter().collect();
            res.renderer.record_into_pass(
                pass,
                self.slot,
                &refs,
                &self.selected,
                self.show_edges,
                self.shaded,
                &self.shade_only,
                self.grid.is_some(),
                textures,
                res.helper_lines.get(self.slot).and_then(|l| l.as_ref()),
                self.shading.flags,
                self.shading.shadow.is_some() || self.shading.ao.is_some(),
            );
        }
    }
}

// ---------------------------------------------------------------------------
// show(): called every frame from LoomApp::update
// ---------------------------------------------------------------------------

/// Draws one viewport (index into `app.state.viewports`) in `rect` and
/// handles its input. Any button press inside the rect activates it first;
/// navigation and tools then act on the active viewport.
pub fn show_one(ui: &mut egui::Ui, app: &mut LoomApp, index: usize, rect: egui::Rect) {
    let ctx = ui.ctx().clone();
    {
            let response = ui.interact(rect, ui.id().with(("viewport", index)), egui::Sense::click_and_drag());
            let painter = ui.painter().with_clip_rect(rect);
            let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(rect));
            if response.hovered() && ctx.input(|i| i.pointer.any_pressed()) && app.state.active_viewport != index {
                let _ = app.dispatch(Command::ActiveViewport { index: index as u32 });
            }
            let is_active = app.state.active_viewport == index;
            let disabled = app.state.viewports[index].disabled && !is_active;
            let aspect = (rect.width() / rect.height().max(1.0)).max(0.01);
            let camera = app.camera_for(index);
            let view = camera.view_matrix();
            let proj = camera.projection_matrix(aspect);
            let view_proj = proj * view;
            let projection = Projection::new(view, proj, rect);
            // Labels: [+] [Top] [Wireframe], each opening its menu.
            // Perspective views get a vertical gradient; axis views stay flat.
            // Painted first: everything else, the labels included, goes over it.
            let env_background = app.state.viewports[index].background_use_environment && app.state.viewports[index].background_display;
            if !((app.state.viewports[index].background.is_some() || env_background) && app.state.viewports[index].background_display) && !app.state.viewports[index].is_orthographic() {
                draw_background_gradient(&painter, rect, app.color("Perspective Background Top"), app.color("Perspective Background Bottom"));
            }
            let over_label = draw_labels(ui, app, index, rect);

            if app.state.region_points_reset {
                app.state.region_points_reset = false;
                app.region_points.clear();
            }
            // A drag whose release happened outside the window: close it so its
            // undo transaction does not absorb later edits.
            {
                let ptr = ctx.input(|i| i.pointer.clone());
                let lost = !ptr.primary_down() && !ptr.button_released(egui::PointerButton::Primary);
                if lost && app.transform_drag.is_some() {
                    app.end_transform_drag();
                    app.shift_sources.clear();
                }
                if lost && app.manip_drag.is_some() {
                    app.manip_drag = None;
                    app.state.undo.end();
                }
                // A camera viewport control drag released outside the window.
                if app.camera_nav_open && !ptr.any_down() && !ptr.any_released() {
                    app.state.undo.end();
                    app.camera_nav_open = false;
                }
            }
            // --- Mouse input ---
            let mods = ctx.input(|i| Modifiers {
                alt: i.modifiers.alt,
                ctrl: i.modifiers.ctrl,
                shift: i.modifiers.shift,
            });
            let pointer = ctx.input(|i| i.pointer.clone());
            // --- ViewCube: a click acts on release; a drag from the cube orbits the view ---
            let cube_settings = app.state.viewcube;
            let gizmo_rect = crate::viewport_gizmo::rect(rect, cube_settings.size);
            let cube_shown = crate::viewport_gizmo::shows_in(is_active, app.state.viewports[index].kind, &cube_settings);
            // Only while nothing else is being dragged across it.
            let cube_free = !app.camera_controller.is_dragging() && app.transform_drag.is_none() && app.drag_select_start.is_none() && app.manip_drag.is_none();
            let over_cube = cube_shown && cube_free && response.hovered() && pointer.hover_pos().is_some_and(|p| gizmo_rect.contains(p));
            if over_cube && pointer.button_pressed(egui::PointerButton::Primary) {
                app.cube_press = pointer.interact_pos().map(|p| (p, false));
            }
            let cube_menu_opened = over_cube && pointer.button_pressed(egui::PointerButton::Secondary);
            if cube_menu_opened {
                app.cube_menu = pointer.interact_pos().map(|p| (p, index));
            }
            let cube_busy = over_cube || (is_active && app.cube_press.is_some());
            if is_active {
                if let Some((start, mut moved)) = app.cube_press {
                    if pointer.button_down(egui::PointerButton::Primary) {
                        if !moved && pointer.interact_pos().is_some_and(|p| p.distance(start) > 3.0) {
                            moved = true;
                            app.view_animation = None;
                            app.state.record_view_as("Orbit");
                            // Dragging an axis view makes it an Orthographic (User) view.
                            if app.state.viewports[index].kind.is_fixed() {
                                let _ = app.dispatch(Command::ViewportView { index: index as u32, kind: loom_commands::ViewKind::Orthographic });
                            }
                        }
                        if moved {
                            let d = pointer.delta();
                            let cam = &mut app.state.viewports[index].camera;
                            cam.orbit(d.x * 0.006, d.y * 0.006);
                            // Keep Scene Upright: never over the top.
                            if cube_settings.keep_upright {
                                let lim = std::f32::consts::FRAC_PI_2 - 1e-3;
                                cam.pitch = cam.pitch.clamp(-lim, lim);
                                cam.roll = 0.0;
                            }
                            ctx.request_repaint();
                        }
                        app.cube_press = Some((start, moved));
                    } else {
                        app.cube_press = None;
                        if moved && cube_settings.snap_to_closest {
                            // Snap to Closest View: the nearest of the cube's 26 views.
                            let north = cube_settings.north.to_radians();
                            let step = std::f32::consts::FRAC_PI_4;
                            let cam = &mut app.state.viewports[index].camera;
                            let yaw = ((cam.yaw - north) / step).round() * step + north;
                            let pitch = (cam.pitch / step).round() * step;
                            app.start_view_animation(yaw, pitch, 0.0);
                        }
                        if !moved {
                            let cam = cube_frame(&app.state.viewports[index].camera, cube_settings.north);
                            if let Some(hit) = crate::viewport_gizmo::hit_test(start, gizmo_rect, &cam, !app.state.viewports[index].is_orthographic()) {
                                cube_click(app, index, hit);
                                ctx.request_repaint();
                            }
                        }
                    }
                }
            }
            // Motion > Trajectories > Sub-Object Keys: a click on a path key selects it.
            let mut trajectory_click = false;
            if app.state.trajectory_keys && is_active && !cube_busy && response.clicked() {
                if let Some(p) = pointer.interact_pos() {
                    if let Some(f) = trajectory_hit(app, view_proj, rect, p) {
                        let op = if ctx.input(|i| i.modifiers.ctrl) { SelectOp::Add } else { SelectOp::Replace };
                        let _ = app.dispatch(Command::TrajectorySelectKeys { frames: vec![f], op });
                        trajectory_click = true;
                    }
                }
            }
            if let Some(p) = pointer.interact_pos().filter(|_| !trajectory_click) {
                if !cube_busy && is_active {
                    let pos = Vec2::new(p.x, p.y);

                    // Paint Soft Selection brush: LMB paints weights on the selected poly.
                    if app.state.soft_paint.is_some() && app.state.selection_mode != SelectionMode::Object {
                        if let Some(target) = app.state.selection.iter().next().copied() {
                            let down = pointer.button_down(egui::PointerButton::Primary) && (response.hovered() || app.soft_painting);
                            if pointer.button_pressed(egui::PointerButton::Primary) && response.hovered() {
                                app.soft_painting = true;
                            }
                            if down && app.soft_painting && (pointer.delta() != egui::Vec2::ZERO || pointer.button_pressed(egui::PointerButton::Primary)) {
                                if let Some((_, point, _)) = surface_hit_node(app, p, rect, view, proj) {
                                    let b = app.soft_brush;
                                    let _ = app.dispatch(Command::PaintSoftSelectionStroke { node: target.0, points: vec![point.to_array()], value: b.value, size: b.size, strength: b.strength });
                                }
                                ctx.request_repaint();
                            }
                            if pointer.button_released(egui::PointerButton::Primary) {
                                app.soft_painting = false;
                            }
                            if let Some(hp) = pointer.hover_pos().filter(|hp| rect.contains(*hp)) {
                                // Brush circle: size in world units at the surface under the cursor.
                                if let Some((_, point, _)) = surface_hit_node(app, hp, rect, view, proj) {
                                    let upp = projection.units_per_pixel(point);
                                    painter.circle_stroke(hp, app.soft_brush.size / upp.max(1e-6), egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(255, 200, 80)));
                                }
                            }
                            if down || app.soft_painting {
                                // The brush owns the button: no selection, no gizmo.
                                app.drag_select_start = None;
                            }
                        }
                    }
                    // Edit Soft Selection: dragging sets Falloff (Ctrl: Pinch, Shift: Bubble).
                    if app.state.soft_edit && app.state.selection_mode != SelectionMode::Object {
                        let soft = app.state.selection.iter().next().and_then(|id| app.state.scene.node(*id)).and_then(|n| n.edit_poly().map(|p| p.soft.clone()).or_else(|| n.edit_spline().map(|s| s.soft.clone())));
                        if let Some(soft) = soft {
                            if pointer.button_down(egui::PointerButton::Primary) && response.hovered() {
                                let dx = pointer.delta().x;
                                if dx != 0.0 {
                                    let m = ctx.input(|i| i.modifiers);
                                    let (mut f, mut pi, mut bu) = (None, None, None);
                                    if m.ctrl {
                                        pi = Some(soft.pinch.get() + dx * 0.01);
                                    } else if m.shift {
                                        bu = Some(soft.bubble.get() + dx * 0.01);
                                    } else {
                                        let at = app.state.selection.iter().next().map(|id| app.state.scene.object_matrix(*id).w_axis.truncate()).unwrap_or_default();
                                        let upp = projection.units_per_pixel(at);
                                        f = Some((soft.falloff.get() + dx * upp).max(0.0));
                                    }
                                    let _ = app.dispatch(Command::SoftSelectionSettings { falloff: f, pinch: pi, bubble: bu, edge_distance: None, affect_backfacing: None });
                                    ctx.request_repaint();
                                }
                                app.drag_select_start = None;
                            }
                        }
                    }
                    // Editable Patch > Weld Target / Bind: a drag from a vertex.
                    if crate::patch_modes::drag(app, &ctx, &pointer, response.hovered(), p, &projection) {
                        app.drag_select_start = None;
                    }
                    // Extrude / Chamfer mode: the drag sets the value with a live preview.
                    if crate::poly_modes::drag(app, &ctx, &pointer, response.hovered(), p, &projection) {
                        app.drag_select_start = None;
                    }
                    // Freeform > PolyDraw > Branches: the drag draws the branch path.
                    if crate::poly_modes::branches_drag(app, &ctx, &pointer, response.hovered(), p, &projection) {
                        app.drag_select_start = None;
                    }
                    // Editable Spline: dragging a Bezier handle square.
                    if crate::spline_modes::handle_drag(app, &ctx, &pointer, response.hovered(), p, &projection) {
                        app.drag_select_start = None;
                    }
                    // Editable Spline > Fillet / Chamfer mode: dragging on a selected vertex.
                    if crate::spline_modes::fillet_drag(app, &ctx, &pointer, response.hovered(), p, &projection) {
                        app.drag_select_start = None;
                    }
                    // VertexPaint brush: LMB paints the active VertexPaint entry's colour.
                    if app.state.vertex_paint_brush {
                        if let Some((target, brush)) = app.state.selection.iter().next().and_then(|id| {
                            let n = app.state.scene.node(*id)?;
                            match &n.modifiers.get(n.active_entry?)?.modifier {
                                loom_scene::Modifier::VertexPaint { brush_size, opacity, color, .. } => Some((*id, (brush_size.get(), opacity.get(), [color[0].get(), color[1].get(), color[2].get()]))),
                                _ => None,
                            }
                        }) {
                            let down = pointer.button_down(egui::PointerButton::Primary) && (response.hovered() || app.deform_painting);
                            if pointer.button_pressed(egui::PointerButton::Primary) && response.hovered() {
                                app.deform_painting = true;
                                app.poly_dragging = true;
                                app.state.undo.begin("Vertex Paint");
                            }
                            if down && app.deform_painting && (pointer.delta() != egui::Vec2::ZERO || pointer.button_pressed(egui::PointerButton::Primary)) {
                                if let Some((_, point, _)) = surface_hit_node(app, p, rect, view, proj) {
                                    let local = app.state.scene.object_matrix(target).inverse().transform_point3(point);
                                    let rgb = [(brush.2[0] * 255.0) as u8, (brush.2[1] * 255.0) as u8, (brush.2[2] * 255.0) as u8];
                                    let _ = app.dispatch(Command::VertexPaintStroke { node: target.0, points: vec![local.to_array()], rgb, size: brush.0, opacity: brush.1 });
                                }
                                ctx.request_repaint();
                            }
                            if pointer.button_released(egui::PointerButton::Primary) && app.deform_painting {
                                app.deform_painting = false;
                                app.poly_dragging = false;
                                app.state.undo.end();
                            }
                            if let Some(hp) = pointer.hover_pos().filter(|hp| rect.contains(*hp)) {
                                if let Some((_, point, _)) = surface_hit_node(app, hp, rect, view, proj) {
                                    let upp = projection.units_per_pixel(point);
                                    painter.circle_stroke(hp, brush.0 / upp.max(1e-6), egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(255, 120, 200)));
                                }
                            }
                            if down || app.deform_painting {
                                app.drag_select_start = None;
                            }
                        }
                    }
                    // VertexPaint > Pick Color From Object: drag over the object, the swatch follows.
                    if app.state.vertex_paint_pick {
                        if let Some((target, _)) = loom_commands::vertex_paint::entry(&app.state) {
                            let down = pointer.button_down(egui::PointerButton::Primary) && (response.hovered() || app.deform_painting);
                            if pointer.button_pressed(egui::PointerButton::Primary) && response.hovered() {
                                app.deform_painting = true;
                                app.poly_dragging = true;
                                app.state.undo.begin("Pick Color");
                            }
                            if down && app.deform_painting && (pointer.is_moving() || pointer.button_pressed(egui::PointerButton::Primary)) {
                                if let Some((hit, point, _)) = surface_hit_node(app, p, rect, view, proj) {
                                    if hit == target {
                                        let local = app.state.scene.object_matrix(target).inverse().transform_point3(point);
                                        let _ = app.dispatch(Command::VertexPaintPickColor { node: target.0, point: local.to_array() });
                                    }
                                }
                                ctx.request_repaint();
                            }
                            if pointer.button_released(egui::PointerButton::Primary) && app.deform_painting {
                                app.deform_painting = false;
                                app.poly_dragging = false;
                                app.state.undo.end();
                            }
                            if down || app.deform_painting {
                                app.drag_select_start = None;
                            }
                        }
                    }
                    // Skin > Edit Envelopes: dragging an envelope end point or a cross-section ring.
                    crate::skin_view::drag(app, &ctx, &pointer, response.hovered(), p, &projection);
                    // Skin > Paint Weights brush.
                    crate::poly_modes::skin_paint(app, &ctx, &painter, &pointer, response.hovered(), p, rect, view, proj, &projection);
                    // Paint Deformation brush: LMB paints on the selected poly (Ctrl inverts, Shift relaxes).
                    if let Some(mode) = app.state.paint_deform {
                        if let Some(target) = app.state.selection.iter().next().copied() {
                            let down = pointer.button_down(egui::PointerButton::Primary) && (response.hovered() || app.deform_painting);
                            if pointer.button_pressed(egui::PointerButton::Primary) && response.hovered() {
                                app.deform_painting = true;
                                app.poly_dragging = true;
                                // One stroke = one undo entry.
                                app.state.undo.begin("Paint Deform");
                            }
                            if down && app.deform_painting && (pointer.delta() != egui::Vec2::ZERO || pointer.button_pressed(egui::PointerButton::Primary)) {
                                if let Some((_, point, _)) = surface_hit_node(app, p, rect, view, proj) {
                                    let mods = ctx.input(|i| i.modifiers);
                                    let mode = if mods.shift { loom_commands::PaintMode::Relax } else { mode };
                                    let _ = app.dispatch(Command::PaintDeformStroke { node: target.0, points: vec![point.to_array()], mode, invert: mods.ctrl });
                                }
                                ctx.request_repaint();
                            }
                            if pointer.button_released(egui::PointerButton::Primary) && app.deform_painting {
                                app.deform_painting = false;
                                app.poly_dragging = false;
                                app.state.undo.end();
                            }
                            if let Some(hp) = pointer.hover_pos().filter(|hp| rect.contains(*hp)) {
                                if let Some((_, point, _)) = surface_hit_node(app, hp, rect, view, proj) {
                                    let size = app.state.scene.node(target).and_then(|n| n.edit_poly().map(|p| p.paint.brush_size)).unwrap_or(20.0);
                                    let upp = projection.units_per_pixel(point);
                                    painter.circle_stroke(hp, size / upp.max(1e-6), egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(80, 200, 255)));
                                }
                            }
                            if down || app.deform_painting {
                                app.drag_select_start = None;
                            }
                        }
                    }
                    // Select and Manipulate: radius / height handles of primitives.
                    let slider_hit = (app.state.manipulate && pointer.button_pressed(egui::PointerButton::Primary) && response.hovered() && app.transform_drag.is_none() && is_active)
                        .then(|| sliders(app).into_iter().find_map(|(id, m)| slider_part(&m, rect, p).map(|part| (id, part))))
                        .flatten();
                    if let Some((id, part)) = slider_hit {
                        // The press is the slider's (it does not select).
                        app.manip_drag = Some(crate::ManipDrag { id, name: ["Value", "Move", "Hide"][part as usize], last: p, origin: Vec3::ZERO, dir: Vec3::X, target: ManipTarget::Slider { part }, plane_up: None });
                        app.state.undo.begin(["Slider Value", "Move Slider", "Show / Hide Slider"][part as usize]);
                        if part == 2 {
                            // Show / hide: a click.
                            let hide = sliders(app).into_iter().find(|(i, _)| *i == id).is_some_and(|(_, m)| m.hide.get());
                            let _ = app.dispatch(Command::SetParameter { id: id.0, name: "Hide".into(), value: if hide { 0.0 } else { 1.0 } });
                        }
                    }
                    if slider_hit.is_none() && app.state.manipulate && pointer.button_pressed(egui::PointerButton::Primary) && response.hovered() && app.transform_drag.is_none() {
                        if let Some(m) = manipulator_at(manipulators(app), &projection, p) {
                            app.manip_drag = Some(crate::ManipDrag { id: m.id, name: m.name, last: p, origin: m.origin, dir: m.dir, target: m.target, plane_up: m.plane_up });
                            app.state.undo.begin(m.name);
                        }
                    }
                    if pointer.button_released(egui::PointerButton::Primary) && app.manip_drag.is_some() {
                        app.manip_drag = None;
                        app.state.undo.end();
                    }
                    if let Some(md) = app.manip_drag.clone().filter(|d| matches!(d.target, ManipTarget::Slider { .. })) {
                        if pointer.delta() != egui::Vec2::ZERO && is_active {
                            if let Some((_, m)) = sliders(app).into_iter().find(|(i, _)| *i == md.id) {
                                if md.target == (ManipTarget::Slider { part: 0 }) {
                                    // The triangle follows the pointer along the bar.
                                    let l = slider_layout(&m, rect);
                                    let t = ((p.x - l.bar.0.x) / (l.bar.1.x - l.bar.0.x).max(1.0)).clamp(0.0, 1.0);
                                    let v = m.minimum.get() + t * (m.maximum.get() - m.minimum.get());
                                    let _ = app.dispatch(Command::SetParameter { id: md.id.0, name: "Value".into(), value: v as f64 });
                                } else if md.target == (ManipTarget::Slider { part: 1 }) {
                                    let d = p - md.last;
                                    let _ = app.dispatch(Command::SetParameter { id: md.id.0, name: "X Position".into(), value: (m.x.get() + d.x / rect.width()) as f64 });
                                    let _ = app.dispatch(Command::SetParameter { id: md.id.0, name: "Y Position".into(), value: (m.y.get() + d.y / rect.height()) as f64 });
                                }
                            }
                            if let Some(md) = app.manip_drag.as_mut() {
                                md.last = p;
                            }
                            ctx.request_repaint();
                        }
                    } else if let Some(md) = app.manip_drag.clone() {
                        if pointer.delta() != egui::Vec2::ZERO {
                            // Change by the pointer movement along the handle direction, in world units.
                            // A ring of its own plane changes by the pointer's distance from its centre in that plane.
                            let plane = md.plane_up.map_or(projection.toward_viewer(), |up| md.dir.cross(up));
                            // A UVW Map gizmo seen edge-on: its handles slide in the view plane.
                            let plane = if matches!(md.target, ManipTarget::ModifierParam { .. }) && plane.normalize_or_zero().dot(projection.toward_viewer()).abs() < 0.1 { projection.toward_viewer() } else { plane };
                            if let (Some(a), Some(b)) = (projection.hit_plane(md.last, md.origin, plane), projection.hit_plane(p, md.origin, plane)) {
                                let delta = match (md.target, md.plane_up) {
                                    // The swivel handle turns round its axis: the change is the angle in degrees.
                                    (ManipTarget::Swivel { axis, .. } | ManipTarget::PlaneAngle { axis }, _) => {
                                        let (u, v) = ((a - md.origin).normalize_or_zero(), (b - md.origin).normalize_or_zero());
                                        u.cross(v).dot(axis).atan2(u.dot(v)).to_degrees()
                                    }
                                    // UVW Map handles slide along their edge in the gizmo plane.
                                    (ManipTarget::ModifierParam { .. }, _) => (b - a).dot(md.dir),
                                    (_, Some(_)) => b.distance(md.origin) - a.distance(md.origin),
                                    _ => (b - a).dot(md.dir),
                                };
                                if delta.abs() > 0.0 {
                                    let _ = app.dispatch(manipulate_command(app, &md, delta));
                                }
                            }
                            if let Some(md) = app.manip_drag.as_mut() {
                                md.last = p;
                            }
                            ctx.request_repaint();
                        }
                    }
                    // A poly mode drag (Extrude, Chamfer, paint brushes) owns the press.
                    if pointer.button_pressed(egui::PointerButton::Primary)
                        && response.hovered()
                        && app.manip_drag.is_none()
                        && !app.poly_dragging
                        && app.state.active_tool != Tool::Select
                        && app.state.pick_mode != Some(loom_commands::PickMode::Link)
                        && app.has_selection()
                        && !(app.poly_dragging && matches!(app.state.pick_mode, Some(loom_commands::PickMode::SplineFillet | loom_commands::PickMode::SplineChamfer)))
                    {
                        let layout = gizmo::layout_for(app, index, rect.height());
                        if let Some(handle) = gizmo::hit(app, &layout, &projection, p) {
                            let object_level = app.state.selection_mode == SelectionMode::Object;
                            let edge_shift = mods.shift && matches!(app.state.selection_mode, SelectionMode::Edge | SelectionMode::Border) && !app.state.spline_selected();
                            let mut drag = DragState::new(handle, p);
                            drag.shift = mods.shift && object_level;
                            app.begin_transform_drag(drag);
                            set_snap_center(app, index, &projection, p);
                            if drag.shift {
                                app.shift_sources = app.state.selection.iter().copied().collect();
                                // Shift+drag: the original stays, a Copy follows the pointer.
                                let _ = app.dispatch(Command::CloneOptions { kind: loom_commands::CloneKind::Copy, copies: 1, name: None, offset: None, rotate_deg: None, scale: None });
                            } else if edge_shift {
                                let _ = app.dispatch(Command::ShiftExtrudeEdges);
                            } else if mods.shift && app.state.selection_mode == SelectionMode::Vertex && app.state.patch_selected() {
                                // Shift+Move of patch handles: their vertices become Corner (refused without handles).
                                let _ = app.dispatch(Command::PatchShiftMoveHandles);
                            }
                            set_constraint_from_handle(app, handle);
                        }
                    }
                    // Select and Move / Rotate / Scale: pressing on an object (not on the
                    // gizmo) selects it if needed and drags it under the active axis constraint.
                    if pointer.button_pressed(egui::PointerButton::Primary)
                        && response.hovered()
                        && app.transform_drag.is_none()
                        && app.manip_drag.is_none()
                        && app.state.active_tool != Tool::Select
                        && !mods.alt
                        && !mods.ctrl
                        && app.state.nav_mode == loom_input::NavMode::None
                        && app.state.pick_mode.is_none()
                        && app.create_kind.is_none()
                        && app.create.is_none()
                        && !app.poly_dragging
                        && app.state.paint_deform.is_none()
                        && !app.state.vertex_paint_brush
                        // Skin > Edit Envelopes: clicks pick vertices and envelopes, the object stays.
                        && !loom_commands::skin::picks_vertices(&app.state)
                    {
                        let object_level = app.state.selection_mode == SelectionMode::Object;
                        let edge_shift = mods.shift && matches!(app.state.selection_mode, SelectionMode::Edge | SelectionMode::Border) && !app.state.spline_selected();
                        // Shift on a patch handle moves it on its own (its vertex becomes Corner).
                        let patch_shift = mods.shift && app.state.selection_mode == SelectionMode::Vertex && app.state.patch_selected();
                        // Sub-objects (not splines, whose knots have their own drags; Shift extrudes edges/borders).
                        let pick = if object_level {
                            pick_object(app, p, rect, view, proj)
                        } else if (!mods.shift || edge_shift || patch_shift) && !app.state.spline_selected() {
                            pick_at(app, p, rect, view, proj, view_proj).filter(|k| match k {
                                Pick::SubObject { mesh, id } => !patch_shift || crate::patch_modes::is_handle(app, app.world_meshes()[*mesh].0, *id),
                                Pick::Object(_) => false,
                            })
                        } else {
                            None
                        };
                        // Selection Lock: a drag anywhere transforms the locked selection.
                        let locked = app.state.selection_locked && app.has_selection();
                        if pick.is_some() || locked {
                            if let (Some(Pick::SubObject { mesh, id }), true, false) = (pick, patch_shift, locked) {
                                let node = app.world_meshes()[mesh].0;
                                crate::patch_modes::shift_handle_press(app, node, id);
                            } else if let Some(pick) = pick.filter(|_| !locked) {
                                let selected = match pick {
                                    Pick::Object(i) => app.state.selection.contains(&app.world_meshes()[i].0),
                                    Pick::SubObject { mesh, id } => app.state.sub_selection.contains(app.world_meshes()[mesh].0, id),
                                };
                                if !selected {
                                    let mut pick_mods = mods;
                                    if edge_shift {
                                        pick_mods.shift = false;
                                    }
                                    apply_picks(app, vec![pick], pick_mods);
                                }
                            }
                            if app.has_selection() && (object_level || !app.state.sub_selection.is_empty()) {
                                let mut drag = DragState::new(body_drag_handle(app.state.active_tool, app.state.axis_constraint), p);
                                drag.shift = mods.shift && object_level;
                                app.begin_transform_drag(drag);
                                set_snap_center(app, index, &projection, p);
                                if drag.shift {
                                    app.shift_sources = app.state.selection.iter().copied().collect();
                                    let _ = app.dispatch(Command::CloneOptions { kind: loom_commands::CloneKind::Copy, copies: 1, name: None, offset: None, rotate_deg: None, scale: None });
                                } else if edge_shift {
                                    let _ = app.dispatch(Command::ShiftExtrudeEdges);
                                }
                            }
                        }
                    }
                    // The motion first, so a release in the same frame keeps the last step.
                    if let Some(mut drag) = app.transform_drag {
                        if pointer.delta() != egui::Vec2::ZERO || pointer.button_released(egui::PointerButton::Primary) {
                            let layout = gizmo::layout_for(app, index, rect.height());
                            if drag.snap_start.is_none() {
                                drag.snap_start = Some(layout.origin);
                            }
                            gizmo::drag(app, &mut drag, &layout, &projection, p, index);
                            app.transform_drag = Some(drag);
                            ctx.request_repaint();
                        }
                    }
                    // Place Highlight: the press and drag place the selection on
                    // the reflected view ray; the release ends the mode.
                    if app.state.pick_mode == Some(loom_commands::PickMode::PlaceHighlight) && app.transform_drag.is_none() {
                        if pointer.button_pressed(egui::PointerButton::Primary) && response.hovered() && !mods.alt && app.state.nav_mode == loom_input::NavMode::None {
                            app.state.undo.begin("Place Highlight");
                            app.place_highlight_drag = true;
                        }
                        if app.place_highlight_drag && pointer.button_down(egui::PointerButton::Primary) {
                            if let Some((_, point, normal)) = surface_hit_node(app, p, rect, view, proj) {
                                let ray = projection.ray(p).1;
                                let _ = app.dispatch(Command::PlaceHighlightAt { point: point.to_array(), normal: normal.to_array(), ray: ray.to_array() });
                            }
                        }
                        if app.place_highlight_drag && pointer.button_released(egui::PointerButton::Primary) {
                            app.place_highlight_drag = false;
                            app.state.undo.end();
                            app.drag_select_start = None;
                            let _ = app.dispatch(Command::PlaceHighlight);
                        }
                    }
                    if pointer.button_released(egui::PointerButton::Primary) {
                        if let Some(drag) = app.transform_drag {
                            app.end_transform_drag();
                            app.consume_snap_override();
                            if drag.shift {
                                app.shift_clone = Some(crate::ShiftClone { tool: app.state.active_tool, sources: std::mem::take(&mut app.shift_sources), offset: drag.offset, rotate_deg: drag.rotate_deg, quat: drag.quat, scale: drag.factors, undo_len: app.state.undo.len() });
                                let _ = app.dispatch(Command::Clone);
                            }
                        }
                    }

                    // Left mouse button:
                    //   Alt+LMB → click or region removes from the selection (as in the reference).
                    //   LMB without Alt → click-pick on release if drag was minimal,
                    //                     marquee area-select otherwise.
                    if let Some(start) = app.alt_click {
                        if pointer.button_down(egui::PointerButton::Primary) && start.distance(p) >= 4.0 {
                            app.alt_click = None;
                            app.drag_select_start = Some(start);
                            app.region_points.clear();
                        }
                    }
                    if app.transform_drag.is_none()
                        && app.manip_drag.is_none()
                        && pointer.button_pressed(egui::PointerButton::Primary)
                        && response.hovered()
                        && !over_label
                        && mods.alt
                        && app.state.nav_mode == loom_input::NavMode::None
                        && app.create.is_none()
                        // AutoGrid + Alt: the click creates on a kept grid instead.
                        && !(app.autogrid && app.create_kind.is_some())
                    {
                        app.alt_click = Some(p);
                    } else if app.transform_drag.is_none()
                        && app.manip_drag.is_none()
                        && pointer.button_pressed(egui::PointerButton::Primary)
                        && response.hovered()
                        // A click on a viewport label opens its menu; it does not select.
                        && !over_label
                    {
                        if app.state.nav_mode != loom_input::NavMode::None {
                            app.state.record_view_as(nav_change_name(app.state.nav_mode));
                        }
                        // Orbit Selected / SubObject: orbit around the selection,
                        // keeping the eye where it is.
                        if matches!(app.state.nav_mode, loom_input::NavMode::Orbit | loom_input::NavMode::OrbitSelected | loom_input::NavMode::OrbitSubObject)
                            && app.state.viewports[index].kind.is_fixed()
                        {
                            let _ = app.dispatch(Command::ViewportView { index: index as u32, kind: loom_commands::ViewKind::Orthographic });
                        }
                        if matches!(app.state.nav_mode, loom_input::NavMode::OrbitSelected | loom_input::NavMode::OrbitSubObject) && app.has_selection() {
                            let pivot = app.selection_pivot();
                            let cam = &mut app.state.active_mut().camera;
                            let eye = cam.eye_position();
                            cam.target = pivot;
                            cam.distance = eye.distance(pivot).max(0.05);
                        }
                        nav_event(app, index, rect, InputEvent::MouseDown {
                                button: MouseButton::Left,
                                pos,
                                mods,
                            });
                        let nav = app.state.nav_mode;
                        if nav != loom_input::NavMode::None && nav != loom_input::NavMode::ZoomRegion {
                            // Modal navigation tool: the camera controller owns the drag.
                        } else if nav == loom_input::NavMode::ZoomRegion {
                            app.drag_select_start = Some(p);
                            app.region_points.clear();
                        } else if !mods.alt || (app.autogrid && app.create_kind.is_some()) {
                            if mods.alt && app.create.is_none() {
                                autogrid_keep(app, index, p, rect, view, proj);
                            }
                            if let Some(session) = app.create.as_mut() {
                                // Click during a height/radius step confirms it.
                                let mut session = session.clone();
                                if session.on_click(app, p) {
                                    app.create = None;
                                    app.creation_finished();
                                } else {
                                    app.create = Some(session);
                                }
                            } else if let Some(session) = app.helper_create.take_if(|s| s.height_from.is_some()) {
                                // Click during a BoxGizmo / CylGizmo height step finishes it.
                                session.on_height_move(app, p);
                                session.finish(app);
                                app.creation_finished();
                            } else if app.create_kind == Some(crate::CreateKind::Bones) {
                                // Bones tool: each click is a joint; the right-click builds the chain.
                                if let Some((mut anchor, _basis)) = creation_anchor(app, index, p, rect, view, proj) {
                                    if let Some(hit) = snap_at(app, index, &projection, p, None, false) {
                                        anchor = hit.point;
                                        app.consume_snap_override();
                                    }
                                    app.bone_points.push(anchor);
                                }
                            } else if let Some(crate::CreateKind::Helper(kind)) = app.create_kind {
                                if let Some((mut anchor, basis)) = creation_anchor(app, index, p, rect, view, proj) {
                                    if let Some(hit) = snap_at(app, index, &projection, p, None, false) {
                                        anchor = hit.point;
                                        app.consume_snap_override();
                                    }
                                    if kind == crate::HelperKind::Slider {
                                        // The slider sits where the click is, in screen space.
                                        let screen = [(p.x - rect.min.x) / rect.width(), (p.y - rect.min.y) / rect.height()];
                                        if app.dispatch(Command::CreateManipulator { kind: "slider".into(), position: anchor.to_array(), view_rotation: [0.0, 0.0, 0.0, 1.0], distance: 0.0, screen }).is_ok() {
                                            app.creation_finished();
                                        }
                                    } else if kind == crate::HelperKind::Tape {
                                        app.camera_create = crate::create_tool::CameraSession::begin_tape(app, anchor, basis.2);
                                    } else if kind.dragged() {
                                        app.helper_create = crate::create_tool::HelperSession::begin(app, kind, anchor, basis);
                                    } else if app.dispatch(Command::CreateHelper { kind: kind.api_name().into(), position: anchor.to_array(), size: kind.default_size() }).is_ok() {
                                        app.creation_finished();
                                    }
                                }
                            } else if app.create_kind == Some(crate::CreateKind::Biped) {
                                // Biped: the press puts the feet down, the drag sets the height.
                                if let Some((mut anchor, basis)) = creation_anchor(app, index, p, rect, view, proj) {
                                    if let Some(hit) = snap_at(app, index, &projection, p, None, false) {
                                        anchor = hit.point;
                                        app.consume_snap_override();
                                    }
                                    let upp = units_per_pixel(app, index, rect);
                                    app.biped_create = crate::create_tool::BipedSession::begin(app, anchor, basis.2, p, upp);
                                }
                            } else if let Some(crate::CreateKind::Camera { target }) = app.create_kind {
                                if let Some((mut anchor, basis)) = creation_anchor(app, index, p, rect, view, proj) {
                                    if let Some(hit) = snap_at(app, index, &projection, p, None, false) {
                                        anchor = hit.point;
                                        app.consume_snap_override();
                                    }
                                    if target {
                                        app.camera_create = crate::create_tool::CameraSession::begin(app, anchor, basis.2);
                                    } else {
                                        crate::create_tool::CameraSession::place_free(app, anchor, basis.2);
                                        app.creation_finished();
                                    }
                                }
                            } else if app.create_kind == Some(crate::CreateKind::RingArray) {
                                if let Some((mut anchor, basis)) = creation_anchor(app, index, p, rect, view, proj) {
                                    if let Some(hit) = snap_at(app, index, &projection, p, None, false) {
                                        anchor = hit.point;
                                        app.consume_snap_override();
                                    }
                                    app.sun_create = crate::create_tool::SunSession::begin_ring(app, anchor, basis.2);
                                }
                            } else if let Some(crate::CreateKind::SunSystem { daylight }) = app.create_kind {
                                if let Some((mut anchor, basis)) = creation_anchor(app, index, p, rect, view, proj) {
                                    if let Some(hit) = snap_at(app, index, &projection, p, None, false) {
                                        anchor = hit.point;
                                        app.consume_snap_override();
                                    }
                                    app.sun_create = crate::create_tool::SunSession::begin(app, daylight, anchor, basis.2);
                                }
                            } else if let Some(crate::CreateKind::Light(kind)) = app.create_kind {
                                if let Some((mut anchor, basis)) = creation_anchor(app, index, p, rect, view, proj) {
                                    if let Some(hit) = snap_at(app, index, &projection, p, None, false) {
                                        anchor = hit.point;
                                        app.consume_snap_override();
                                    }
                                    if kind.targeted() {
                                        app.camera_create = crate::create_tool::CameraSession::begin_light(app, kind, anchor, basis.2);
                                    } else {
                                        crate::create_tool::CameraSession::place_light(app, kind, anchor, basis.2);
                                        app.creation_finished();
                                    }
                                }
                            } else if app.create_kind == Some(crate::CreateKind::Line) {
                                // Line tool: every click is a knot on the construction plane
                                // (none while "Close spline?" waits for its answer).
                                if let Some((mut anchor, basis)) = creation_anchor(app, index, p, rect, view, proj).filter(|_| app.state.dialog != Some(loom_commands::Dialog::CloseSpline)) {
                                    if let Some(hit) = snap_at(app, index, &projection, p, None, false) {
                                        anchor = hit.point;
                                        app.consume_snap_override();
                                    }
                                    match app.line.take() {
                                        None => app.line = crate::create_tool::LineSession::begin(app, anchor, basis.2),
                                        Some(mut line) => {
                                            if mods.shift {
                                                anchor = line.constrained(app, anchor, basis);
                                            }
                                            let first = line.first_knot_screen(app, &projection);
                                            if !line.on_press(app, anchor, p, first) {
                                                app.line = Some(line);
                                            }
                                        }
                                    }
                                }
                            } else if let Some(kind) = app.create_kind {
                                if let Some((mut anchor, basis)) = creation_anchor(app, index, p, rect, view, proj) {
                                    if let Some(hit) = snap_at(app, index, &projection, p, None, false) {
                                        anchor = hit.point;
                                        app.consume_snap_override();
                                    }
                                    let upp = units_per_pixel(app, index, rect);
                                    app.create = crate::create_tool::CreateSession::begin(app, kind, anchor, basis, p, upp);
                                }
                            } else if app.state.selection_region == loom_commands::SelectionRegion::Fence && app.state.pick_mode.is_none() {
                                // Fence: each click adds a corner; clicking near the first corner closes it.
                                let close = app.region_points.len() >= 3 && app.region_points[0].distance(p) < 8.0;
                                if close {
                                    let region = drag_region(app, p, p);
                                    let items = region_select(app, &region, rect, view_proj);
                                    apply_picks(app, items, mods);
                                    app.region_points.clear();
                                } else {
                                    app.region_points.push(p);
                                }
                            } else if !app.poly_dragging {
                                app.drag_select_start = Some(p);
                                app.region_points.clear();
                                app.region_points.push(p);
                            }
                        }
                    }
                    if pointer.button_released(egui::PointerButton::Primary) {
                        nav_event(app, index, rect, InputEvent::MouseUp {
                                button: MouseButton::Left,
                                pos,
                                mods,
                            });
                        if let Some(line) = app.line.as_mut() {
                            line.on_release();
                        }
                        if let Some(session) = app.camera_create.take() {
                            session.finish(app);
                            app.creation_finished();
                        }
                        if let Some(mut session) = app.helper_create.take() {
                            if session.height_from.is_some() || session.on_release(p, units_per_pixel(app, index, rect)) {
                                app.helper_create = Some(session);
                            } else {
                                session.finish(app);
                                app.creation_finished();
                            }
                        }
                        if let Some(session) = app.sun_create.take() {
                            session.finish(app);
                            app.creation_finished();
                        }
                        if let Some(session) = app.biped_create.take() {
                            let hit = plane_hit_at(p, rect, view, proj, session.feet, session.normal);
                            session.finish(app, hit, p);
                            app.creation_finished();
                        }
                        if app.alt_click.take().is_some() {
                            // Alt+click removes: normals at the Edit Normals Normal level, VertexPaint
                            // faces with Face Selection on, Skin vertices at Edit Envelopes, else the picked items.
                            let special = app.state.pick_mode.is_none()
                                && (crate::poly_modes::normals_pick(app, &projection, None, p, mods)
                                    || crate::poly_modes::vertex_paint_face_pick(app, &projection, None, p, mods)
                                    || crate::poly_modes::skin_pick(app, &projection, None, p, mods)
                                    || crate::morph_view::pick(app, &projection, None, p, mods));
                            if !special {
                                let picked = picks_at(app, p, rect, view, proj, view_proj);
                                apply_picks(app, picked, mods);
                            }
                        } else if app.transform_drag.is_none() {
                            if let Some(mut session) = app.create.take() {
                                if session.on_release(app, p) {
                                    app.creation_finished();
                                } else {
                                    app.create = Some(session);
                                }
                            } else if let Some(start) = app.drag_select_start.filter(|_| app.state.nav_mode == loom_input::NavMode::ZoomRegion) {
                                app.drag_select_start = None;
                                let region = egui::Rect::from_two_pos(start, p);
                                if region.width() > 4.0 && region.height() > 4.0 {
                                    let centre_hit = ground_hit(region.center(), rect, view, proj);
                                    let factor = (region.height() / rect.height()).max(region.width() / rect.width()).clamp(0.01, 1.0);
                                    let cam = &mut app.state.active_mut().camera;
                                    if let Some(c) = centre_hit {
                                        cam.target = c;
                                    }
                                    cam.distance = (cam.distance * factor).max(0.05);
                                }
                            } else if let Some(start) = app.drag_select_start.take() {
                                let drag_px = (start - p).length();
                                if drag_px < 4.0 {
                                    if matches!(app.state.pick_mode, Some(loom_commands::PickMode::SpacingPointA | loom_commands::PickMode::SpacingPointB | loom_commands::PickMode::MeasureDistanceA | loom_commands::PickMode::MeasureDistanceB | loom_commands::PickMode::BipedFootstep)) {
                                        // Spacing Tool > Pick Points, Measure Distance: the snap point, else the construction plane.
                                        let point = snap_at(app, index, &projection, p, None, false).map(|h| h.point).or_else(|| creation_anchor(app, index, p, rect, view, proj).map(|(a, _)| a));
                                        if let Some(pt) = point {
                                            let _ = app.dispatch(Command::PickPoint { point: pt.to_array() });
                                        }
                                    } else if matches!(app.state.pick_mode, Some(loom_commands::PickMode::SeamPointA | loom_commands::PickMode::SeamPointB)) {
                                        // Point To Point Seam: the nearest vertex of the Unwrap object.
                                        if let Some(Pick::SubObject { mesh, id: SubObjectId::Vertex(v) }) = pick_vertex(app, p, rect, view_proj) {
                                            let node = app.world_meshes()[mesh].0;
                                            let _ = app.dispatch(Command::SeamPoint { node: node.0, vertex: v.0 });
                                        }
                                    } else if app.state.pick_mode.is_none() && app.state.uv_editor.edit_seams && app.state.unwrap_entry().is_some() {
                                        // Edit Seams: a click on an edge toggles it.
                                        if let Some(Pick::SubObject { mesh, id: SubObjectId::Edge(e) }) = pick_edge(app, p, rect, view_proj) {
                                            let node = app.world_meshes()[mesh].0;
                                            let _ = app.dispatch(Command::ToggleSeamEdge { node: node.0, edge: e.0 });
                                        }
                                    } else if app.camera_match_assign && app.utility == crate::command_panel::utilities::Utility::CameraMatch {
                                        // Camera Match > Assign Position: the selected CamPoint's pixel.
                                        let point = app.state.selection.iter().copied().find(|id| matches!(app.state.scene.node(*id).map(|n| &n.object), Some(loom_scene::ObjectKind::CamPoint { .. })));
                                        if let Some(id) = point {
                                            let image = camera_match_rect(app, &ctx, index, rect, view_proj);
                                            let (w, h) = (app.state.scene.render.width as f32, app.state.scene.render.height as f32);
                                            let xy = [(p.x - image.min.x) / image.width().max(1e-3) * w, (p.y - image.min.y) / image.height().max(1e-3) * h];
                                            let _ = app.dispatch(Command::CamPointScreen { id: id.0, screen: Some(xy) });
                                        }
                                    } else if app.state.pick_mode == Some(loom_commands::PickMode::WorkingPivotView) {
                                        if let Some(pt) = working_pivot_view_point(app, index, p, rect, view, proj) {
                                            let _ = app.dispatch(Command::PickPoint { point: pt.to_array() });
                                        }
                                    } else if app.state.pick_mode == Some(loom_commands::PickMode::WorkingPivotSurface) {
                                        // A surface under the pointer, else the construction plane (like AutoGrid).
                                        if let Some((id, point, normal)) = surface_hit_node(app, p, rect, view, proj) {
                                            let _ = app.dispatch(Command::PickSurface { id: id.0, point: point.to_array(), normal: normal.to_array() });
                                        } else if let Some((point, (_, _, n))) = creation_anchor(app, index, p, rect, view, proj) {
                                            let (x, y, z) = glam::Quat::from_rotation_arc(Vec3::Z, n).to_euler(glam::EulerRot::XYZ);
                                            let _ = app.dispatch(Command::SetWorkingPivot { position: Some(point.to_array()), rotation_deg: Some([x.to_degrees(), y.to_degrees(), z.to_degrees()]) });
                                            let _ = app.dispatch(Command::ExitPickMode);
                                        }
                                    } else if matches!(app.state.pick_mode, Some(loom_commands::PickMode::NormalAlignSource | loom_commands::PickMode::NormalAlignTarget | loom_commands::PickMode::AlignCamera | loom_commands::PickMode::UvwMapNormal | loom_commands::PickMode::UvwMapRegionA | loom_commands::PickMode::UvwMapRegionB)) {
                                        if let Some((id, point, normal)) = surface_hit_node(app, p, rect, view, proj) {
                                            let _ = app.dispatch(Command::PickSurface { id: id.0, point: point.to_array(), normal: normal.to_array() });
                                        }
                                    } else if crate::spline_modes::is_spline_pick(app.state.pick_mode) {
                                        crate::spline_modes::click(app, p, rect, view_proj);
                                    } else if crate::poly_modes::is_poly_pick(app.state.pick_mode) {
                                        crate::poly_modes::click(app, index, p, rect, view, proj);
                                    } else if crate::patch_modes::is_patch_pick(app.state.pick_mode) {
                                        crate::patch_modes::click(app, index, p, rect, view, proj);
                                    } else if app.state.pick_mode.is_none()
                                        && (crate::poly_modes::normals_pick(app, &projection, None, p, mods)
                                            || crate::poly_modes::vertex_paint_face_pick(app, &projection, None, p, mods)
                                            || crate::poly_modes::skin_pick(app, &projection, None, p, mods)
                                            || crate::poly_modes::ffd_pick(app, &projection, None, p, mods)
                                            || crate::morph_view::pick(app, &projection, None, p, mods))
                                    {
                                    } else if app.state.pick_mode.is_some() && !matches!(app.state.pick_mode, Some(loom_commands::PickMode::SplineFillet | loom_commands::PickMode::SplineChamfer)) {
                                        if let Some(Pick::Object(i)) = pick_object(app, p, rect, view, proj) {
                                            let id = app.world_meshes()[i].0;
                                            // Hide by Hit with Ctrl: the children go too.
                                            if mods.ctrl && app.state.pick_mode == Some(loom_commands::PickMode::HideByHit) {
                                                let _ = app.dispatch(Command::HideByHitTree { id: id.0 });
                                            } else {
                                                let _ = app.dispatch(Command::PickHit { id: id.0 });
                                            }
                                        }
                                    } else {
                                        let double = pointer.button_double_clicked(egui::PointerButton::Primary);
                                        if !(double && double_click(app, p, rect, view, proj, view_proj, mods)) {
                                            let mut picked = picks_at(app, p, rect, view, proj, view_proj);
                                            cycle_object_pick(app, p, rect, view, proj, &mut picked, double);
                                            apply_click_picks(app, picked, mods);
                                        }
                                    }
                                } else if app.state.pick_mode == Some(loom_commands::PickMode::Link) {
                                    // Select and Link: drag from the child to the parent.
                                    let child = pick_object(app, start, rect, view, proj).and_then(|k| if let Pick::Object(i) = k { Some(app.world_meshes()[i].0) } else { None });
                                    let parent = pick_object(app, p, rect, view, proj).and_then(|k| if let Pick::Object(i) = k { Some(app.world_meshes()[i].0) } else { None });
                                    if let (Some(child), Some(parent)) = (child, parent) {
                                        let child = app.state.selection_target(child);
                                        if child != parent {
                                            if !app.state.selection.contains(&child) {
                                                let _ = app.dispatch(Command::SelectNodes { ids: vec![child.0], op: SelectOp::Replace });
                                            }
                                            let _ = app.dispatch(Command::PickHit { id: parent.0 });
                                        }
                                    }
                                } else {
                                    let region = drag_region(app, start, p);
                                    if !crate::poly_modes::normals_pick(app, &projection, Some(&region), p, mods) && !crate::poly_modes::vertex_paint_face_pick(app, &projection, Some(&region), p, mods) && !crate::poly_modes::skin_pick(app, &projection, Some(&region), p, mods) && !crate::poly_modes::ffd_pick(app, &projection, Some(&region), p, mods) && !crate::morph_view::pick(app, &projection, Some(&region), p, mods) {
                                        // Auto Window/Crossing by Direction: left-to-right = Window, right-to-left = Crossing.
                                        let window = if app.state.prefs.auto_window_crossing { p.x >= start.x } else { app.state.window_selection };
                                        let items = region_select_mode(app, &region, rect, view_proj, window);
                                        apply_picks(app, items, mods);
                                    }
                                }
                                app.region_points.clear();
                            }
                        }
                    }
                    if pointer.delta() != egui::Vec2::ZERO
                        && app.drag_select_start.is_some()
                        && matches!(app.state.selection_region, loom_commands::SelectionRegion::Lasso | loom_commands::SelectionRegion::Paint)
                        && app.region_points.last().is_none_or(|l| l.distance(p) > 3.0)
                    {
                        app.region_points.push(p);
                    }
                    if pointer.delta() != egui::Vec2::ZERO && pointer.button_down(egui::PointerButton::Primary) {
                        if let Some(mut line) = app.line.take() {
                            let hit = plane_hit_at(p, rect, view, proj, line.origin, line.normal);
                            line.on_drag(app, hit, p);
                            app.line = Some(line);
                            ctx.request_repaint();
                        }
                    }
                    if pointer.delta() != egui::Vec2::ZERO {
                        if let Some(mut session) = app.biped_create.take() {
                            let hit = plane_hit_at(p, rect, view, proj, session.feet, session.normal);
                            session.on_drag(app, hit, p);
                            app.biped_create = Some(session);
                            ctx.request_repaint();
                        }
                        if let Some(session) = app.helper_create.clone().filter(|s| s.height_from.is_some()) {
                            session.on_height_move(app, p);
                            ctx.request_repaint();
                        } else if let Some(session) = app.helper_create.clone() {
                            let mut hit = plane_hit_at(p, rect, view, proj, session.anchor, session.basis.2);
                            if let Some(snap) = snap_at(app, index, &projection, p, Some(session.anchor), false) {
                                hit = Some(snap.point);
                            }
                            if let Some(at) = hit {
                                session.on_drag(app, at);
                            }
                            ctx.request_repaint();
                        }
                        if let Some(session) = app.sun_create.clone() {
                            let mut hit = plane_hit_at(p, rect, view, proj, session.anchor, session.normal);
                            if let Some(snap) = snap_at(app, index, &projection, p, Some(session.anchor), false) {
                                hit = Some(snap.point);
                            }
                            if let Some(at) = hit {
                                session.on_drag(app, at);
                            }
                            ctx.request_repaint();
                        }
                        if let Some(session) = app.camera_create.clone() {
                            let mut hit = plane_hit_at(p, rect, view, proj, session.origin, session.normal);
                            if let Some(snap) = snap_at(app, index, &projection, p, None, false) {
                                hit = Some(snap.point);
                            }
                            if let Some(at) = hit {
                                session.on_drag(app, at);
                            }
                            ctx.request_repaint();
                        }
                        if let Some(mut session) = app.create.take() {
                            let mut hit = plane_hit_at(p, rect, view, proj, session.anchor, session.normal());
                            if let Some(snap) = snap_at(app, index, &projection, p, Some(session.anchor), false) {
                                hit = Some(snap.point);
                            }
                            session.on_move(app, hit, p);
                            app.create = Some(session);
                            ctx.request_repaint();
                        }
                    }
                    // Right click cancels a creation in progress or a by-Hit mode;
                    // otherwise it opens the quad menu (on the click).
                    if pointer.button_pressed(egui::PointerButton::Secondary) && response.hovered() && !over_label && !over_cube {
                        if app.transform_drag.is_some() {
                            app.cancel_transform_drag();
                        } else if app.drag_select_start.is_some() && pointer.primary_down() {
                            // A right-click during a region drag cancels the selection.
                            app.drag_select_start = None;
                            app.region_points.clear();
                        } else if let Some(session) = app.create.take() {
                            session.cancel(app);
                        } else if let Some(session) = app.helper_create.take() {
                            session.cancel(app);
                        } else if app.create_kind.is_some() && app.bone_points.is_empty() && app.line.is_none() {
                            // A right-click with nothing being dragged out ends the create mode.
                            app.create_kind = None;
                        } else if let Some(line) = app.line.take() {
                            line.finish(app);
                            app.creation_finished();
                        } else if !app.bone_points.is_empty() {
                            let points: Vec<[f32; 3]> = app.bone_points.drain(..).map(|p| p.to_array()).collect();
                            if points.len() >= 2 && app.dispatch(Command::CreateBoneChain { points, name: None }).is_ok() {
                                app.creation_finished();
                            }
                        } else if loom_commands::skin::painting(&app.state) {
                            // Right-click ends Paint Weights.
                            let _ = app.dispatch(Command::SkinPaintWeightsToggle);
                        } else if app.state.pick_mode.is_some() {
                            let _ = app.dispatch(Command::ExitPickMode);
                        } else if app.state.nav_mode != loom_input::NavMode::None {
                            app.state.nav_mode = loom_input::NavMode::None;
                        } else if !app.region_points.is_empty() && app.drag_select_start.is_none() {
                            app.region_points.clear();
                        } else if app.state.prefs.right_click_selected_only && !node_at(app, p).is_some_and(|n| app.state.selection.contains(&n)) {
                            // Right Click Menu over Selected Only: elsewhere a right-click opens nothing.
                            app.quad_menu = None;
                        } else {
                            // A right-click elsewhere while one is open reopens it there.
                            let mut open = crate::quad_menu::Open::new(p, index);
                            open.kind = crate::quad_menu::QuadKind::for_modifiers(mods);
                            app.quad_menu = Some(open);
                        }
                    }
                    // Middle mouse button = pan; Alt+MMB orbits, which turns an
                    // axis view into an Orthographic (User) view.
                    if pointer.button_pressed(egui::PointerButton::Middle) && response.hovered() {
                        if mods.alt && !mods.ctrl && app.state.viewports[index].kind.is_fixed() {
                            let _ = app.dispatch(Command::ViewportView { index: index as u32, kind: loom_commands::ViewKind::Orthographic });
                        }
                        app.state.record_view_as(if mods.alt && mods.ctrl { "Zoom" } else if mods.alt { "Orbit" } else { "Pan" });
                        nav_event(app, index, rect, InputEvent::MouseDown {
                                button: MouseButton::Middle,
                                pos,
                                mods,
                            });
                    }
                    if pointer.button_released(egui::PointerButton::Middle) {
                        nav_event(app, index, rect, InputEvent::MouseUp {
                                button: MouseButton::Middle,
                                pos,
                                mods,
                            });
                    }
                    // MouseMove fires every frame the pointer moves; the controller's internal
                    // `dragging` state decides whether to act on it. `delta`, not the smoothed
                    // `is_moving`: that stays false below ~20 frames a second.
                    if pointer.delta() != egui::Vec2::ZERO {
                        let before = app.state.active().camera.distance;
                        nav_event(app, index, rect, InputEvent::MouseMove { pos, mods });
                        let after = app.state.active().camera.distance;
                        if app.camera_controller.is_dragging() && (after - before).abs() > 0.0 {
                            match app.state.nav_mode {
                                loom_input::NavMode::Fov => {
                                    // FOV tool: the drag changes the field of view, not the distance.
                                    let vp = app.state.active_mut();
                                    vp.camera.distance = before;
                                    let fov = vp.fov_radians.to_degrees();
                                    let deg = snapped_angle(app, fov, after / before).clamp(1.0, 175.0);
                                    app.state.active_mut().fov_radians = deg.to_radians();
                                }
                                loom_input::NavMode::ZoomAll => {
                                    let factor = after / before;
                                    let active = app.state.active_viewport;
                                    // Shift leaves the Perspective views out.
                                    for (i, vp) in app.state.viewports.iter_mut().enumerate() {
                                        if i != active && !(mods.shift && vp.kind == loom_commands::ViewKind::Perspective) {
                                            vp.camera.distance = (vp.camera.distance * factor).max(0.05);
                                        }
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                }
            }
            let scroll = ctx.input(|i| i.raw_scroll_delta.y);
            if scroll.abs() > 0.0 && response.hovered() && !disabled {
                // Preferences > Viewports > Mouse Control: Wheel Zoom Increment, Zoom About Mouse Point.
                let delta = scroll / 50.0 * app.state.prefs.wheel_zoom_increment;
                let vp = &app.state.viewports[index];
                let about = if vp.is_orthographic() { app.state.prefs.zoom_about_mouse_ortho } else { app.state.prefs.zoom_about_mouse_persp };
                let not_camera = !matches!(vp.kind, loom_commands::ViewKind::Camera(_));
                let (target, to_eye, d0) = (vp.camera.target, vp.camera.basis().2, vp.camera.distance);
                let anchor = ctx.input(|i| i.pointer.hover_pos()).filter(|_| about && not_camera).and_then(|p| plane_hit_at(p, rect, view, proj, target, to_eye));
                nav_event(app, index, rect, InputEvent::Scroll {
                        delta_y: delta,
                        pos: Vec2::ZERO,
                        mods,
                    });
                if let Some(p) = anchor {
                    // The point under the pointer stays there: the target moves toward it as much as the view zoomed.
                    let cam = &mut app.state.viewports[index].camera;
                    let f = cam.distance / d0.max(1e-6);
                    cam.target = p + (cam.target - p) * f;
                }
            }

            // --- Build callback and enqueue ---
            let camera_pos = app.state.viewports[index].camera.eye_position();
            let selected: Vec<usize> = app
                .world_meshes()
                .iter()
                .enumerate()
                .filter(|(_, (id, _))| app.state.selection.contains(id))
                .map(|(i, _)| i)
                .collect();

            // Adaptive Degradation: a simpler level while views are navigated too slowly.
            let level = shown_shading(app, index);
            let (wire, grid_plane, edged_faces, show_grid, view_shading) = {
                let vp = &app.state.viewports[index];
                let grid_plane = match vp.kind {
                    loom_commands::ViewKind::Front | loom_commands::ViewKind::Back => loom_render::GridPlane::XZ,
                    loom_commands::ViewKind::Left | loom_commands::ViewKind::Right => loom_render::GridPlane::YZ,
                    _ => loom_render::GridPlane::XY,
                };
                use loom_commands::Shading as S;
                let lighting = match level {
                    S::Flat => 1,
                    _ => 0,
                };
                // Hidden Line: faces in the viewport colour hide the lines behind them.
                let override_color = (level == S::HiddenLine).then_some([0.0806, 0.0806, 0.0806]);
                let mut flags = 0;
                if matches!(level, S::Smooth | S::Facets) {
                    flags |= loom_render::view_flags::NO_HIGHLIGHTS;
                }
                if matches!(level, S::Facets | S::FacetsHighlights) {
                    flags |= loom_render::view_flags::FACETED;
                }
                flags |= match vp.transparency {
                    loom_commands::Transparency::None => loom_render::view_flags::OPAQUE,
                    loom_commands::Transparency::Simple => loom_render::view_flags::SCREEN_DOOR,
                    loom_commands::Transparency::Best => 0,
                };
                if vp.disable_textures {
                    flags |= loom_render::view_flags::NO_TEXTURES;
                }
                if vp.force_two_sided {
                    flags |= loom_render::view_flags::TWO_SIDED;
                }
                if level == S::LitWireframes {
                    flags |= loom_render::view_flags::LIT_WIRE;
                }
                let ppp = ctx.pixels_per_point();
                let mut view_shading = loom_render::ViewShading { lighting, override_color, flags, viewport_px: [rect.min.x * ppp, rect.min.y * ppp, rect.width() * ppp, rect.height() * ppp], display_gamma: app.state.scene.render.gamma.display_power().unwrap_or(0.0), ..Default::default() };
                if lighting == 0 && override_color.is_none() {
                    // Degrade to Default Lighting: no scene lights while degraded.
                    let mut lit = vp.clone();
                    if app.degrading && app.state.degradation.degrade_to_default_lighting {
                        lit.scene_lights = false;
                    }
                    view_shading = crate::light_overlay::view_lighting(app, &lit, view, view_shading);
                    if vp.shadows && !(app.degrading && app.state.degradation.degrade_to_default_lighting) {
                        view_shading.shadow = shadow_set(app, vp, &view_shading);
                    }
                }
                if vp.ambient_occlusion && override_color.is_none() && !app.degrading {
                    view_shading.ao = Some((vp.ao_radius, vp.ao_intensity, ao_view_proj(app, index, aspect)));
                }
                let edges = (vp.edged_faces && level != S::BoundingBox) || level == S::HiddenLine;
                (!level.shaded(), grid_plane, edges, vp.show_grid, view_shading)
            };
            // Viewport background image: fitted by its Aspect Ratio and, with
            // Lock Zoom/Pan, zoomed and panned with the scene since the lock.
            if env_background {
                // Use Environment Background: the Environment's colour, or
                // its map (Use Map on) stretched over the view.
                let env = &app.state.scene.environment;
                let c = env.background.get().to_array().map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
                painter.rect_filled(rect, 0.0, egui::Color32::from_rgb(c[0], c[1], c[2]));
                if let Some(path) = env.map().map(str::to_owned) {
                    if let Some(tex) = app.env_background_texture(&ctx, &path) {
                        painter.image(tex.id(), rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
                    }
                }
            } else if let Some(path) = app.state.viewports[index].background.clone().filter(|_| app.state.viewports[index].background_display) {
                let version = app.state.viewports[index].background_version;
                if let Some(tex) = app.background_texture(&ctx, &path, version) {
                    let target = background_rect(&app.state.viewports[index], rect, tex.size(), (app.state.scene.render.width, app.state.scene.render.height), view_proj);
                    painter.image(tex.id(), target, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
                }
            }
            // Realistic: Bevy's image is the 3D view (no grid); without a GPU
            // (the headless app) the viewport falls back to the shaded view.
            let realistic = app.state.viewports[index].shading == loom_commands::Shading::Realistic && app.realistic_available();
            if realistic {
                let ppp = ctx.pixels_per_point();
                let size = [(rect.width() * ppp).round().max(1.0) as u32, (rect.height() * ppp).round().max(1.0) as u32];
                match app.realistic_texture(index, size, view, proj) {
                    Some(tex) => {
                        painter.image(tex, rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
                    }
                    None => ctx.request_repaint(),
                }
            }
            let keep_selected = app.degrading && app.state.degradation.never_degrade_selected && app.state.viewports[index].shading.shaded();
            let shade_only = shade_only(app, index, &selected);
            // Shaded views without Edged Faces outline the selection only
            // with Display Selected with Edged Faces (the brackets show it otherwise).
            let bbox = level == loom_commands::Shading::BoundingBox;
            let selected = if (wire && !bbox) || edged_faces || app.state.display.display_selected_edged || app.state.selection_mode != SelectionMode::Object { selected } else { Vec::new() };
            // Helper line art: depth-tested on the GPU, drawn over everything
            // with Draw On Top (and in Realistic views, which have no line pass).
            let (helper_depth_lines, helper_top_lines) = crate::helper_overlay::lines(app, view_proj, rect, realistic);
            let cb = (!realistic).then(|| egui_wgpu::Callback::new_paint_callback(
                rect,
                ViewportCallback {
                    slot: index,
                    view_proj,
                    camera_pos,
                    upload: app.pending_upload.clone(),
                    shading: view_shading,
                    selected,
                    show_edges: (edged_faces || wire || app.state.selection_mode.is_edge_level()) && level != loom_commands::Shading::BoundingBox,
                    shaded: !wire,
                    shade_only,
                    // An active grid object replaces the home grid.
                    grid: (show_grid && app.state.active_grid().is_none()).then(|| {
                        let v = home_grid_view(app, index, rect, grid_plane);
                        loom_render::GridParams {
                            plane: grid_plane,
                            spacing: v.spacing,
                            major_every: app.state.home_grid.major_every,
                            cells: v.cells,
                            center: v.center,
                            colors: [app.color_f32("Home Grid"), app.color_f32("Home Grid Major Lines"), app.color_f32("Home Grid World Axes")],
                        }
                    }),
                    helper_lines: helper_depth_lines.clone(),
                    casters: if view_shading.shadow.is_some() || view_shading.ao.is_some() { shadow_casters(app) } else { Vec::new() },
                },
            ));
            if let Some(cb) = cb {
                painter.add(cb);
            }

            let hover_pos = ctx.input(|i| i.pointer.hover_pos());
            draw_shapes(&painter, app, view_proj, rect);
            crate::camera_overlay::draw(&painter, app, index, view_proj, rect);
            crate::helper_overlay::draw(&painter, app, view_proj, rect, &helper_top_lines);
            crate::light_overlay::draw(&painter, app, index, view_proj, rect, realistic);
            if app.utility == crate::command_panel::utilities::Utility::CameraMatch {
                camera_match_crosses(&painter, app, &ctx, index, rect, view_proj);
            }
            crate::spline_modes::draw(&painter, app, &projection);
            draw_mode_overlays(&painter, app, view_proj, rect);
            draw_soft_selection(&painter, app, view_proj, rect);
            // Active Viewport Only: an inactive view holds the frame playback started on.
            if app.state.playing && !is_active {
                if let Some(tex) = app.frozen_views.get(&index) {
                    painter.image(tex.id(), rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
                }
            }
            draw_patch_lattice(&painter, app, view_proj, rect);
            draw_subobject_overlay(&painter, app, view_proj, rect);
            // Preview Selection: the sub-object under the cursor glows yellow.
            if is_active && app.state.preview_selection != loom_commands::PreviewSelect::Off && app.state.selection_mode != SelectionMode::Object && app.transform_drag.is_none() {
                if let Some(hp) = hover_pos.filter(|hp| rect.contains(*hp)) {
                    if let Some(Pick::SubObject { mesh, id }) = pick_at(app, hp, rect, view, proj, view_proj) {
                        if let Some((_, m)) = app.world_meshes().get(mesh) {
                            draw_sub_object(&painter, m, id, view_proj, rect, egui::Color32::YELLOW);
                        }
                    }
                }
            }
            // Show Cage: the base mesh edges over the NURMS result.
            if app.state.selection_mode != SelectionMode::Object {
                let cage = egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(255, 160, 40));
                for id in app.state.selection.iter() {
                    let show = app.state.scene.node(*id).and_then(|n| n.edit_poly().map(|p| p.subdiv.use_nurms.get() && p.subdiv.show_cage)).unwrap_or(false);
                    if !show {
                        continue;
                    }
                    if let Some((_, m)) = app.world_meshes().iter().find(|(n, _)| n == id) {
                        for (i, _) in m.half_edges().iter().enumerate() {
                            let e = HalfEdgeId(i as u32);
                            if m.canonical_edge_id(e) == Some(e) {
                                draw_edge_overlay(&painter, m, e, view_proj, rect, cage);
                            }
                        }
                    }
                }
            }
            if level == loom_commands::Shading::BoundingBox {
                draw_bounding_boxes(&painter, app, view_proj, rect, keep_selected);
            }
            if app.state.prefs.display_world_axis {
                draw_world_axis(&painter, app, view, rect);
            }
            // Preferences > Viewport Tooltips: the name of the object under a resting pointer.
            if app.state.prefs.viewport_tooltips && response.hovered() && app.quad_menu.is_none() && app.create.is_none() && app.transform_drag.is_none() {
                let (rest, still) = ctx.input(|i| (!i.pointer.any_down() && i.pointer.time_since_last_movement() > 0.5, i.pointer.time_since_last_movement()));
                if !rest {
                    ctx.request_repaint_after(std::time::Duration::from_secs_f32((0.55 - still).max(0.05)));
                } else if let Some(name) = ctx.input(|i| i.pointer.hover_pos()).and_then(|p| node_at(app, p)).and_then(|n| app.state.scene.node(n)).map(|n| n.name.clone()) {
                    egui::show_tooltip_at_pointer(&ctx, ui.layer_id(), egui::Id::new(("viewport_tooltip", index)), |ui| ui.label(name));
                }
            }
            // Key Bracket Display: wireframe views bracket objects keyed at this frame.
            if matches!(level, loom_commands::Shading::Wireframe | loom_commands::Shading::LitWireframes) {
                draw_brackets(&painter, &key_bracket_boxes(app), view_proj, rect);
            }
            draw_open_groups(&painter, app, view_proj, rect);
            draw_shape_check(&painter, app, view_proj, rect);
            if app.state.selection_brackets && app.state.selection_mode == SelectionMode::Object {
                draw_selection_brackets(&painter, app, view_proj, rect);
                // Bones tool preview: the joints clicked so far.
                if !app.bone_points.is_empty() {
                    let stroke = egui::Stroke::new(1.5_f32, egui::Color32::from_rgb(230, 200, 90));
                    let pts: Vec<Option<egui::Pos2>> = app.bone_points.iter().map(|w| project_world_to_screen(*w, view_proj, rect)).collect();
                    for w in pts.windows(2) {
                        if let (Some(a), Some(b)) = (w[0], w[1]) {
                            painter.line_segment([a, b], stroke);
                        }
                    }
                    for p in pts.iter().flatten() {
                        painter.circle_filled(*p, 3.0, egui::Color32::from_rgb(230, 200, 90));
                    }
                }
            }
            if app.state.show_statistics && is_active {
                draw_statistics(&painter, app, rect, ctx.input(|i| i.stable_dt));
            }
            if app.state.viewports[index].safe_frames {
                draw_safe_frames(&painter, app, rect);
                // Safe Frames > Region: the render region's outline stays while it is not being edited.
                let r = &app.state.scene.render;
                if app.state.display.safe_frames.region && r.area.uses_region() && !app.state.rendered.edit_region && index == loom_commands::render::render_viewport(&app.state) {
                    let frame = crate::rendered_frame::output_frame(app, index, rect);
                    let a = r.area_rect();
                    let area = egui::Rect::from_min_max(frame.min + egui::vec2(a[0], a[1]) * frame.size(), frame.min + egui::vec2(a[2], a[3]) * frame.size());
                    painter.rect_stroke(area, 0.0, egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(255, 255, 255)), egui::StrokeKind::Middle);
                }
            }
            draw_trajectories(&painter, app, view_proj, rect);
            draw_ghosts(&painter, app, view_proj, rect);
            draw_xview(&painter, app, index, view_proj, rect, camera_pos);
            draw_links(&painter, app, view_proj, rect);
            let mut gizmo_hover = None;
            if is_active && app.has_selection() {
                let layout = gizmo::layout_for(app, index, rect.height());
                let hovered = hover_pos.and_then(|p| gizmo::hit(app, &layout, &projection, p));
                gizmo::draw(&painter, app, &layout, &projection, hovered, app.transform_drag.as_ref());
                gizmo_hover = hovered;
            }
            // What the pointer is over, for this frame's cursor (crate::cursor).
            if response.hovered() && !over_label && !over_cube {
                let idle = app.transform_drag.is_none() && !app.camera_controller.is_dragging() && app.state.nav_mode == loom_input::NavMode::None && app.state.pick_mode.is_none() && app.drag_select_start.is_none();
                let (mut object, mut sub_object) = (false, false);
                if let Some(p) = hover_pos.filter(|p| idle && gizmo_hover.is_none() && rect.contains(*p)) {
                    if app.state.selection_mode == SelectionMode::Object {
                        object = pick_object(app, p, rect, view, proj).is_some();
                    } else {
                        sub_object = matches!(pick_at(app, p, rect, view, proj, view_proj), Some(Pick::SubObject { .. }));
                    }
                }
                app.viewport_hover = Some(crate::cursor::ViewportHover { gizmo: gizmo_hover, object, sub_object });
            }
            if is_active {
                crate::poly_modes::draw(&painter, app, &projection, hover_pos.filter(|h| rect.contains(*h)));
            }
            if is_active {
                for (id, m) in sliders(app) {
                    draw_slider(&painter, app, id, &m, rect, hover_pos);
                }
            }
            if app.state.manipulate && is_active {
                let ms = manipulators(app);
                // Only the one a press would take lights up under the pointer.
                let under = hover_pos.and_then(|h| ms.iter().enumerate().filter_map(|(i, m)| m.hit_distance(&projection, h).map(|d| (d, i))).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, i)| i));
                for (i, m) in ms.into_iter().enumerate() {
                    let hover = hover_pos.filter(|_| under == Some(i));
                    draw_manipulator(&painter, &projection, &m, hover, app.manip_drag.as_ref().is_some_and(|d| d.id == m.id && d.name == m.name && d.target == m.target));
                }
            }
            if app.state.prefs.show_cross_hair && is_active {
                if let Some(hp) = hover_pos.filter(|hp| rect.contains(*hp)) {
                    let c = egui::Color32::from_gray(200);
                    painter.line_segment([egui::pos2(rect.left(), hp.y), egui::pos2(rect.right(), hp.y)], egui::Stroke::new(1.0_f32, c));
                    painter.line_segment([egui::pos2(hp.x, rect.top()), egui::pos2(hp.x, rect.bottom())], egui::Stroke::new(1.0_f32, c));
                }
            }
            // AutoGrid: an axis tripod follows the cursor over surfaces.
            if is_active {
                if let Some((at, (x, y, z))) = hover_pos.and_then(|hp| autogrid_tripod(app, index, hp)) {
                    let len = units_per_pixel(app, index, rect) * 40.0;
                    if let Some(o) = projection.screen(at) {
                        for (axis, label, color) in [(x, "X", egui::Color32::from_rgb(230, 60, 60)), (y, "Y", egui::Color32::from_rgb(60, 200, 60)), (z, "Z", egui::Color32::from_rgb(80, 120, 255))] {
                            if let Some(e) = projection.screen(at + axis * len) {
                                painter.line_segment([o, e], egui::Stroke::new(1.5_f32, color));
                                painter.text(e, egui::Align2::LEFT_BOTTOM, label, egui::FontId::proportional(11.0), color);
                            }
                        }
                    }
                }
            }
            // Snap marker: while creating, or with Move active (dragging or hovering).
            if is_active && app.state.snaps_on && rect.contains(hover_pos.unwrap_or(egui::pos2(-1.0, -1.0))) {
                let hp = hover_pos.unwrap();
                let dragging = app.transform_drag.is_some() && app.state.active_tool == Tool::Move;
                let creating = app.create.is_some() || app.create_kind.is_some();
                if dragging || creating || app.state.active_tool == Tool::Move {
                    let start = app.transform_drag.as_ref().and_then(|d| d.snap_start).or_else(|| app.create.as_ref().map(|c| c.anchor));
                    if let Some(hit) = snap_preview(app, index, &projection, hp, start, dragging) {
                        let from = if dragging || app.create.is_some() { start.and_then(|w| projection.screen(w)) } else { None };
                        draw_snap_marker(&painter, app, &hit, from);
                    }
                }
            }
            if cube_shown {
                let cam = cube_frame(&app.state.viewports[index].camera, cube_settings.north);
                let perspective = !app.state.viewports[index].is_orthographic();
                let hovered = (over_cube || (is_active && app.cube_press.is_some())).then(|| hover_pos.and_then(|p| crate::viewport_gizmo::hit_test(p, gizmo_rect, &cam, perspective)));
                crate::viewport_gizmo::draw(&painter, gizmo_rect, &cam, perspective, hovered, &cube_settings);
            }
            // The Orbit trackball: a yellow circle with handles at its quadrant points.
            let orbit_mode = matches!(app.state.nav_mode, loom_input::NavMode::Orbit | loom_input::NavMode::OrbitSelected | loom_input::NavMode::OrbitSubObject);
            if is_active && orbit_mode && !matches!(app.state.viewports[index].kind, loom_commands::ViewKind::Camera(_)) {
                let (c, r) = (rect.center(), trackball_radius(rect));
                let yellow = egui::Color32::from_rgb(230, 210, 40);
                painter.circle_stroke(c, r, egui::Stroke::new(1.5_f32, yellow));
                for d in [egui::vec2(-r, 0.0), egui::vec2(r, 0.0), egui::vec2(0.0, -r), egui::vec2(0.0, r)] {
                    painter.rect_stroke(egui::Rect::from_center_size(c + d, egui::vec2(7.0, 7.0)), 0.0, egui::Stroke::new(1.5_f32, yellow), egui::StrokeKind::Middle);
                }
            }
            if app.state.viewports[index].clipping {
                clip_slider(ui, &painter, app, index, rect);
            }

            // --- Marquee overlay (drawn after the 3D scene) ---
            if let Some(start) = app.drag_select_start.filter(|_| is_active) {
                if let Some(end) = pointer.interact_pos() {
                    if app.state.pick_mode == Some(loom_commands::PickMode::Link) {
                        // Select and Link's rubber-band line from the child to the pointer.
                        painter.add(egui::Shape::dashed_line(&[start, end], egui::Stroke::new(1.0_f32, egui::Color32::WHITE), 4.0, 3.0));
                    } else {
                        draw_region(&painter, &drag_region(app, start, end));
                    }
                }
                ctx.request_repaint(); // keep redrawing while dragging
            } else if is_active && app.state.selection_region == loom_commands::SelectionRegion::Fence && !app.region_points.is_empty() {
                let mut pts = app.region_points.clone();
                if let Some(h) = pointer.hover_pos() {
                    pts.push(h);
                }
                painter.add(egui::Shape::line(pts, egui::Stroke::new(1.0_f32, egui::Color32::from_white_alpha(180))));
            }
            // The ViewCube's right-click menu.
            if let Some((at, _)) = app.cube_menu.filter(|(_, i)| *i == index) {
                let entries = crate::label_menus::viewcube_entries(app, index);
                let area = egui::Area::new(egui::Id::new("viewcube_menu")).fixed_pos(at).order(egui::Order::Foreground).show(&ctx, |ui| {
                    egui::Frame::menu(ui.style()).show(ui, |ui| {
                        ui.set_min_width(190.0);
                        crate::label_menus::render(ui, app, index, &entries);
                    });
                });
                // Picking an item or clicking elsewhere closes it.
                let outside = pointer.interact_pos().is_some_and(|p| !area.response.rect.contains(p));
                // (Not on the press that opened it: the area has no size yet.)
                if !cube_menu_opened && (pointer.button_released(egui::PointerButton::Primary) || (outside && pointer.any_pressed())) {
                    app.cube_menu = None;
                }
            }
            let _ = ui;
    }
}

/// The view change a navigation mode makes, as Undo View names it.
fn nav_change_name(mode: loom_input::NavMode) -> &'static str {
    use loom_input::NavMode as N;
    match mode {
        N::Zoom | N::ZoomAll => "Zoom",
        N::ZoomRegion => "Zoom Region",
        N::Pan => "Pan",
        N::Orbit | N::OrbitSelected | N::OrbitSubObject => "Orbit",
        N::Fov => "Field-of-View",
        _ => "Change",
    }
}

/// One navigation event for viewport `index`. Views move their own orbit;
/// through a camera the camera viewport controls move the camera node
/// instead (Truck for a pan, Orbit / Pan Camera, Dolly, Perspective, Roll,
/// FOV), each drag one scene undo step. A press in an Orbit mode uses the
/// trackball (`rect`) and Angle Snap.
fn nav_event(app: &mut LoomApp, index: usize, rect: egui::Rect, ev: InputEvent) -> bool {
    use loom_input::NavMode as N;
    if let InputEvent::MouseDown { .. } = ev {
        let orbit_mode = matches!(app.state.nav_mode, N::Orbit | N::OrbitSelected | N::OrbitSubObject);
        let c = rect.center();
        app.camera_controller.set_trackball(orbit_mode.then(|| (Vec2::new(c.x, c.y), trackball_radius(rect))));
        let snap = app.state.angle_snap_on.then(|| app.state.prefs.gizmos.orbit_snap_angle.to_radians());
        app.camera_controller.set_orbit_snap(snap);
        // Angle Snap: Roll turns in Options > Angle steps; FOV, Hotspot and Falloff snap to them.
        app.camera_controller.set_roll_snap(app.state.angle_snap_on.then(|| app.state.snaps.angle_deg.to_radians()));
        app.nav_angle = None;
        app.camera_controller.set_walk_lock_vertical(app.state.walk.lock_vertical);
        let w = app.state.walk;
        app.camera_controller.set_walk_rotation(w.lock_horizontal, w.invert_vertical, w.rotation);
    }
    let camera = match app.state.viewports[index].kind {
        loom_commands::ViewKind::Camera(id) => Some(id),
        _ => None,
    };
    let Some(before) = camera.and_then(|id| loom_commands::camera::orbit_of(&app.state.scene, id)) else {
        return app.camera_controller.handle(ev, &mut app.state.viewports[index].camera);
    };
    if app.state.active_viewport != index {
        let _ = app.dispatch(Command::ActiveViewport { index: index as u32 });
    }
    let was = app.camera_controller.is_dragging();
    let mut after = before.clone();
    let changed = app.camera_controller.handle(ev, &mut after);
    let now = app.camera_controller.is_dragging();
    if now && !was && !app.camera_nav_open {
        app.state.undo.begin("Camera Navigation");
        app.camera_nav_open = true;
    }
    if changed {
        let mode = app.state.nav_mode;
        let (right, up, _) = before.basis();
        let shift = after.target - before.target;
        let factor = after.distance / before.distance.max(1e-6);
        let deg = |a: f32, b: f32| loom_input::camera_control::wrap_angle(b - a).to_degrees();
        let op: Option<(&str, f32, Option<f32>)> = if (factor - 1.0).abs() > 1e-6 {
            Some(match mode {
                N::Fov => {
                    let fov = match app.state.scene.node(camera.unwrap()).map(|n| &n.object) {
                        Some(loom_scene::ObjectKind::Camera { fov, .. }) => fov.get(),
                        _ => 45.0,
                    };
                    ("fov", snapped_angle(app, fov, factor).clamp(1.0, 175.0), None)
                }
                N::LightHotspot | N::LightFalloff => {
                    let (hot, fall) = match app.state.scene.node(camera.unwrap()).map(|n| &n.object) {
                        Some(loom_scene::ObjectKind::Light(l)) => (l.hotspot.get(), l.falloff.get()),
                        _ => (43.0, 45.0),
                    };
                    if mode == N::LightHotspot { ("hotspot", snapped_angle(app, hot, factor), None) } else { ("falloff", snapped_angle(app, fall, factor), None) }
                }
                N::DollyTarget => ("dolly_target", 1.0 / factor, None),
                N::DollyBoth => ("dolly_both", factor, None),
                N::Perspective => ("perspective", factor, None),
                _ => ("dolly", factor, None),
            })
        } else if (after.roll - before.roll).abs() > 1e-6 {
            Some(("roll", -deg(before.roll, after.roll), None))
        } else if (after.yaw - before.yaw).abs() > 1e-6 || (after.pitch - before.pitch).abs() > 1e-6 {
            let (dyaw, dpitch) = (deg(before.yaw, after.yaw), deg(before.pitch, after.pitch));
            // A walkthrough drag turns the view about the eye: the camera turns in place.
            let about_eye = mode == N::WalkThrough && (after.eye_position() - before.eye_position()).length() <= 1e-4 * before.distance.max(1.0);
            Some(if mode == N::PanCamera {
                ("pan", -dyaw, Some(dpitch))
            } else if about_eye {
                ("pan", dyaw, Some(-dpitch))
            } else {
                ("orbit", dyaw, Some(dpitch))
            })
        } else if shift.length_squared() > 0.0 {
            Some(("truck", shift.dot(right), Some(shift.dot(up))))
        } else {
            None
        };
        if let Some((op, x, y)) = op {
            let _ = app.dispatch(Command::NavigateCamera { op: op.into(), x, y });
        }
    }
    if !now && app.camera_nav_open {
        app.state.undo.end();
        app.camera_nav_open = false;
    }
    changed
}

/// A FOV / Hotspot / Falloff drag's new angle: `current` scaled by this
/// event's zoom `factor`; with Angle Snap on, the total since the press
/// snapped to the Options tab angle.
fn snapped_angle(app: &mut LoomApp, current: f32, factor: f32) -> f32 {
    if !app.state.angle_snap_on {
        return current * factor;
    }
    let (start, acc) = app.nav_angle.get_or_insert((current, 1.0));
    *acc *= factor;
    let raw = *start * *acc;
    // Never snapped down to nothing: one step is the least.
    app.state.snap_angle_deg(raw).max(app.state.snaps.angle_deg)
}

/// Where viewport `vp`'s background image (`image` pixels) is drawn in
/// `rect`: Match Viewport fills it, Match Bitmap / Match Rendering Output fit
/// that aspect in it, centred. Locked, the image keeps the place it had in
/// the view it was locked in: centred on the anchor's target and scaled by
/// the zoom since.
pub(crate) fn background_rect(vp: &loom_commands::Viewport, rect: egui::Rect, image: [usize; 2], render: (u32, u32), view_proj: Mat4) -> egui::Rect {
    use loom_commands::viewport::BackgroundAspect as A;
    let aspect = match vp.background_aspect {
        A::Viewport => None,
        A::Bitmap => Some(image[0] as f32 / image[1].max(1) as f32),
        A::Rendering => Some(render.0 as f32 / render.1.max(1) as f32),
    };
    let size = match aspect {
        None => rect.size(),
        Some(a) if rect.width() / rect.height().max(1.0) > a => egui::vec2(rect.height() * a, rect.height()),
        Some(a) => egui::vec2(rect.width(), rect.width() / a.max(1e-6)),
    };
    match vp.background_anchor.filter(|_| vp.background_locked) {
        Some((target, distance)) => {
            let centre = project_world_to_screen(target, view_proj, rect).unwrap_or(rect.center());
            egui::Rect::from_center_size(centre, size * (distance / vp.camera.distance.max(1e-6)))
        }
        None => egui::Rect::from_center_size(rect.center(), size),
    }
}

/// Where Camera Match screen coordinates lie in viewport `index`: over its
/// background image when one shows, else as the render output fits the view.
fn camera_match_rect(app: &mut LoomApp, ctx: &egui::Context, index: usize, rect: egui::Rect, view_proj: Mat4) -> egui::Rect {
    let render = (app.state.scene.render.width, app.state.scene.render.height);
    let vp = &app.state.viewports[index];
    let shown = vp.background.clone().filter(|_| vp.background_display).map(|path| (path, vp.background_version));
    let image = shown.and_then(|(path, version)| app.background_texture(ctx, &path, version)).map_or([render.0 as usize, render.1 as usize], |t| t.size());
    background_rect(&app.state.viewports[index], rect, image, render, view_proj)
}

/// Camera Match: each CamPoint's screen coordinates as a small red cross.
fn camera_match_crosses(painter: &egui::Painter, app: &mut LoomApp, ctx: &egui::Context, index: usize, rect: egui::Rect, view_proj: Mat4) {
    let image = camera_match_rect(app, ctx, index, rect, view_proj);
    let (w, h) = (app.state.scene.render.width.max(1) as f32, app.state.scene.render.height.max(1) as f32);
    let stroke = egui::Stroke::new(1.5_f32, egui::Color32::RED);
    for n in app.state.scene.nodes() {
        let loom_scene::ObjectKind::CamPoint { screen: Some(s), .. } = &n.object else { continue };
        let c = image.min + egui::vec2(s[0] / w * image.width(), s[1] / h * image.height());
        painter.line_segment([c - egui::vec2(4.0, 0.0), c + egui::vec2(4.0, 0.0)], stroke);
        painter.line_segment([c - egui::vec2(0.0, 4.0), c + egui::vec2(0.0, 4.0)], stroke);
    }
}

/// AutoGrid: the axis tripod that follows the cursor over a surface while a
/// create tool is waiting for its first click: (point, (x, y, z axes)), or
/// None off every surface.
pub(crate) fn autogrid_tripod(app: &LoomApp, index: usize, p: egui::Pos2) -> Option<(Vec3, (Vec3, Vec3, Vec3))> {
    if !app.autogrid || app.create_kind.is_none() || app.create.is_some() {
        return None;
    }
    let rect = *app.viewport_rects.get(index)?;
    if !rect.contains(p) {
        return None;
    }
    let camera = app.camera_for(index);
    let (view, proj) = (camera.view_matrix(), camera.projection_matrix(rect.width() / rect.height().max(1.0)));
    surface_hit(app, p, rect, view, proj)?;
    creation_anchor(app, index, p, rect, view, proj)
}

/// The world point under screen point `p` on the active view's focus plane
/// (through its centre, facing the eye); None off the active viewport.
pub(crate) fn view_point_under(app: &LoomApp, p: egui::Pos2) -> Option<Vec3> {
    let i = app.state.active_viewport;
    let rect = *app.viewport_rects.get(i)?;
    if !rect.contains(p) || matches!(app.state.viewports[i].kind, loom_commands::ViewKind::Camera(_)) {
        return None;
    }
    let camera = app.camera_for(i);
    let (view, proj) = (camera.view_matrix(), camera.projection_matrix(rect.width() / rect.height().max(1.0)));
    let local = Vec2::new(p.x - rect.left(), p.y - rect.top());
    let (origin, dir) = loom_render::pick::screen_to_world_ray(local, Vec2::new(rect.width(), rect.height()), view, proj);
    let cam = &app.state.viewports[i].camera;
    let normal = cam.basis().2;
    let denom = dir.dot(normal);
    if denom.abs() < 1e-6 {
        return None;
    }
    let t = (cam.target - origin).dot(normal) / denom;
    Some(origin + dir * t)
}

/// The Orbit trackball's radius in a viewport.
fn trackball_radius(rect: egui::Rect) -> f32 {
    rect.width().min(rect.height()) * 0.375
}

/// The view as the cube sees it: turned back by the Angle of North (degrees).
fn cube_frame(cam: &loom_input::OrbitCamera, north: f32) -> loom_input::OrbitCamera {
    let mut c = cam.clone();
    c.yaw = loom_input::camera_control::wrap_angle(c.yaw - north.to_radians());
    c
}

/// Animates the active view from its angles before `change` to those after
/// (ViewCube transitions; at once with Animated Transitions off). Fit-to-View
/// on View Change zooms to the scene's extents after it.
fn animate_view(app: &mut LoomApp, change: impl FnOnce(&mut LoomApp)) {
    let settings = app.state.viewcube;
    if !settings.animated {
        change(app);
        if settings.fit_to_view {
            let _ = app.dispatch(Command::ZoomExtents);
        }
        return;
    }
    if settings.fit_to_view {
        let _ = app.dispatch(Command::ZoomExtents);
    }
    let before = app.state.active().camera.clone();
    change(app);
    let after = app.state.active().camera.clone();
    let cam = &mut app.state.active_mut().camera;
    (cam.yaw, cam.pitch, cam.roll) = (before.yaw, before.pitch, before.roll);
    app.start_view_animation(after.yaw, after.pitch, after.roll);
}

/// A click on the ViewCube: a face sets that axis view (the face already
/// shown keeps it), an edge or corner an angled view in the current
/// projection, Home the Home view; in a face view the roll arrows turn it
/// 90 degrees and the triangles go to the adjacent face.
fn cube_click(app: &mut LoomApp, index: usize, hit: crate::viewport_gizmo::Hit) {
    use crate::viewport_gizmo::{self as cube, Hit};
    if app.state.active_viewport != index {
        let _ = app.dispatch(Command::ActiveViewport { index: index as u32 });
    }
    let north = app.state.viewcube.north.to_radians();
    let cam = cube_frame(&app.state.viewports[index].camera, app.state.viewcube.north);
    let idx = index as u32;
    let orbit = |yaw: Option<f32>, pitch: Option<f32>, roll: f32| Command::Orbit { yaw: yaw.map(|y| (y + north).to_degrees()), pitch: pitch.map(f32::to_degrees), distance: None, target: None, roll: Some(roll.to_degrees()) };
    if north.abs() > 1e-4 {
        // The cube is turned: a face is no longer a world axis view, so every
        // pick is a user view in the cube's frame.
        let user = if app.state.viewports[index].is_orthographic() { loom_commands::ViewKind::Orthographic } else { loom_commands::ViewKind::Perspective };
        let target: Option<(f32, f32, f32)> = match hit {
            Hit::Home => None,
            Hit::Spot(dir) => {
                let (yaw, pitch) = match cube::face_of(dir) {
                    Some(face) => cube::view_kind(face).angles().expect("faces are axis views"),
                    None => cube::spot_angles(dir),
                };
                Some((yaw, pitch, 0.0))
            }
            Hit::RollLeft | Hit::RollRight => {
                let turn = if hit == Hit::RollLeft { -std::f32::consts::FRAC_PI_2 } else { std::f32::consts::FRAC_PI_2 };
                Some((cam.yaw, cam.pitch, cam.roll + turn))
            }
            Hit::Adjacent(side) => {
                let (eye, up) = cube::adjacent(&cam, side);
                cube::face_of(eye.round().as_ivec3()).map(|face| {
                    let (yaw, pitch) = cube::view_kind(face).angles().expect("faces are axis views");
                    (yaw, pitch, cube::roll_for(yaw, pitch, up))
                })
            }
        };
        match target {
            None => animate_view(app, |app| {
                let _ = app.dispatch(Command::HomeView);
            }),
            Some((yaw, pitch, roll)) => animate_view(app, |app| {
                if app.state.viewports[index].kind != user {
                    let _ = app.dispatch(Command::ViewportView { index: idx, kind: user });
                }
                let _ = app.dispatch(orbit(Some(yaw), Some(pitch), roll));
            }),
        }
        return;
    }
    match hit {
        Hit::Home => animate_view(app, |app| {
            let _ = app.dispatch(Command::HomeView);
        }),
        Hit::Spot(dir) => match cube::face_of(dir) {
            Some(face) => {
                let kind = cube::view_kind(face);
                if app.state.viewports[index].kind == kind && cam.roll.abs() < 1e-4 {
                    return;
                }
                animate_view(app, |app| {
                    let _ = app.dispatch(Command::ViewportView { index: idx, kind });
                });
            }
            None => {
                let (yaw, pitch) = cube::spot_angles(dir);
                let kind = if app.state.viewports[index].is_orthographic() { loom_commands::ViewKind::Orthographic } else { loom_commands::ViewKind::Perspective };
                animate_view(app, |app| {
                    if app.state.viewports[index].kind != kind {
                        let _ = app.dispatch(Command::ViewportView { index: idx, kind });
                    }
                    let _ = app.dispatch(orbit(Some(yaw), Some(pitch), 0.0));
                });
            }
        },
        Hit::RollLeft | Hit::RollRight => {
            // Left turns the view counterclockwise, right clockwise.
            let turn = if hit == Hit::RollLeft { -std::f32::consts::FRAC_PI_2 } else { std::f32::consts::FRAC_PI_2 };
            animate_view(app, |app| {
                let _ = app.dispatch(orbit(None, None, cam.roll + turn));
            });
        }
        Hit::Adjacent(side) => {
            let (eye, up) = cube::adjacent(&cam, side);
            if let Some(face) = cube::face_of(eye.round().as_ivec3()) {
                let kind = cube::view_kind(face);
                let (yaw, pitch) = kind.angles().expect("axis views have fixed angles");
                let roll = cube::roll_for(yaw, pitch, up);
                animate_view(app, |app| {
                    let _ = app.dispatch(Command::ViewportView { index: idx, kind });
                    let _ = app.dispatch(orbit(None, None, roll));
                });
            }
        }
    }
}

/// The three viewport label menus (General, POV, Shading).
/// Returns true when the pointer is over a label (its right-click is the label's menu, not the quad menu).
fn draw_labels(ui: &mut egui::Ui, app: &mut LoomApp, index: usize, rect: egui::Rect) -> bool {
    let mut over = false;
    // The labels sit over the 3D image (drawn later in the viewport's own
    // layer): their own background layer, painted after the panel.
    let painter = &ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Background, egui::Id::new("viewport_labels"))).with_clip_rect(rect);
    let (kind, shading, disabled) = {
        let vp = &app.state.viewports[index];
        (app.state.view_label(index), vp.shading.label(), vp.disabled)
    };
    let font = egui::FontId::proportional(13.0);
    let label_color = app.color("Viewport Label Text");
    let mut x = rect.min.x + 6.0;
    let y = rect.min.y + 4.0;
    let items: [(String, u8); 3] = [("[ + ]".to_owned(), 0), (format!("[ {kind} ]"), 1), (format!("[ {shading} ]"), 2)];
    for (text, which) in items {
        let galley = painter.layout_no_wrap(text, font.clone(), label_color);
        let size = galley.size();
        let r = egui::Rect::from_min_size(egui::pos2(x, y), size);
        let entries = match which {
            0 => crate::label_menus::general_entries(app, index),
            1 => crate::label_menus::pov_entries(app, index),
            _ => crate::label_menus::shading_entries(app, index),
        };
        // A real menu (submenus open to the side, picking an item or clicking
        // elsewhere closes it); its own text is invisible, the label above is drawn on top.
        let text = galley.text().to_owned();
        let button = egui::Button::new(egui::RichText::new(text).font(font.clone()).color(egui::Color32::TRANSPARENT)).frame(false);
        let resp = ui
            .put(r, |ui: &mut egui::Ui| {
                egui::menu::menu_custom_button(ui, button, |ui| {
                    ui.set_min_width(170.0);
                    crate::label_menus::render(ui, app, index, &entries);
                })
                .response
            })
            .context_menu(|ui| {
                ui.set_min_width(170.0);
                crate::label_menus::render(ui, app, index, &entries);
            });
        let hovered = resp.is_some_and(|r| r.response.hovered()) || ui.rect_contains_pointer(r);
        over |= hovered;
        let color = if hovered { egui::Color32::WHITE } else { label_color };
        painter.galley(r.min, galley, color);
        x += size.x + 10.0;
    }
    if disabled {
        painter.text(egui::pos2(x, y), egui::Align2::LEFT_TOP, "<Disabled>", font.clone(), label_color);
    }
    // Working Pivot modes show under the viewport name.
    let wp = match (app.state.edit_working_pivot, app.state.use_working_pivot) {
        (true, _) => Some("EDIT WP"),
        (false, true) => Some("USE WP"),
        _ => None,
    };
    if let Some(t) = wp {
        painter.text(egui::pos2(rect.min.x + 6.0, y + 18.0), egui::Align2::LEFT_TOP, t, font, label_color);
    }
    over
}

/// Place Pivot To View: the pointer on the screen-parallel plane through the
/// working pivot.
fn working_pivot_view_point(app: &LoomApp, index: usize, p: egui::Pos2, rect: egui::Rect, view: Mat4, proj: Mat4) -> Option<Vec3> {
    let local = Vec2::new(p.x - rect.left(), p.y - rect.top());
    let (origin, dir) = loom_render::pick::screen_to_world_ray(local, Vec2::new(rect.width(), rect.height()), view, proj);
    let n = loom_commands::transform::view_axes(&app.state, index).z_axis;
    let denom = dir.dot(n);
    if denom.abs() <= 1e-6 {
        return None;
    }
    let t = (app.state.working_pivot.origin - origin).dot(n) / denom;
    (t >= 0.0).then_some(origin + dir * t)
}

/// World units per screen pixel at the view's focus distance.
fn units_per_pixel(app: &LoomApp, index: usize, rect: egui::Rect) -> f32 {
    let vp = &app.state.viewports[index];
    if vp.is_orthographic() {
        return (vp.camera.distance * 0.8284 / rect.height().max(1.0)).max(1e-4);
    }
    // The Perspective FOV spans the view's width (with Safe Frames, the live area's).
    let proj = app.camera_for(index).projection_matrix(rect.width() / rect.height().max(1.0));
    (2.0 * vp.camera.distance / proj.x_axis.x.max(1e-6) / rect.width().max(1.0)).max(1e-4)
}
/// The view-projection of the AO depth pass: the view's own, with near and
/// far fitted to the shadow casters' bounds (depth precision follows far / near).
/// The home grid a viewport draws at its current zoom (see `HomeGrid::ortho_view`
/// and `HomeGrid::perspective_view`).
pub(crate) fn home_grid_view(app: &LoomApp, index: usize, rect: egui::Rect, plane: loom_render::GridPlane) -> loom_commands::snap::GridView {
    let g = &app.state.home_grid;
    let camera = app.camera_for(index);
    let proj = camera.projection_matrix((rect.width() / rect.height().max(1.0)).max(0.01));
    if camera.perspective {
        return g.perspective_view(camera.orbit.distance, 1.0 / proj.y_axis.y.max(1e-6));
    }
    // World units per pixel from the projection's height; the view centre
    // and its farthest corner found on the grid plane along the line of sight.
    let units_per_px = 2.0 / proj.y_axis.y.max(1e-9) / rect.height().max(1.0);
    let (u, v, n) = match plane {
        loom_render::GridPlane::XY => (0, 1, glam::Vec3::Z),
        loom_render::GridPlane::XZ => (0, 2, glam::Vec3::Y),
        loom_render::GridPlane::YZ => (1, 2, glam::Vec3::X),
    };
    let inv = (proj * camera.view_matrix()).inverse();
    let dir = (inv.project_point3(glam::Vec3::new(0.0, 0.0, 1.0)) - inv.project_point3(glam::Vec3::ZERO)).normalize_or_zero();
    let near = inv.project_point3(glam::Vec3::ZERO);
    let facing = dir.dot(n).abs().max(0.125);
    let t = if dir.dot(n).abs() > 1e-6 { -near.dot(n) / dir.dot(n) } else { 0.0 };
    let c = near + dir * t;
    let half_extent = units_per_px * 0.5 * rect.size().length() / facing;
    g.ortho_view(units_per_px, [c[u], c[v]], half_extent)
}

pub(crate) fn ao_view_proj(app: &LoomApp, index: usize, aspect: f32) -> glam::Mat4 {
    let mut c = app.camera_for(index);
    let eye = c.orbit.eye_position();
    let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    for i in shadow_casters(app) {
        let (a, b) = app.world_meshes()[i].1.aabb();
        lo = lo.min(a);
        hi = hi.max(b);
    }
    if c.perspective && lo.is_finite() && hi.is_finite() {
        let far = (0..8)
            .map(|i| Vec3::new(if i & 1 == 0 { lo.x } else { hi.x }, if i & 2 == 0 { lo.y } else { hi.y }, if i & 4 == 0 { lo.z } else { hi.z }))
            .map(|p| (p - eye).length())
            .fold(0.0, f32::max);
        let near = (eye.clamp(lo, hi) - eye).length();
        c.far = far.max(1e-2) * 1.01;
        c.near = (near * 0.99).max(c.far * 1e-4).max(1e-3);
    }
    c.projection_matrix(aspect) * c.view_matrix()
}

/// The world meshes that cast viewport shadows: geometry with Cast Shadows
/// on (light, camera and helper icons cast none).
pub(crate) fn shadow_casters(app: &LoomApp) -> Vec<usize> {
    app.world_meshes()
        .iter()
        .enumerate()
        .filter(|(_, (id, _))| app.state.scene.node(*id).is_some_and(|n| n.object.has_render_geometry() && app.state.scene.render_of(n).cast_shadows))
        .map(|(i, _)| i)
        .collect()
}

/// Viewport shadows: the view's lights cast them (point lights through a
/// cube), framed on the visible objects' bounds.
pub(crate) fn shadow_set(app: &LoomApp, vp: &loom_commands::Viewport, shading: &loom_render::ViewShading) -> Option<loom_render::ShadowSet> {
    if shading.lighting != 2 {
        return None;
    }
    let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    for i in shadow_casters(app) {
        let (a, b) = app.world_meshes()[i].1.aabb();
        lo = lo.min(a);
        hi = hi.max(b);
    }
    loom_render::shadow_set(&shading.lights, (lo, hi), vp.soft_shadows, vp.shadow_intensity)
}

/// The world meshes a view shades whatever its level: Shade Selected's
/// selection, and while the view degrades the selection with Never Degrade
/// Selected and the objects set to Never Degrade.
pub(crate) fn shade_only(app: &LoomApp, index: usize, selected: &[usize]) -> Vec<usize> {
    let degrading = app.degrading && app.state.viewports[index].shading.shaded();
    let keep_selected = degrading && app.state.degradation.never_degrade_selected;
    let mut out = if app.state.shade_selected || keep_selected { selected.to_vec() } else { Vec::new() };
    if degrading {
        for (i, (id, _)) in app.world_meshes().iter().enumerate() {
            if app.state.scene.node(*id).is_some_and(|n| n.display.never_degrade) && !out.contains(&i) {
                out.push(i);
            }
        }
    }
    out
}


/// The level viewport `index` draws at: its own, or while Adaptive
/// Degradation degrades, the Active or General level.
pub(crate) fn shown_shading(app: &LoomApp, index: usize) -> loom_commands::Shading {
    let own = app.state.viewports[index].shading;
    if !app.degrading || own == loom_commands::Shading::Realistic {
        return own;
    }
    let d = &app.state.degradation;
    let to = if index == app.state.active_viewport { d.active } else { d.general };
    // Never more detailed than the view's own level.
    let rank = |s: loom_commands::Shading| loom_commands::Shading::LEVELS.iter().position(|l| *l == s).unwrap_or(0);
    if rank(to) > rank(own) { to } else { own }
}

/// The world axis tripod in the view's lower-left corner: X, Y and Z as the
/// view sees them, in the gizmo axis colours.
fn draw_world_axis(painter: &egui::Painter, app: &LoomApp, view: Mat4, rect: egui::Rect) {
    let origin = egui::pos2(rect.left() + 30.0, rect.bottom() - 30.0);
    let len = 18.0;
    let font = egui::FontId::proportional(11.0);
    for (axis, label, color) in [(Vec3::X, "X", app.color("X Axis")), (Vec3::Y, "Y", app.color("Y Axis")), (Vec3::Z, "Z", app.color("Z Axis"))] {
        // The axis turned into view space: its screen direction (y down) and how much it faces the eye.
        let v = view.transform_vector3(axis);
        let tip = origin + egui::vec2(v.x, -v.y) * len;
        painter.line_segment([origin, tip], egui::Stroke::new(1.5_f32, color));
        painter.text(origin + egui::vec2(v.x, -v.y) * (len + 7.0), egui::Align2::CENTER_CENTER, label, font.clone(), color);
    }
}

/// Bounding Box: each visible object as its local bounding box, in its
/// wireframe colour (white when selected; `skip_selected`: the selection is drawn shaded).
fn draw_bounding_boxes(painter: &egui::Painter, app: &LoomApp, view_proj: Mat4, rect: egui::Rect, skip_selected: bool) {
    for n in app.state.scene.nodes().filter(|n| app.state.is_visible(n)) {
        let selected = app.state.selection.contains(&n.id);
        if selected && skip_selected {
            continue;
        }
        let (min, max) = n.cage_mesh().aabb();
        let m = app.state.scene.object_matrix(n.id);
        let c = |x: f32, y: f32, z: f32| project_world_to_screen(m.transform_point3(Vec3::new(x, y, z)), view_proj, rect);
        let corners = [c(min.x, min.y, min.z), c(max.x, min.y, min.z), c(max.x, max.y, min.z), c(min.x, max.y, min.z), c(min.x, min.y, max.z), c(max.x, min.y, max.z), c(max.x, max.y, max.z), c(min.x, max.y, max.z)];
        let wc = app.state.scene.display_color(n);
        let color = if selected { app.color("Selection") } else { egui::Color32::from_rgb(wc[0], wc[1], wc[2]) };
        for (a, b) in [(0, 1), (1, 2), (2, 3), (3, 0), (4, 5), (5, 6), (6, 7), (7, 4), (0, 4), (1, 5), (2, 6), (3, 7)] {
            if let (Some(p), Some(q)) = (corners[a], corners[b]) {
                painter.line_segment([p, q], egui::Stroke::new(1.0_f32, color));
            }
        }
    }
}

/// The pointer's world position on the active viewport's construction plane
/// (the status bar's coordinate display); None when it is not over that viewport.
pub(crate) fn cursor_world(app: &LoomApp, p: egui::Pos2) -> Option<Vec3> {
    let i = app.state.active_viewport;
    let rect = *app.viewport_rects.get(i)?;
    if !rect.contains(p) {
        return None;
    }
    let camera = app.camera_for(i);
    let (view, proj) = (camera.view_matrix(), camera.projection_matrix(rect.width() / rect.height().max(1.0)));
    let (o, _, _, n) = app.state.construction_plane(i);
    plane_hit_at(p, rect, view, proj, o, n)
}

/// Pointer on the construction plane: the z = 0 plane in Top/Perspective
/// views, the view's own plane (through the origin) in the axis views.
fn ground_hit(p: egui::Pos2, viewport_rect: egui::Rect, view: Mat4, proj: Mat4) -> Option<Vec3> {
    plane_hit(p, viewport_rect, view, proj, Vec3::Z)
}

fn plane_hit(p: egui::Pos2, viewport_rect: egui::Rect, view: Mat4, proj: Mat4, normal: Vec3) -> Option<Vec3> {
    plane_hit_at(p, viewport_rect, view, proj, Vec3::ZERO, normal)
}

/// The pointer ray's hit on the plane through `at` with `normal`.
fn plane_hit_at(p: egui::Pos2, viewport_rect: egui::Rect, view: Mat4, proj: Mat4, at: Vec3, normal: Vec3) -> Option<Vec3> {
    let local = Vec2::new(p.x - viewport_rect.left(), p.y - viewport_rect.top());
    let size = Vec2::new(viewport_rect.width(), viewport_rect.height());
    let (origin, dir) = loom_render::pick::screen_to_world_ray(local, size, view, proj);
    let denom = dir.dot(normal);
    if denom.abs() <= 1e-6 {
        return None;
    }
    let t = (at - origin).dot(normal) / denom;
    (t >= 0.0).then_some(origin + dir * t)
}

/// Where a creation starts: the view's construction plane, or with AutoGrid
/// the surface under the cursor (point and its smoothed normal).
pub(crate) fn creation_anchor(app: &LoomApp, index: usize, p: egui::Pos2, rect: egui::Rect, view: Mat4, proj: Mat4) -> Option<(Vec3, (Vec3, Vec3, Vec3))> {
    // The active grid's plane in every view, else the view's home grid plane.
    let (o, u, v, n) = app.state.construction_plane(index);
    if app.autogrid {
        if let Some((node, point, normal)) = surface_hit_node(app, p, rect, view, proj) {
            let n = normal.normalize_or_zero();
            let helper = if n.z.abs() < 0.9 { Vec3::Z } else { Vec3::X };
            let mut u = helper.cross(n).normalize_or_zero();
            // User Grids > AutoGrid Object space: X follows the hit object's X.
            if app.state.user_grids.autogrid_object_space {
                let ox = app.state.scene.world_matrix(node).x_axis.truncate();
                let along = (ox - n * ox.dot(n)).normalize_or_zero();
                if along != Vec3::ZERO {
                    u = along;
                }
            }
            let v = n.cross(u);
            return Some((point, (u, v, n)));
        }
    }
    plane_hit_at(p, rect, view, proj, o, n).map(|pt| (pt, (u, v, n)))
}

/// AutoGrid with Alt held: a grid object is made on the surface under the
/// pointer and activated (it stays as the construction plane), and AutoGrid
/// turns off; the creation then builds on that grid.
fn autogrid_keep(app: &mut LoomApp, index: usize, p: egui::Pos2, rect: egui::Rect, view: Mat4, proj: Mat4) {
    let Some((point, (_, _, n))) = surface_hit(app, p, rect, view, proj).and_then(|_| creation_anchor(app, index, p, rect, view, proj)) else { return };
    let size = app.state.grid_spacing() * 10.0;
    let selection = app.state.selection.clone();
    let Ok(r) = app.dispatch(Command::CreateHelper { kind: "grid".into(), position: point.to_array(), size }) else { return };
    let Some(grid) = r["node"].as_u64() else { return };
    let (x, y, z) = glam::Quat::from_rotation_arc(Vec3::Z, n).to_euler(glam::EulerRot::XYZ);
    let _ = app.dispatch(Command::SetTransform { id: grid, position: None, rotation_deg: Some([x.to_degrees(), y.to_degrees(), z.to_degrees()]), scale: None });
    let _ = app.dispatch(Command::ActivateGridObject);
    app.state.selection = selection;
    app.autogrid = false;
}

/// Nearest mesh surface under the pointer, as (point, normal).
fn surface_hit(app: &LoomApp, p: egui::Pos2, rect: egui::Rect, view: Mat4, proj: Mat4) -> Option<(Vec3, Vec3)> {
    surface_hit_node(app, p, rect, view, proj).map(|(_, pt, n)| (pt, n))
}

/// Nearest mesh surface under the pointer with its node: (node, point,
/// normal). The normal is the surface's as its smoothing shows it: the
/// corner normals (smoothing groups) interpolated across the hit triangle,
/// the face normal on faces without a group; it faces the eye.
pub(crate) fn surface_hit_node(app: &LoomApp, p: egui::Pos2, rect: egui::Rect, view: Mat4, proj: Mat4) -> Option<(loom_scene::NodeId, Vec3, Vec3)> {
    let local = Vec2::new(p.x - rect.left(), p.y - rect.top());
    let size = Vec2::new(rect.width(), rect.height());
    let (origin, dir) = loom_render::pick::screen_to_world_ray(local, size, view, proj);
    // (t, mesh index, face, fan triangle's corners within the face)
    let mut best: Option<(f32, usize, FaceId, [usize; 3])> = None;
    for (m, (_, mesh)) in app.world_meshes().iter().enumerate() {
        for face_i in 0..mesh.face_count() {
            let Some(points) = mesh.face_positions(FaceId(face_i as u32)) else { continue };
            if points.len() < 3 {
                continue;
            }
            for i in 1..points.len() - 1 {
                if let Some(t) = ray_triangle(origin, dir, points[0], points[i], points[i + 1]) {
                    if best.is_none_or(|(bt, ..)| t < bt) {
                        best = Some((t, m, FaceId(face_i as u32), [0, i, i + 1]));
                    }
                }
            }
        }
    }
    let (t, m, face, corners) = best?;
    let (id, mesh) = &app.world_meshes()[m];
    let point = origin + dir * t;
    let points = mesh.face_positions(face)?;
    let verts = mesh.face_vertex_ids(face)?;
    let [a, b, c] = corners.map(|k| points[k]);
    // Barycentric weights of the hit point in the triangle.
    let area = (b - a).cross(c - a);
    let w = |x: Vec3, y: Vec3| (y - x).cross(point - x).dot(area) / area.length_squared().max(1e-20);
    let (wa, wb, wc) = (w(b, c), w(c, a), w(a, b));
    let n = corners.map(|k| mesh.vertex_normal(verts[k], face));
    let mut normal = (n[0] * wa + n[1] * wb + n[2] * wc).normalize_or_zero();
    if normal == Vec3::ZERO {
        normal = mesh.face_normal(face);
    }
    Some((*id, point, if normal.dot(dir) > 0.0 { -normal } else { normal }))
}

/// Click picks: with By Vertex on at an edge / polygon level, a click on a
/// vertex selects every edge / polygon that uses it.
fn picks_at(app: &LoomApp, p: egui::Pos2, rect: egui::Rect, view: Mat4, proj: Mat4, view_proj: Mat4) -> Vec<Pick> {
    if by_vertex_on(app) {
        if let Some(Pick::SubObject { mesh, id: SubObjectId::Vertex(v) }) = pick_vertex(app, p, rect, view_proj) {
            return by_vertex_picks(app, mesh, &[v]);
        }
        return Vec::new();
    }
    let pick = pick_at(app, p, rect, view, proj, view_proj);
    if pick.is_none() && app.state.selection_mode == SelectionMode::Object {
        return target_line_picks(app, p, rect, view, proj);
    }
    pick.into_iter().collect()
}

/// By Vertex applies: at an edge / face level, or at a patch's Handle level.
fn by_vertex_on(app: &LoomApp) -> bool {
    let mode = app.state.selection_mode;
    app.state.select_by_vertex && mode != SelectionMode::Object && (mode != SelectionMode::Vertex || (app.state.mesh_patch.handle_level && app.state.selection.iter().any(|id| app.state.scene.node(*id).is_some_and(|n| n.edit_patch().is_some()))))
}

/// By Vertex: the sub-objects of the current level that use the vertices
/// `verts` of `world_meshes()[mesh]`; on a patch only lattice vertices
/// count, and the Handle level takes the vertices' handles.
fn by_vertex_picks(app: &LoomApp, mesh: usize, verts: &[VertexId]) -> Vec<Pick> {
    let mode = app.state.selection_mode;
    let (node, m) = &app.world_meshes()[mesh];
    let mut verts: Vec<VertexId> = verts.to_vec();
    if let Some(pm) = app.state.scene.node(*node).and_then(|n| n.edit_patch()).map(|o| &o.patch) {
        let nv = pm.verts.len() as u32;
        verts.retain(|v| v.0 < nv);
        if mode == SelectionMode::Vertex {
            let mut handles: Vec<u32> = pm.edges.iter().flat_map(|e| (0..2).filter(|s| verts.contains(&VertexId(e.v[*s]))).map(|s| nv + e.vec[s]).collect::<Vec<_>>()).collect();
            handles.sort_unstable();
            handles.dedup();
            return handles.into_iter().map(|h| Pick::SubObject { mesh, id: SubObjectId::Vertex(VertexId(h)) }).collect();
        }
    }
    if mode == SelectionMode::Vertex {
        return Vec::new();
    }
    let edge = matches!(mode, SelectionMode::Edge | SelectionMode::Border);
    let level = if edge { loom_mesh::select_ops::SubLevel::Edge } else { loom_mesh::select_ops::SubLevel::Face };
    let raw: Vec<u32> = verts.iter().map(|v| v.0).collect();
    let ids = loom_mesh::select_ops::convert_selection(m, loom_mesh::select_ops::SubLevel::Vertex, &raw, level, false);
    ids.into_iter().map(|raw| Pick::SubObject { mesh, id: if edge { SubObjectId::Edge(HalfEdgeId(raw)) } else { SubObjectId::Face(FaceId(raw)) } }).collect()
}

/// Clicking the line from a target camera or light to its target picks both.
fn target_line_picks(app: &LoomApp, p: egui::Pos2, rect: egui::Rect, view: Mat4, proj: Mat4) -> Vec<Pick> {
    let view_proj = proj * view;
    let local = p - rect.min;
    let (origin, dir) = loom_render::pick::screen_to_world_ray(Vec2::new(local.x, local.y), Vec2::new(rect.width(), rect.height()), view, proj);
    let index = |id: NodeId| app.world_meshes().iter().position(|(n, _)| *n == id);
    let mut best: Option<(f32, Vec<Pick>)> = None;
    for (i, (id, _)) in app.world_meshes().iter().enumerate() {
        let Some(node) = app.state.scene.node(*id) else { continue };
        let target = match &node.object {
            loom_scene::ObjectKind::Camera { target, .. } => *target,
            loom_scene::ObjectKind::Light(l) => l.target,
            _ => None,
        };
        let Some(ti) = target.and_then(index) else { continue };
        let a = app.state.scene.world_matrix(*id).w_axis.truncate();
        let b = app.state.scene.world_matrix(app.world_meshes()[ti].0).w_axis.truncate();
        if let Some(t) = segment_hit(a, b, p, rect, view_proj, origin, dir) {
            if best.as_ref().is_none_or(|(bt, _)| t < *bt) {
                best = Some((t, vec![Pick::Object(i), Pick::Object(ti)]));
            }
        }
    }
    best.map(|(_, picks)| picks).unwrap_or_default()
}

fn pick_at(
    app: &LoomApp,
    p: egui::Pos2,
    rect: egui::Rect,
    view: Mat4,
    proj: Mat4,
    view_proj: Mat4,
) -> Option<Pick> {
    if app.state.spline_selected() && app.state.selection_mode != SelectionMode::Object && app.state.selection_mode != SelectionMode::Vertex {
        return crate::spline_modes::pick_sub(app, p, rect, view_proj);
    }
    match app.state.selection_mode {
        SelectionMode::Object => pick_object(app, p, rect, view, proj),
        SelectionMode::Vertex => pick_vertex(app, p, rect, view_proj),
        SelectionMode::Edge | SelectionMode::Border => pick_edge(app, p, rect, view_proj),
        SelectionMode::Face | SelectionMode::Element => pick_face(app, p, rect, view, proj),
    }
}

fn pick_object(
    app: &LoomApp,
    p: egui::Pos2,
    rect: egui::Rect,
    view: Mat4,
    proj: Mat4,
) -> Option<Pick> {
    object_hits(app, p, rect, view, proj).first().map(|&i| Pick::Object(i))
}

/// The object drawn under screen point `p` in whichever viewport holds it
/// (a sample slot dragged from the Material Editor onto an object).
pub(crate) fn node_at(app: &LoomApp, p: egui::Pos2) -> Option<NodeId> {
    let index = if app.state.maximized { app.state.active_viewport } else { app.viewport_rects.iter().position(|r| r.contains(p))? };
    let rect = *app.viewport_rects.get(index).filter(|r| r.contains(p))?;
    let camera = app.camera_for(index);
    let aspect = (rect.width() / rect.height().max(1.0)).max(0.01);
    object_hits(app, p, rect, camera.view_matrix(), camera.projection_matrix(aspect)).first().map(|&i| app.world_meshes()[i].0)
}

/// Objects under `p` in pick order, as indices into `world_meshes`: a shape
/// whose outline is within reach, else every object whose drawn surface the
/// pointer ray hits (in a Wireframe view: whose drawn edges pass within 4 px),
/// solid ones front to back and then See-Through ones, so what a See-Through
/// object encloses is picked through it.
fn object_hits(app: &LoomApp, p: egui::Pos2, rect: egui::Rect, view: Mat4, proj: Mat4) -> Vec<usize> {
    let view_proj = proj * view;
    if let Some(i) = pick_shape(app, p, rect, view_proj) {
        return vec![i];
    }
    // A Slider manipulator picks by its screen parts (in the active viewport).
    if app.viewport_rects.get(app.state.active_viewport).is_some_and(|r| *r == rect) {
        for (id, m) in sliders(app) {
            if slider_part(&m, rect, p).is_some() || (m.hide.get() && slider_layout(&m, rect).label.distance(p) < 10.0) {
                if let Some(i) = app.world_meshes().iter().position(|(n, _)| *n == id) {
                    return vec![i];
                }
            }
        }
    }
    let local = p - rect.min;
    let (origin, dir) = loom_render::pick::screen_to_world_ray(Vec2::new(local.x, local.y), Vec2::new(rect.width(), rect.height()), view, proj);
    let wire = app.state.active().shading == loom_commands::Shading::Wireframe;
    let mut hits: Vec<(bool, f32, usize)> = Vec::new();
    for (i, (id, _)) in app.world_meshes().iter().enumerate() {
        let mesh = app.drawn_mesh(i);
        if mesh.face_count() == 0 {
            // A line-drawn Dummy or atmospheric apparatus picks by its drawn lines.
            if app.state.scene.node(*id).is_some_and(|n| matches!(n.object, loom_scene::ObjectKind::Dummy { .. } | loom_scene::ObjectKind::AtmosApparatus { .. } | loom_scene::ObjectKind::Manipulator(_))) {
                let upp = crate::helper_overlay::units_per_px(view_proj, rect);
                let t = loom_commands::helpers::helper_lines(&app.state, *id, &upp).into_iter().filter_map(|(a, b, _)| segment_hit(a, b, p, rect, view_proj, origin, dir)).min_by(f32::total_cmp);
                if let Some(t) = t {
                    hits.push((true, t, i));
                }
            }
            continue;
        }
        let t = if wire { edge_hit(mesh, p, rect, view_proj, origin, dir) } else { loom_render::pick::ray_mesh(origin, dir, mesh) };
        if let Some(t) = t {
            hits.push((app.state.scene.node(*id).is_some_and(crate::draws_see_through), t, i));
        }
    }
    hits.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    hits.into_iter().map(|(_, _, i)| i).collect()
}

/// The nearest point (as a distance along the ray) of a mesh edge drawn
/// within 4 px of `p`.
fn edge_hit(mesh: &Mesh, p: egui::Pos2, rect: egui::Rect, view_proj: Mat4, origin: Vec3, dir: Vec3) -> Option<f32> {
    let mut best: Option<f32> = None;
    for he_i in 0..mesh.half_edges().len() {
        let e = HalfEdgeId(he_i as u32);
        if mesh.canonical_edge_id(e) != Some(e) {
            continue;
        }
        let Some((va, vb)) = mesh.edge_vertices(e) else { continue };
        let (Some(wa), Some(wb)) = (mesh.vertex_position(va), mesh.vertex_position(vb)) else { continue };
        if let Some(t) = segment_hit(wa, wb, p, rect, view_proj, origin, dir) {
            if best.is_none_or(|bt| t < bt) {
                best = Some(t);
            }
        }
    }
    best
}

/// The distance along the ray of a world segment drawn within 4 px of `p`.
fn segment_hit(wa: Vec3, wb: Vec3, p: egui::Pos2, rect: egui::Rect, view_proj: Mat4, origin: Vec3, dir: Vec3) -> Option<f32> {
    let (a, b) = (project_world_to_screen(wa, view_proj, rect)?, project_world_to_screen(wb, view_proj, rect)?);
    let ab = b - a;
    let s = if ab.length_sq() < 1e-6 { 0.0 } else { ((p - a).dot(ab) / ab.length_sq()).clamp(0.0, 1.0) };
    ((a + ab * s).distance(p) <= 4.0).then(|| (wa + (wb - wa) * s - origin).dot(dir))
}

/// A repeat click within 2 px of the last object click picks the next object
/// under it (and comes round again); a double-click never steps.
fn cycle_object_pick(app: &mut LoomApp, p: egui::Pos2, rect: egui::Rect, view: Mat4, proj: Mat4, picked: &mut Vec<Pick>, double: bool) {
    if !matches!(picked.as_slice(), [Pick::Object(_)]) {
        app.pick_cycle = None;
        return;
    }
    let hits = object_hits(app, p, rect, view, proj);
    let ids: Vec<NodeId> = hits.iter().map(|&i| app.world_meshes()[i].0).collect();
    let k = match &app.pick_cycle {
        Some((q, prev, k)) if !double && q.distance(p) <= 2.0 && *prev == ids => (k + 1) % ids.len(),
        _ => 0,
    };
    *picked = vec![Pick::Object(hits[k])];
    app.pick_cycle = Some((p, ids, k));
}

/// Viewport double-clicks: on an object, it and all its descendants are
/// selected; on an Editable Poly / Edit Poly edge, its loop.
fn double_click(app: &mut LoomApp, p: egui::Pos2, rect: egui::Rect, view: Mat4, proj: Mat4, view_proj: Mat4, mods: Modifiers) -> bool {
    app.pick_cycle = None;
    match app.state.selection_mode {
        SelectionMode::Object => {
            let Some(Pick::Object(i)) = pick_object(app, p, rect, view, proj) else { return false };
            let id = app.world_meshes()[i].0;
            let ids: Vec<u64> = std::iter::once(id).chain(app.state.scene.descendants(id)).map(|n| n.0).collect();
            let op = if mods.ctrl { SelectOp::Add } else { SelectOp::Replace };
            let _ = app.dispatch(Command::SelectNodes { ids, op });
            true
        }
        SelectionMode::Edge if !app.state.spline_selected() => {
            let Some(Pick::SubObject { mesh, id: SubObjectId::Edge(e) }) = pick_edge(app, p, rect, view_proj) else { return false };
            let edges = loom_mesh::select_ops::edge_loop(&app.world_meshes()[mesh].1, &[e]);
            apply_picks(app, edges.into_iter().map(|e| Pick::SubObject { mesh, id: SubObjectId::Edge(e) }).collect(), mods);
            true
        }
        _ => false,
    }
}

pub(crate) fn pick_vertex(
    app: &LoomApp,
    p: egui::Pos2,
    rect: egui::Rect,
    view_proj: Mat4,
) -> Option<Pick> {
    let view_dir = view_direction(app, app.state.active_viewport);
    let mut best: Option<(usize, VertexId, f32)> = None;
    for (mesh_i, (node_id, mesh)) in app.world_meshes().iter().enumerate() {
        if !app.state.selection.contains(node_id) {
            continue;
        }
        for (vertex_i, vertex) in mesh.vertices().iter().enumerate() {
            if !sub_pickable(app, mesh, SubObjectId::Vertex(VertexId(vertex_i as u32)), view_dir) {
                continue;
            }
            if let Some(sp) = project_world_to_screen(vertex.position, view_proj, rect) {
                let d = sp.distance(p);
                if d <= 10.0 && best.is_none_or(|(_, _, bd)| d < bd) {
                    best = Some((mesh_i, VertexId(vertex_i as u32), d));
                }
            }
        }
    }
    best.map(|(mesh, vertex, _)| Pick::SubObject {
        mesh,
        id: SubObjectId::Vertex(vertex),
    })
}

pub(crate) fn pick_edge(
    app: &LoomApp,
    p: egui::Pos2,
    rect: egui::Rect,
    view_proj: Mat4,
) -> Option<Pick> {
    let view_dir = view_direction(app, app.state.active_viewport);
    let mut best: Option<(usize, HalfEdgeId, f32)> = None;
    for (mesh_i, (node_id, mesh)) in app.world_meshes().iter().enumerate() {
        if !app.state.selection.contains(node_id) {
            continue;
        }
        for (he_i, _) in mesh.half_edges().iter().enumerate() {
            let he_id = HalfEdgeId(he_i as u32);
            if mesh.canonical_edge_id(he_id) != Some(he_id)
                || !sub_pickable(app, mesh, SubObjectId::Edge(he_id), view_dir)
                || (app.state.selection_mode == SelectionMode::Border && app.state.pick_mode.is_none() && !loom_mesh::select_ops::is_border_edge(mesh, he_id))
            {
                continue;
            }
            let Some((a_id, b_id)) = mesh.edge_vertices(he_id) else {
                continue;
            };
            let Some(a) = mesh.vertex_position(a_id) else {
                continue;
            };
            let Some(b) = mesh.vertex_position(b_id) else {
                continue;
            };
            let Some(sa) = project_world_to_screen(a, view_proj, rect) else {
                continue;
            };
            let Some(sb) = project_world_to_screen(b, view_proj, rect) else {
                continue;
            };
            let d = distance_to_segment(p, sa, sb);
            if d <= 8.0 && best.is_none_or(|(_, _, bd)| d < bd) {
                best = Some((mesh_i, he_id, d));
            }
        }
    }
    best.map(|(mesh, edge, _)| Pick::SubObject {
        mesh,
        id: SubObjectId::Edge(edge),
    })
}

pub(crate) fn pick_face(
    app: &LoomApp,
    p: egui::Pos2,
    rect: egui::Rect,
    view: Mat4,
    proj: Mat4,
) -> Option<Pick> {
    let local = p - rect.min;
    let viewport_size = Vec2::new(rect.width(), rect.height());
    let (origin, dir) = loom_render::pick::screen_to_world_ray(
        Vec2::new(local.x, local.y),
        viewport_size,
        view,
        proj,
    );
    let view_dir = view_direction(app, app.state.active_viewport);
    let mut best: Option<(usize, FaceId, f32)> = None;
    for (mesh_i, (node_id, mesh)) in app.world_meshes().iter().enumerate() {
        if !app.state.selection.contains(node_id) {
            continue;
        }
        for face_i in 0..mesh.face_count() {
            let face_id = FaceId(face_i as u32);
            if !sub_pickable(app, mesh, SubObjectId::Face(face_id), view_dir) {
                continue;
            }
            let Some(points) = mesh.face_positions(face_id) else {
                continue;
            };
            if points.len() < 3 {
                continue;
            }
            for i in 1..points.len() - 1 {
                if let Some(t) = ray_triangle(origin, dir, points[0], points[i], points[i + 1]) {
                    if best.is_none_or(|(_, _, bt)| t < bt) {
                        best = Some((mesh_i, face_id, t));
                    }
                }
            }
        }
    }
    best.map(|(mesh, face, _)| Pick::SubObject {
        mesh,
        id: SubObjectId::Face(face),
    })
}

/// Screen points that represent a sub-object for region selection.
fn candidate_points(mesh: &Mesh, id: SubObjectId, view_proj: Mat4, rect: egui::Rect) -> Vec<egui::Pos2> {
    let project = |p: Vec3| project_world_to_screen(p, view_proj, rect);
    match id {
        SubObjectId::Vertex(v) => mesh.vertex_position(v).and_then(project).into_iter().collect(),
        SubObjectId::Edge(e) => mesh
            .edge_vertices(e)
            .map(|(a, b)| [a, b].into_iter().filter_map(|v| mesh.vertex_position(v)).filter_map(project).collect())
            .unwrap_or_default(),
        SubObjectId::Face(f) => mesh.face_positions(f).map(|pts| pts.into_iter().filter_map(project).collect()).unwrap_or_default(),
    }
}

/// Object region selection by the drawn geometry: Window needs every vertex
/// inside the region; Crossing any part of the object: a vertex, a point
/// along an edge, or a face under the region's centre.
fn object_in_region(mesh: &Mesh, region: &crate::region::Region, view_proj: Mat4, rect: egui::Rect, window: bool) -> bool {
    let project = |p: Vec3| project_world_to_screen(p, view_proj, rect);
    let points: Vec<egui::Pos2> = mesh.vertices().iter().filter_map(|v| project(v.position)).collect();
    if window || points.is_empty() {
        return region.selects(&points, window);
    }
    if points.iter().any(|p| region.contains(*p)) {
        return true;
    }
    for he_i in 0..mesh.half_edges().len() {
        let e = HalfEdgeId(he_i as u32);
        if mesh.canonical_edge_id(e) != Some(e) {
            continue;
        }
        let Some((a, b)) = mesh.edge_vertices(e) else { continue };
        let (Some(a), Some(b)) = (mesh.vertex_position(a).and_then(project), mesh.vertex_position(b).and_then(project)) else { continue };
        let steps = ((b - a).length() / 4.0).ceil().clamp(1.0, 256.0) as usize;
        if (1..steps).any(|k| region.contains(a + (b - a) * (k as f32 / steps as f32))) {
            return true;
        }
    }
    let centre = region.bounding_rect().center() - rect.min;
    let (origin, dir) = loom_render::pick::screen_to_world_ray(Vec2::new(centre.x, centre.y), Vec2::new(rect.width(), rect.height()), Mat4::IDENTITY, view_proj);
    region.contains(region.bounding_rect().center()) && loom_render::pick::ray_mesh(origin, dir, mesh).is_some()
}

/// Region selection with Window (fully enclosed) or Crossing (touched) semantics.
fn region_select(app: &LoomApp, region: &crate::region::Region, viewport_rect: egui::Rect, view_proj: Mat4) -> Vec<Pick> {
    region_select_mode(app, region, viewport_rect, view_proj, app.state.window_selection)
}

/// Sub-objects that cannot be picked: hidden ones, and with Ignore
/// Backfacing those whose normal points away from the viewer.
fn sub_pickable(app: &LoomApp, mesh: &Mesh, id: SubObjectId, view_dir: Vec3) -> bool {
    if loom_commands::is_hidden(mesh, id) {
        return false;
    }
    if !app.state.ignore_backfacing {
        return true;
    }
    let facing = |f: FaceId| mesh.face_normal(f).dot(view_dir) < 0.0;
    match id {
        SubObjectId::Face(f) => facing(f),
        SubObjectId::Vertex(v) => {
            let fs = mesh.faces_around_vertex(v);
            fs.is_empty() || fs.iter().any(|f| facing(*f))
        }
        SubObjectId::Edge(e) => {
            let he = &mesh.half_edges()[e.0 as usize];
            let twin = &mesh.half_edges()[he.twin.0 as usize];
            let fs: Vec<FaceId> = he.face.into_iter().chain(twin.face).collect();
            fs.is_empty() || fs.iter().any(|f| facing(*f))
        }
    }
}

/// Unit view direction (from the eye into the scene) of a viewport camera.
fn view_direction(app: &LoomApp, index: usize) -> Vec3 {
    let cam = &app.state.viewports[index.min(app.state.viewports.len() - 1)].camera;
    (cam.target - cam.eye_position()).normalize_or_zero()
}

fn region_select_mode(app: &LoomApp, region: &crate::region::Region, viewport_rect: egui::Rect, view_proj: Mat4, window: bool) -> Vec<Pick> {
    let view_dir = view_direction(app, app.state.active_viewport);
    let mut items = Vec::new();
    if app.state.spline_selected() && matches!(app.state.selection_mode, SelectionMode::Edge | SelectionMode::Border | SelectionMode::Face | SelectionMode::Element) {
        return crate::spline_modes::region_subs(app, region, viewport_rect, view_proj, window);
    }
    // By Vertex on a patch: a region takes what uses the vertices inside it.
    let patch_by_vertex = by_vertex_on(app);
    for (mesh_i, (node_id, mesh)) in app.world_meshes().iter().enumerate() {
        if patch_by_vertex && app.state.selection.contains(node_id) && app.state.scene.node(*node_id).is_some_and(|n| n.edit_patch().is_some()) {
            let inside: Vec<VertexId> = (0..mesh.vertex_count() as u32)
                .map(VertexId)
                .filter(|v| sub_pickable(app, mesh, SubObjectId::Vertex(*v), view_dir) && region.selects(&candidate_points(mesh, SubObjectId::Vertex(*v), view_proj, viewport_rect), window))
                .collect();
            items.extend(by_vertex_picks(app, mesh_i, &inside));
            continue;
        }
        match app.state.selection_mode {
            SelectionMode::Object => {
                let selectable = app.state.scene.node(*node_id).is_some_and(|n| !n.frozen && app.state.selection_filter.accepts(n));
                if selectable && object_in_region(app.drawn_mesh(mesh_i), region, view_proj, viewport_rect, window) {
                    items.push(Pick::Object(mesh_i));
                }
            }
            // A sub-object level edits only the selected objects.
            _ if !app.state.selection.contains(node_id) => {}
            SelectionMode::Vertex => {
                for vertex_i in 0..mesh.vertex_count() {
                    let id = SubObjectId::Vertex(VertexId(vertex_i as u32));
                    if sub_pickable(app, mesh, id, view_dir) && region.selects(&candidate_points(mesh, id, view_proj, viewport_rect), window) {
                        items.push(Pick::SubObject { mesh: mesh_i, id });
                    }
                }
            }
            SelectionMode::Edge | SelectionMode::Border => {
                for he_i in 0..mesh.half_edges().len() {
                    let he_id = HalfEdgeId(he_i as u32);
                    if mesh.canonical_edge_id(he_id) != Some(he_id) {
                        continue;
                    }
                    let id = SubObjectId::Edge(he_id);
                    if sub_pickable(app, mesh, id, view_dir) && region.selects(&candidate_points(mesh, id, view_proj, viewport_rect), window) {
                        items.push(Pick::SubObject { mesh: mesh_i, id });
                    }
                }
            }
            SelectionMode::Face | SelectionMode::Element => {
                for face_i in 0..mesh.face_count() {
                    let id = SubObjectId::Face(FaceId(face_i as u32));
                    if sub_pickable(app, mesh, id, view_dir) && region.selects(&candidate_points(mesh, id, view_proj, viewport_rect), window) {
                        items.push(Pick::SubObject { mesh: mesh_i, id });
                    }
                }
            }
        }
    }
    items
}

/// The region a drag from `start` to `end` describes in the active mode.
fn drag_region(app: &LoomApp, start: egui::Pos2, end: egui::Pos2) -> crate::region::Region {
    use crate::region::Region;
    match app.state.selection_region {
        loom_commands::SelectionRegion::Rectangular => Region::Rect(egui::Rect::from_two_pos(start, end)),
        loom_commands::SelectionRegion::Circular => Region::Circle { center: start, radius: start.distance(end) },
        loom_commands::SelectionRegion::Lasso => Region::Polygon(app.region_points.clone()),
        loom_commands::SelectionRegion::Paint => Region::Paint { path: app.region_points.clone(), radius: app.state.prefs.paint_brush_size * 0.5 },
        loom_commands::SelectionRegion::Fence => Region::Polygon(app.region_points.clone()),
    }
}

fn draw_region(painter: &egui::Painter, region: &crate::region::Region) {
    use crate::region::Region;
    let fill = egui::Color32::from_white_alpha(28);
    let stroke = egui::Stroke::new(1.0_f32, egui::Color32::from_white_alpha(180));
    match region {
        Region::Rect(r) => {
            painter.rect_filled(*r, 0.0, fill);
            painter.rect_stroke(*r, 0.0, stroke, egui::StrokeKind::Middle);
        }
        Region::Circle { center, radius } => {
            painter.circle_filled(*center, *radius, fill);
            painter.circle_stroke(*center, *radius, stroke);
        }
        Region::Polygon(pts) => {
            if pts.len() >= 2 {
                painter.add(egui::Shape::closed_line(pts.clone(), stroke));
            }
        }
        Region::Paint { path, radius } => {
            for p in path {
                painter.circle_filled(*p, *radius, egui::Color32::from_white_alpha(12));
            }
            if let Some(last) = path.last() {
                painter.circle_stroke(*last, *radius, stroke);
            }
        }
    }
}

/// Shapes as polylines: white, selected orange; the knots of a Line being drawn.
fn draw_shapes(painter: &egui::Painter, app: &LoomApp, view_proj: Mat4, viewport_rect: egui::Rect) {
    for n in app.state.scene.nodes() {
        if !app.state.is_visible(n) {
            continue;
        }
        let Some(base) = n.edit_shape() else { continue };
        let selected = app.state.selection.contains(&n.id);
        let editing = selected && app.state.selection_mode != SelectionMode::Object && n.active_entry.is_none_or(|a| n.editing_spline_entry() == Some(a));
        // A shape turned into a mesh by its stack shows the mesh, not the outline,
        // unless its splines are being edited.
        if !n.modifiers.is_empty() && !editing && app.state.scene.eval_mesh(n.id).value.mesh.face_count() > 0 {
            continue;
        }
        // Otherwise the outline is the stack's shape (Fillet/Chamfer, Trim/Extend, …),
        // or with Show End Result off the active entry's.
        let shape = if n.modifiers.is_empty() || editing {
            base
        } else {
            let v = match n.active_entry.filter(|_| app.below_end_result(n.id)) {
                Some(a) => app.state.scene.evaluated(n.id, Some(a)),
                None => app.state.scene.eval_mesh(n.id),
            };
            v.value.shape.clone().unwrap_or(base)
        };
        let world = app.state.scene.object_matrix(n.id);
        let color = if selected { egui::Color32::from_rgb(255, 150, 40) } else if n.frozen { egui::Color32::from_gray(110) } else { egui::Color32::from_gray(235) };
        let stroke = egui::Stroke::new(1.5_f32, color);
        for (si, pl) in shape.polylines().iter().enumerate() {
            let pts: Vec<Option<egui::Pos2>> = pl.iter().map(|p| project_world_to_screen(world.transform_point3(*p), view_proj, viewport_rect)).collect();
            let closed = shape.splines.get(si).is_some_and(|s| s.closed);
            let segs = if closed { pts.len() } else { pts.len().saturating_sub(1) };
            for i in 0..segs {
                if let (Some(a), Some(b)) = (pts[i], pts[(i + 1) % pts.len()]) {
                    painter.line_segment([a, b], stroke);
                }
            }
        }
        if app.line.as_ref().is_some_and(|l| l.node == n.id) {
            for s in &shape.splines {
                for k in &s.knots {
                    if let Some(sp) = project_world_to_screen(world.transform_point3(k.pos), view_proj, viewport_rect) {
                        painter.rect_filled(egui::Rect::from_center_size(sp, egui::vec2(6.0, 6.0)), 0.0, egui::Color32::WHITE);
                    }
                }
            }
        }
    }
}

/// The shape node whose outline passes within 6 px of `p`, as an index into `world_meshes`.
fn pick_shape(app: &LoomApp, p: egui::Pos2, rect: egui::Rect, view_proj: Mat4) -> Option<usize> {
    let mut best: Option<(usize, f32)> = None;
    for (i, (id, _)) in app.world_meshes().iter().enumerate() {
        let Some(n) = app.state.scene.node(*id) else { continue };
        let Some(shape) = n.object.shape() else { continue };
        let world = app.state.scene.object_matrix(*id);
        for (si, pl) in shape.polylines().iter().enumerate() {
            let pts: Vec<Option<egui::Pos2>> = pl.iter().map(|q| project_world_to_screen(world.transform_point3(*q), view_proj, rect)).collect();
            let closed = shape.splines.get(si).is_some_and(|s| s.closed);
            let segs = if closed { pts.len() } else { pts.len().saturating_sub(1) };
            for k in 0..segs {
                let (Some(a), Some(b)) = (pts[k], pts[(k + 1) % pts.len()]) else { continue };
                let ab = b - a;
                let t = if ab.length_sq() < 1e-6 { 0.0 } else { ((p - a).dot(ab) / ab.length_sq()).clamp(0.0, 1.0) };
                let d = (a + ab * t).distance(p);
                if d <= 6.0 && best.is_none_or(|(_, bd)| d < bd) {
                    best = Some((i, d));
                }
            }
        }
    }
    best.map(|(i, _)| i)
}

fn draw_mode_overlays(
    painter: &egui::Painter,
    app: &LoomApp,
    view_proj: Mat4,
    viewport_rect: egui::Rect,
) {
    let vertex_level = app.state.selection_mode == SelectionMode::Vertex;
    {
        let color = egui::Color32::from_gray(210);
        for (id, mesh) in app.world_meshes() {
            let ticks = app.state.scene.node(*id).is_some_and(|n| app.state.scene.display_of(n).vertex_ticks);
            // Vertex level shows only the edited (selected) objects' vertices.
            let edited = vertex_level && app.state.selection.contains(id);
            if !app.state.show_vertices && !edited && !ticks {
                continue;
            }
            // Preferences > Viewports: small solid squares of the vertex Size
            // (2 × Size + 1 pixels across: this build's scale), or tick marks.
            let size = app.state.prefs.vertex_size.clamp(2, 7) as f32;
            for vertex in mesh.vertices() {
                if let Some(sp) = project_world_to_screen(vertex.position, view_proj, viewport_rect) {
                    if app.state.prefs.vertex_dots {
                        painter.rect_filled(egui::Rect::from_center_size(sp, egui::Vec2::splat(size * 2.0 + 1.0)), 0.0, color);
                    } else {
                        let s = egui::Stroke::new(1.0_f32, color);
                        painter.line_segment([sp - egui::vec2(size, 0.0), sp + egui::vec2(size, 0.0)], s);
                        painter.line_segment([sp - egui::vec2(0.0, size), sp + egui::vec2(0.0, size)], s);
                    }
                }
            }
        }
    }
}

/// Editable Patch at a sub-object level: the lattice, each vertex joined to
/// its handles and the handles of an edge to each other.
fn draw_patch_lattice(painter: &egui::Painter, app: &LoomApp, view_proj: Mat4, viewport_rect: egui::Rect) {
    if app.state.selection_mode == SelectionMode::Object {
        return;
    }
    let handle = egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(230, 200, 60));
    let lattice = egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(200, 160, 40));
    for id in &app.state.selection {
        let Some(node) = app.state.scene.node(*id) else { continue };
        let Some(p) = node.edit_patch() else { continue };
        let world = app.state.scene.object_matrix(*id);
        let at = |v: glam::Vec3| project_world_to_screen(world.transform_point3(v), view_proj, viewport_rect);
        let pm = &p.patch;
        // Edges of hidden patches only are not drawn.
        let shown: std::collections::BTreeSet<(u32, u32)> = pm.patches.iter().filter(|q| !q.hidden).flat_map(|q| (0..q.v.len()).map(|k| { let (a, b) = (q.v[k], q.v[(k + 1) % q.v.len()]); (a.min(b), a.max(b)) }).collect::<Vec<_>>()).collect();
        for e in pm.edges.iter().filter(|e| shown.contains(&(e.v[0].min(e.v[1]), e.v[0].max(e.v[1])))) {
            let pts = [pm.verts[e.v[0] as usize], pm.vecs[e.vec[0] as usize], pm.vecs[e.vec[1] as usize], pm.verts[e.v[1] as usize]];
            let s: Vec<Option<egui::Pos2>> = pts.iter().map(|q| at(*q)).collect();
            for (k, stroke) in [(0, handle), (1, lattice), (2, handle)] {
                if let (Some(a), Some(b)) = (s[k], s[k + 1]) {
                    painter.line_segment([a, b], stroke);
                }
            }
            for q in [s[1], s[2]].into_iter().flatten() {
                painter.rect_filled(egui::Rect::from_center_size(q, egui::Vec2::splat(crate::spline_modes::handle_px(app))), 0.0, handle.color);
            }
        }
    }
}

fn draw_subobject_overlay(
    painter: &egui::Painter,
    app: &LoomApp,
    view_proj: Mat4,
    viewport_rect: egui::Rect,
) {
    let orange = egui::Color32::from_rgb(255, 150, 40);
    let stroke = egui::Stroke::new(2.0_f32, orange);
    for (node, id) in app.state.sub_selection.iter() {
        let Some((_, mesh)) = app.world_meshes().iter().find(|(n, _)| *n == node) else {
            continue;
        };
        match id {
            SubObjectId::Vertex(vertex_id) => {
                if let Some(pos) = mesh.vertex_position(vertex_id) {
                    if let Some(sp) = project_world_to_screen(pos, view_proj, viewport_rect) {
                        painter.circle_filled(sp, 5.0, orange);
                        painter.circle_stroke(
                            sp,
                            6.0,
                            egui::Stroke::new(1.0_f32, egui::Color32::BLACK),
                        );
                    }
                }
            }
            SubObjectId::Edge(edge_id) => {
                draw_edge_overlay(painter, mesh, edge_id, view_proj, viewport_rect, stroke)
            }
            SubObjectId::Face(face_id) => {
                if let Some(ids) = mesh.face_vertex_ids(face_id) {
                    // F2 Shade Selected Faces: red tint over the polygon.
                    if app.state.shade_selected_faces {
                        let pts: Vec<egui::Pos2> = ids
                            .iter()
                            .filter_map(|v| mesh.vertex_position(*v))
                            .filter_map(|p| project_world_to_screen(p, view_proj, viewport_rect))
                            .collect();
                        if pts.len() >= 3 {
                            painter.add(egui::Shape::convex_polygon(pts, egui::Color32::from_rgba_unmultiplied(255, 0, 0, 90), egui::Stroke::NONE));
                        }
                    }
                    // An Editable Mesh polygon's invisible edges stay undrawn.
                    let corners = mesh.face_corners(face_id).unwrap_or_default();
                    for i in 0..ids.len() {
                        if corners.get(i).is_some_and(|he| !mesh.edge_visible(*he)) {
                            continue;
                        }
                        let a = ids[i];
                        let b = ids[(i + 1) % ids.len()];
                        draw_segment_overlay(painter, mesh, a, b, view_proj, viewport_rect, stroke);
                    }
                }
            }
        }
    }
}

/// J: white corner brackets around each selected object's screen bounds.
/// Snap resolution for the pointer in a viewport: the construction plane of
/// the view, the selection excluded while a transform drag moves it.
/// Snaps on, Auto Key off, Use Transform Coordinate Center: a Rotate /
/// Scale drag turns about the snap point under the press (the reference's
/// "rotations and scales occur about the snap point").
fn set_snap_center(app: &mut LoomApp, index: usize, projection: &Projection, p: egui::Pos2) {
    app.state.snap_center = None;
    if matches!(app.state.active_tool, Tool::Rotate | Tool::Scale) && app.state.center_mode == loom_commands::CenterMode::TransformCoordinate {
        app.state.snap_center = snap_at(app, index, projection, p, None, false).map(|h| h.point);
    }
}

pub fn snap_at(app: &LoomApp, index: usize, projection: &Projection, pointer: egui::Pos2, start: Option<Vec3>, exclude_selection: bool) -> Option<loom_commands::snap::SnapHit> {
    snap_within(app, index, projection, pointer, start, exclude_selection, app.state.snaps.radius_px)
}

/// `snap_at` with the preview radius: marker shown, no snap yet.
pub fn snap_preview(app: &LoomApp, index: usize, projection: &Projection, pointer: egui::Pos2, start: Option<Vec3>, exclude_selection: bool) -> Option<loom_commands::snap::SnapHit> {
    snap_within(app, index, projection, pointer, start, exclude_selection, app.state.snaps.preview_radius_px.max(app.state.snaps.radius_px))
}

fn snap_within(app: &LoomApp, index: usize, projection: &Projection, pointer: egui::Pos2, start: Option<Vec3>, exclude_selection: bool, radius_px: f32) -> Option<loom_commands::snap::SnapHit> {
    if !app.state.snaps_on {
        return None;
    }
    let plane = app.state.construction_plane(index);
    // Moving objects: skip them and their descendants. Moving sub-objects:
    // skip only the vertices that move, so a vertex can snap to its own mesh.
    let sub_object = app.state.selection_mode != SelectionMode::Object;
    let exclude: Vec<loom_scene::NodeId> = if exclude_selection && !sub_object {
        app.state.scene.nodes().filter(|nd| app.state.selection.contains(&nd.id) || app.state.selection.iter().any(|s| app.state.scene.is_descendant(nd.id, *s))).map(|nd| nd.id).collect()
    } else {
        Vec::new()
    };
    let exclude_vertices: Vec<(loom_scene::NodeId, u32)> = if exclude_selection && sub_object {
        loom_commands::selected_vertices(&app.state).into_iter().flat_map(|(id, vs)| vs.into_iter().map(move |v| (id, v.0))).collect()
    } else {
        Vec::new()
    };
    let project = |w: Vec3| projection.screen(w).map(|p| Vec2::new(p.x, p.y));
    let q = loom_commands::snap::SnapQuery {
        pointer: Vec2::new(pointer.x, pointer.y),
        ray: projection.ray(pointer),
        project: &project,
        plane,
        start,
        exclude: &exclude,
        exclude_vertices: &exclude_vertices,
    };
    loom_commands::snap::resolve_within(&app.state, &q, radius_px)
}

/// Snap marker (shape per snap type) and the rubber band from the
/// operation's start point.
fn draw_snap_marker(painter: &egui::Painter, app: &LoomApp, hit: &loom_commands::snap::SnapHit, rubber_from: Option<egui::Pos2>) {
    use loom_commands::snap::SnapKind as K;
    let s = &app.state.snaps;
    if !s.marker_display {
        return;
    }
    let c = egui::pos2(hit.screen.x, hit.screen.y);
    let r = (s.marker_size * 0.5).max(3.0);
    let color = egui::Color32::from_rgb(s.marker_color[0], s.marker_color[1], s.marker_color[2]);
    let stroke = egui::Stroke::new(1.5_f32, color);
    match hit.kind {
        K::GridPoint => {
            painter.line_segment([egui::pos2(c.x - r, c.y), egui::pos2(c.x + r, c.y)], stroke);
            painter.line_segment([egui::pos2(c.x, c.y - r), egui::pos2(c.x, c.y + r)], stroke);
        }
        K::GridLine => {
            painter.line_segment([egui::pos2(c.x - r, c.y - r), egui::pos2(c.x + r, c.y + r)], stroke);
            painter.line_segment([egui::pos2(c.x - r, c.y + r), egui::pos2(c.x + r, c.y - r)], stroke);
        }
        K::Vertex | K::Endpoint | K::BoundingBox => {
            painter.rect_stroke(egui::Rect::from_center_size(c, egui::vec2(r * 2.0, r * 2.0)), 0.0, stroke, egui::StrokeKind::Middle);
        }
        K::Pivot => {
            painter.circle_stroke(c, r, stroke);
            painter.circle_filled(c, 2.0, color);
        }
        K::Midpoint | K::CenterFace => {
            let pts = vec![egui::pos2(c.x, c.y - r), egui::pos2(c.x + r, c.y + r), egui::pos2(c.x - r, c.y + r)];
            painter.add(egui::Shape::closed_line(pts, stroke));
        }
        K::EdgeSegment | K::Perpendicular => {
            let pts = vec![egui::pos2(c.x, c.y - r), egui::pos2(c.x + r, c.y), egui::pos2(c.x, c.y + r), egui::pos2(c.x - r, c.y)];
            painter.add(egui::Shape::closed_line(pts, stroke));
        }
        K::Face => {
            painter.rect_stroke(egui::Rect::from_center_size(c, egui::vec2(r * 2.0, r * 2.0)), 0.0, stroke, egui::StrokeKind::Middle);
            painter.line_segment([egui::pos2(c.x - r, c.y - r), egui::pos2(c.x + r, c.y + r)], stroke);
            painter.line_segment([egui::pos2(c.x - r, c.y + r), egui::pos2(c.x + r, c.y - r)], stroke);
        }
    }
    painter.text(egui::pos2(c.x + r + 4.0, c.y - r - 2.0), egui::Align2::LEFT_BOTTOM, hit.kind.label(), egui::FontId::proportional(10.0), color);
    if let (Some(from), true) = (rubber_from, s.show_rubber_band) {
        painter.line_segment([from, c], egui::Stroke::new(1.0_f32, egui::Color32::from_gray(230)));
    }
}

/// A built-in manipulator of a selected primitive (Select and Manipulate).
pub struct Manipulator {
    pub id: loom_scene::NodeId,
    pub name: &'static str,
    /// World point the handle is drawn at.
    pub handle: Vec3,
    /// World origin the handle measures from and the unit direction it moves along.
    pub origin: Vec3,
    pub dir: Vec3,
    /// Ring radius (world) for radius manipulators, None for height.
    pub ring: Option<f32>,
    /// What a drag changes.
    pub target: ManipTarget,
    /// The ring's plane, when it is not the default one round `dir`: the
    /// ring is drawn in the plane of `dir` and this axis, it is picked along
    /// its whole outline and a drag changes its radius in that plane.
    pub plane_up: Option<Vec3>,
    /// The tooltip shown while hovered (object, parameter and value);
    /// None shows the name.
    pub tip: Option<String>,
}

impl Manipulator {
    /// The ring's points (world), when it has its own plane.
    fn outline(&self) -> Option<Vec<Vec3>> {
        let (up, r) = (self.plane_up?, self.ring?);
        Some((0..=48).map(|i| {
            let t = i as f32 / 48.0 * std::f32::consts::TAU;
            self.origin + (self.dir * t.cos() + up * t.sin()) * r
        }).collect())
    }

    /// Whether screen point `pos` is over the manipulator: its handle, or
    /// anywhere on a ring of its own plane.
    pub fn hits(&self, p: &Projection, pos: egui::Pos2) -> bool {
        self.hit_distance(p, pos).is_some()
    }

    /// How far (pixels) `pos` is from the handle or the ring, when it is
    /// over the manipulator.
    pub fn hit_distance(&self, p: &Projection, pos: egui::Pos2) -> Option<f32> {
        let handle = p.screen(self.handle).map(|sp| sp.distance(pos)).filter(|d| *d <= 8.0);
        let ring = self.outline().and_then(|pts| {
            let pts: Vec<egui::Pos2> = pts.iter().filter_map(|w| p.screen(*w)).collect();
            pts.windows(2)
                .map(|w| {
                    let (a, b) = (w[0], w[1]);
                    let ab = b - a;
                    let t = ((pos - a).dot(ab) / ab.length_sq().max(1e-6)).clamp(0.0, 1.0);
                    (a + ab * t).distance(pos)
                })
                .filter(|d| *d <= 5.0)
                .min_by(f32::total_cmp)
        });
        match (handle, ring) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }
}

/// The manipulator a press at `pos` takes: the nearest one under it
/// (rings close together, such as a light's hotspot and falloff).
pub fn manipulator_at(ms: Vec<Manipulator>, p: &Projection, pos: egui::Pos2) -> Option<Manipulator> {
    ms.into_iter().filter_map(|m| m.hit_distance(p, pos).map(|d| (d, m))).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, m)| m)
}

/// What a manipulator drag changes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ManipTarget {
    /// The node's float parameter `name` (`Command::Manipulate`).
    Param,
    /// Reaction Manager, Curve off: state `state` of slave `slave` of
    /// reaction `reaction` whose master is a Position axis; `per_unit` world
    /// units per master unit. Influence: the sphere's size is the state's
    /// Influence; Value: the centre is the state's master value.
    Influence { reaction: u32, slave: u32, state: u32, per_unit: f32 },
    ReactionValue { reaction: u32, slave: u32, state: u32, per_unit: f32 },
    /// A spotlight's or directional light's Hotspot / Falloff outline at
    /// `distance` (object units) down the light; `scale` world units per
    /// object unit. Spotlights' values are cone angles, directional ones
    /// beam widths.
    LightCone { spot: bool, distance: f32, scale: f32 },
    /// Float parameter `name` of stack entry `index` of the node: a drag of
    /// one world unit changes it by `per_unit`.
    ModifierParam { index: u32, per_unit: f32 },
    /// The Swivel Angle of IK chain `chain` (HI solver): the handle turns
    /// about the chain's root-to-goal axis `axis`.
    Swivel { chain: u32, axis: Vec3 },
    /// A Plane Angle manipulator's Angle: the lever turns about its local Z
    /// (`axis`, world).
    PlaneAngle { axis: Vec3 },
    /// A Slider manipulator, in screen space: `part` 0 the value triangle,
    /// 1 the move handle, 2 the show / hide handle.
    Slider { part: u8 },
}

/// The command a manipulator drag of `delta` world units along its direction runs.
fn manipulate_command(app: &LoomApp, md: &crate::ManipDrag, delta: f32) -> Command {
    match md.target {
        ManipTarget::Param => Command::Manipulate { id: md.id.0, name: md.name.to_owned(), delta: delta as f64 },
        ManipTarget::Influence { reaction, slave, state, per_unit } => {
            // Influence 0 reaches the span of all states: the drag starts from that.
            let reach = app.state.scene.reactions.get(reaction as usize).and_then(|r| r.slaves.get(slave as usize)).map_or(0.0, |s| {
                let b = s.blend_of(state as usize).influence;
                let lo = s.states.iter().map(|p| p.0).fold(f32::INFINITY, f32::min);
                let hi = s.states.iter().map(|p| p.0).fold(f32::NEG_INFINITY, f32::max);
                if b > 0.0 { b } else if hi - lo > 1e-6 { hi - lo } else { 1.0 }
            });
            Command::SetReactionStateBlend { reaction, slave, state, strength: None, influence: Some((reach + delta / per_unit).max(1e-3)), falloff: None }
        }
        ManipTarget::ReactionValue { reaction, slave, state, per_unit } => Command::MoveReactionStates { reaction, slave, states: vec![state], master_delta: delta / per_unit, slave_delta: 0.0, value_scale: None },
        ManipTarget::LightCone { spot, distance, scale } => {
            let current = app.state.scene.node(md.id).and_then(|n| n.object.parameters().into_iter().find(|(n, _)| *n == md.name)).map_or(0.0, |(_, v)| match v {
                loom_scene::ParamValue::Float(f) => f,
                _ => 0.0,
            });
            // The outline's half size grows by the drag; the value follows it.
            let half = if spot { distance * (current.min(179.0) * 0.5).to_radians().tan() } else { current * 0.5 };
            let half = (half + delta / scale.max(1e-6)).max(1e-4);
            let value = if spot { 2.0 * (half / distance.max(1e-6)).atan().to_degrees() } else { 2.0 * half };
            Command::SetParameter { id: md.id.0, name: md.name.to_owned(), value: value as f64 }
        }
        ManipTarget::PlaneAngle { .. } => {
            let current = app.state.scene.node(md.id).and_then(|n| n.object.parameters().into_iter().find(|(n, _)| *n == "Angle")).map_or(0.0, |(_, v)| v.as_f64() as f32);
            Command::SetParameter { id: md.id.0, name: "Angle".into(), value: (current + delta) as f64 }
        }
        ManipTarget::Slider { .. } => unreachable!("sliders drag in screen space"),
        ManipTarget::Swivel { chain, .. } => {
            // `delta` is the turn in degrees about the axis.
            let current = app.state.scene.ik_chains.iter().find(|c| c.id == chain).map_or(0.0, |c| c.swivel_deg);
            Command::SetIkChainParameter { chain, name: "Swivel Angle".into(), value: (current + delta) as f64 }
        }
        ManipTarget::ModifierParam { index, per_unit } => {
            let current = app.state.scene.node(md.id).and_then(|n| n.modifiers.get(index as usize)).and_then(|s| s.modifier.parameters().into_iter().find(|(n, _)| *n == md.name)).map_or(0.0, |(_, v)| match v {
                loom_scene::ParamValue::Float(f) => f,
                _ => 0.0,
            });
            Command::SetModifierParameter { index, name: md.name.to_owned(), value: (current + delta * per_unit) as f64 }
        }
    }
}

/// Radius / height manipulators of the selected primitives: radius
/// parameters get a ring in the object's XY plane with a handle on local
/// +X, Box / Cylinder / Cone / Tube / Pyramid heights a handle on top.
/// Selected Reaction Manager slaves with Curve off whose master is a
/// Position axis get an Influence sphere per state (handle on the master
/// axis) with the Reaction Value handle at its centre.
pub fn manipulators(app: &LoomApp) -> Vec<Manipulator> {
    let mut out = Vec::new();
    for id in app.state.selection.iter().copied() {
        let Some(node) = app.state.scene.node(id) else { continue };
        let world = app.state.scene.object_matrix(id);
        let origin = world.w_axis.truncate();
        let xa = world.x_axis.truncate().normalize_or_zero();
        let za = world.z_axis.truncate().normalize_or_zero();
        let mut height = None;
        for (name, value) in node.object.parameters() {
            let loom_scene::ParamValue::Float(v) = value else { continue };
            match name {
                "Radius" | "Radius 1" | "Radius 2" => {
                    let r = world.transform_vector3(Vec3::X * v).length();
                    out.push(Manipulator { id, name, handle: origin + xa * r, origin, dir: xa, ring: Some(r), target: ManipTarget::Param, plane_up: None, tip: None });
                }
                "Height" => height = Some(v),
                _ => {}
            }
        }
        if let Some(h) = height {
            let top = world.transform_point3(Vec3::Z * h);
            out.push(Manipulator { id, name: "Height", handle: top, origin, dir: za, ring: None, target: ManipTarget::Param, plane_up: None, tip: None });
        }
        reaction_manipulators(app, id, &mut out);
        light_manipulators(app, id, &mut out);
        helper_manipulators(app, id, &mut out);
    }
    uvw_map_manipulators(app, &mut out);
    swivel_manipulators(app, &mut out);
    out
}

/// A selected Plane Angle manipulator: its lever's handle turns round the
/// pivot in the local XY plane. A selected Cone Angle manipulator: its base
/// outline widens or narrows the cone.
fn helper_manipulators(app: &LoomApp, id: loom_scene::NodeId, out: &mut Vec<Manipulator>) {
    let Some(node) = app.state.scene.node(id) else { return };
    let loom_scene::ObjectKind::Manipulator(m) = &node.object else { return };
    let world = app.state.scene.world_matrix(id);
    let tip = Some(format!("{} Angle: {:.1}", node.name, m.value.get()));
    match m.kind {
        loom_scene::ManipKind::PlaneAngle => {
            let origin = world.w_axis.truncate();
            let a = m.value.get().to_radians();
            let lever = world.transform_vector3(Vec3::new(-a.sin(), a.cos(), 0.0) * m.distance.get());
            let r = lever.length();
            if r < 1e-4 {
                return;
            }
            let axis = world.z_axis.truncate().normalize_or_zero();
            let dir = lever / r;
            out.push(Manipulator { id, name: "Angle", handle: origin + lever, origin, dir, ring: Some(r), target: ManipTarget::PlaneAngle { axis }, plane_up: Some(axis.cross(dir)), tip });
        }
        loom_scene::ManipKind::ConeAngle => {
            let d = m.distance.get().max(1e-3);
            let half = d * (m.value.get().min(179.0) * 0.5).to_radians().tan();
            let xa = world.x_axis.truncate();
            let scale = xa.length();
            let origin = world.transform_point3(Vec3::new(0.0, 0.0, -d));
            let (x, y) = (xa.normalize_or_zero(), world.y_axis.truncate().normalize_or_zero());
            out.push(Manipulator { id, name: "Angle", handle: origin + x * half * scale, origin, dir: x, ring: Some(half * scale), target: ManipTarget::LightCone { spot: true, distance: d, scale }, plane_up: Some(y), tip });
        }
        loom_scene::ManipKind::Slider => {}
    }
}

/// A Slider manipulator's screen parts in viewport `rect`: the label's
/// place, the move square, the show / hide circle's centre, the bar's ends
/// and the value triangle's tip.
pub struct SliderLayout {
    pub label: egui::Pos2,
    pub mover: egui::Rect,
    pub toggle: egui::Pos2,
    pub bar: (egui::Pos2, egui::Pos2),
    pub triangle: egui::Pos2,
}

pub fn slider_layout(m: &loom_scene::ManipHelper, rect: egui::Rect) -> SliderLayout {
    let o = rect.min + egui::vec2(m.x.get() * rect.width(), m.y.get() * rect.height());
    let row = o.y + 18.0;
    let start = o.x + 30.0;
    let (lo, hi) = (m.minimum.get(), m.maximum.get());
    let t = if (hi - lo).abs() > 1e-9 { ((m.value.get() - lo) / (hi - lo)).clamp(0.0, 1.0) } else { 0.0 };
    SliderLayout {
        label: o,
        mover: egui::Rect::from_center_size(egui::pos2(o.x + 5.0, row), egui::vec2(9.0, 9.0)),
        toggle: egui::pos2(o.x + 18.0, row),
        bar: (egui::pos2(start, row), egui::pos2(start + m.width.get(), row)),
        triangle: egui::pos2(start + t * m.width.get(), row + 2.0),
    }
}

/// The slider part under `p` (0 triangle / bar, 1 move, 2 show / hide).
pub fn slider_part(m: &loom_scene::ManipHelper, rect: egui::Rect, p: egui::Pos2) -> Option<u8> {
    let l = slider_layout(m, rect);
    if l.mover.expand(2.0).contains(p) {
        return Some(1);
    }
    if l.toggle.distance(p) <= 6.0 {
        return Some(2);
    }
    if m.hide.get() {
        return None;
    }
    let near_bar = p.x >= l.bar.0.x - 6.0 && p.x <= l.bar.1.x + 6.0 && (p.y - l.bar.0.y).abs() <= 9.0;
    near_bar.then_some(0)
}

/// The visible Slider manipulators (they show in the active viewport).
pub fn sliders(app: &LoomApp) -> Vec<(loom_scene::NodeId, loom_scene::ManipHelper)> {
    app.state
        .scene
        .nodes()
        .filter(|n| app.state.is_visible(n))
        .filter_map(|n| match &n.object {
            loom_scene::ObjectKind::Manipulator(m) if m.kind == loom_scene::ManipKind::Slider => Some((n.id, (**m).clone())),
            _ => None,
        })
        .collect()
}

fn draw_slider(painter: &egui::Painter, app: &LoomApp, id: loom_scene::NodeId, m: &loom_scene::ManipHelper, rect: egui::Rect, hover: Option<egui::Pos2>) {
    let l = slider_layout(m, rect);
    let selected = app.state.selection.contains(&id);
    let wire = app.state.scene.node(id).map_or([0, 200, 90], |n| n.wire_color);
    let base = if app.state.manipulate { egui::Color32::from_rgb(0, 200, 90) } else if selected { egui::Color32::WHITE } else { egui::Color32::from_rgb(wire[0], wire[1], wire[2]) };
    let hot = |part: u8| app.state.manipulate && (hover.is_some_and(|h| slider_part(m, rect, h) == Some(part)) || app.manip_drag.as_ref().is_some_and(|d| d.id == id && d.target == ManipTarget::Slider { part }));
    let col = |part: u8| if hot(part) { egui::Color32::from_rgb(255, 0, 0) } else { base };
    let font = egui::FontId::proportional(11.0);
    let text = if m.hide.get() { m.label.clone() } else { format!("{}  {:.2}", m.label, m.value.get()) };
    painter.text(l.label, egui::Align2::LEFT_TOP, text, font, base);
    painter.rect_stroke(l.mover, 0.0, egui::Stroke::new(1.0_f32, col(1)), egui::StrokeKind::Middle);
    painter.circle_stroke(l.toggle, 4.0, egui::Stroke::new(1.0_f32, col(2)));
    if !m.hide.get() {
        painter.line_segment([l.bar.0, l.bar.1], egui::Stroke::new(1.5_f32, base));
        let t = l.triangle;
        painter.add(egui::Shape::convex_polygon(vec![t, egui::pos2(t.x - 5.0, t.y + 8.0), egui::pos2(t.x + 5.0, t.y + 8.0)], col(0), egui::Stroke::NONE));
    }
}

/// The Swivel Angle of each HI / IK Limb solver chain whose goal is selected: a
/// handle at the chain's middle joint on a circle round the root-to-goal
/// axis; dragging it round the circle turns the solver plane.
fn swivel_manipulators(app: &LoomApp, out: &mut Vec<Manipulator>) {
    let scene = &app.state.scene;
    for chain in &scene.ik_chains {
        if !matches!(chain.solver, loom_scene::ik::IkSolver::HI | loom_scene::ik::IkSolver::Limb) || !app.state.selection.contains(&chain.goal) {
            continue;
        }
        // The joint after the root along the chain.
        let mut joint = chain.end;
        while let Some(p) = scene.node(joint).and_then(|n| n.parent) {
            if p == chain.start {
                break;
            }
            joint = p;
        }
        let root = scene.world_matrix(chain.start).w_axis.truncate();
        let goal = scene.world_matrix(chain.goal).w_axis.truncate();
        let elbow = scene.world_matrix(joint).w_axis.truncate();
        let axis = (goal - root).normalize_or_zero();
        if axis == Vec3::ZERO {
            continue;
        }
        let centre = root + axis * (elbow - root).dot(axis);
        let off = elbow - centre;
        let (dir, r) = if off.length() > 1e-3 { (off.normalize(), off.length()) } else { (axis.any_orthonormal_vector(), (goal - root).length() * 0.25) };
        let node = scene.node(chain.goal).map_or(String::new(), |n| n.name.clone());
        out.push(Manipulator {
            id: chain.goal,
            name: "Swivel Angle",
            handle: centre + dir * r,
            origin: centre,
            dir,
            ring: Some(r.max(1e-3)),
            target: ManipTarget::Swivel { chain: chain.id, axis },
            plane_up: Some(axis.cross(dir)),
            tip: Some(format!("{node} Swivel Angle: {:.1}", chain.swivel_deg)),
        });
    }
}

/// A float parameter's value for a tooltip.
fn float_of(params: Vec<(&'static str, loom_scene::ParamValue)>, name: &str) -> f32 {
    params.into_iter().find(|(n, _)| *n == name).map_or(0.0, |(_, v)| match v {
        loom_scene::ParamValue::Float(f) => f,
        _ => 0.0,
    })
}

/// A selected spotlight's or directional light's Hotspot and Falloff
/// outlines where the viewport draws them (at the target distance down the
/// light): dragging one changes its value, the two constraining each other
/// as their spinners do.
fn light_manipulators(app: &LoomApp, id: loom_scene::NodeId, out: &mut Vec<Manipulator>) {
    let scene = &app.state.scene;
    let Some(node) = scene.node(id) else { return };
    let loom_scene::ObjectKind::Light(l) = &node.object else { return };
    if !l.light_type.aims() || l.photometric.is_some() {
        return;
    }
    let spot = l.light_type == loom_scene::light::LightType::Spot;
    let world = scene.world_matrix(id);
    let distance = loom_scene::light::target_distance(scene, id).unwrap_or(loom_scene::light::DEFAULT_TARGET_DISTANCE).max(1e-3);
    let xa = world.x_axis.truncate();
    let scale = xa.length();
    let (x, y) = (xa.normalize_or_zero(), world.y_axis.truncate().normalize_or_zero());
    let origin = world.transform_point3(Vec3::new(0.0, 0.0, -distance));
    for (name, value) in [("Hotspot", l.hotspot.get()), ("Falloff", l.falloff.get())] {
        let half = if spot { distance * (value.min(179.0) * 0.5).to_radians().tan() } else { value * 0.5 };
        let r = half * scale;
        out.push(Manipulator {
            id,
            name,
            handle: origin + x * r,
            origin,
            dir: x,
            ring: Some(r),
            target: ManipTarget::LightCone { spot, distance, scale },
            plane_up: Some(y),
            tip: Some(format!("{} {name}: {value:.1}", node.name)),
        });
    }
}

/// The active UVW Map entry of the one object in the Modify panel (Planar
/// or Box, Real-World Map Size off): handles on the gizmo's width and length
/// edges change Width / Length (the edge follows the pointer), the small
/// circles beside them U Tile / V Tile (one gizmo width or length of drag
/// per tile).
fn uvw_map_manipulators(app: &LoomApp, out: &mut Vec<Manipulator>) {
    if app.state.selection.len() != 1 {
        return;
    }
    let Some(id) = app.state.selection.iter().next().copied() else { return };
    let Some(node) = app.state.scene.node(id) else { return };
    let Some(index) = node.active_entry else { return };
    let Some(slot) = node.modifiers.get(index) else { return };
    let loom_scene::Modifier::UVWMap { projection, length, width, height, real_world, gizmo, .. } = &slot.modifier else { return };
    if real_world.get() || !matches!(projection.get(), 0 | 4) {
        return;
    }
    let m = app.state.scene.object_matrix(id) * gizmo.matrix();
    let (w, l) = (width.get() * 0.5, length.get() * 0.5);
    // A box's handles sit on its top face.
    let z = if projection.get() == 4 { height.get() * 0.5 } else { 0.0 };
    let (xs, ys) = (m.x_axis.truncate().length().max(1e-6), m.y_axis.truncate().length().max(1e-6));
    let (x, y) = (m.x_axis.truncate() / xs, m.y_axis.truncate() / ys);
    let at = |p: Vec3| m.transform_point3(p);
    let index = index as u32;
    let params = slot.modifier.parameters();
    let tip = |name: &str| Some(format!("{} {name}: {:.3}", node.name, float_of(params.clone(), name)));
    // The edge moves with the pointer: the size changes by twice the drag.
    out.push(Manipulator { id, name: "Width", handle: at(Vec3::new(w, 0.0, z)), origin: at(Vec3::new(0.0, 0.0, z)), dir: x, ring: None, target: ManipTarget::ModifierParam { index, per_unit: 2.0 / xs }, plane_up: Some(y), tip: tip("Width") });
    out.push(Manipulator { id, name: "Length", handle: at(Vec3::new(0.0, l, z)), origin: at(Vec3::new(0.0, 0.0, z)), dir: y, ring: None, target: ManipTarget::ModifierParam { index, per_unit: 2.0 / ys }, plane_up: Some(x), tip: tip("Length") });
    let gap = 0.15;
    out.push(Manipulator { id, name: "U Tile", handle: at(Vec3::new(w * (1.0 + gap), -l * 0.5, z)), origin: at(Vec3::new(w, -l * 0.5, z)), dir: x, ring: None, target: ManipTarget::ModifierParam { index, per_unit: 1.0 / (width.get().max(1e-4) * xs) }, plane_up: Some(y), tip: tip("U Tile") });
    out.push(Manipulator { id, name: "V Tile", handle: at(Vec3::new(-w * 0.5, l * (1.0 + gap), z)), origin: at(Vec3::new(-w * 0.5, l, z)), dir: y, ring: None, target: ManipTarget::ModifierParam { index, per_unit: 1.0 / (length.get().max(1e-4) * ys) }, plane_up: Some(x), tip: tip("V Tile") });
}

/// The Influence and Reaction Value manipulators of slave node `id`.
fn reaction_manipulators(app: &LoomApp, id: loom_scene::NodeId, out: &mut Vec<Manipulator>) {
    let scene = &app.state.scene;
    for (ri, r) in scene.reactions.iter().enumerate() {
        let k = match r.master_param.as_str() {
            "Position X" | "Position.X" => 0,
            "Position Y" | "Position.Y" => 1,
            "Position Z" | "Position.Z" => 2,
            _ => continue,
        };
        let axis = Vec3::AXES[k];
        let Some(master) = scene.node(r.master_node) else { continue };
        let local = master.transform.position.get();
        let parent = master.parent.map_or(Mat4::IDENTITY, |p| scene.world_matrix(p));
        let dir_world = parent.transform_vector3(axis);
        let per_unit = dir_world.length();
        let dir = dir_world.normalize_or_zero();
        if per_unit < 1e-9 {
            continue;
        }
        for (si, s) in r.slaves.iter().enumerate().filter(|(_, s)| s.node == id && !s.curve) {
            let lo = s.states.iter().map(|p| p.0).fold(f32::INFINITY, f32::min);
            let hi = s.states.iter().map(|p| p.0).fold(f32::NEG_INFINITY, f32::max);
            let span = if hi - lo > 1e-6 { hi - lo } else { 1.0 };
            for (i, st) in s.states.iter().enumerate() {
                let mut p = local;
                p[k] = st.0;
                let centre = parent.transform_point3(p);
                let b = s.blend_of(i);
                let reach = if b.influence > 0.0 { b.influence } else { span } * per_unit;
                let (reaction, slave, state) = (ri as u32, si as u32, i as u32);
                out.push(Manipulator { id, name: "Influence", handle: centre + dir * reach, origin: centre, dir, ring: Some(reach), target: ManipTarget::Influence { reaction, slave, state, per_unit }, plane_up: None, tip: None });
                out.push(Manipulator { id, name: "Reaction Value", handle: centre, origin: centre, dir, ring: None, target: ManipTarget::ReactionValue { reaction, slave, state, per_unit }, plane_up: None, tip: None });
            }
        }
    }
}

fn draw_manipulator(painter: &egui::Painter, p: &Projection, m: &Manipulator, hover: Option<egui::Pos2>, dragging: bool) {
    let Some(hp) = p.screen(m.handle) else { return };
    let hot = dragging || hover.is_some_and(|h| m.hits(p, h));
    let idle = match m.target {
        ManipTarget::Param | ManipTarget::LightCone { .. } | ManipTarget::ModifierParam { .. } | ManipTarget::Swivel { .. } | ManipTarget::PlaneAngle { .. } | ManipTarget::Slider { .. } => egui::Color32::from_rgb(0, 200, 90),
        ManipTarget::Influence { .. } => egui::Color32::from_rgb(230, 210, 40),
        ManipTarget::ReactionValue { .. } => egui::Color32::from_rgb(110, 190, 255),
    };
    let color = if hot { egui::Color32::from_rgb(255, 0, 0) } else { idle };
    let tip = m.tip.as_deref().unwrap_or(m.name);
    if let Some(pts) = m.outline() {
        // A ring of its own plane (light cones): the whole outline is the handle.
        let pts: Vec<egui::Pos2> = pts.iter().filter_map(|w| p.screen(*w)).collect();
        painter.add(egui::Shape::line(pts, egui::Stroke::new(if hot { 2.0 } else { 1.0_f32 }, color)));
        if hot {
            painter.text(egui::pos2(hp.x + 8.0, hp.y - 8.0), egui::Align2::LEFT_BOTTOM, tip, egui::FontId::proportional(11.0), color);
        }
        return;
    }
    if matches!(m.target, ManipTarget::ModifierParam { .. }) {
        // UVW Map: the edges' handles are squares on the gizmo, the tiling ones small circles beside it.
        if m.name.ends_with("Tile") {
            painter.circle_stroke(hp, 4.5, egui::Stroke::new(1.5_f32, color));
        } else {
            painter.rect_filled(egui::Rect::from_center_size(hp, egui::vec2(8.0, 8.0)), 1.0, color);
        }
        if hot {
            painter.text(egui::pos2(hp.x + 8.0, hp.y - 8.0), egui::Align2::LEFT_BOTTOM, tip, egui::FontId::proportional(11.0), color);
        }
        return;
    }
    let circle = |a: Vec3, b: Vec3, r: f32| {
        let pts: Vec<egui::Pos2> = (0..=48)
            .filter_map(|i| {
                let t = i as f32 / 48.0 * std::f32::consts::TAU;
                p.screen(m.origin + (a * t.cos() + b * t.sin()) * r)
            })
            .collect();
        painter.add(egui::Shape::line(pts, egui::Stroke::new(1.0_f32, color.gamma_multiply(0.7))));
    };
    if let Some(r) = m.ring {
        let up = {
            let helper = if m.dir.z.abs() < 0.9 { Vec3::Z } else { Vec3::X };
            m.dir.cross(helper).normalize_or_zero()
        };
        circle(m.dir, up, r);
        if matches!(m.target, ManipTarget::Influence { .. }) {
            // The Influence sphere: two more great circles.
            let side = m.dir.cross(up);
            circle(m.dir, side, r);
            circle(up, side, r);
        }
    } else if let Some(o) = p.screen(m.origin).filter(|_| m.target == ManipTarget::Param) {
        painter.line_segment([o, hp], egui::Stroke::new(1.0_f32, color.gamma_multiply(0.7)));
    }
    if matches!(m.target, ManipTarget::ReactionValue { .. }) {
        painter.circle_filled(hp, 4.5, color);
    } else {
        painter.rect_filled(egui::Rect::from_center_size(hp, egui::vec2(8.0, 8.0)), 1.0, color);
    }
    if hot {
        painter.text(egui::pos2(hp.x + 8.0, hp.y - 8.0), egui::Align2::LEFT_BOTTOM, m.name, egui::FontId::proportional(11.0), color);
    }
}

/// Picking a gizmo handle also sets the Axis Constraints toolbar.
/// The gizmo handle a drag on the object body uses: the active axis constraint
/// (Rotate turns about a plane's normal; an XYZ constraint is the screen plane,
/// screen rotation or uniform scale).
fn body_drag_handle(tool: Tool, c: loom_commands::AxisConstraint) -> gizmo::Handle {
    use gizmo::{Handle as H, Plane as P};
    use loom_commands::AxisConstraint as C;
    match (tool, c) {
        (_, C::X) => H::Axis(Axis::X),
        (_, C::Y) => H::Axis(Axis::Y),
        (_, C::Z) => H::Axis(Axis::Z),
        (Tool::Rotate, C::XY) => H::Axis(Axis::Z),
        (Tool::Rotate, C::YZ) => H::Axis(Axis::X),
        (Tool::Rotate, C::ZX) => H::Axis(Axis::Y),
        (Tool::Rotate, C::XYZ) => H::Screen,
        (Tool::Scale, C::XYZ) => H::Uniform,
        (_, C::XYZ) => H::CenterBox,
        (_, C::XY) => H::Plane(P::XY),
        (_, C::YZ) => H::Plane(P::YZ),
        (_, C::ZX) => H::Plane(P::ZX),
    }
}

fn set_constraint_from_handle(app: &mut LoomApp, handle: gizmo::Handle) {
    use loom_commands::AxisConstraint as C;
    let c = match handle {
        gizmo::Handle::Axis(Axis::X) => C::X,
        gizmo::Handle::Axis(Axis::Y) => C::Y,
        gizmo::Handle::Axis(Axis::Z) => C::Z,
        gizmo::Handle::Plane(gizmo::Plane::XY) => C::XY,
        gizmo::Handle::Plane(gizmo::Plane::YZ) => C::YZ,
        gizmo::Handle::Plane(gizmo::Plane::ZX) => C::ZX,
        gizmo::Handle::Uniform | gizmo::Handle::Free => C::XYZ,
        gizmo::Handle::CenterBox | gizmo::Handle::Screen => return,
    };
    app.state.axis_constraint = c;
}

/// World boxes the selection brackets go around: each selected object's drawn
/// result (a skinned mesh as posed, not its bind-pose cage); a group head, which
/// has no mesh, gets its members' bounds.
pub(crate) fn selection_bracket_boxes(app: &LoomApp) -> Vec<(Vec3, Vec3)> {
    let bounds = |i: usize| app.world_display().get(i).filter(|m| m.vertex_count() > 0).map(|m| m.aabb());
    let drawn = |id: NodeId| app.world_meshes().iter().position(|(n, _)| *n == id).and_then(bounds);
    let mut boxes: Vec<(Vec3, Vec3)> = Vec::new();
    for id in app.state.selection.iter() {
        let Some(n) = app.state.scene.node(*id) else { continue };
        // An open group shows its pink box instead (`open_group_boxes`).
        if n.object.group_open() == Some(false) {
            let members = app.state.scene.descendants(*id).into_iter().filter_map(drawn);
            if let Some(b) = members.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))) {
                boxes.push(b);
            }
        }
        // A container's box: its helper, with Expand Bounding Box its contents too.
        if let Some(c) = &n.container {
            let world = app.state.scene.world_matrix(*id);
            let h = n.object.dummy_extents().unwrap_or(Vec3::ZERO) * 0.5;
            let corners = (0..8).map(|i| world.transform_point3(Vec3::new(if i & 1 == 0 { -h.x } else { h.x }, if i & 2 == 0 { -h.y } else { h.y }, if i & 4 == 0 { -h.z } else { h.z })));
            let helper = corners.fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |b, p| (b.0.min(p), b.1.max(p)));
            let contents = if c.expand_bounding_box { app.state.scene.descendants(*id) } else { Vec::new() };
            boxes.push(contents.into_iter().filter_map(drawn).fold(helper, |a, b| (a.0.min(b.0), a.1.max(b.1))));
        }
    }
    for (i, (id, _)) in app.world_meshes().iter().enumerate() {
        if !app.state.selection.contains(id) {
            continue;
        }
        if let Some(b) = bounds(i) {
            boxes.push(b);
        }
    }
    boxes
}

/// Group > Open: each open group's members' bounds, drawn as a pink box.
pub(crate) fn open_group_boxes(app: &LoomApp) -> Vec<(Vec3, Vec3)> {
    let drawn = |id: NodeId| app.world_meshes().iter().position(|(n, _)| *n == id).and_then(|i| app.world_display().get(i).filter(|m| m.vertex_count() > 0).map(|m| m.aabb()));
    app.state
        .scene
        .nodes()
        .filter(|n| n.object.group_open() == Some(true) && app.state.is_visible(n))
        .filter_map(|n| app.state.scene.descendants(n.id).into_iter().filter_map(drawn).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))))
        .collect()
}

/// The pink box of an open group.
pub(crate) const OPEN_GROUP_PINK: egui::Color32 = egui::Color32::from_rgb(255, 140, 200);

fn draw_open_groups(painter: &egui::Painter, app: &LoomApp, view_proj: Mat4, viewport_rect: egui::Rect) {
    let stroke = egui::Stroke::new(1.0_f32, OPEN_GROUP_PINK);
    for (mn, mx) in open_group_boxes(app) {
        let c = |i: usize| Vec3::new(if i & 1 == 0 { mn.x } else { mx.x }, if i & 2 == 0 { mn.y } else { mx.y }, if i & 4 == 0 { mn.z } else { mx.z });
        for (a, b) in [(0, 1), (2, 3), (4, 5), (6, 7), (0, 2), (1, 3), (4, 6), (5, 7), (0, 4), (1, 5), (2, 6), (3, 7)] {
            if let (Some(p), Some(q)) = (project_world_to_screen(c(a), view_proj, viewport_rect), project_world_to_screen(c(b), view_proj, viewport_rect)) {
                painter.line_segment([p, q], stroke);
            }
        }
    }
}

/// Shape Check's red boxes: where the checked shape crosses itself.
pub(crate) const SHAPE_CHECK_RED: egui::Color32 = egui::Color32::from_rgb(255, 0, 0);

fn draw_shape_check(painter: &egui::Painter, app: &LoomApp, view_proj: Mat4, viewport_rect: egui::Rect) {
    if app.state.shape_check.is_none() {
        return;
    }
    for p in crate::command_panel::utilities::shape_check_points(painter.ctx(), app) {
        if let Some(s) = project_world_to_screen(p, view_proj, viewport_rect) {
            painter.rect_stroke(egui::Rect::from_center_size(s, egui::vec2(8.0, 8.0)), 0.0, egui::Stroke::new(1.5_f32, SHAPE_CHECK_RED), egui::StrokeKind::Middle);
        }
    }
}

fn draw_selection_brackets(painter: &egui::Painter, app: &LoomApp, view_proj: Mat4, viewport_rect: egui::Rect) {
    draw_brackets(painter, &selection_bracket_boxes(app), view_proj, viewport_rect);
}

/// Preferences > Animation > Key Bracket Display: the world boxes of the
/// objects (all, selected or none) with a transform key at the current
/// frame; with Use Current Transform only the active tool's transform
/// counts (all three with the Select tool), else the Position / Rotation /
/// Scale switches. Objects without geometry (cameras, lights, helpers) get
/// a bracket around their pivot.
pub(crate) fn key_bracket_boxes(app: &LoomApp) -> Vec<(Vec3, Vec3)> {
    let p = &app.state.prefs;
    if p.key_brackets >= 2 {
        return Vec::new();
    }
    let prs = if p.key_brackets_current_transform {
        match app.state.active_tool {
            Tool::Move => [true, false, false],
            Tool::Rotate => [false, true, false],
            Tool::Scale => [false, false, true],
            Tool::Select => [true; 3],
        }
    } else {
        p.key_brackets_prs
    };
    let t = app.state.current_frame as f32;
    app.state
        .scene
        .nodes()
        .filter(|n| (p.key_brackets == 0 || app.state.selection.contains(&n.id)) && app.state.is_visible(n))
        .filter(|n| {
            let tr = &n.transform;
            (prs[0] && tr.position.has_key_at(t)) || (prs[1] && tr.rotation.has_key_at(t)) || (prs[2] && tr.scale.has_key_at(t))
        })
        .map(|n| {
            app.state.object_bounds(n.id).unwrap_or_else(|| {
                let c = app.state.scene.world_matrix(n.id).w_axis.truncate();
                (c, c)
            })
        })
        .collect()
}

/// White corner brackets around the screen rectangle of each world box.
fn draw_brackets(painter: &egui::Painter, boxes: &[(Vec3, Vec3)], view_proj: Mat4, viewport_rect: egui::Rect) {
    let stroke = egui::Stroke::new(1.0_f32, egui::Color32::WHITE);
    for &(mn, mx) in boxes {
        let mut bounds: Option<egui::Rect> = None;
        for i in 0..8 {
            let c = Vec3::new(if i & 1 == 0 { mn.x } else { mx.x }, if i & 2 == 0 { mn.y } else { mx.y }, if i & 4 == 0 { mn.z } else { mx.z });
            if let Some(sp) = project_world_to_screen(c, view_proj, viewport_rect) {
                bounds = Some(bounds.map_or(egui::Rect::from_min_max(sp, sp), |b| b.union(egui::Rect::from_min_max(sp, sp))));
            }
        }
        let Some(b) = bounds else { continue };
        let b = b.expand(4.0);
        let l = (b.width().min(b.height()) * 0.25).clamp(4.0, 12.0);
        for (corner, dx, dy) in [(b.left_top(), 1.0, 1.0), (b.right_top(), -1.0, 1.0), (b.left_bottom(), 1.0, -1.0), (b.right_bottom(), -1.0, -1.0)] {
            painter.line_segment([corner, corner + egui::vec2(dx * l, 0.0)], stroke);
            painter.line_segment([corner, corner + egui::vec2(0.0, dy * l)], stroke);
        }
    }
}

/// Safe frames: the render live area (default 4:3 output) with the action-
/// safe (90 %) and title-safe (80 %) regions.
/// The selection's motion paths: a line through every frame, white frame
/// ticks, red key boxes (white when selected), the current frame in yellow.
/// The objects whose trajectories show: the selection while Show
/// Trajectories (or the Motion panel's Trajectories mode) is on, plus every
/// visible object with the Trajectory display property.
fn trajectory_nodes(app: &LoomApp) -> Vec<loom_scene::NodeId> {
    let mut ids: Vec<loom_scene::NodeId> = if app.state.show_trajectories || app.motion_trajectories || app.state.trajectory_keys { app.state.selection.iter().copied().collect() } else { Vec::new() };
    for n in app.state.scene.nodes() {
        if app.state.scene.display_of(n).trajectory && app.state.is_visible(n) && !ids.contains(&n.id) {
            ids.push(n.id);
        }
    }
    ids
}

fn draw_trajectories(painter: &egui::Painter, app: &LoomApp, view_proj: glam::Mat4, rect: egui::Rect) {
    let frame = app.state.current_frame;
    for id in &trajectory_nodes(app) {
        let Some((pts, keys)) = loom_commands::motion::trajectory(&app.state, *id) else { continue };
        let screen: Vec<Option<egui::Pos2>> = pts.iter().map(|(_, p)| project_world_to_screen(*p, view_proj, rect)).collect();
        for w in screen.windows(2) {
            if let (Some(a), Some(b)) = (w[0], w[1]) {
                painter.line_segment([a, b], egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(220, 220, 220)));
            }
        }
        for ((f, _), s) in pts.iter().zip(&screen) {
            let Some(s) = s else { continue };
            if keys.contains(f) {
                let sel = app.state.trajectory_keys && app.state.trajectory_selected.contains(f);
                let r = egui::Rect::from_center_size(*s, egui::vec2(7.0, 7.0));
                painter.rect_filled(r, 0.0, if sel { egui::Color32::WHITE } else { egui::Color32::from_rgb(220, 40, 40) });
                if app.state.show_key_times {
                    painter.text(*s + egui::vec2(6.0, -6.0), egui::Align2::LEFT_BOTTOM, f.to_string(), egui::FontId::proportional(11.0), egui::Color32::WHITE);
                }
            } else {
                painter.circle_filled(*s, 1.5, egui::Color32::WHITE);
            }
            if *f == frame {
                painter.circle_stroke(*s, 5.0, egui::Stroke::new(1.5_f32, egui::Color32::YELLOW));
            }
        }
    }
}

/// The frames Show Ghosting draws, with true for those before the current one.
pub(crate) fn ghost_frames(app: &LoomApp) -> Vec<(i32, bool)> {
    let p = &app.state.prefs;
    let f = app.state.current_frame;
    let mut out = Vec::new();
    for k in 1..=p.ghost_frames.max(1) as i32 {
        let d = k * p.ghost_nth.max(1) as i32;
        if p.ghost_mode != 1 {
            out.push((f - d, true));
        }
        if p.ghost_mode != 0 {
            out.push((f + d, false));
        }
    }
    out
}

/// Show Ghosting: each selected object's wireframe at the ghost frames,
/// yellow before the current frame and cyan after it.
fn draw_ghosts(painter: &egui::Painter, app: &LoomApp, view_proj: glam::Mat4, rect: egui::Rect) {
    if !app.state.show_ghosting {
        return;
    }
    let scene = &app.state.scene;
    for id in &app.state.selection {
        for (f, before) in ghost_frames(app) {
            let color = if before { egui::Color32::from_rgb(230, 220, 40) } else { egui::Color32::from_rgb(40, 210, 230) };
            let (edges, m) = scene.at_time(f as f32, || (scene.eval_mesh(*id).value.mesh.unique_edges(), scene.object_matrix(*id)));
            for (a, b) in edges {
                if let (Some(a), Some(b)) = (project_world_to_screen(m.transform_point3(a), view_proj, rect), project_world_to_screen(m.transform_point3(b), view_proj, rect)) {
                    painter.line_segment([a, b], egui::Stroke::new(1.0_f32, color));
                }
            }
            if app.state.prefs.ghost_frame_numbers {
                if let Some(s) = project_world_to_screen(m.w_axis.truncate(), view_proj, rect) {
                    painter.text(s, egui::Align2::LEFT_BOTTOM, f.to_string(), egui::FontId::proportional(11.0), color);
                }
            }
        }
    }
}

/// xView: the flagged sub-objects in green, and in the active view the
/// test's name and result at the bottom (or top, Display On Top).
fn draw_xview(painter: &egui::Painter, app: &LoomApp, index: usize, view_proj: glam::Mat4, rect: egui::Rect, eye: Vec3) {
    let Some(test) = app.state.xview.test else { return };
    let (hits, message) = loom_commands::xview::results(&app.state, Some(eye));
    let green = egui::Color32::from_rgb(40, 230, 60);
    let scr = |p: Vec3| project_world_to_screen(p, view_proj, rect);
    for h in &hits {
        let Some(n) = app.state.scene.node(h.node) else { continue };
        let mesh = n.cage_mesh();
        let m = app.state.scene.object_matrix(h.node);
        for i in &h.items {
            match h.kind {
                loom_commands::xview::XViewKind::Vertices => {
                    if let Some(p) = mesh.vertices().get(*i as usize).and_then(|v| scr(m.transform_point3(v.position))) {
                        painter.rect_filled(egui::Rect::from_center_size(p, egui::vec2(5.0, 5.0)), 0.0, green);
                    }
                }
                loom_commands::xview::XViewKind::Edges => {
                    if let Some((a, b)) = mesh.edge_vertices(loom_mesh::HalfEdgeId(*i)) {
                        if let (Some(a), Some(b)) = (mesh.vertex_position(a).and_then(|p| scr(m.transform_point3(p))), mesh.vertex_position(b).and_then(|p| scr(m.transform_point3(p)))) {
                            painter.line_segment([a, b], egui::Stroke::new(2.0_f32, green));
                        }
                    }
                }
                loom_commands::xview::XViewKind::Faces => {
                    if let Some(pts) = mesh.face_positions(loom_mesh::FaceId(*i)) {
                        let s: Vec<egui::Pos2> = pts.iter().filter_map(|p| scr(m.transform_point3(*p))).collect();
                        if s.len() == pts.len() && s.len() >= 3 {
                            painter.add(egui::Shape::convex_polygon(s, green.gamma_multiply(0.45), egui::Stroke::new(1.0_f32, green)));
                        }
                    }
                }
            }
        }
    }
    if index == app.state.active_viewport {
        let text = format!("{}: {}", test.label(), message);
        let (pos, align) = if app.state.xview.display_on_top { (rect.center_top() + egui::vec2(0.0, 22.0), egui::Align2::CENTER_TOP) } else { (rect.center_bottom() - egui::vec2(0.0, 8.0), egui::Align2::CENTER_BOTTOM) };
        painter.text(pos, align, text, egui::FontId::proportional(13.0), green);
    }
}

/// The trajectory key frame under a screen point, if any.
fn trajectory_hit(app: &LoomApp, view_proj: glam::Mat4, rect: egui::Rect, p: egui::Pos2) -> Option<i32> {
    for id in &app.state.selection {
        let Some((pts, keys)) = loom_commands::motion::trajectory(&app.state, *id) else { continue };
        for (f, w) in &pts {
            if keys.contains(f) && project_world_to_screen(*w, view_proj, rect).is_some_and(|s| s.distance(p) < 6.0) {
                return Some(*f);
            }
        }
    }
    None
}

/// Link Display > Display Links: a link from each such visible object's
/// pivot to its parent's pivot, in the object colour, with a diamond at the
/// child end (a plain line with Preferences > Draw Links as Lines).
fn draw_links(painter: &egui::Painter, app: &LoomApp, view_proj: glam::Mat4, rect: egui::Rect) {
    let scene = &app.state.scene;
    for n in scene.nodes().filter(|n| n.display.display_links && app.state.is_visible(n)) {
        let Some(parent) = n.parent else { continue };
        let child = scene.world_matrix(n.id).w_axis.truncate();
        let to = scene.world_matrix(parent).w_axis.truncate();
        let (Some(a), Some(b)) = (project_world_to_screen(child, view_proj, rect), project_world_to_screen(to, view_proj, rect)) else { continue };
        let c = n.wire_color;
        let color = if app.state.selection.contains(&n.id) { egui::Color32::WHITE } else { egui::Color32::from_rgb(c[0], c[1], c[2]) };
        painter.line_segment([a, b], egui::Stroke::new(1.5_f32, color));
        if app.state.prefs.links_as_lines {
            continue;
        }
        let d = 4.0;
        painter.add(egui::Shape::convex_polygon(vec![a + egui::vec2(0.0, -d), a + egui::vec2(d, 0.0), a + egui::vec2(0.0, d), a + egui::vec2(-d, 0.0)], egui::Color32::TRANSPARENT, egui::Stroke::new(1.0_f32, color)));
    }
}

/// Polygon, triangle, edge and vertex counts of what the viewports draw:
/// every visible object, or only the selected ones.
pub(crate) fn statistics_counts(app: &LoomApp, selection_only: bool) -> [usize; 4] {
    let mut c = [0usize; 4];
    for (i, (id, _)) in app.world_meshes().iter().enumerate() {
        if selection_only && !app.state.selection.contains(id) {
            continue;
        }
        let m = app.drawn_mesh(i);
        for f in 0..m.face_count() {
            if let Some(v) = m.face_vertex_ids(FaceId(f as u32)) {
                c[0] += 1;
                c[1] += v.len().saturating_sub(2);
            }
        }
        c[2] += m.unique_edges().len();
        c[3] += m.vertex_count();
    }
    c
}

/// Show Statistics (7): the counts the Statistics panel picks, for Total,
/// Selection or both, and the frame rate, under the viewport labels.
fn draw_statistics(painter: &egui::Painter, app: &LoomApp, rect: egui::Rect, dt: f32) {
    use loom_commands::display::StatisticsScope;
    let s = app.state.display.statistics;
    let mut columns: Vec<(&str, [usize; 4])> = Vec::new();
    if s.scope != StatisticsScope::Selection {
        columns.push(("Total", statistics_counts(app, false)));
    }
    if s.scope != StatisticsScope::Total {
        columns.push(("Selected", statistics_counts(app, true)));
    }
    let group = |n: usize| {
        let d = n.to_string();
        let mut out = String::new();
        for (i, ch) in d.chars().enumerate() {
            if i > 0 && (d.len() - i).is_multiple_of(3) {
                out.push(',');
            }
            out.push(ch);
        }
        out
    };
    let mut rows: Vec<(String, Vec<String>)> = vec![(String::new(), columns.iter().map(|c| c.0.to_owned()).collect())];
    for (on, label, k) in [(s.polygons, "Polys:", 0), (s.triangles, "Tris:", 1), (s.edges, "Edges:", 2), (s.vertices, "Verts:", 3)] {
        if on {
            rows.push((label.to_owned(), columns.iter().map(|c| group(c.1[k])).collect()));
        }
    }
    if s.fps {
        rows.push(("FPS:".to_owned(), vec![if dt > 0.0 { format!("{:.3}", 1.0 / dt) } else { "-".to_owned() }]));
    }
    let font = egui::FontId::monospace(12.0);
    let color = app.color("Viewport Statistics Text");
    let top = rect.top() + 24.0;
    for (r, (label, values)) in rows.iter().enumerate() {
        let y = top + r as f32 * 15.0;
        painter.text(egui::pos2(rect.left() + 10.0, y), egui::Align2::LEFT_TOP, label, font.clone(), color);
        for (c, v) in values.iter().enumerate() {
            painter.text(egui::pos2(rect.left() + 130.0 + c as f32 * 90.0, y), egui::Align2::RIGHT_TOP, v, font.clone(), color);
        }
    }
}

/// The live area: the render output's image aspect fitted into the viewport.
pub(crate) fn safe_frame_live_area(app: &LoomApp, rect: egui::Rect) -> egui::Rect {
    let aspect = app.state.scene.render.image_aspect().max(0.01);
    let (w, h) = if rect.width() / rect.height() > aspect { (rect.height() * aspect, rect.height()) } else { (rect.width(), rect.width() / aspect) };
    egui::Rect::from_center_size(rect.center(), egui::vec2(w, h))
}

/// Safe Frames: Live Area (render aspect), Action / Title / User Safe
/// frames (percent smaller than the live area) and the 12-Field Grid.
fn draw_safe_frames(painter: &egui::Painter, app: &LoomApp, rect: egui::Rect) {
    let s = app.state.display.safe_frames;
    let live = safe_frame_live_area(app, rect);
    let (w, h) = (live.width(), live.height());
    let frame = |pct: [f32; 2]| live.shrink2(egui::vec2(w * pct[0] / 200.0, h * pct[1] / 200.0));
    let stroke = |c: [u8; 3]| egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(c[0], c[1], c[2]));
    // Preferences > Mask Viewport to Safe Region: what lies outside the live area is masked.
    if app.state.prefs.mask_to_safe_region {
        let mask = egui::Color32::from_black_alpha(200);
        for r in [
            egui::Rect::from_min_max(rect.min, egui::pos2(rect.max.x, live.min.y)),
            egui::Rect::from_min_max(egui::pos2(rect.min.x, live.max.y), rect.max),
            egui::Rect::from_min_max(egui::pos2(rect.min.x, live.min.y), egui::pos2(live.min.x, live.max.y)),
            egui::Rect::from_min_max(egui::pos2(live.max.x, live.min.y), egui::pos2(rect.max.x, live.max.y)),
        ] {
            if r.width() > 0.0 && r.height() > 0.0 {
                painter.rect_filled(r, 0.0, mask);
            }
        }
    }
    if s.live_area {
        painter.rect_stroke(live, 0.0, stroke([255, 230, 0]), egui::StrokeKind::Middle);
    }
    if s.action_safe {
        painter.rect_stroke(frame(s.action), 0.0, stroke([90, 200, 255]), egui::StrokeKind::Middle);
    }
    if s.title_safe {
        painter.rect_stroke(frame(s.title), 0.0, stroke([255, 150, 60]), egui::StrokeKind::Middle);
    }
    if s.user_safe {
        painter.rect_stroke(frame(s.user), 0.0, stroke([230, 90, 230]), egui::StrokeKind::Middle);
    }
    if s.grid {
        let (cols, rows) = if s.grid_4x3 { (4, 3) } else { (12, 9) };
        let st = egui::Stroke::new(1.0_f32, egui::Color32::from_gray(150));
        for i in 1..cols {
            let x = live.left() + w * i as f32 / cols as f32;
            painter.line_segment([egui::pos2(x, live.top()), egui::pos2(x, live.bottom())], st);
        }
        for i in 1..rows {
            let y = live.top() + h * i as f32 / rows as f32;
            painter.line_segment([egui::pos2(live.left(), y), egui::pos2(live.right(), y)], st);
        }
    }
}

/// The soft selection gradient: red (1) → orange → yellow → blue (0).
fn soft_color(w: f32) -> egui::Color32 {
    let w = w.clamp(0.0, 1.0);
    let lerp = |a: [f32; 3], b: [f32; 3], t: f32| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
    let c = if w > 0.66 { lerp([255.0, 160.0, 0.0], [255.0, 0.0, 0.0], (w - 0.66) / 0.34) } else if w > 0.33 { lerp([255.0, 255.0, 0.0], [255.0, 160.0, 0.0], (w - 0.33) / 0.33) } else { lerp([60.0, 90.0, 255.0], [255.0, 255.0, 0.0], w / 0.33) };
    egui::Color32::from_rgb(c[0] as u8, c[1] as u8, c[2] as u8)
}

/// Soft Selection weights: vertex dots (and faces with Shaded Face Toggle)
/// coloured by weight.
fn draw_soft_selection(painter: &egui::Painter, app: &LoomApp, view_proj: Mat4, rect: egui::Rect) {
    if app.state.selection_mode == SelectionMode::Object {
        return;
    }
    for (id, mesh) in app.world_meshes() {
        let on = app.state.scene.node(*id).and_then(|n| n.edit_poly()).is_some_and(|p| p.soft.on);
        if !on {
            continue;
        }
        let w = app.state.soft_weights(*id);
        if w.len() != mesh.vertex_count() {
            continue;
        }
        if app.state.soft_shaded_faces {
            for (fi, _) in mesh.faces().iter().enumerate() {
                let Some(ids) = mesh.face_vertex_ids(FaceId(fi as u32)) else { continue };
                let avg = ids.iter().map(|v| w[v.0 as usize]).sum::<f32>() / ids.len().max(1) as f32;
                if avg <= 0.0 {
                    continue;
                }
                let pts: Vec<egui::Pos2> = ids.iter().filter_map(|v| mesh.vertex_position(*v)).filter_map(|p| project_world_to_screen(p, view_proj, rect)).collect();
                if pts.len() >= 3 {
                    painter.add(egui::Shape::convex_polygon(pts, soft_color(avg).gamma_multiply(0.45), egui::Stroke::NONE));
                }
            }
        }
        for (i, v) in mesh.vertices().iter().enumerate() {
            if w[i] <= 0.0 || w[i] >= 1.0 {
                continue;
            }
            if let Some(sp) = project_world_to_screen(v.position, view_proj, rect) {
                painter.circle_filled(sp, 4.0, soft_color(w[i]));
            }
        }
    }
}

/// One sub-object outline / dot in a colour.
fn draw_sub_object(painter: &egui::Painter, mesh: &Mesh, id: SubObjectId, view_proj: Mat4, rect: egui::Rect, color: egui::Color32) {
    let stroke = egui::Stroke::new(2.0_f32, color);
    match id {
        SubObjectId::Vertex(v) => {
            if let Some(sp) = mesh.vertex_position(v).and_then(|p| project_world_to_screen(p, view_proj, rect)) {
                painter.circle_filled(sp, 5.0, color);
            }
        }
        SubObjectId::Edge(e) => draw_edge_overlay(painter, mesh, e, view_proj, rect, stroke),
        SubObjectId::Face(f) => {
            if let Some(ids) = mesh.face_vertex_ids(f) {
                for i in 0..ids.len() {
                    draw_segment_overlay(painter, mesh, ids[i], ids[(i + 1) % ids.len()], view_proj, rect, stroke);
                }
            }
        }
    }
}

fn draw_edge_overlay(
    painter: &egui::Painter,
    mesh: &Mesh,
    edge_id: HalfEdgeId,
    view_proj: Mat4,
    viewport_rect: egui::Rect,
    stroke: egui::Stroke,
) {
    if let Some((a, b)) = mesh.edge_vertices(edge_id) {
        draw_segment_overlay(painter, mesh, a, b, view_proj, viewport_rect, stroke);
    }
}

fn draw_segment_overlay(
    painter: &egui::Painter,
    mesh: &Mesh,
    a: VertexId,
    b: VertexId,
    view_proj: Mat4,
    viewport_rect: egui::Rect,
    stroke: egui::Stroke,
) {
    let Some(a) = mesh.vertex_position(a) else {
        return;
    };
    let Some(b) = mesh.vertex_position(b) else {
        return;
    };
    let Some(sa) = project_world_to_screen(a, view_proj, viewport_rect) else {
        return;
    };
    let Some(sb) = project_world_to_screen(b, view_proj, viewport_rect) else {
        return;
    };
    painter.line_segment([sa, sb], stroke);
}

/// Project a world-space point through view*proj into egui screen pixels.
/// Returns `None` if the point is behind the camera (w <= 0).
pub(crate) fn project_world_to_screen(
    world: Vec3,
    view_proj: Mat4,
    viewport_rect: egui::Rect,
) -> Option<egui::Pos2> {
    let clip = view_proj * glam::Vec4::new(world.x, world.y, world.z, 1.0);
    if clip.w <= 1e-6 {
        return None;
    }
    let ndc_x = clip.x / clip.w;
    let ndc_y = clip.y / clip.w;
    let sx = viewport_rect.min.x + (ndc_x + 1.0) * 0.5 * viewport_rect.width();
    let sy = viewport_rect.min.y + (1.0 - ndc_y) * 0.5 * viewport_rect.height();
    Some(egui::Pos2::new(sx, sy))
}

fn distance_to_segment(p: egui::Pos2, a: egui::Pos2, b: egui::Pos2) -> f32 {
    let p = Vec2::new(p.x, p.y);
    let a = Vec2::new(a.x, a.y);
    let b = Vec2::new(b.x, b.y);
    let ab = b - a;
    let denom = ab.length_squared();
    if denom <= f32::EPSILON {
        return p.distance(a);
    }
    let t = ((p - a).dot(ab) / denom).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

pub(crate) fn ray_triangle(origin: Vec3, dir: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Option<f32> {
    let eps = 1e-6;
    let edge1 = b - a;
    let edge2 = c - a;
    let h = dir.cross(edge2);
    let det = edge1.dot(h);
    if det.abs() < eps {
        return None;
    }
    let inv_det = 1.0 / det;
    let s = origin - a;
    let u = inv_det * s.dot(h);
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = s.cross(edge1);
    let v = inv_det * dir.dot(q);
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = inv_det * edge2.dot(q);
    (t > eps).then_some(t)
}

/// Perspective background: dark at the top, where the viewport labels sit,
/// lighter toward the bottom (Customize User Interface > Colors).
fn draw_background_gradient(painter: &egui::Painter, rect: egui::Rect, top: egui::Color32, bottom: egui::Color32) {
    let mut mesh = egui::Mesh::default();
    for (pos, color) in [(rect.left_top(), top), (rect.right_top(), top), (rect.right_bottom(), bottom), (rect.left_bottom(), bottom)] {
        mesh.colored_vertex(pos, color);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(egui::Shape::mesh(mesh));
}

/// Viewport Clipping's extent tick marks.
pub(crate) const CLIP_TICK: egui::Color32 = egui::Color32::from_rgb(235, 235, 140);

/// Viewport Clipping's slider on the viewport's right edge: the top arrow is
/// the far plane, the bottom one the near plane, over the eye-to-scene range.
fn clip_slider(ui: &mut egui::Ui, painter: &egui::Painter, app: &mut LoomApp, index: usize, rect: egui::Rect) {
    let track = egui::Rect::from_min_max(egui::pos2(rect.right() - 16.0, rect.top() + 140.0), egui::pos2(rect.right() - 6.0, rect.bottom() - 16.0));
    if track.height() < 40.0 {
        return;
    }
    let vp = &app.state.viewports[index];
    let eye = app.camera_for(index).orbit.eye_position();
    // Range: from the eye to the far side of the scene (or a bit past the target).
    // The nearest and farthest scene-extent corners from the eye.
    let extent = app.state.scene_bounds().map(|(lo, hi)| {
        (0..8).map(|i| Vec3::new(if i & 1 == 0 { lo.x } else { hi.x }, if i & 2 == 0 { lo.y } else { hi.y }, if i & 4 == 0 { lo.z } else { hi.z }).distance(eye)).fold((f32::MAX, 0.0_f32), |(a, b), d| (a.min(d), b.max(d)))
    });
    let range = extent.map_or(0.0, |e| e.1).max(vp.camera.distance * 2.0).max(vp.clip.0 + 1.0);
    let y_of = |d: f32| track.bottom() - (d / range).clamp(0.0, 1.0) * track.height();
    let d_of = |y: f32| ((track.bottom() - y) / track.height()).clamp(0.0, 1.0) * range;
    let (near, far) = vp.clip;
    painter.rect_filled(egui::Rect::from_center_size(track.center(), egui::vec2(2.0, track.height())), 0.0, egui::Color32::from_gray(150));
    // Tick marks: where the scene's extents lie on the range.
    if let Some((a, b)) = extent {
        for d in [a, b] {
            let y = y_of(d);
            painter.line_segment([egui::pos2(track.left() - 2.0, y), egui::pos2(track.right() + 2.0, y)], egui::Stroke::new(1.0_f32, CLIP_TICK));
        }
    }
    let arrow = |y: f32, up: bool, hot: bool| {
        let (x0, x1) = (track.left(), track.right());
        let tip = if up { y - 6.0 } else { y + 6.0 };
        let c = if hot { egui::Color32::from_rgb(255, 210, 60) } else { egui::Color32::from_gray(220) };
        painter.add(egui::Shape::convex_polygon(vec![egui::pos2(x0, y), egui::pos2(x1, y), egui::pos2((x0 + x1) * 0.5, tip)], c, egui::Stroke::new(1.0_f32, egui::Color32::BLACK)));
    };
    let mut changed = None;
    for (which, d) in [(1usize, far), (0usize, near)] {
        let y = y_of(d.min(range));
        let hit = egui::Rect::from_center_size(egui::pos2(track.center().x, y), egui::vec2(18.0, 14.0));
        let r = ui.interact(hit, ui.id().with(("clip_slider", index, which)), egui::Sense::drag());
        if r.dragged() {
            if let Some(p) = r.interact_pointer_pos() {
                changed = Some((which, d_of(p.y)));
            }
        }
        arrow(y, which == 1, r.hovered() || r.dragged());
    }
    if let Some((which, d)) = changed {
        let (n, f) = if which == 0 { (d.min(far - 1e-3), far) } else { (near, d.max(near + 1e-3)) };
        let _ = app.dispatch(Command::SetViewportClipping { index: Some(index as u32), near: n, far: f });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn point_segment_distance_hits_segment_body() {
        let p = egui::Pos2::new(5.0, 3.0);
        let a = egui::Pos2::new(0.0, 0.0);
        let b = egui::Pos2::new(10.0, 0.0);
        assert!((distance_to_segment(p, a, b) - 3.0).abs() < 1e-5);
    }

    #[test]
    fn ray_triangle_hits_front_face() {
        let t = ray_triangle(
            Vec3::new(0.25, 0.25, 1.0),
            -Vec3::Z,
            Vec3::ZERO,
            Vec3::X,
            Vec3::Y,
        );
        assert!(t.is_some_and(|t| (t - 1.0).abs() < 1e-5));
    }
}
