//! A small curve graph (Skin Morph's soft selection and Custom Falloff):
//! a Move / Insert toolbar, points dragged in the graph, a right-click on a
//! point deletes it. The curve runs straight between its points.

use eframe::egui;

const POINT: f32 = 6.0;
/// A Bezier handle's length on screen, either side of its point.
const HANDLE: f32 = 24.0;

/// The slope a Bezier point takes without a handle of its own: between its
/// neighbours (an end point's: its segment's), as `LensCurves::at_curve`.
fn auto_slope(points: &[[f32; 2]], j: usize) -> f32 {
    let a = points[j.saturating_sub(1)];
    let b = points[(j + 1).min(points.len() - 1)];
    if (b[0] - a[0]).abs() > 1e-6 {
        (b[1] - a[1]) / (b[0] - a[0])
    } else {
        0.0
    }
}

/// Draws the graph of `points` (x and y in 0..1) and returns the edited
/// points when an edit finishes (a drag released, an inserted or deleted point).
pub fn show(ui: &mut egui::Ui, id_salt: &str, points: &[[f32; 2]]) -> Option<Vec<[f32; 2]>> {
    let id = ui.id().with(("curve_graph", id_salt));
    let insert_id = id.with("insert");
    let mut insert: bool = ui.ctx().data(|d| d.get_temp(insert_id)).unwrap_or(false);
    ui.horizontal(|ui| {
        if ui.selectable_label(!insert, "Move").on_hover_text("Drag points in the graph").clicked() {
            insert = false;
        }
        if ui.selectable_label(insert, "Insert").on_hover_text("Click in the graph to add a point").clicked() {
            insert = true;
        }
    });
    ui.ctx().data_mut(|d| d.insert_temp(insert_id, insert));
    let width = ui.available_width().clamp(120.0, 220.0);
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 90.0), egui::Sense::click_and_drag());
    let inner = rect.shrink(4.0);
    let to_screen = |p: [f32; 2]| egui::pos2(inner.left() + p[0] * inner.width(), inner.bottom() - p[1].clamp(-0.1, 1.1) * inner.height());
    let to_graph = |s: egui::Pos2| [((s.x - inner.left()) / inner.width()).clamp(0.0, 1.0), ((inner.bottom() - s.y) / inner.height()).clamp(0.0, 1.0)];
    // The points being dragged live in memory until the release.
    let drag_id = id.with("drag");
    let mut dragging: Option<(usize, Vec<[f32; 2]>)> = ui.ctx().data(|d| d.get_temp(drag_id));
    let shown: Vec<[f32; 2]> = dragging.as_ref().map(|d| d.1.clone()).unwrap_or_else(|| points.to_vec());
    let nearest = |pos: egui::Pos2| shown.iter().enumerate().map(|(i, p)| (i, to_screen(*p).distance(pos))).filter(|(_, d)| *d <= POINT + 2.0).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(i, _)| i);
    let mut result = None;
    if response.drag_started() && !insert {
        if let Some(i) = response.interact_pointer_pos().and_then(nearest) {
            dragging = Some((i, shown.clone()));
        }
    }
    if let (Some((i, pts)), Some(pos)) = (dragging.as_mut(), response.interact_pointer_pos()) {
        let mut g = to_graph(pos);
        let last = pts.len() - 1;
        // The ends stay at x 0 and 1; inner points stay between their neighbours.
        g[0] = if *i == 0 { 0.0 } else if *i == last { 1.0 } else { g[0].clamp(pts[*i - 1][0], pts[*i + 1][0]) };
        pts[*i] = g;
    }
    if response.drag_stopped() {
        if let Some((_, pts)) = dragging.take() {
            result = Some(pts);
        }
    }
    if response.clicked() && insert {
        if let Some(pos) = response.interact_pointer_pos() {
            let mut pts = shown.clone();
            pts.push(to_graph(pos));
            pts.sort_by(|a, b| a[0].total_cmp(&b[0]));
            result = Some(pts);
        }
    }
    if response.secondary_clicked() {
        if let Some(i) = response.interact_pointer_pos().and_then(nearest) {
            if i != 0 && i != shown.len() - 1 {
                let mut pts = shown.clone();
                pts.remove(i);
                result = Some(pts);
            }
        }
    }
    ui.ctx().data_mut(|d| match &dragging {
        Some(v) => d.insert_temp(drag_id, v.clone()),
        None => d.remove::<(usize, Vec<[f32; 2]>)>(drag_id),
    });
    let painter = ui.painter_at(rect);
    let visuals = ui.visuals();
    painter.rect_filled(rect, 2.0, visuals.extreme_bg_color);
    let grid = egui::Stroke::new(1.0_f32, visuals.widgets.noninteractive.bg_stroke.color);
    for k in 1..4 {
        let t = k as f32 / 4.0;
        painter.line_segment([to_screen([t, 0.0]), to_screen([t, 1.0])], grid);
        painter.line_segment([to_screen([0.0, t]), to_screen([1.0, t])], grid);
    }
    let curve: Vec<egui::Pos2> = shown.iter().map(|p| to_screen(*p)).collect();
    painter.add(egui::Shape::line(curve.clone(), egui::Stroke::new(1.5_f32, egui::Color32::from_rgb(230, 230, 230))));
    for (i, c) in curve.iter().enumerate() {
        let active = dragging.as_ref().is_some_and(|d| d.0 == i);
        painter.rect_filled(egui::Rect::from_center_size(*c, egui::vec2(POINT, POINT)), 0.0, if active { egui::Color32::from_rgb(255, 255, 255) } else { egui::Color32::from_rgb(240, 200, 60) });
    }
    if dragging.is_some() {
        ui.ctx().request_repaint();
    }
    result
}

/// What a drag in the curve dialog's graph does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Tool {
    /// Move: 0 any direction, 1 horizontally only, 2 vertically only.
    #[default]
    Move,
    MoveHorizontal,
    MoveVertical,
    ScalePoint,
    AddCorner,
    AddBezier,
    Pan,
    ZoomHorizontally,
    ZoomVertically,
    Zoom,
    ZoomRegion,
}

/// The curve dialog's state between frames: the tool, the selected points,
/// the part of the graph shown (x and y ranges) and a drag in progress.
#[derive(Debug, Clone)]
struct DialogState {
    tool: Tool,
    selected: Vec<usize>,
    view: [f32; 4],
    /// The pointer where the drag started, the points and view then.
    drag: Option<(egui::Pos2, Vec<[f32; 2]>, [f32; 4])>,
    /// A Bezier point whose handle is being dragged, and its slope so far.
    handle: Option<(usize, f32)>,
}

impl Default for DialogState {
    fn default() -> Self {
        Self { tool: Tool::Move, selected: Vec::new(), view: [-0.05, 1.05, -0.1, 1.1], drag: None, handle: None }
    }
}

/// A lens effect curve dialog (Radial Falloff, Circular Falloff, Radial
/// Size): the toolbar's Move (flyout: any direction, horizontal, vertical),
/// Scale Point, Add Point (flyout: Corner or Bezier Point) and Delete Point;
/// the graph, where a click selects a point (Ctrl adds) and the tool drags;
/// the status bar's Horizontal / Vertical Position of the selected point,
/// Pan, Zoom Extents (all, horizontal, vertical), Zoom Horizontally /
/// Vertically, Zoom and Zoom Region. A selected Bezier point shows its two
/// handles (in line); dragging either sets the slope the curve passes
/// through the point with. Returns the edited points, their Bezier flags and
/// handle slopes when an edit finishes.
pub fn show_dialog(ui: &mut egui::Ui, id_salt: &str, points: &[[f32; 2]], bezier: &[bool], slopes: &[Option<f32>]) -> Option<(Vec<[f32; 2]>, Vec<bool>, Vec<Option<f32>>)> {
    let id = ui.id().with(("curve_dialog", id_salt));
    let mut st: DialogState = ui.ctx().data(|d| d.get_temp(id)).unwrap_or_default();
    let flags: Vec<bool> = (0..points.len()).map(|i| bezier.get(i).copied().unwrap_or(false)).collect();
    let mut handles: Vec<Option<f32>> = (0..points.len()).map(|i| slopes.get(i).copied().flatten()).collect();
    st.selected.retain(|i| *i < points.len());
    // The curve changed under a handle drag (undo, another element's curve): drop it.
    if st.handle.is_some_and(|(i, _)| i >= points.len() || !flags[i]) {
        st.handle = None;
    }
    let mut result: Option<(Vec<[f32; 2]>, Vec<bool>, Vec<Option<f32>>)> = None;
    let tool_button = |ui: &mut egui::Ui, st: &mut DialogState, label: &str, tool: Tool, tip: &str| {
        if ui.selectable_label(st.tool == tool, label).on_hover_text(tip).clicked() {
            st.tool = tool;
        }
    };
    ui.horizontal(|ui| {
        let move_label = match st.tool {
            Tool::MoveHorizontal => "Move Horizontal",
            Tool::MoveVertical => "Move Vertical",
            _ => "Move",
        };
        let on = matches!(st.tool, Tool::Move | Tool::MoveHorizontal | Tool::MoveVertical);
        if ui.selectable_label(on, move_label).on_hover_text("Move the selected points").clicked() && !on {
            st.tool = Tool::Move;
        }
        ui.menu_button(crate::icons::DOWN, |ui| {
            for (label, t) in [("Move", Tool::Move), ("Move Horizontal", Tool::MoveHorizontal), ("Move Vertical", Tool::MoveVertical)] {
                if ui.button(label).clicked() {
                    st.tool = t;
                    ui.close_menu();
                }
            }
        });
        tool_button(ui, &mut st, "Scale Point", Tool::ScalePoint, "Drag up or down to scale the selected points vertically");
        let add_label = if st.tool == Tool::AddBezier { "Add Bezier Point" } else { "Add Corner Point" };
        let on = matches!(st.tool, Tool::AddCorner | Tool::AddBezier);
        if ui.selectable_label(on, add_label).on_hover_text("Click in the graph to add a point").clicked() && !on {
            st.tool = Tool::AddCorner;
        }
        ui.menu_button(format!("{} ", crate::icons::DOWN), |ui| {
            for (label, t) in [("Add Corner Point", Tool::AddCorner), ("Add Bezier Point", Tool::AddBezier)] {
                if ui.button(label).clicked() {
                    st.tool = t;
                    ui.close_menu();
                }
            }
        });
        let deletable: Vec<usize> = st.selected.iter().copied().filter(|i| *i != 0 && *i + 1 != points.len()).collect();
        if ui.add_enabled(!deletable.is_empty(), egui::Button::new("Delete Point")).on_hover_text("Delete the selected points (not the ends)").clicked() {
            let (mut pts, mut fl, mut hs) = (Vec::new(), Vec::new(), Vec::new());
            for (i, p) in points.iter().enumerate() {
                if !deletable.contains(&i) {
                    pts.push(*p);
                    fl.push(flags[i]);
                    hs.push(handles[i]);
                }
            }
            st.selected.clear();
            result = Some((pts, fl, hs));
        }
    });
    let width = ui.available_width().clamp(260.0, 420.0);
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 160.0), egui::Sense::click_and_drag());
    let inner = rect.shrink(4.0);
    let [x0, x1, y0, y1] = st.view;
    let to_screen = |p: [f32; 2]| egui::pos2(inner.left() + (p[0] - x0) / (x1 - x0) * inner.width(), inner.bottom() - (p[1] - y0) / (y1 - y0) * inner.height());
    let to_graph = |s: egui::Pos2| [x0 + (s.x - inner.left()) / inner.width() * (x1 - x0), y0 + (inner.bottom() - s.y) / inner.height() * (y1 - y0)];
    let nearest = |pts: &[[f32; 2]], pos: egui::Pos2| pts.iter().enumerate().map(|(i, p)| (i, to_screen(*p).distance(pos))).filter(|(_, d)| *d <= POINT + 2.0).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(i, _)| i);
    let ctrl = ui.input(|i| i.modifiers.ctrl);
    let pointer = response.interact_pointer_pos();
    let moving = matches!(st.tool, Tool::Move | Tool::MoveHorizontal | Tool::MoveVertical | Tool::ScalePoint);
    // A selected Bezier point's handle ends: the slope through the point, a
    // fixed length either side on screen.
    let slope_of = |i: usize| handles[i].unwrap_or_else(|| auto_slope(points, i));
    let handle_ends = |i: usize, s: f32| -> [egui::Pos2; 2] {
        let c = to_screen(points[i]);
        let d = egui::vec2(inner.width() / (x1 - x0), -s * inner.height() / (y1 - y0)).normalized() * HANDLE;
        [c - d, c + d]
    };
    let on_handle = |p: egui::Pos2| st.selected.iter().copied().filter(|i| flags[*i]).find(|i| handle_ends(*i, slope_of(*i)).iter().any(|e| e.distance(p) <= POINT));
    if response.drag_started() {
        // From where the button went down, not where the drag was recognised.
        if let Some(p) = ui.input(|i| i.pointer.press_origin()).or(pointer) {
            if let Some(i) = on_handle(p).filter(|_| moving) {
                st.handle = Some((i, slope_of(i)));
            } else if moving {
                if let Some(i) = nearest(points, p) {
                    if !st.selected.contains(&i) {
                        if !ctrl {
                            st.selected.clear();
                        }
                        st.selected.push(i);
                    }
                }
            }
            if st.handle.is_none() {
                st.drag = Some((p, points.to_vec(), st.view));
            }
        }
    }
    // A handle follows the pointer: the slope from the point to it.
    if let (Some((i, _)), Some(p)) = (st.handle, pointer) {
        let (c, g) = (points[i], to_graph(p));
        if (g[0] - c[0]).abs() > 1e-4 {
            st.handle = Some((i, (g[1] - c[1]) / (g[0] - c[0])));
        }
    }
    if response.drag_stopped() {
        if let Some((i, s)) = st.handle.take() {
            let mut hs = handles.clone();
            hs[i] = Some(s);
            result = Some((points.to_vec(), flags.clone(), hs));
        }
    }
    if let Some((i, s)) = st.handle {
        handles[i] = Some(s);
    }
    let mut shown: Vec<[f32; 2]> = points.to_vec();
    if let (Some((from, start_pts, start_view)), Some(p)) = (st.drag.clone(), pointer) {
        let d = p - from;
        let [a0, a1, b0, b1] = start_view;
        let (gx, gy) = (d.x / inner.width() * (a1 - a0), -d.y / inner.height() * (b1 - b0));
        let last = start_pts.len() - 1;
        match st.tool {
            Tool::Move | Tool::MoveHorizontal | Tool::MoveVertical | Tool::ScalePoint => {
                for &i in &st.selected {
                    let mut q = start_pts[i];
                    match st.tool {
                        Tool::ScalePoint => q[1] = (q[1] * (1.0 - d.y / 100.0)).clamp(0.0, 1.0),
                        _ => {
                            if st.tool != Tool::MoveVertical {
                                q[0] += gx;
                            }
                            if st.tool != Tool::MoveHorizontal {
                                q[1] = (q[1] + gy).clamp(0.0, 1.0);
                            }
                        }
                    }
                    // The ends stay at x 0 and 1; inner points between their neighbours.
                    q[0] = if i == 0 { 0.0 } else if i == last { 1.0 } else { q[0].clamp(start_pts[i - 1][0], start_pts[i + 1][0]) };
                    shown[i] = q;
                }
            }
            Tool::Pan => st.view = [a0 - gx, a1 - gx, b0 - gy, b1 - gy],
            Tool::ZoomHorizontally | Tool::ZoomVertically | Tool::Zoom => {
                // Dragging up or right zooms in, about the middle of the graph.
                let k = (-(d.x - d.y) / 200.0).exp();
                let (cx, hx, cy, hy) = ((a0 + a1) / 2.0, (a1 - a0) / 2.0, (b0 + b1) / 2.0, (b1 - b0) / 2.0);
                let (hx, hy) = match st.tool {
                    Tool::ZoomHorizontally => (hx * k, hy),
                    Tool::ZoomVertically => (hx, hy * k),
                    _ => (hx * k, hy * k),
                };
                st.view = [cx - hx, cx + hx, cy - hy, cy + hy];
            }
            _ => {}
        }
    }
    if response.drag_stopped() {
        if let Some((from, start_pts, start_view)) = st.drag.take() {
            if moving && shown != start_pts {
                result = Some((shown.clone(), flags.clone(), handles.clone()));
            }
            if st.tool == Tool::ZoomRegion {
                if let Some(p) = pointer {
                    st.view = start_view;
                    let (a, b) = (to_graph(from), to_graph(p));
                    if (a[0] - b[0]).abs() > 1e-3 && (a[1] - b[1]).abs() > 1e-3 {
                        st.view = [a[0].min(b[0]), a[0].max(b[0]), a[1].min(b[1]), a[1].max(b[1])];
                    }
                }
            }
        }
    }
    if response.clicked() {
        if let Some(p) = pointer {
            match st.tool {
                Tool::AddCorner | Tool::AddBezier => {
                    let g = to_graph(p);
                    if g[0] > 0.0 && g[0] < 1.0 {
                        let at = points.iter().position(|q| q[0] > g[0]).unwrap_or(points.len());
                        let (mut pts, mut fl, mut hs) = (points.to_vec(), flags.clone(), handles.clone());
                        pts.insert(at, [g[0], g[1].clamp(0.0, 1.0)]);
                        fl.insert(at, st.tool == Tool::AddBezier);
                        hs.insert(at, None);
                        st.selected = vec![at];
                        result = Some((pts, fl, hs));
                    }
                }
                _ => match nearest(points, p) {
                    Some(i) if ctrl => {
                        if let Some(k) = st.selected.iter().position(|s| *s == i) {
                            st.selected.remove(k);
                        } else {
                            st.selected.push(i);
                        }
                    }
                    Some(i) => st.selected = vec![i],
                    None if !ctrl => st.selected.clear(),
                    None => {}
                },
            }
        }
    }
    // The graph.
    let painter = ui.painter_at(rect);
    let visuals = ui.visuals();
    painter.rect_filled(rect, 2.0, visuals.extreme_bg_color);
    let grid = egui::Stroke::new(1.0_f32, visuals.widgets.noninteractive.bg_stroke.color);
    for k in 0..=4 {
        let t = k as f32 / 4.0;
        painter.line_segment([to_screen([t, y0]), to_screen([t, y1])], grid);
        painter.line_segment([to_screen([x0, t]), to_screen([x1, t])], grid);
    }
    let steps = 96;
    let line: Vec<egui::Pos2> = (0..=steps).map(|k| {
        let x = k as f32 / steps as f32;
        to_screen([x, loom_scene::environment::LensCurves::at_curve(&shown, &flags, &handles, x)])
    }).collect();
    painter.add(egui::Shape::line(line, egui::Stroke::new(1.5_f32, egui::Color32::from_rgb(230, 230, 230))));
    for (i, q) in shown.iter().enumerate() {
        let c = to_screen(*q);
        let col = if st.selected.contains(&i) { egui::Color32::WHITE } else { egui::Color32::from_rgb(240, 200, 60) };
        if flags[i] && st.selected.contains(&i) {
            // The handles of a selected Bezier point.
            let ends = handle_ends(i, handles[i].unwrap_or_else(|| auto_slope(&shown, i)));
            painter.line_segment(ends, egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(120, 200, 255)));
            for e in ends {
                painter.circle_stroke(e, POINT / 2.0, egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(120, 200, 255)));
            }
        }
        if flags[i] {
            painter.circle_filled(c, POINT / 2.0 + 0.5, col);
        } else {
            painter.rect_filled(egui::Rect::from_center_size(c, egui::vec2(POINT, POINT)), 0.0, col);
        }
    }
    if let (Tool::ZoomRegion, Some((from, _, _)), Some(p)) = (st.tool, &st.drag, pointer) {
        painter.rect_stroke(egui::Rect::from_two_pos(*from, p), 0.0, egui::Stroke::new(1.0_f32, egui::Color32::WHITE), egui::StrokeKind::Inside);
    }
    // The status bar.
    ui.horizontal(|ui| {
        let sel = st.selected.first().copied().filter(|_| st.selected.len() == 1);
        let (mut h, mut v) = sel.map(|i| (points[i][0], points[i][1])).unwrap_or((0.0, 0.0));
        let last = points.len() - 1;
        ui.add_enabled_ui(sel.is_some_and(|i| i != 0 && i != last), |ui| {
            if ui.add(crate::spinner::spin(&mut h, 0.0..=1.0).speed(0.005)).on_hover_text("Horizontal Position").changed() {
                if let Some(i) = sel {
                    let mut pts = points.to_vec();
                    pts[i][0] = h.clamp(points[i - 1][0], points[i + 1][0]);
                    result = Some((pts, flags.clone(), handles.clone()));
                }
            }
        });
        ui.add_enabled_ui(sel.is_some(), |ui| {
            if ui.add(crate::spinner::spin(&mut v, 0.0..=1.0).speed(0.005)).on_hover_text("Vertical Position").changed() {
                if let Some(i) = sel {
                    let mut pts = points.to_vec();
                    pts[i][1] = v;
                    result = Some((pts, flags.clone(), handles.clone()));
                }
            }
        });
        tool_button(ui, &mut st, "Pan", Tool::Pan, "Drag to pan the graph");
        let ys: Vec<f32> = (0..=64).map(|k| loom_scene::environment::LensCurves::at_curve(points, &flags, &handles, k as f32 / 64.0)).collect();
        let (lo, hi) = ys.iter().fold((f32::MAX, f32::MIN), |(a, b), y| (a.min(*y), b.max(*y)));
        let (lo, hi) = if hi - lo < 0.1 { (lo - 0.05, hi + 0.05) } else { (lo, hi) };
        let pad = |a: f32, b: f32| ((b - a) * 0.05).max(0.01);
        if ui.button("Zoom Extents").on_hover_text("Fit the whole curve").clicked() {
            st.view = [-0.05, 1.05, lo - pad(lo, hi), hi + pad(lo, hi)];
        }
        if ui.button("Zoom Horizontal Extents").on_hover_text("Fit the curve's length").clicked() {
            st.view[0] = -0.05;
            st.view[1] = 1.05;
        }
        if ui.button("Zoom Vertical Extents").on_hover_text("Fit the curve's height").clicked() {
            st.view[2] = lo - pad(lo, hi);
            st.view[3] = hi + pad(lo, hi);
        }
    });
    ui.horizontal(|ui| {
        tool_button(ui, &mut st, "Zoom Horizontally", Tool::ZoomHorizontally, "Drag to scale the graph's width");
        tool_button(ui, &mut st, "Zoom Vertically", Tool::ZoomVertically, "Drag to scale the graph's height");
        tool_button(ui, &mut st, "Zoom", Tool::Zoom, "Drag to zoom the graph in or out");
        tool_button(ui, &mut st, "Zoom Region", Tool::ZoomRegion, "Drag a region to fill the graph");
    });
    if st.drag.is_some() {
        ui.ctx().request_repaint();
    }
    ui.ctx().data_mut(|d| d.insert_temp(id, st));
    result
}
