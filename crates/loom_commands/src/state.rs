//! Everything a command can touch. UI-only state (gizmo drags, pointer
//! positions) lives in `loom_ui::LoomApp`, not here.

use glam::Vec3;
use loom_input::OrbitCamera;
use loom_mesh::{FaceId, HalfEdgeId, VertexId};
use crate::viewport::{default_kinds, Dialog, HideCategories, LayoutSplits, NavMode, Viewport, ViewportLayout};
use loom_scene::{Node, NodeId, ObjectKind, Scene, UndoStack};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SelectionMode {
    Object,
    Vertex,
    Edge,
    /// Open edges only (Editable Poly > Border).
    Border,
    /// Polygons (the level is called "Polygon").
    Face,
    /// Connected groups of polygons (Editable Poly > Element).
    Element,
}

impl SelectionMode {
    /// Editable Poly sub-object levels in order (keys 1–5).
    pub const ALL: [SelectionMode; 5] = [
        SelectionMode::Vertex,
        SelectionMode::Edge,
        SelectionMode::Border,
        SelectionMode::Face,
        SelectionMode::Element,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SelectionMode::Object => "Object",
            SelectionMode::Vertex => "Vertex",
            SelectionMode::Edge => "Edge",
            SelectionMode::Border => "Border",
            SelectionMode::Face => "Polygon",
            SelectionMode::Element => "Element",
        }
    }

    /// Which id kind this level selects.
    pub fn is_edge_level(self) -> bool {
        matches!(self, SelectionMode::Edge | SelectionMode::Border)
    }

    pub fn is_face_level(self) -> bool {
        matches!(self, SelectionMode::Face | SelectionMode::Element)
    }
}

/// The base object's sub-object levels as the modifier stack lists them under
/// its `+`, with the selection mode each one enters. Empty for objects without
/// levels (parametric primitives and shapes).
pub fn base_sub_levels(object: &loom_scene::ObjectKind) -> Vec<(&'static str, SelectionMode)> {
    match object {
        loom_scene::ObjectKind::EditablePoly(_) => SelectionMode::ALL.iter().map(|m| (m.label(), *m)).collect(),
        // Face and Polygon both select faces (Polygon takes whole polygons).
        loom_scene::ObjectKind::EditableMesh(_) => MESH_LEVELS.to_vec(),
        // Vertex and Handle both pick lattice points (Handle the handles).
        loom_scene::ObjectKind::EditablePatch(_) => PATCH_LEVELS.to_vec(),
        loom_scene::ObjectKind::EditableSpline(_) => vec![("Vertex", SelectionMode::Vertex), ("Segment", SelectionMode::Edge), ("Spline", SelectionMode::Face)],
        _ => Vec::new(),
    }
}

/// Editable Mesh / Edit Mesh sub-object levels with their selection modes.
pub const MESH_LEVELS: [(&str, SelectionMode); 5] =
    [("Vertex", SelectionMode::Vertex), ("Edge", SelectionMode::Edge), ("Face", SelectionMode::Face), ("Polygon", SelectionMode::Face), ("Element", SelectionMode::Element)];

/// Editable Patch / Edit Patch sub-object levels with their selection modes.
pub const PATCH_LEVELS: [(&str, SelectionMode); 5] =
    [("Vertex", SelectionMode::Vertex), ("Handle", SelectionMode::Vertex), ("Edge", SelectionMode::Edge), ("Patch", SelectionMode::Face), ("Element", SelectionMode::Element)];

/// A named sub-object selection in the copy buffer: its name, the level it
/// was copied at (`handles`: a patch's Handle level) and its ids.
#[derive(Debug, Clone, PartialEq)]
pub struct NamedSubBuffer {
    pub name: String,
    pub mode: SelectionMode,
    pub handles: bool,
    pub ids: Vec<SubObjectId>,
}

/// Editable Mesh / Editable Patch rollout settings, and which of two levels
/// sharing a selection mode is active.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MeshPatchSettings {
    /// Editable Mesh at the Face mode is at its Polygon level (a click takes the polygon).
    pub polygon_level: bool,
    /// Editable Patch at the Vertex mode is at its Handle level.
    pub handle_level: bool,
    /// Selection > Ignore Visible Edges (Polygon level): polygons by Planar Thresh.
    pub ignore_visible_edges: bool,
    /// Selection > Planar Thresh (degrees).
    pub planar_thresh: f32,
    /// Surface Properties (Edge) > Auto Edge Threshold (degrees).
    pub auto_edge_threshold: f32,
    pub auto_edge_mode: loom_mesh::tri_mesh::AutoEdgeMode,
    /// Edit Geometry > Explode angle (degrees).
    pub explode_angle: f32,
    /// Edit Geometry > Explode to Objects (else to Elements).
    pub explode_to_objects: bool,
    /// Edit Geometry > Tessellate Tension (percent).
    pub tension: f32,
    /// Edit Geometry > Tessellate by Face-Center (else by Edge).
    pub face_center: bool,
    /// Edit Geometry > Extrude amount.
    pub extrude: f32,
    /// Edit Geometry > Bevel outline amount.
    pub outline: f32,
    /// Editable Patch > Geometry > Extrude & Bevel: Extrusion.
    pub patch_extrude: f32,
    /// Editable Patch > Geometry > Extrude & Bevel: Outlining.
    pub patch_outline: f32,
    /// Editable Patch > Geometry > Weld Threshold.
    pub patch_weld_threshold: f32,
    /// Editable Patch > Surface > Relax Value.
    pub relax_amount: f32,
    /// Editable Patch > Surface > Iterations.
    pub relax_iterations: u32,
    /// Editable Patch > Surface > Keep Boundary Points Fixed.
    pub relax_keep_boundary: bool,
    /// Editable Patch > Selection > Filter (Vertex level): vertices and
    /// vectors (handles) can be picked; never both off.
    pub filter_vertices: bool,
    pub filter_vectors: bool,
    /// Editable Patch > Weld > Target: the pixels spinner (how near the
    /// pointer must be to the target vertex).
    pub patch_target_pixels: f32,
    /// Editable Patch > Tangent > Copy Length / Paste Length.
    pub patch_tangent_length: bool,
    /// Editable Patch > Tangent > Copy: the copied handle (its vector from its vertex).
    #[serde(skip)]
    pub patch_tangent: Option<[f32; 3]>,
    /// Editable Patch > Detach > Reorient.
    pub patch_detach_reorient: bool,
    /// Editable Patch > Attach > Reorient.
    pub patch_attach_reorient: bool,
    /// Editable Patch > Create: the corners clicked so far (object, existing
    /// vertex or world point).
    #[serde(skip)]
    pub patch_create: Vec<(u64, Option<u32>, [f32; 3])>,
    /// Editable Patch > Geometry > Subdivide > Propagate.
    pub patch_propagate: bool,
    /// Editable Patch > Extrude & Bevel > Bevel Smoothing: Start and Finish.
    pub patch_bevel_start: loom_mesh::patch::BevelSmoothing,
    pub patch_bevel_finish: loom_mesh::patch::BevelSmoothing,
}

impl Default for MeshPatchSettings {
    fn default() -> Self {
        Self {
            polygon_level: false,
            handle_level: false,
            ignore_visible_edges: false,
            planar_thresh: 45.0,
            auto_edge_threshold: 24.0,
            auto_edge_mode: Default::default(),
            explode_angle: 24.0,
            explode_to_objects: true,
            tension: 25.0,
            face_center: false,
            extrude: 10.0,
            outline: 0.0,
            patch_extrude: 10.0,
            patch_outline: 0.0,
            patch_weld_threshold: 0.1,
            relax_amount: 0.5,
            relax_iterations: 1,
            relax_keep_boundary: true,
            filter_vertices: true,
            filter_vectors: true,
            patch_target_pixels: 4.0,
            patch_tangent_length: false,
            patch_tangent: None,
            patch_detach_reorient: false,
            patch_attach_reorient: false,
            patch_create: Vec::new(),
            patch_propagate: true,
            patch_bevel_start: loom_mesh::patch::BevelSmoothing::Linear,
            patch_bevel_finish: loom_mesh::patch::BevelSmoothing::Linear,
        }
    }
}

/// Paint Soft Selection brush.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SoftPaint {
    Paint,
    Blur,
    Revert,
}

/// Selection rollout > Preview Selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum PreviewSelect {
    #[default]
    Off,
    SubObj,
    Multi,
}

impl PreviewSelect {
    pub fn next(self) -> Self {
        match self {
            PreviewSelect::Off => PreviewSelect::SubObj,
            PreviewSelect::SubObj => PreviewSelect::Multi,
            PreviewSelect::Multi => PreviewSelect::Off,
        }
    }
}

/// Purpose of the Select From Scene dialog when opened by a "by Name" button.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum DialogPurpose {
    #[default]
    Select,
    Hide,
    Unhide,
    Freeze,
    Unfreeze,
    /// Editable Poly > Attach List.
    Attach,
    /// Skin > Bones > Add.
    SkinAddBones,
    /// Select By Name while Select and Link is on: the Select Parent dialog.
    LinkParent,
    /// Select By Name while Group > Attach is on: the Attach To Group dialog.
    GroupAttach,
}

/// A one-shot viewport pick mode (Display panel "by Hit" buttons, Select and Link).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PickMode {
    /// Boolean > Pick Operand B.
    BooleanOperandB,
    /// ProBoolean > Start Picking.
    ProBooleanOperand,
    /// Loft > Get Path.
    LoftGetPath,
    /// Loft > Get Shape.
    LoftGetShape,
    /// Editable Spline > Attach: click a shape.
    SplineAttach,
    /// Editable Spline > Refine: click a segment to add a knot.
    SplineRefine,
    /// Editable Spline > Insert: click a segment, the new knot follows the mouse.
    SplineInsert,
    /// Editable Spline > Fillet / Chamfer: drag on a selected vertex.
    SplineFillet,
    SplineChamfer,
    /// Editable Poly > Extrude Along Spline: click a shape.
    ExtrudeAlongSpline,
    /// Editable Patch > Weld > Target: drag a vertex onto another.
    PatchWeldTarget,
    /// Editable Patch > Bind: drag an edge-based vertex onto an edge.
    PatchBind,
    /// Editable Patch > Create (Patch / Element): click the new patch's corners.
    PatchCreate,
    /// Editable Patch > Tangent > Copy / Paste: click a handle end.
    PatchTangentCopy,
    PatchTangentPaste,
    /// Editable Patch > Flip Normal Mode: click a patch to turn it over.
    PatchFlipNormal,
    HideByHit,
    FreezeByHit,
    UnfreezeByHit,
    /// Edit > Select By > Color: the next clicked object gives the colour.
    SelectByColor,
    /// Utilities > Shape Check > Pick Object.
    ShapeCheck,
    /// Reaction Manager: the next clicked object offers its tracks.
    ReactionTrack,
    /// Spring controller > Springs > Add: each clicked object becomes a spring.
    SpringAdd,
    /// Select and Link: the next clicked object becomes the selection's parent.
    Link,
    /// Material Editor > Pick Material From Object: the eyedropper.
    PickMaterial,
    /// Align (Alt+A): pick the target object, then the Align dialog opens.
    AlignTarget,
    /// Quick Align (Shift+A): pick the target object.
    QuickAlignTarget,
    /// Normal Align (Alt+N): pick a face on the source, then on the target.
    NormalAlignSource,
    NormalAlignTarget,
    /// Align Camera: pick a face; the selected camera looks down its normal.
    AlignCamera,
    /// Light Include/Exclude tool > Assign to Light: the light the selected
    /// objects are included in or excluded from.
    LightInclExclAssign,
    /// Light Include/Exclude tool > Choose Light: the light the list shows.
    LightInclExclChoose,
    /// Unwrap UVW > Point To Point Edge Selection: first and next vertex.
    SeamPointA,
    SeamPointB,
    /// Edit UVWs > Target Weld: the tv to weld, then its target.
    TvTargetWeldSource,
    TvTargetWeldTarget,
    /// UVW Map > Normal Align: pick a face.
    UvwMapNormal,
    /// UVW Map > Acquire: pick the object to copy from.
    UvwMapAcquire,
    /// UVW Map > Region Fit: first and second corner.
    UvwMapRegionA,
    UvwMapRegionB,
    /// Spacing Tool > Pick Points: first and second point.
    SpacingPointA,
    SpacingPointB,
    /// Target Weld: pick the vertex to move, then the vertex to weld it onto.
    TargetWeldSource,
    TargetWeldTarget,
    /// Insert Vertex: clicks land on an edge or inside a polygon.
    InsertVertex,
    /// Edit Triangulation: two vertices of one polygon.
    EditTriangulationA,
    EditTriangulationB,
    /// Create (polygon level): vertices in order.
    CreatePolygon,
    /// Create (vertex level): a world point per click.
    CreateVertex,
    /// Hinge From Edge: the next edge pick is the hinge.
    HingeEdge,
    /// Attach: the next clicked object joins the selected poly.
    AttachObject,
    /// QuickSlice: two points.
    QuickSliceA,
    QuickSliceB,
    /// Cut: start and end surface points.
    CutA,
    CutB,
    /// Swift Loop: each click on an edge inserts a loop across its ring.
    SwiftLoop,
    /// Bridge Edges > Pick Edge 1 / Pick Edge 2: the next edge pick.
    BridgeEdge1,
    BridgeEdge2,
    /// Attach to Group: the next clicked group takes the selection.
    GroupAttach,
    /// Linked XForm / Preserve: the next clicked object is the control / original.
    ModifierNode,
    /// Editable Spline > Trim / Extend / Cross Insert / Bind: a click in the viewport (Pick Point).
    SplineTrim,
    SplineExtend,
    SplineCrossInsert,
    SplineBind,
    /// Trim/Extend modifier > Pick Locations: each click trims or extends there.
    TrimExtendModifier,
    /// Unwrap UVW > Spline Map: the next clicked shape is the mapping spline.
    UnwrapSplineMap,
    /// Animation > Constraints / Motion panel Add … Target: the clicked object is the target.
    Constraint(crate::motion::ConstraintPick),
    /// Reference Coordinate System > Pick: the clicked object's axes become the system.
    CoordSystem,
    /// XRef Scenes dialog > Bind: the clicked object becomes the parent of `AppState::xref_bind`.
    XrefBind,
    /// Working Pivot > Place Pivot To: View (a point in the screen plane) / Surface.
    WorkingPivotView,
    WorkingPivotSurface,
    /// Protractor > Pick Object 1 / 2: the clicked object.
    ProtractorObject(u8),
    /// Biped Structure > Xtras > Pick Parent: the clicked part becomes the tail's parent.
    BipedXtraParent,
    /// Biped Footstep Creation > Create Footsteps (append): each click places a footstep.
    BipedFootstep,
    /// Tools > Measure Distance: first and second point.
    MeasureDistanceA,
    MeasureDistanceB,
    /// Clone and Align > Pick: each clicked object joins the destinations.
    CloneAlignDestination,
    /// Place Highlight: drag over a surface.
    PlaceHighlight,
    /// Spacing Tool > Pick Path: the clicked shape is the path.
    SpacingPath,
    /// Skin Morph > Pick Bone: each clicked bone joins the list.
    SkinMorphBone,
    /// Skin Morph > External Mesh: the clicked object becomes the current morph's target.
    SkinMorphExternal,
    /// Skin Wrap > Add: each clicked object becomes a control object.
    SkinWrapControl,
}

/// Paint Deformation brushes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PaintMode {
    PushPull,
    Relax,
    Revert,
}

/// Tessellate > Operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum TessKind {
    Edge,
    #[default]
    Face,
}

/// Edit Geometry > Constraints.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum PolyConstraint {
    #[default]
    None,
    Edges,
    Faces,
    Normals,
}

/// Hierarchy > Working Pivot: the scene's one working pivot (world space).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct WorkingPivot {
    pub origin: Vec3,
    pub rotation: glam::Quat,
}

/// Transform manager settings put aside while a Working Pivot mode is on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SavedManagers {
    pub coord_by_tool: [CoordSystem; 4],
    pub center_by_tool: [(CenterMode, CenterMode); 4],
    pub center: (CenterMode, CenterMode),
    pub tool: Tool,
}

/// The Slice Plane gizmo (world space).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SlicePlane {
    pub origin: Vec3,
    pub rotation: glam::Quat,
    /// Half-size of the drawn square.
    pub size: f32,
}

impl Default for SlicePlane {
    fn default() -> Self {
        Self { origin: Vec3::ZERO, rotation: glam::Quat::IDENTITY, size: 10.0 }
    }
}

impl SlicePlane {
    pub fn normal(&self) -> Vec3 {
        self.rotation * Vec3::Z
    }
}

/// Extrude Polygons > Extrusion Type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ExtrudeKind {
    #[default]
    Group,
    LocalNormal,
    ByPolygon,
}

/// Drag modes of the Edit rollouts (the mode buttons).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PolyDrag {
    Extrude,
    Chamfer,
    Inset,
    Bevel,
    Outline,
    Hinge,
}

/// Last-used values of the Editable Poly settings windows; the plain buttons
/// use them and the Loom commands with arguments update them.
/// Compound Objects rollouts: Boolean operation / Copy-Move, ProBoolean
/// operation, Loft path percent for the next Get Shape.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CompoundSettings {
    pub boolean_op: u32,
    pub move_operand: bool,
    pub proboolean_op: u32,
    pub loft_path_percent: f32,
}

impl Default for CompoundSettings {
    fn default() -> Self {
        Self { boolean_op: 2, move_operand: true, proboolean_op: 0, loft_path_percent: 0.0 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PolySettings {
    pub weld_threshold: f32,
    pub chamfer_amount: f32,
    pub chamfer_segments: u32,
    pub chamfer_open: bool,
    pub connect_segments: u32,
    pub connect_pinch: f32,
    pub connect_slide: f32,
    pub bridge_segments: u32,
    pub bridge_smooth: f32,
    pub bridge_adjacent: f32,
    pub bridge_twist1: i32,
    pub bridge_twist2: i32,
    /// Bridge Taper / Bias (borders and polygons). Bias 0.0 is the page's
    /// default; the page gives no Taper default, 0.0 leaves the bridge straight.
    pub bridge_taper: f32,
    pub bridge_bias: f32,
    pub extrude_height: f32,
    pub extrude_width: f32,
    pub extrude_kind: ExtrudeKind,
    pub inset_amount: f32,
    pub inset_by_polygon: bool,
    pub bevel_height: f32,
    pub bevel_outline: f32,
    pub bevel_kind: ExtrudeKind,
    pub outline_amount: f32,
    pub hinge_angle: f32,
    pub hinge_segments: u32,
    /// The picked hinge edge (node, raw edge id).
    pub hinge_edge: Option<(NodeId, u32)>,
    /// Bridge Edges: Bridge Specific Edges (the picked edges) instead of the selection.
    pub bridge_specific: bool,
    /// Bridge Edges > Pick Edge 1 / 2 (node, raw edge id).
    pub bridge_edges: [Option<(NodeId, u32)>; 2],
    pub msmooth_smoothness: f32,
    pub msmooth_separate_by_smoothing: bool,
    pub msmooth_separate_by_materials: bool,
    pub tess_kind: TessKind,
    pub tess_tension: f32,
    pub relax_amount: f32,
    pub relax_iterations: u32,
    pub relax_hold_boundary: bool,
    pub relax_hold_outer: bool,
    pub auto_smooth_threshold: f32,
    /// PolyDraw > Branch Taper: the branch end is 1 + this times the start size.
    pub branch_taper: f32,
    /// PolyDraw > Minimum Distance: pixels the mouse moves between branch segments.
    pub branch_min_distance: f32,
}

impl Default for PolySettings {
    fn default() -> Self {
        Self {
            weld_threshold: 0.1,
            chamfer_amount: 1.0,
            chamfer_segments: 1,
            chamfer_open: false,
            connect_segments: 1,
            connect_pinch: 0.0,
            connect_slide: 0.0,
            bridge_segments: 1,
            bridge_smooth: 45.0,
            bridge_adjacent: 45.0,
            bridge_twist1: 0,
            bridge_twist2: 0,
            bridge_taper: 0.0,
            bridge_bias: 0.0,
            extrude_height: 1.0,
            extrude_width: 0.5,
            extrude_kind: ExtrudeKind::Group,
            inset_amount: 1.0,
            inset_by_polygon: false,
            bevel_height: 1.0,
            bevel_outline: 0.0,
            bevel_kind: ExtrudeKind::Group,
            outline_amount: 1.0,
            hinge_angle: 30.0,
            hinge_segments: 1,
            hinge_edge: None,
            bridge_specific: false,
            bridge_edges: [None, None],
            msmooth_smoothness: 1.0,
            msmooth_separate_by_smoothing: false,
            msmooth_separate_by_materials: false,
            tess_kind: TessKind::Face,
            tess_tension: 25.0,
            relax_amount: 0.5,
            relax_iterations: 1,
            relax_hold_boundary: true,
            relax_hold_outer: false,
            auto_smooth_threshold: 45.0,
            branch_taper: -0.5,
            branch_min_distance: 10.0,
        }
    }
}

/// Align dialog > Current Object / Target Object point.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AlignPoint {
    Minimum,
    #[default]
    Center,
    PivotPoint,
    Maximum,
}

impl AlignPoint {
    pub const ALL: [AlignPoint; 4] = [AlignPoint::Minimum, AlignPoint::Center, AlignPoint::PivotPoint, AlignPoint::Maximum];

    pub fn label(self) -> &'static str {
        match self {
            AlignPoint::Minimum => "Minimum",
            AlignPoint::Center => "Center",
            AlignPoint::PivotPoint => "Pivot Point",
            AlignPoint::Maximum => "Maximum",
        }
    }
}

/// Mirror dialog > Mirror Axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum MirrorAxis {
    #[default]
    X,
    Y,
    Z,
    XY,
    YZ,
    ZX,
}

impl MirrorAxis {
    pub const ALL: [MirrorAxis; 6] = [MirrorAxis::X, MirrorAxis::Y, MirrorAxis::Z, MirrorAxis::XY, MirrorAxis::YZ, MirrorAxis::ZX];

    pub fn label(self) -> &'static str {
        match self {
            MirrorAxis::X => "X",
            MirrorAxis::Y => "Y",
            MirrorAxis::Z => "Z",
            MirrorAxis::XY => "XY",
            MirrorAxis::YZ => "YZ",
            MirrorAxis::ZX => "ZX",
        }
    }

    /// Which frame axes are negated.
    pub fn flips(self) -> [bool; 3] {
        match self {
            MirrorAxis::X => [true, false, false],
            MirrorAxis::Y => [false, true, false],
            MirrorAxis::Z => [false, false, true],
            MirrorAxis::XY => [true, true, false],
            MirrorAxis::YZ => [false, true, true],
            MirrorAxis::ZX => [true, false, true],
        }
    }
}

/// Spacing Tool > Context.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SpacingContext {
    #[default]
    Centers,
    Edges,
}

/// The two surface picks of a Normal Align, kept for the dialog's offsets.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct NormalAlignPicks {
    pub source_point: Vec3,
    pub source_normal: Vec3,
    pub target_point: Vec3,
    pub target_normal: Vec3,
}

/// Main Toolbar > Selection Filter list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SelectionFilter {
    #[default]
    All,
    Geometry,
    Shapes,
    Lights,
    Cameras,
    Helpers,
    Bone,
    IKChainObject,
    Point,
}

impl SelectionFilter {
    pub const ALL: [SelectionFilter; 9] = [
        SelectionFilter::All, SelectionFilter::Geometry, SelectionFilter::Shapes, SelectionFilter::Lights,
        SelectionFilter::Cameras, SelectionFilter::Helpers, SelectionFilter::Bone, SelectionFilter::IKChainObject, SelectionFilter::Point,
    ];
    pub fn label(self) -> &'static str {
        match self {
            SelectionFilter::All => "All",
            SelectionFilter::Geometry => "Geometry",
            SelectionFilter::Shapes => "Shapes",
            SelectionFilter::Lights => "Lights",
            SelectionFilter::Cameras => "Cameras",
            SelectionFilter::Helpers => "Helpers",
            SelectionFilter::Bone => "Bone",
            SelectionFilter::IKChainObject => "IK Chain Object",
            SelectionFilter::Point => "Point",
        }
    }
    /// Whether a node passes the filter.
    pub fn accepts(self, node: &Node) -> bool {
        match self {
            SelectionFilter::All => true,
            SelectionFilter::Geometry => !matches!(node.object, ObjectKind::Camera { .. } | ObjectKind::Light(_)) && !node.object.is_shape(),
            SelectionFilter::Shapes => node.object.is_shape(),
            SelectionFilter::Cameras => matches!(node.object, ObjectKind::Camera { .. }),
            SelectionFilter::Lights => matches!(node.object, ObjectKind::Light(_)),
            // No helpers, bones, IK chains or points exist yet.
            _ => false,
        }
    }
}

/// Main Toolbar > Selection Region flyout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SelectionRegion {
    #[default]
    Rectangular,
    Circular,
    Fence,
    Lasso,
    Paint,
}

impl SelectionRegion {
    pub const ALL: [SelectionRegion; 5] = [SelectionRegion::Rectangular, SelectionRegion::Circular, SelectionRegion::Fence, SelectionRegion::Lasso, SelectionRegion::Paint];
    pub fn label(self) -> &'static str {
        match self {
            SelectionRegion::Rectangular => "Rectangular Selection Region",
            SelectionRegion::Circular => "Circular Selection Region",
            SelectionRegion::Fence => "Fence Selection Region",
            SelectionRegion::Lasso => "Lasso Selection Region",
            SelectionRegion::Paint => "Paint Selection Region",
        }
    }
}

/// Main Toolbar > Scale flyout: Uniform, Non-Uniform or Squash.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ScaleKind {
    #[default]
    Uniform,
    NonUniform,
    Squash,
}

impl ScaleKind {
    pub const ALL: [ScaleKind; 3] = [ScaleKind::Uniform, ScaleKind::NonUniform, ScaleKind::Squash];
    pub fn label(self) -> &'static str {
        match self {
            ScaleKind::Uniform => "Select and Uniform Scale",
            ScaleKind::NonUniform => "Select and Non-uniform Scale",
            ScaleKind::Squash => "Select and Squash",
        }
    }
    /// The next flyout button (Scale Cycle).
    pub fn next(self) -> ScaleKind {
        match self {
            ScaleKind::Uniform => ScaleKind::NonUniform,
            ScaleKind::NonUniform => ScaleKind::Squash,
            ScaleKind::Squash => ScaleKind::Uniform,
        }
    }
}

/// Main Toolbar > Reference Coordinate System.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum CoordSystem {
    #[default]
    View,
    Screen,
    World,
    Parent,
    Local,
    Gimbal,
    Grid,
    /// The working pivot's axes (Hierarchy > Working Pivot).
    Working,
    Pick,
}

impl CoordSystem {
    pub const ALL: [CoordSystem; 9] = [CoordSystem::View, CoordSystem::Screen, CoordSystem::World, CoordSystem::Parent, CoordSystem::Local, CoordSystem::Gimbal, CoordSystem::Grid, CoordSystem::Working, CoordSystem::Pick];
    pub fn label(self) -> &'static str {
        match self {
            CoordSystem::View => "View",
            CoordSystem::Screen => "Screen",
            CoordSystem::World => "World",
            CoordSystem::Parent => "Parent",
            CoordSystem::Local => "Local",
            CoordSystem::Gimbal => "Gimbal",
            CoordSystem::Grid => "Grid",
            CoordSystem::Working => "Working",
            CoordSystem::Pick => "Pick",
        }
    }
}

/// Every utility of the Utilities panel (More... lists them; Configure Button Sets places them).
pub const UTILITIES: [&str; 17] = [
    "Measure", "Rescale World Units", "Collapse", "Color Clipboard", "Reset XForm", "Assign Vertex Colors", "Link Inheritance (Selected)",
    "Channel Info", "UVW Remove", "Bitmap/Photometric Paths", "Panorama Exporter", "Camera Match", "Resource Collector", "IFL Manager", "Shape Check",
    "Follow/Bank", "Batch ProOptimizer",
];

fn one_u32() -> u32 {
    1
}

/// Walkthrough navigation: the key step's size and speed, the rotation
/// sensitivity, and the rotation locks and inversion.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WalkThrough {
    /// Step size factor ([ / ] change it, Alt+[ resets it to 1).
    pub step: f32,
    /// 1 Accelerate (Q), -1 Decelerate (Z), 0 neither.
    pub speed: i8,
    /// Lock Vertical Rotation (Space): drags turn the view horizontally only.
    pub lock_vertical: bool,
    /// Rotation sensitivity factor of a drag (Increase / Decrease Rotation Sensitivity).
    pub rotation: f32,
    /// Lock Horizontal Rotation: drags tilt the view vertically only.
    pub lock_horizontal: bool,
    /// Invert Vertical Rotation: the view tilts the way the mouse drags.
    pub invert_vertical: bool,
}

impl Default for WalkThrough {
    fn default() -> Self {
        Self { step: 1.0, speed: 0, lock_vertical: false, rotation: 1.0, lock_horizontal: false, invert_vertical: false }
    }
}

impl WalkThrough {
    /// The length factor of one key step.
    pub fn factor(&self) -> f32 {
        self.step * match self.speed {
            1 => 4.0,
            -1 => 0.25,
            _ => 1.0,
        }
    }
}

/// Preferences > Gizmos (the settings the gizmos read).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GizmoPrefs {
    /// "Transform Gizmos: On" (Shift+Ctrl+X toggles).
    pub enabled: bool,
    pub show_axis_labels: bool,
    pub allow_multiple: bool,
    /// Gizmo size as a percent of the viewport height (1–100; "=" / "-" step 2).
    /// Older prefs stored `size_px` (pixels); serde ignores that key and this defaults.
    #[serde(default = "default_gizmo_size")]
    pub size: f32,
    /// Move gizmo: plane handle size as a percent of the axis length (default 50).
    pub move_plane_size: f32,
    /// Move gizmo: plane handle offset as a percent of the axis length (default 50).
    pub move_plane_offset: f32,
    /// Move gizmo: dragging the centre box moves in screen space.
    pub center_box_handle: bool,
    pub rotate_free_rotation: bool,
    pub rotate_show_tripod: bool,
    pub rotate_screen_handle: bool,
    pub rotate_show_pie_slice: bool,
    pub rotate_angle_data: bool,
    /// Scale gizmo size as a percent of the gizmo size (default 100).
    pub scale_size: f32,
    /// Move gizmo Relative Size: percent of the gizmo size (0–500, default 100).
    pub move_size: f32,
    /// Rotate gizmo Relative Size: percent of the gizmo size (0–500, default 100).
    pub rotate_size: f32,
    /// Move gizmo Plane Handles: On.
    pub move_plane_handles: bool,
    /// Scale gizmo Uniform Handle Size: centre to the uniform handle's edge, percent of the scale gizmo (default 50).
    pub scale_uniform_handle: f32,
    /// Scale gizmo 2-Axis Handle Size: uniform handle's edge to the 2-axis handle's edge, percent of the scale gizmo (default 20).
    pub scale_two_axis_handle: f32,
    /// Uniform 2-Axis Scaling: a 2-axis handle scales uniformly.
    pub uniform_two_axis_scaling: bool,
    /// Rotation Increment: degrees per pixel of mouse movement for the
    /// Linear Roll and Legacy R4 rotation methods (default 0.5).
    pub rotation_increment_per_px: f32,
    /// Rotate gizmo Rotation Method: 0 Linear Roll, 1 Circular Crank, 2
    /// Legacy R4 (Circular Crank is this build's default).
    pub rotation_method: u8,
    /// Rotate gizmo Planar Angle Threshold (degrees): Circular Crank acts as
    /// Linear Roll on an axis at this angle or less to the view plane
    /// (5 is this build's default).
    pub planar_angle_threshold: f32,
    /// Move/Rotate Transforms: Projection (on) or Intersection (off, the
    /// default) for plane drags in perspective views.
    pub move_projection: bool,
    /// Move/Rotate Transforms: Persp Sens, the Projection drag's sensitivity
    /// (1.0 is this build's default).
    pub persp_sens: f32,
    /// Viewport orbit snap angle in degrees (default 10).
    pub orbit_snap_angle: f32,
}

fn default_gizmo_size() -> f32 {
    20.0
}

fn default_true() -> bool {
    true
}

impl Default for GizmoPrefs {
    fn default() -> Self {
        Self {
            enabled: true,
            show_axis_labels: true,
            allow_multiple: false,
            size: default_gizmo_size(),
            move_plane_size: 50.0,
            move_plane_offset: 50.0,
            center_box_handle: true,
            rotate_free_rotation: true,
            rotate_show_tripod: false,
            rotate_screen_handle: true,
            rotate_show_pie_slice: true,
            rotate_angle_data: true,
            scale_size: 100.0,
            move_size: 100.0,
            rotate_size: 100.0,
            move_plane_handles: true,
            scale_uniform_handle: 50.0,
            scale_two_axis_handle: 20.0,
            uniform_two_axis_scaling: false,
            rotation_increment_per_px: 0.5,
            rotation_method: 1,
            planar_angle_threshold: 5.0,
            move_projection: false,
            persp_sens: 1.0,
            orbit_snap_angle: 10.0,
        }
    }
}

/// Keep Creating's default (the reference keeps the create tool on; this
/// build makes one object, then returns to Select).
pub const KEEP_CREATING_DEFAULT: bool = false;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub gizmos: GizmoPrefs,
    /// Viewport Configuration > SteeringWheels.
    pub wheels: crate::steering::WheelPrefs,
    /// The Brush Presets toolbar's presets.
    pub brush_presets: crate::brush_presets::BrushPresets,
    /// Preferences > General > Spinners > Use Snap (Spinner Snap Toggle).
    pub spinner_snap: bool,
    /// Preferences > General > Spinners > Snap value (default 1.0).
    pub spinner_snap_value: f32,
    /// Preferences > General > Spinners > Precision (decimals, default 3).
    pub spinner_precision: usize,
    pub spinner_wrap_cursor: bool,
    /// Preferences > General > Scene Undo > Levels (default 20).
    pub undo_levels: usize,
    /// Preferences > General > Reference Coordinate System > Constant.
    pub ref_coord_constant: bool,
    /// Preferences > General > Auto Window/Crossing by Direction.
    pub auto_window_crossing: bool,
    /// Preferences > General > Paint Selection Brush Size (px, default 20).
    pub paint_brush_size: f32,
    /// Preferences > Viewports > Viewport tooltips / Show cross hair cursor.
    pub viewport_tooltips: bool,
    pub show_cross_hair: bool,
    /// Preferences > General: Space toggles Selection Lock (off by default).
    #[serde(default)]
    pub space_selection_lock: bool,
    /// Preferences > General / Create menu / the Object Type Pin: the create
    /// tool stays on after an object is made (off: one object, then Select).
    pub keep_creating: bool,
    /// Preferences > Files > Auto Backup: Enable (default on).
    pub auto_backup_enable: bool,
    /// Number of Autobak files (default 3).
    pub auto_backup_count: u32,
    /// Backup Interval (minutes, default 5.0).
    pub auto_backup_interval_min: f32,
    /// Auto Backup File Name (default "AutoBackup").
    pub auto_backup_name: String,
    /// Preferences > Animation > Local Center During Animate: with Auto Key
    /// on, Rotate and Scale use each object's pivot (default on).
    #[serde(default = "default_true")]
    pub local_center_during_animate: bool,
    /// Preferences > Files > Recent Files in File Menu (0-50, default 10).
    pub recent_files_count: usize,
    /// General > Sub-Materials > Assign Automatically (default on).
    pub sub_material_assign_auto: bool,
    /// Rendering > Default Ambient Light Color (0..1): the ambient a reset scene starts with.
    pub default_ambient: [f32; 3],
    /// General > Command Panel > Rollout Threshold (pixels; 50 is this build's default).
    pub rollout_threshold: f32,
    /// General > Layer Defaults > Default to By Layer for New Nodes.
    pub default_by_layer: bool,
    /// Customize User Interface > Keyboard > Overrides Active: holding an
    /// Editable Poly mode's shortcut turns the mode on only while held
    /// (on is this build's default).
    pub overrides_active: bool,
    /// Rendering > Output File Sequencing > Nth Serial Numbering: frames
    /// rendered every Nth number their files one apart (off: by frame).
    pub nth_serial_numbering: bool,
    /// Keyboard > Delay To Override (ms, 250 is this build's default): a key
    /// held this long is a temporary override; a shorter press toggles.
    pub override_delay_ms: f32,
    /// General > Layer Defaults > New Lights Renderable By Layer.
    pub new_lights_renderable_by_layer: bool,
    /// General > Layer Defaults > Propagate Unhide/Unfreeze Commands to
    /// Layers: 0 Propagate, 1 Do Not Propagate, 2 Ask.
    pub propagate_layers: u8,
    /// Preferences > Viewports > Grid Nudge Distance (Nudge Grid Up / Down, default 1.0).
    #[serde(default = "default_nudge")]
    pub grid_nudge_distance: f32,
    /// Preferences > General > Floating windows as separate OS windows: the
    /// Material Editor, Track View and the other modeless floaters open as
    /// windows of their own that can leave the main window (default on; the
    /// UI falls back to in-app windows where the backend can't).
    #[serde(default = "default_true")]
    pub floating_os_windows: bool,
    /// Preferences > Viewports > Display World Axis (the tripod in each view's corner).
    pub display_world_axis: bool,
    /// Preferences > Viewports > Mask Viewport to Safe Region.
    pub mask_to_safe_region: bool,
    /// Preferences > Viewports > Show Vertices As Dots: on, mesh vertices
    /// show as small solid squares; off, as tick marks (on: this build's
    /// default, the reference gives none).
    pub vertex_dots: bool,
    /// Preferences > Viewports > Size: the vertex size (2 to 7, default 2 as the reference says).
    pub vertex_size: u32,
    /// Preferences > Viewports > Handle Size: patch and spline vertex handles (2 to 7, default 3 as the reference says).
    pub handle_size: u32,
    /// Preferences > Viewports > Draw Links as Lines: Display Links draws
    /// plain lines, without the link shape (off: this build's default, the reference gives none).
    pub links_as_lines: bool,
    /// Preferences > Viewports > Backface Cull on Object Creation: objects
    /// created from here on start with Object Properties > Backface Cull on
    /// (off: this build's default, the reference gives none).
    pub backface_cull_on_creation: bool,
    /// Preferences > Viewports > Attenuate Lights: the shaded viewports show
    /// the lights' near / far attenuation; off, attenuated lights light as
    /// though unattenuated (default off as the reference says).
    pub attenuate_lights: bool,
    /// Preferences > Viewports > Filter Environment Backgrounds: a viewport's
    /// environment background map is filtered (smooth) instead of pixelated
    /// (off: this build's default, after the reference's advice to leave it off).
    pub filter_env_background: bool,
    /// Preferences > Viewports > Low Res Environment Background: the
    /// environment background map at half its width and height, magnified
    /// (on: this build's default, after the reference's tip to keep it on).
    pub low_res_env_background: bool,
    /// Preferences > Viewports > Non Scaling Object Size: the display size
    /// of the camera and light icons (default 1 as the reference says).
    pub non_scaling_size: f32,
    /// Preferences > Viewports > Mouse Control: Zoom About Mouse Point (orthographic, perspective views).
    pub zoom_about_mouse_ortho: bool,
    pub zoom_about_mouse_persp: bool,
    /// Preferences > Viewports > Mouse Control: Right Click Menu over Selected Only.
    pub right_click_selected_only: bool,
    /// Preferences > Viewports > Mouse Control: Wheel Zoom Increment (a multiple of the program's step).
    pub wheel_zoom_increment: f32,
    /// Preferences > General > UI Display: Large Toolbar Buttons.
    pub large_toolbar_buttons: bool,
    /// Preferences > General > UI Display: Flyout Time (ms a button is held before its flyout opens).
    pub flyout_time_ms: f32,
    /// Preferences > General > UI Display: Topology Dependence Warning.
    pub topology_warning: bool,
    /// Preferences > Animation > Auto Key Default Frame: On (an Auto Key
    /// change away from the start frame also keys the start frame) and the
    /// start frame, 0 or 1.
    pub auto_key_default_frame: bool,
    pub auto_key_start_frame: u8,
    /// Preferences > Animation > Key Bracket Display: which objects show
    /// key brackets in wireframe viewports (0 All Objects, 1 Selected
    /// Objects, 2 None), Use Current Transform, and the Position / Rotation /
    /// Scale switches used when it is off.
    pub key_brackets: u8,
    pub key_brackets_current_transform: bool,
    pub key_brackets_prs: [bool; 3],
    /// Preferences > Animation > Controller Defaults (Set Defaults): the
    /// In / Out tangents of new Bezier keys and the Tension, Continuity,
    /// Bias, Ease To and Ease From of new TCB keys.
    pub bezier_default_tangents: (loom_scene::anim::TangentType, loom_scene::anim::TangentType),
    pub tcb_defaults: [f32; 5],
    /// Preferences > General > UI Display: Display Stack Collapse Warning
    /// (asked before Collapse To / Collapse All).
    pub stack_collapse_warning: bool,
    /// Preferences > General > UI Display: Save UI Configuration on Exit
    /// (off: the settings file keeps the layout it had when 3dLoom started).
    pub save_ui_on_exit: bool,
    /// Preferences > Files: Backup on Save (the previous file is kept in the autoback folder).
    pub backup_on_save: bool,
    /// Preferences > Files > Compress on Save: the scene file is written gzipped.
    pub compress_on_save: bool,
    /// Preferences > Files: Increment on Save (Save writes the next numbered name).
    pub increment_on_save: bool,
    /// Preferences > Files: Zoom Extents on Import.
    pub zoom_extents_on_import: bool,
    /// Preferences > Files > Reload textures on change: a bitmap file the
    /// scene shows is read again when its date changes (default on as the
    /// reference says).
    pub reload_textures_on_change: bool,
    /// Preferences > Files: Save Schematic View (the Schematic Views are
    /// saved with the scene file) and Save File Properties (File >
    /// File Properties is saved with it), both default on.
    pub save_schematic_view: bool,
    pub save_file_properties: bool,
    /// Preferences > Rendering > Messages: Write Messages to File, the
    /// .log file, Append to File (off: the first message of a session
    /// starts the file anew).
    pub render_log: bool,
    pub render_log_path: Option<String>,
    pub render_log_append: bool,
    /// Render Message Window right-click > Show Information Messages
    /// (off: the window lists only warnings and errors).
    pub render_show_info: bool,
    /// Render Message Window right-click > Open Message Window on Error.
    pub render_open_on_error: bool,
    /// Render Setup > Output Size preset buttons (Configure Preset): width, height, pixel aspect.
    pub size_presets: [(u32, u32, f32); 4],
    /// Ghosting: how many ghosts, every Nth frame, 0 before / 1 after / 2 both, frame numbers beside them.
    #[serde(default = "one_u32")]
    pub ghost_frames: u32,
    #[serde(default = "one_u32")]
    pub ghost_nth: u32,
    #[serde(default)]
    pub ghost_mode: u32,
    #[serde(default)]
    pub ghost_frame_numbers: bool,
    /// Inverse Kinematics > Applied IK / Interactive IK: Position threshold
    /// and Iterations (this build's defaults: Applied 0.1 / 500, Interactive 1.0 / 10).
    pub applied_ik_threshold: f32,
    pub applied_ik_iterations: u32,
    pub interactive_ik_threshold: f32,
    pub interactive_ik_iterations: u32,
    /// Inverse Kinematics > Always Transform Children of the World: a
    /// selected unlinked object moves normally while Interactive IK is on.
    pub ik_transform_world_children: bool,
    /// Rendering > Render Termination Alert: a finished render asks for the
    /// user's attention (the taskbar entry flashes; no audio in this build).
    pub render_termination_alert: bool,
    /// Rendering > Background > Don't Antialias Against Background: a
    /// finished frame's geometry outlines are not blended with the
    /// background (render against black).
    pub dont_antialias_background: bool,
    /// Rendering > Background > Use Environment Alpha: the environment
    /// map's alpha joins the rendered image's alpha (off: the background
    /// is transparent).
    pub use_environment_alpha: bool,
    /// Rendering > Background > Filter Background: the antialiasing filter
    /// also runs over the background map (off: it stays as sharp as the
    /// pixels sample it).
    pub filter_background: bool,
    /// Viewports > Display Driver > Antialiasing: the viewports' MSAA sample
    /// count, 1 (None) or 4. The window takes it when 3dLoom starts.
    pub viewport_antialiasing: u32,
    /// Utilities > Configure Button Sets: the saved button sets.
    pub utility_sets: Vec<UtilitySet>,
    /// Containers > Display Status in Viewports: 0 Always, 1 Never, 2 Per
    /// Container (each container's Display > Status; this build's default).
    pub container_status_display: u8,
}

/// A saved Utilities panel button set.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UtilitySet {
    pub name: String,
    pub buttons: Vec<String>,
}

/// The built-in button set's name (the reference's one default set).
pub const DEFAULT_UTILITY_SET: &str = "Default";

/// The built-in button set: every utility but the ones the More list holds.
pub fn default_utility_buttons() -> Vec<String> {
    UTILITIES.iter().filter(|s| !matches!(**s, "Resource Collector" | "IFL Manager" | "Shape Check" | "Follow/Bank" | "Batch ProOptimizer")).map(|s| (*s).to_owned()).collect()
}

fn default_nudge() -> f32 {
    1.0
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            gizmos: GizmoPrefs::default(),
            wheels: Default::default(),
            brush_presets: Default::default(),
            spinner_snap: false,
            spinner_snap_value: 1.0,
            spinner_precision: 3,
            spinner_wrap_cursor: true,
            undo_levels: 20,
            ref_coord_constant: false,
            auto_window_crossing: false,
            paint_brush_size: 20.0,
            viewport_tooltips: true,
            show_cross_hair: false,
            space_selection_lock: false,
            keep_creating: KEEP_CREATING_DEFAULT,
            auto_backup_enable: true,
            auto_backup_count: 3,
            auto_backup_interval_min: 5.0,
            auto_backup_name: "AutoBackup".into(),
            local_center_during_animate: true,
            recent_files_count: 10,
            sub_material_assign_auto: true,
            default_ambient: [0.0; 3],
            rollout_threshold: 50.0,
            default_by_layer: false,
            new_lights_renderable_by_layer: false,
            overrides_active: true,
            nth_serial_numbering: false,
            override_delay_ms: 250.0,
            // The reference gives no default; Do Not Propagate keeps this build's old behaviour.
            propagate_layers: 1,
            grid_nudge_distance: 1.0,
            floating_os_windows: true,
            display_world_axis: true,
            vertex_dots: true,
            vertex_size: 2,
            handle_size: 3,
            links_as_lines: false,
            backface_cull_on_creation: false,
            attenuate_lights: false,
            filter_env_background: false,
            low_res_env_background: true,
            non_scaling_size: 1.0,
            mask_to_safe_region: false,
            zoom_about_mouse_ortho: true,
            zoom_about_mouse_persp: false,
            right_click_selected_only: false,
            wheel_zoom_increment: 1.0,
            large_toolbar_buttons: false,
            flyout_time_ms: 300.0,
            topology_warning: true,
            stack_collapse_warning: true,
            auto_key_default_frame: true,
            auto_key_start_frame: 0,
            key_brackets: 1,
            key_brackets_current_transform: true,
            key_brackets_prs: [true; 3],
            bezier_default_tangents: (loom_scene::anim::TangentType::Auto, loom_scene::anim::TangentType::Auto),
            tcb_defaults: loom_scene::anim::TCB_FACTORY,
            save_ui_on_exit: true,
            backup_on_save: false,
            compress_on_save: false,
            increment_on_save: false,
            zoom_extents_on_import: true,
            reload_textures_on_change: true,
            save_schematic_view: true,
            save_file_properties: true,
            render_log: false,
            render_log_path: None,
            render_log_append: false,
            render_show_info: false,
            render_open_on_error: true,
            size_presets: [(320, 240, 1.0), (640, 480, 1.0), (1280, 720, 1.0), (1920, 1080, 1.0)],
            ghost_frames: 1,
            ghost_nth: 1,
            ghost_mode: 0,
            ghost_frame_numbers: false,
            applied_ik_threshold: 0.1,
            applied_ik_iterations: 500,
            interactive_ik_threshold: 1.0,
            interactive_ik_iterations: 10,
            ik_transform_world_children: true,
            render_termination_alert: false,
            dont_antialias_background: false,
            use_environment_alpha: false,
            filter_background: false,
            viewport_antialiasing: 4,
            utility_sets: Vec::new(),
            container_status_display: 2,
        }
    }
}

/// The tangent types a new Bezier key can start with, in the order of the
/// Set Controller Defaults lists (and of `Bezier Default In / Out Tangent`).
pub const TANGENT_DEFAULTS: [loom_scene::anim::TangentType; 7] = {
    use loom_scene::anim::TangentType as T;
    [T::Auto, T::Smooth, T::Linear, T::Step, T::Fast, T::Slow, T::Custom]
};

pub fn tangent_index(t: loom_scene::anim::TangentType) -> usize {
    TANGENT_DEFAULTS.iter().position(|d| *d == t).unwrap_or(0)
}

impl Prefs {
    /// Preference names for `Set Preference`, with their current values.
    pub const NAMES: [&'static str; 89] = [
        "Auto Backup Enable", "Auto Backup Count", "Auto Backup Interval",
        "Scene Undo Levels", "Reference Coordinate System Constant", "Auto Window/Crossing by Direction", "Paint Selection Brush Size",
        "Spinner Precision", "Spinner Snap", "Spinner Use Snap", "Spinner Wrap Cursor", "Viewport Tooltips", "Show Cross Hair Cursor",
        "Transform Gizmos", "Show Axis Labels", "Allow Multiple Gizmos", "Gizmo Size", "Move Plane Handle Size", "Move Plane Handle Offset",
        "Center Box Handle", "Rotate Free Rotation", "Rotate Show Tripod", "Rotate Screen Handle", "Rotate Show Pie Slice", "Rotate Angle Data",
        "Scale Size", "Rotation Increment", "Space Locks Selection", "Local Center During Animate", "Recent Files in File Menu", "Keep Creating",
        "Grid Nudge Distance", "Floating Windows as OS Windows", "Display World Axis", "Mask Viewport to Safe Region", "Zoom About Mouse Point Orthographic", "Zoom About Mouse Point Perspective",
        "Right Click Menu over Selected Only", "Wheel Zoom Increment", "Large Toolbar Buttons", "Flyout Time", "Topology Dependence Warning", "Backup on Save",
        "Increment on Save", "Zoom Extents on Import", "Reload Textures on Change", "Container Display Status in Viewports", "Move Gizmo Relative Size", "Rotate Gizmo Relative Size", "Move Plane Handles",
        "Scale Uniform Handle Size", "Scale 2-Axis Handle Size", "Uniform 2-Axis Scaling",
        "Ghosting Frames", "Ghosting Nth Frame", "Ghosting Mode", "Ghosting Frame Numbers",
        "Rotation Method", "Planar Angle Threshold", "Move/Rotate Projection", "Persp Sens",
        "Overrides Active", "Delay To Override", "Nth Serial Numbering",
        "Applied IK Threshold", "Applied IK Iterations", "Interactive IK Threshold", "Interactive IK Iterations", "Always Transform Children of the World",
        "Render Termination Alert", "Don't Antialias Against Background", "Use Environment Alpha", "Filter Background",
        "Stack Collapse Warning", "Save UI Configuration on Exit", "Auto Key Default Frame", "Auto Key Start Frame",
        "Key Bracket Display", "Key Brackets Use Current Transform", "Key Brackets Position", "Key Brackets Rotation", "Key Brackets Scale",
        "Bezier Default In Tangent", "Bezier Default Out Tangent", "TCB Default Tension", "TCB Default Continuity", "TCB Default Bias",
        "TCB Default Ease To", "TCB Default Ease From",
    ];

    pub fn get(&self, name: &str) -> Option<f64> {
        let b = |v: bool| if v { 1.0 } else { 0.0 };
        Some(match name {
            "Scene Undo Levels" => self.undo_levels as f64,
            "Reference Coordinate System Constant" => b(self.ref_coord_constant),
            "Auto Window/Crossing by Direction" => b(self.auto_window_crossing),
            "Paint Selection Brush Size" => self.paint_brush_size as f64,
            "Spinner Precision" => self.spinner_precision as f64,
            "Spinner Snap" => self.spinner_snap_value as f64,
            "Spinner Use Snap" => b(self.spinner_snap),
            "Spinner Wrap Cursor" => b(self.spinner_wrap_cursor),
            "Viewport Tooltips" => b(self.viewport_tooltips),
            "Space Locks Selection" => b(self.space_selection_lock),
            "Keep Creating" => b(self.keep_creating),
            "Local Center During Animate" => b(self.local_center_during_animate),
            "Show Cross Hair Cursor" => b(self.show_cross_hair),
            "Auto Backup Enable" => b(self.auto_backup_enable),
            "Auto Backup Count" => self.auto_backup_count as f64,
            "Auto Backup Interval" => self.auto_backup_interval_min as f64,
            "Recent Files in File Menu" => self.recent_files_count as f64,
            "Sub-Materials Assign Automatically" => b(self.sub_material_assign_auto),
            "Default Ambient Light Color R" => self.default_ambient[0] as f64,
            "Default Ambient Light Color G" => self.default_ambient[1] as f64,
            "Default Ambient Light Color B" => self.default_ambient[2] as f64,
            "Rollout Threshold" => self.rollout_threshold as f64,
            "Default to By Layer for New Nodes" => b(self.default_by_layer),
            "New Lights Renderable By Layer" => b(self.new_lights_renderable_by_layer),
            "Overrides Active" => b(self.overrides_active),
            "Nth Serial Numbering" => b(self.nth_serial_numbering),
            "Delay To Override" => self.override_delay_ms as f64,
            "Propagate Unhide/Unfreeze to Layers" => self.propagate_layers as f64,
            "Grid Nudge Distance" => self.grid_nudge_distance as f64,
            "Floating Windows as OS Windows" => b(self.floating_os_windows),
            "Display World Axis" => b(self.display_world_axis),
            "Mask Viewport to Safe Region" => b(self.mask_to_safe_region),
            "Show Vertices As Dots" => b(self.vertex_dots),
            "Vertex Size" => self.vertex_size as f64,
            "Handle Size" => self.handle_size as f64,
            "Draw Links as Lines" => b(self.links_as_lines),
            "Backface Cull on Object Creation" => b(self.backface_cull_on_creation),
            "Attenuate Lights" => b(self.attenuate_lights),
            "Filter Environment Backgrounds" => b(self.filter_env_background),
            "Low Res Environment Background" => b(self.low_res_env_background),
            "Non Scaling Object Size" => self.non_scaling_size as f64,
            "Zoom About Mouse Point Orthographic" => b(self.zoom_about_mouse_ortho),
            "Zoom About Mouse Point Perspective" => b(self.zoom_about_mouse_persp),
            "Right Click Menu over Selected Only" => b(self.right_click_selected_only),
            "Wheel Zoom Increment" => self.wheel_zoom_increment as f64,
            "Large Toolbar Buttons" => b(self.large_toolbar_buttons),
            "Flyout Time" => self.flyout_time_ms as f64,
            "Topology Dependence Warning" => b(self.topology_warning),
            "Stack Collapse Warning" => b(self.stack_collapse_warning),
            "Auto Key Default Frame" => b(self.auto_key_default_frame),
            "Auto Key Start Frame" => self.auto_key_start_frame as f64,
            "Key Bracket Display" => self.key_brackets as f64,
            "Key Brackets Use Current Transform" => b(self.key_brackets_current_transform),
            "Key Brackets Position" => b(self.key_brackets_prs[0]),
            "Key Brackets Rotation" => b(self.key_brackets_prs[1]),
            "Key Brackets Scale" => b(self.key_brackets_prs[2]),
            "Bezier Default In Tangent" => tangent_index(self.bezier_default_tangents.0) as f64,
            "Bezier Default Out Tangent" => tangent_index(self.bezier_default_tangents.1) as f64,
            "TCB Default Tension" => self.tcb_defaults[0] as f64,
            "TCB Default Continuity" => self.tcb_defaults[1] as f64,
            "TCB Default Bias" => self.tcb_defaults[2] as f64,
            "TCB Default Ease To" => self.tcb_defaults[3] as f64,
            "TCB Default Ease From" => self.tcb_defaults[4] as f64,
            "Save UI Configuration on Exit" => b(self.save_ui_on_exit),
            "Backup on Save" => b(self.backup_on_save),
            "Compress on Save" => b(self.compress_on_save),
            "Increment on Save" => b(self.increment_on_save),
            "Zoom Extents on Import" => b(self.zoom_extents_on_import),
            "Reload Textures on Change" => b(self.reload_textures_on_change),
            "Save Schematic View" => b(self.save_schematic_view),
            "Save File Properties" => b(self.save_file_properties),
            "Container Display Status in Viewports" => self.container_status_display as f64,
            "Transform Gizmos" => b(self.gizmos.enabled),
            "Show Axis Labels" => b(self.gizmos.show_axis_labels),
            "Allow Multiple Gizmos" => b(self.gizmos.allow_multiple),
            "Gizmo Size" => self.gizmos.size as f64,
            "Move Plane Handle Size" => self.gizmos.move_plane_size as f64,
            "Move Plane Handle Offset" => self.gizmos.move_plane_offset as f64,
            "Center Box Handle" => b(self.gizmos.center_box_handle),
            "Rotate Free Rotation" => b(self.gizmos.rotate_free_rotation),
            "Rotate Show Tripod" => b(self.gizmos.rotate_show_tripod),
            "Rotate Screen Handle" => b(self.gizmos.rotate_screen_handle),
            "Rotate Show Pie Slice" => b(self.gizmos.rotate_show_pie_slice),
            "Rotate Angle Data" => b(self.gizmos.rotate_angle_data),
            "Scale Size" => self.gizmos.scale_size as f64,
            "Move Gizmo Relative Size" => self.gizmos.move_size as f64,
            "Rotate Gizmo Relative Size" => self.gizmos.rotate_size as f64,
            "Move Plane Handles" => b(self.gizmos.move_plane_handles),
            "Scale Uniform Handle Size" => self.gizmos.scale_uniform_handle as f64,
            "Scale 2-Axis Handle Size" => self.gizmos.scale_two_axis_handle as f64,
            "Uniform 2-Axis Scaling" => b(self.gizmos.uniform_two_axis_scaling),
            "Ghosting Frames" => self.ghost_frames as f64,
            "Ghosting Nth Frame" => self.ghost_nth as f64,
            "Ghosting Mode" => self.ghost_mode as f64,
            "Ghosting Frame Numbers" => b(self.ghost_frame_numbers),
            "Rotation Increment" => self.gizmos.rotation_increment_per_px as f64,
            "Rotation Method" => self.gizmos.rotation_method as f64,
            "Planar Angle Threshold" => self.gizmos.planar_angle_threshold as f64,
            "Move/Rotate Projection" => b(self.gizmos.move_projection),
            "Persp Sens" => self.gizmos.persp_sens as f64,
            "Viewport Orbit Snap Angle" => self.gizmos.orbit_snap_angle as f64,
            "Applied IK Threshold" => self.applied_ik_threshold as f64,
            "Applied IK Iterations" => self.applied_ik_iterations as f64,
            "Interactive IK Threshold" => self.interactive_ik_threshold as f64,
            "Interactive IK Iterations" => self.interactive_ik_iterations as f64,
            "Always Transform Children of the World" => b(self.ik_transform_world_children),
            "Render Termination Alert" => b(self.render_termination_alert),
            "Don't Antialias Against Background" => b(self.dont_antialias_background),
            "Use Environment Alpha" => b(self.use_environment_alpha),
            "Filter Background" => b(self.filter_background),
            "Viewport Antialiasing" => self.viewport_antialiasing as f64,
            _ => return None,
        })
    }

    pub fn set(&mut self, name: &str, v: f64) -> Result<(), String> {
        let on = v != 0.0;
        let f = v as f32;
        match name {
            "Scene Undo Levels" => self.undo_levels = (v.max(1.0)) as usize,
            "Reference Coordinate System Constant" => self.ref_coord_constant = on,
            "Auto Window/Crossing by Direction" => self.auto_window_crossing = on,
            "Paint Selection Brush Size" => self.paint_brush_size = f.max(1.0),
            "Spinner Precision" => self.spinner_precision = v.clamp(0.0, 10.0) as usize,
            "Spinner Snap" => self.spinner_snap_value = f.max(1e-6),
            "Spinner Use Snap" => self.spinner_snap = on,
            "Spinner Wrap Cursor" => self.spinner_wrap_cursor = on,
            "Viewport Tooltips" => self.viewport_tooltips = on,
            "Space Locks Selection" => self.space_selection_lock = on,
            "Keep Creating" => self.keep_creating = on,
            "Local Center During Animate" => self.local_center_during_animate = on,
            "Auto Backup Enable" => self.auto_backup_enable = on,
            "Auto Backup Count" => self.auto_backup_count = v.clamp(1.0, 99.0) as u32,
            "Auto Backup Interval" => self.auto_backup_interval_min = f.clamp(0.1, 1440.0),
            "Recent Files in File Menu" => self.recent_files_count = v.clamp(0.0, 50.0) as usize,
            "Sub-Materials Assign Automatically" => self.sub_material_assign_auto = on,
            "Default Ambient Light Color R" => self.default_ambient[0] = f.clamp(0.0, 1.0),
            "Default Ambient Light Color G" => self.default_ambient[1] = f.clamp(0.0, 1.0),
            "Default Ambient Light Color B" => self.default_ambient[2] = f.clamp(0.0, 1.0),
            "Rollout Threshold" => self.rollout_threshold = f.clamp(0.0, 2000.0),
            "Default to By Layer for New Nodes" => self.default_by_layer = on,
            "New Lights Renderable By Layer" => self.new_lights_renderable_by_layer = on,
            "Overrides Active" => self.overrides_active = on,
            "Nth Serial Numbering" => self.nth_serial_numbering = on,
            "Delay To Override" => self.override_delay_ms = f.clamp(0.0, 5000.0),
            "Propagate Unhide/Unfreeze to Layers" => self.propagate_layers = v.clamp(0.0, 2.0) as u8,
            "Show Cross Hair Cursor" => self.show_cross_hair = on,
            "Grid Nudge Distance" => self.grid_nudge_distance = f.max(0.0),
            "Floating Windows as OS Windows" => self.floating_os_windows = on,
            "Display World Axis" => self.display_world_axis = on,
            "Mask Viewport to Safe Region" => self.mask_to_safe_region = on,
            "Show Vertices As Dots" => self.vertex_dots = on,
            "Vertex Size" => self.vertex_size = v.round().clamp(2.0, 7.0) as u32,
            "Handle Size" => self.handle_size = v.round().clamp(2.0, 7.0) as u32,
            "Draw Links as Lines" => self.links_as_lines = on,
            "Backface Cull on Object Creation" => self.backface_cull_on_creation = on,
            "Attenuate Lights" => self.attenuate_lights = on,
            "Filter Environment Backgrounds" => self.filter_env_background = on,
            "Low Res Environment Background" => self.low_res_env_background = on,
            "Non Scaling Object Size" => self.non_scaling_size = f.clamp(0.01, 100.0),
            "Zoom About Mouse Point Orthographic" => self.zoom_about_mouse_ortho = on,
            "Zoom About Mouse Point Perspective" => self.zoom_about_mouse_persp = on,
            "Right Click Menu over Selected Only" => self.right_click_selected_only = on,
            "Wheel Zoom Increment" => self.wheel_zoom_increment = f.clamp(0.1, 10.0),
            "Large Toolbar Buttons" => self.large_toolbar_buttons = on,
            "Flyout Time" => self.flyout_time_ms = f.clamp(0.0, 2000.0),
            "Topology Dependence Warning" => self.topology_warning = on,
            "Stack Collapse Warning" => self.stack_collapse_warning = on,
            "Auto Key Default Frame" => self.auto_key_default_frame = on,
            "Auto Key Start Frame" => self.auto_key_start_frame = if f >= 0.5 { 1 } else { 0 },
            "Key Bracket Display" => self.key_brackets = v.clamp(0.0, 2.0).round() as u8,
            "Key Brackets Use Current Transform" => self.key_brackets_current_transform = on,
            "Key Brackets Position" => self.key_brackets_prs[0] = on,
            "Key Brackets Rotation" => self.key_brackets_prs[1] = on,
            "Key Brackets Scale" => self.key_brackets_prs[2] = on,
            "Bezier Default In Tangent" => self.bezier_default_tangents.0 = TANGENT_DEFAULTS[(v.max(0.0).round() as usize).min(TANGENT_DEFAULTS.len() - 1)],
            "Bezier Default Out Tangent" => self.bezier_default_tangents.1 = TANGENT_DEFAULTS[(v.max(0.0).round() as usize).min(TANGENT_DEFAULTS.len() - 1)],
            "TCB Default Tension" => self.tcb_defaults[0] = f.clamp(0.0, 50.0),
            "TCB Default Continuity" => self.tcb_defaults[1] = f.clamp(0.0, 50.0),
            "TCB Default Bias" => self.tcb_defaults[2] = f.clamp(0.0, 50.0),
            "TCB Default Ease To" => self.tcb_defaults[3] = f.clamp(0.0, 50.0),
            "TCB Default Ease From" => self.tcb_defaults[4] = f.clamp(0.0, 50.0),
            "Save UI Configuration on Exit" => self.save_ui_on_exit = on,
            "Backup on Save" => self.backup_on_save = on,
            "Compress on Save" => self.compress_on_save = on,
            "Increment on Save" => self.increment_on_save = on,
            "Zoom Extents on Import" => self.zoom_extents_on_import = on,
            "Reload Textures on Change" => self.reload_textures_on_change = on,
            "Save Schematic View" => self.save_schematic_view = on,
            "Save File Properties" => self.save_file_properties = on,
            "Container Display Status in Viewports" => self.container_status_display = v.clamp(0.0, 2.0).round() as u8,
            "Transform Gizmos" => self.gizmos.enabled = on,
            "Show Axis Labels" => self.gizmos.show_axis_labels = on,
            "Allow Multiple Gizmos" => self.gizmos.allow_multiple = on,
            "Gizmo Size" => self.gizmos.size = f.clamp(1.0, 100.0),
            "Move Plane Handle Size" => self.gizmos.move_plane_size = f.clamp(1.0, 100.0),
            "Move Plane Handle Offset" => self.gizmos.move_plane_offset = f.clamp(0.0, 100.0),
            "Center Box Handle" => self.gizmos.center_box_handle = on,
            "Rotate Free Rotation" => self.gizmos.rotate_free_rotation = on,
            "Rotate Show Tripod" => self.gizmos.rotate_show_tripod = on,
            "Rotate Screen Handle" => self.gizmos.rotate_screen_handle = on,
            "Rotate Show Pie Slice" => self.gizmos.rotate_show_pie_slice = on,
            "Rotate Angle Data" => self.gizmos.rotate_angle_data = on,
            "Scale Size" => self.gizmos.scale_size = f.clamp(10.0, 400.0),
            "Move Gizmo Relative Size" => self.gizmos.move_size = f.clamp(0.0, 500.0),
            "Rotate Gizmo Relative Size" => self.gizmos.rotate_size = f.clamp(0.0, 500.0),
            "Move Plane Handles" => self.gizmos.move_plane_handles = on,
            "Scale Uniform Handle Size" => self.gizmos.scale_uniform_handle = f.clamp(1.0, 95.0),
            "Scale 2-Axis Handle Size" => self.gizmos.scale_two_axis_handle = f.clamp(0.0, 99.0),
            "Uniform 2-Axis Scaling" => self.gizmos.uniform_two_axis_scaling = on,
            "Ghosting Frames" => self.ghost_frames = v.clamp(1.0, 50.0) as u32,
            "Ghosting Nth Frame" => self.ghost_nth = v.clamp(1.0, 1000.0) as u32,
            "Ghosting Mode" => self.ghost_mode = v.clamp(0.0, 2.0) as u32,
            "Ghosting Frame Numbers" => self.ghost_frame_numbers = on,
            "Rotation Increment" => self.gizmos.rotation_increment_per_px = f.clamp(0.0, 180.0),
            "Rotation Method" => self.gizmos.rotation_method = v.clamp(0.0, 2.0) as u8,
            "Planar Angle Threshold" => self.gizmos.planar_angle_threshold = f.clamp(0.0, 90.0),
            "Move/Rotate Projection" => self.gizmos.move_projection = on,
            "Persp Sens" => self.gizmos.persp_sens = f.clamp(0.01, 100.0),
            "Viewport Orbit Snap Angle" => self.gizmos.orbit_snap_angle = f.max(0.0),
            "Applied IK Threshold" => self.applied_ik_threshold = f.max(0.0001),
            "Applied IK Iterations" => self.applied_ik_iterations = v.clamp(1.0, 10_000.0) as u32,
            "Interactive IK Threshold" => self.interactive_ik_threshold = f.max(0.0001),
            "Interactive IK Iterations" => self.interactive_ik_iterations = v.clamp(1.0, 10_000.0) as u32,
            "Always Transform Children of the World" => self.ik_transform_world_children = on,
            "Render Termination Alert" => self.render_termination_alert = on,
            "Don't Antialias Against Background" => self.dont_antialias_background = on,
            "Use Environment Alpha" => self.use_environment_alpha = on,
            "Filter Background" => self.filter_background = on,
            "Viewport Antialiasing" => self.viewport_antialiasing = if v >= 2.0 { 4 } else { 1 },
            _ => return Err(format!("unknown preference {name:?}")),
        }
        Ok(())
    }
}

/// Units Setup: system unit and display unit scale.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SystemUnit {
    #[default]
    Inches,
    Feet,
    Millimeters,
    Centimeters,
    Meters,
    Kilometers,
}

impl SystemUnit {
    pub const ALL: [SystemUnit; 6] = [SystemUnit::Inches, SystemUnit::Feet, SystemUnit::Millimeters, SystemUnit::Centimeters, SystemUnit::Meters, SystemUnit::Kilometers];

    pub fn label(self) -> &'static str {
        match self {
            SystemUnit::Inches => "Inches",
            SystemUnit::Feet => "Feet",
            SystemUnit::Millimeters => "Millimeters",
            SystemUnit::Centimeters => "Centimeters",
            SystemUnit::Meters => "Meters",
            SystemUnit::Kilometers => "Kilometers",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|u| u.label().eq_ignore_ascii_case(s))
    }

    pub fn metres(self) -> f64 {
        match self {
            SystemUnit::Inches => 0.0254,
            SystemUnit::Feet => 0.3048,
            SystemUnit::Millimeters => 0.001,
            SystemUnit::Centimeters => 0.01,
            SystemUnit::Meters => 1.0,
            SystemUnit::Kilometers => 1000.0,
        }
    }
}

/// Display Unit Scale choices (Metric, US Standard, Custom, Generic).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub enum DisplayUnits {
    #[default]
    Generic,
    Millimeters,
    Centimeters,
    Meters,
    Kilometers,
    DecimalInches,
    DecimalFeet,
    FeetDecimalInches,
    Custom { name: String, value: f32, unit: SystemUnit },
    FractionalInches,
    FractionalFeet,
    FeetFractionalInches,
}

impl DisplayUnits {
    pub const NAMES: [&'static str; 12] = ["Generic", "Millimeters", "Centimeters", "Meters", "Kilometers", "Fractional Inches", "Decimal Inches", "Fractional Feet", "Decimal Feet", "Feet w/ Fractional Inches", "Feet w/ Decimal Inches", "Custom"];

    /// The US Standard units, in the Units Setup list's order.
    pub const US: [&'static str; 6] = ["Fractional Inches", "Decimal Inches", "Fractional Feet", "Decimal Feet", "Feet w/ Fractional Inches", "Feet w/ Decimal Inches"];

    /// The fraction denominators the fractional units offer.
    pub const FRACTIONS: [u32; 9] = [1, 2, 4, 8, 10, 16, 32, 64, 100];

    /// A display unit by its Units Setup name (Custom takes its own fields).
    pub fn by_name(name: &str) -> Option<DisplayUnits> {
        Some(match name {
            "Generic" => DisplayUnits::Generic,
            "Millimeters" => DisplayUnits::Millimeters,
            "Centimeters" => DisplayUnits::Centimeters,
            "Meters" => DisplayUnits::Meters,
            "Kilometers" => DisplayUnits::Kilometers,
            "Fractional Inches" => DisplayUnits::FractionalInches,
            "Decimal Inches" => DisplayUnits::DecimalInches,
            "Fractional Feet" => DisplayUnits::FractionalFeet,
            "Decimal Feet" => DisplayUnits::DecimalFeet,
            "Feet w/ Fractional Inches" => DisplayUnits::FeetFractionalInches,
            "Feet w/ Decimal Inches" => DisplayUnits::FeetDecimalInches,
            _ => return None,
        })
    }

    /// Shown with a fraction (Fractional Inches / Feet, Feet w/ Fractional Inches).
    pub fn fractional(&self) -> bool {
        matches!(self, DisplayUnits::FractionalInches | DisplayUnits::FractionalFeet | DisplayUnits::FeetFractionalInches)
    }

    /// Feet and inches together (where Default Units applies).
    pub fn feet_and_inches(&self) -> bool {
        matches!(self, DisplayUnits::FeetDecimalInches | DisplayUnits::FeetFractionalInches)
    }

    pub fn label(&self) -> &'static str {
        match self {
            DisplayUnits::Generic => "Generic",
            DisplayUnits::Millimeters => "Millimeters",
            DisplayUnits::Centimeters => "Centimeters",
            DisplayUnits::Meters => "Meters",
            DisplayUnits::Kilometers => "Kilometers",
            DisplayUnits::DecimalInches => "Decimal Inches",
            DisplayUnits::DecimalFeet => "Decimal Feet",
            DisplayUnits::FeetDecimalInches => "Feet w/ Decimal Inches",
            DisplayUnits::Custom { .. } => "Custom",
            DisplayUnits::FractionalInches => "Fractional Inches",
            DisplayUnits::FractionalFeet => "Fractional Feet",
            DisplayUnits::FeetFractionalInches => "Feet w/ Fractional Inches",
        }
    }

    /// Size of one display unit in metres and its suffix (None = generic).
    fn scale(&self) -> Option<(f64, String)> {
        Some(match self {
            DisplayUnits::Generic => return None,
            DisplayUnits::Millimeters => (0.001, "mm".into()),
            DisplayUnits::Centimeters => (0.01, "cm".into()),
            DisplayUnits::Meters => (1.0, "m".into()),
            DisplayUnits::Kilometers => (1000.0, "km".into()),
            DisplayUnits::DecimalInches | DisplayUnits::FractionalInches => (0.0254, "\"".into()),
            DisplayUnits::DecimalFeet | DisplayUnits::FeetDecimalInches | DisplayUnits::FractionalFeet | DisplayUnits::FeetFractionalInches => (0.3048, "'".into()),
            DisplayUnits::Custom { name, value, unit } => ((*value as f64) * unit.metres(), name.clone()),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UnitsSetup {
    pub system_unit: SystemUnit,
    /// System Unit Setup: 1 unit = `system_scale` system units.
    pub system_scale: f32,
    pub display: DisplayUnits,
    /// The fractional units' denominator (1/8 shows eighths).
    #[serde(default = "eighths")]
    pub fraction: u32,
    /// Default Units of Feet w/ Inches: a number typed without a unit is feet (else inches).
    #[serde(default = "feet")]
    pub default_feet: bool,
    /// System Unit Setup > Respect System Units in Files.
    #[serde(default = "feet")]
    pub respect_system_units: bool,
}

fn eighths() -> u32 {
    8
}

fn feet() -> bool {
    true
}

impl Default for UnitsSetup {
    fn default() -> Self {
        Self { system_unit: SystemUnit::Inches, system_scale: 1.0, display: DisplayUnits::Generic, fraction: 8, default_feet: true, respect_system_units: true }
    }
}

impl UnitsSetup {
    /// Display units per scene unit, and the suffix ("" for generic units).
    pub fn display_factor(&self) -> (f64, String) {
        match self.display.scale() {
            None => (1.0, String::new()),
            Some((metres_per_display, suffix)) => ((self.system_scale as f64) * self.system_unit.metres() / metres_per_display, suffix),
        }
    }

    /// A typed length in scene units. A plain number is in display units; a
    /// number with a unit (7", -3.5in, 2', 1ft, 5'7", 10mm, 2.5cm, 1m, 0.1km
    /// or the custom unit's name) is converted. A series of numbers is
    /// summed (14 286 175, 1' 1, 3 1/8), each with its own unit; in US
    /// Standard units a plain number after feet is inches (1' 2). Fractions
    /// (18/3, 18/3cm) are read. Typographic quotes and the en dash count as
    /// " ' and -.
    pub fn parse(&self, text: &str) -> Option<f64> {
        let t: String = text
            .trim()
            .chars()
            .map(|c| match c {
                '\u{201c}' | '\u{201d}' | '\u{2033}' => '"',
                '\u{2018}' | '\u{2019}' | '\u{2032}' => '\'',
                '\u{2013}' | '\u{2212}' => '-',
                c => c,
            })
            .collect();
        let scene_metres = self.system_scale as f64 * self.system_unit.metres();
        let us = matches!(
            self.display,
            DisplayUnits::FractionalInches | DisplayUnits::DecimalInches | DisplayUnits::FractionalFeet | DisplayUnits::DecimalFeet | DisplayUnits::FeetFractionalInches | DisplayUnits::FeetDecimalInches
        );
        let t = t.replace('\'', "' ");
        let mut sum = 0.0;
        let mut any = false;
        // The sign of a feet entry carries to the inches after it (-1' 2" is -(1' 2")).
        let mut feet_sign: Option<f64> = None;
        // A whole number and the fraction after it are one mixed number (3 1/2").
        let mut toks: Vec<String> = Vec::new();
        for tok in t.split_whitespace() {
            let mixed = tok.starts_with(|c: char| c.is_ascii_digit()) && tok.contains('/') && toks.last().is_some_and(|p| p.parse::<u64>().is_ok());
            match toks.last_mut() {
                Some(p) if mixed => *p = format!("{p} {tok}"),
                _ => toks.push(tok.to_owned()),
            }
        }
        for tok in &toks {
            let tok = tok.as_str();
            let i = tok.find(|c: char| c.is_alphabetic() || c == '"' || c == '\'').unwrap_or(tok.len());
            let v: f64 = number(&tok[..i])?;
            let unit = tok[i..].trim().to_ascii_lowercase();
            let inches = |v: f64| feet_sign.map_or(v, |sg| sg * v.abs()) * (0.0254 / scene_metres);
            sum += match unit.as_str() {
                "'" | "ft" => {
                    feet_sign = Some(if tok.starts_with('-') { -1.0 } else { 1.0 });
                    v * (0.3048 / scene_metres)
                }
                "" if us && feet_sign.is_some() => inches(v),
                // Feet w/ Inches: a bare number is in the Default Units.
                "" if self.display.feet_and_inches() && !self.default_feet => v * (0.0254 / scene_metres),
                "" => v / self.display_factor().0,
                "\"" | "in" => inches(v),
                "mm" => v * (0.001 / scene_metres),
                "cm" => v * (0.01 / scene_metres),
                "m" => v * (1.0 / scene_metres),
                "km" => v * (1000.0 / scene_metres),
                u if !u.is_empty() && u.eq_ignore_ascii_case(&self.display_factor().1) => v / self.display_factor().0,
                _ => return None,
            };
            any = true;
        }
        any.then_some(sum)
    }

    pub fn format(&self, v: f32, decimals: usize) -> String {
        let (f, suffix) = self.display_factor();
        let d = v as f64 * f;
        if self.display.fractional() {
            let den = self.fraction.max(1) as f64;
            // A whole number and a reduced fraction of `den`: 3 1/8.
            let frac = |x: f64| {
                let sign = if x < 0.0 { "-" } else { "" };
                let n = (x.abs() * den).round() as u64;
                let (whole, mut num) = (n / den as u64, n % den as u64);
                let mut d = den as u64;
                let g = gcd(num, d);
                if g > 1 {
                    num /= g;
                    d /= g;
                }
                match (whole, num) {
                    (w, 0) => format!("{sign}{w}"),
                    (0, n) => format!("{sign}{n}/{d}"),
                    (w, n) => format!("{sign}{w} {n}/{d}"),
                }
            };
            return match self.display {
                DisplayUnits::FeetFractionalInches => {
                    let total_in = d * 12.0;
                    let sign = if total_in < 0.0 { "-" } else { "" };
                    let feet = (total_in.abs() / 12.0).trunc();
                    let inches = total_in.abs() - feet * 12.0;
                    // 11 63/64" can round up to a whole foot.
                    let (feet, inches) = if (inches * den).round() >= 12.0 * den { (feet + 1.0, 0.0) } else { (feet, inches) };
                    format!("{sign}{}'{}\"", feet as i64, frac(inches))
                }
                _ => format!("{}{suffix}", frac(d)),
            };
        }
        let rounded = (d * 10f64.powi(decimals as i32)).round() / 10f64.powi(decimals as i32);
        if suffix.is_empty() {
            return trim_float(rounded, decimals);
        }
        if self.display == DisplayUnits::FeetDecimalInches {
            let feet = rounded.trunc();
            let inches = (rounded - feet) * 12.0;
            return format!("{}'{}\"", feet as i64, trim_float((inches * 1000.0).round() / 1000.0, decimals));
        }
        format!("{}{suffix}", trim_float(rounded, decimals))
    }
}

fn gcd(a: u64, b: u64) -> u64 {
    if b == 0 { a.max(1) } else { gcd(b, a % b) }
}

/// A number, a fraction (1/8) or a whole number and a fraction (3 1/8).
fn number(text: &str) -> Option<f64> {
    let t = text.trim();
    if let Ok(v) = t.parse::<f64>() {
        return Some(v);
    }
    let (whole, frac) = match t.rsplit_once(' ') {
        Some((w, f)) => (w.trim().parse::<f64>().ok()?, f),
        None => (0.0, t),
    };
    let (n, d) = frac.split_once('/')?;
    let (n, d): (f64, f64) = (n.trim().parse().ok()?, d.trim().parse().ok()?);
    if d == 0.0 {
        return None;
    }
    let sign = if whole < 0.0 || (whole == 0.0 && t.starts_with('-')) { -1.0 } else { 1.0 };
    Some(sign * (whole.abs() + n.abs() / d))
}

/// Decimal string with at most `decimals` places and at least one.
fn trim_float(v: f64, decimals: usize) -> String {
    let s = format!("{v:.decimals$}");
    let s = s.trim_end_matches('0');
    let s = s.strip_suffix('.').map(|t| format!("{t}.0")).unwrap_or_else(|| s.to_owned());
    if s.is_empty() || s == "-" { "0.0".into() } else { s }
}

/// Clone Options dialog > Object.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum CloneKind {
    #[default]
    Copy,
    Instance,
    /// Until the modifier stack exists a reference behaves as an instance.
    Reference,
}

/// Axis Constraints toolbar state (F5/F6/F7 axes, F8 cycles the planes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AxisConstraint {
    X,
    Y,
    Z,
    #[default]
    XY,
    YZ,
    ZX,
    XYZ,
}

/// Main Toolbar > Use Center flyout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum CenterMode {
    #[default]
    PivotPoint,
    Selection,
    TransformCoordinate,
}

impl CenterMode {
    pub const ALL: [CenterMode; 3] = [CenterMode::PivotPoint, CenterMode::Selection, CenterMode::TransformCoordinate];
    pub fn label(self) -> &'static str {
        match self {
            CenterMode::PivotPoint => "Use Pivot Point Center",
            CenterMode::Selection => "Use Selection Center",
            CenterMode::TransformCoordinate => "Use Transform Coordinate Center",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum SubObjectId {
    Vertex(VertexId),
    Edge(HalfEdgeId),
    Face(FaceId),
}

/// Sub-object selection per node.
#[derive(Debug, Clone, Default)]
pub struct SubSelection {
    items: BTreeMap<NodeId, BTreeSet<SubObjectId>>,
}

impl SubSelection {
    pub fn clear(&mut self) {
        self.items.clear();
    }
    pub fn is_empty(&self) -> bool {
        self.items.values().all(|s| s.is_empty())
    }
    pub fn len(&self) -> usize {
        self.items.values().map(|s| s.len()).sum()
    }
    pub fn insert(&mut self, node: NodeId, id: SubObjectId) {
        self.items.entry(node).or_default().insert(id);
    }
    pub fn remove(&mut self, node: NodeId, id: SubObjectId) -> bool {
        self.items.get_mut(&node).is_some_and(|s| s.remove(&id))
    }
    pub fn contains(&self, node: NodeId, id: SubObjectId) -> bool {
        self.items.get(&node).is_some_and(|s| s.contains(&id))
    }
    pub fn toggle(&mut self, node: NodeId, id: SubObjectId) {
        if !self.remove(node, id) {
            self.insert(node, id);
        }
    }
    pub fn iter(&self) -> impl Iterator<Item = (NodeId, SubObjectId)> + '_ {
        self.items
            .iter()
            .flat_map(|(n, s)| s.iter().map(move |id| (*n, *id)))
    }
    pub fn by_node(&self) -> impl Iterator<Item = (NodeId, &BTreeSet<SubObjectId>)> + '_ {
        self.items.iter().map(|(n, s)| (*n, s))
    }
    pub fn retain_nodes(&mut self, keep: impl Fn(NodeId) -> bool) {
        self.items.retain(|n, _| keep(*n));
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tool {
    Select,
    Move,
    Rotate,
    Scale,
}

impl Tool {
    pub const ALL: [Tool; 4] = [Tool::Select, Tool::Move, Tool::Rotate, Tool::Scale];

    pub fn label(self) -> &'static str {
        match self {
            Tool::Select => "Select Object",
            Tool::Move => "Select and Move",
            Tool::Rotate => "Select and Rotate",
            Tool::Scale => "Select and Scale",
        }
    }
}

/// Viewport Configuration > ViewCube.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ViewCubeSettings {
    /// Show the ViewCube (Alt+Ctrl+V).
    pub show: bool,
    /// Show in All Views (else only in the active one).
    pub all_views: bool,
    /// ViewCube Size: 0 Large, 1 Normal, 2 Small, 3 Tiny.
    pub size: u8,
    /// Inactive Opacity, 0..=1.
    pub inactive_opacity: f32,
    /// Show Compass Below the ViewCube.
    pub compass: bool,
    /// When Dragging on the ViewCube > Snap to Closest View.
    pub snap_to_closest: bool,
    /// When Clicking on the ViewCube > Fit-to-View on View Change.
    pub fit_to_view: bool,
    /// Use Animated Transitions when Switching Views.
    pub animated: bool,
    /// Keep Scene Upright (no orbiting over the top while dragging the cube).
    pub keep_upright: bool,
    /// Angle of North (degrees): the cube's Front face turned about world Z.
    pub north: f32,
}

impl Default for ViewCubeSettings {
    fn default() -> Self {
        Self { show: true, all_views: false, size: 1, inactive_opacity: 0.5, compass: true, snap_to_closest: true, fit_to_view: false, animated: true, keep_upright: false, north: 0.0 }
    }
}

/// A stored view: the ViewCube Home view and Views > Save Active View.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SavedView {
    pub target: [f32; 3],
    pub distance: f32,
    pub yaw: f32,
    pub pitch: f32,
    #[serde(default)]
    pub roll: f32,
    #[serde(alias = "fov_y_radians")]
    pub fov_radians: f32,
    /// Save Active View keeps the shading; the Home view does not.
    #[serde(default)]
    pub shading: Option<crate::viewport::Shading>,
}

impl SavedView {
    pub fn of(vp: &crate::viewport::Viewport) -> Self {
        let c = &vp.camera;
        Self { target: c.target.to_array(), distance: c.distance, yaw: c.yaw, pitch: c.pitch, roll: c.roll, fov_radians: vp.fov_radians, shading: None }
    }

    pub fn camera(&self) -> OrbitCamera {
        OrbitCamera { target: Vec3::from_array(self.target), distance: self.distance, yaw: self.yaw, pitch: self.pitch, roll: self.roll }
    }
}

/// Which viewport view the (single, for now) viewport shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ViewKind {
    Top,
    Bottom,
    Front,
    Back,
    Left,
    Right,
    Perspective,
    Orthographic,
    Camera(NodeId),
    /// Shape view: an orthographic view put square to a shape's local XY
    /// plane (Shape Viewport); orbiting it makes it an Orthographic view.
    Shape,
}

impl ViewKind {
    /// Viewport label.
    pub fn label(self) -> &'static str {
        match self {
            ViewKind::Top => "Top",
            ViewKind::Bottom => "Bottom",
            ViewKind::Front => "Front",
            ViewKind::Back => "Back",
            ViewKind::Left => "Left",
            ViewKind::Right => "Right",
            ViewKind::Perspective => "Perspective",
            ViewKind::Orthographic => "Orthographic",
            ViewKind::Camera(_) => "Camera",
            ViewKind::Shape => "Shape",
        }
    }

    /// Orbit (yaw, pitch) in radians for the axis views; `None` for the
    /// free views, which keep the current angles.
    pub fn angles(self) -> Option<(f32, f32)> {
        use std::f32::consts::{FRAC_PI_2, PI};
        Some(match self {
            ViewKind::Front => (-FRAC_PI_2, 0.0),
            ViewKind::Back => (FRAC_PI_2, 0.0),
            ViewKind::Left => (PI, 0.0),
            ViewKind::Right => (0.0, 0.0),
            // Eye on the -Y side so +X is screen-right and +Y screen-up.
            ViewKind::Top => (-FRAC_PI_2, 1.5697),
            ViewKind::Bottom => (-FRAC_PI_2, -1.5697),
            ViewKind::Perspective | ViewKind::Orthographic | ViewKind::Camera(_) | ViewKind::Shape => return None,
        })
    }

    /// A view tied to its direction (an axis view or the Shape view): orbiting
    /// it turns it into an Orthographic (User) view.
    pub fn is_fixed(self) -> bool {
        self.angles().is_some() || self == ViewKind::Shape
    }

    pub fn is_perspective(self) -> bool {
        matches!(self, ViewKind::Perspective | ViewKind::Camera(_))
    }

    /// Construction plane of the view as (right, up, normal) world axes:
    /// Objects are created on the plane the view's home grid lies in.
    pub fn construction_plane(self) -> (Vec3, Vec3, Vec3) {
        match self {
            ViewKind::Front => (Vec3::X, Vec3::Z, -Vec3::Y),
            ViewKind::Back => (-Vec3::X, Vec3::Z, Vec3::Y),
            ViewKind::Left => (-Vec3::Y, Vec3::Z, -Vec3::X),
            ViewKind::Right => (Vec3::Y, Vec3::Z, Vec3::X),
            ViewKind::Bottom => (Vec3::X, -Vec3::Y, -Vec3::Z),
            _ => (Vec3::X, Vec3::Y, Vec3::Z),
        }
    }
}

/// Snapshot of what Shift+Z (Undo Viewport Operation) restores.
#[derive(Debug, Clone)]
pub struct ViewState {
    pub camera: OrbitCamera,
    pub view_kind: ViewKind,
    pub fov_radians: f32,
}

/// Simple snapshot stack for viewport undo (Shift+Z / Shift+Y).
#[derive(Debug, Default, Clone)]
pub struct ViewUndo {
    /// Each view before a change, with the change's name ("Zoom", "Pan"...).
    undo: Vec<(ViewState, String)>,
    redo: Vec<(ViewState, String)>,
}

/// View changes kept per viewport (the reference keeps the last 20).
pub const VIEW_UNDO_DEPTH: usize = 20;

impl ViewUndo {
    pub fn record(&mut self, before: ViewState) {
        self.record_as(before, "Change");
    }
    /// Records the view before the change named `what` (Undo View `what`).
    pub fn record_as(&mut self, before: ViewState, what: &str) {
        self.undo.push((before, what.to_owned()));
        if self.undo.len() > VIEW_UNDO_DEPTH {
            self.undo.remove(0);
        }
        self.redo.clear();
    }
    pub fn undo(&mut self, current: ViewState) -> Option<ViewState> {
        let (prev, what) = self.undo.pop()?;
        self.redo.push((current, what));
        Some(prev)
    }
    pub fn redo(&mut self, current: ViewState) -> Option<ViewState> {
        let (next, what) = self.redo.pop()?;
        self.undo.push((current, what));
        Some(next)
    }
    /// The name of the change Undo View Change would undo.
    pub fn undo_label(&self) -> Option<&str> {
        self.undo.last().map(|u| u.1.as_str())
    }
    pub fn redo_label(&self) -> Option<&str> {
        self.redo.last().map(|u| u.1.as_str())
    }
    pub fn len(&self) -> usize {
        self.undo.len()
    }
    pub fn is_empty(&self) -> bool {
        self.undo.is_empty()
    }
}

pub struct AppState {
    pub scene: Scene,
    /// The selection pivot, held for the length of one transform command
    /// (every node's frame asks for it; computing it walks every mesh).
    pub(crate) pivot_cache: std::cell::Cell<Option<Vec3>>,
    pub undo: UndoStack,
    pub selection: BTreeSet<NodeId>,
    /// The selection in the order it was picked (Collapse's Boolean takes
    /// the first picked object as the one the others are subtracted from).
    pub pick_order: Vec<NodeId>,
    pub sub_selection: SubSelection,
    /// Editable Mesh / Editable Patch settings and level flags.
    pub mesh_patch: MeshPatchSettings,
    /// Selection before / after each undo step (selection undo).
    pub sel_history: crate::sel_undo::SelHistory,
    /// Selected control points of the active FFD entry (lattice indices).
    pub ffd_selection: BTreeSet<u32>,
    /// VertexPaint: the viewport brush is on.
    pub vertex_paint_brush: bool,
    /// VertexPaint: Pick Color From Object (the eyedropper) is on.
    pub vertex_paint_pick: bool,
    /// VertexPaint: Face Selection is on (viewport clicks select the faces painting is limited to).
    pub vertex_paint_faces: bool,
    pub selection_mode: SelectionMode,
    pub active_tool: Tool,
    pub viewports: Vec<Viewport>,
    pub active_viewport: usize,
    pub layout: ViewportLayout,
    pub splits: LayoutSplits,
    pub maximized: bool,
    pub nav_mode: NavMode,
    /// Walkthrough navigation keys' state (step size, speed toggles, vertical lock).
    pub walk: WalkThrough,
    /// Configure Modifier Sets > Show All Sets in List.
    pub show_all_sets_in_list: bool,
    /// Modifier List > Use Pivot Points: a modifier added to several
    /// objects works about each one's pivot (on) or about the selection's
    /// centre as one modifier (off); kept for the session.
    pub use_pivot_points: bool,
    /// Track bar Configure > Show Frame Numbers.
    pub track_bar_frame_numbers: bool,
    /// Track bar > Configure > Show Selection Range (off: this build's default, the reference gives none).
    pub track_bar_selection_range: bool,
    /// Track bar > Filter > Keyable Tracks Only (off: this build's default, the reference gives none).
    pub track_bar_keyable_only: bool,
    /// Track bar > Filter > Parameter Collector Keys: the Parameter
    /// Collector's Show / Isolate Keys in Track Bar options reach the track
    /// bar (on: this build's default, the reference gives none).
    pub track_bar_collector_keys: bool,
    /// Track bar > Filter > List Controller – Active Only: of a List
    /// controller only the active entry's keys (off: this build's default).
    pub track_bar_list_active_only: bool,
    /// Track bar > Filter > List Controller – Hide Weights (off: this build's default).
    pub track_bar_list_hide_weights: bool,
    /// Track bar > Filter > Layer Controller – Active Only: only the active
    /// animation layer's keys (off: this build's default).
    pub track_bar_layer_active_only: bool,
    /// Track bar > Filter > Layer Controller – Hide Weights (off: this build's default).
    pub track_bar_layer_hide_weights: bool,
    /// Track bar > Configure > Snap to Frames: moved keys land on whole frames;
    /// off, they can sit between frames (on: this build's default, the reference gives none).
    pub track_bar_snap_frames: bool,
    /// Utilities > Batch ProOptimizer settings.
    pub batch_optimize: crate::batch_optimize::BatchOptimizeSettings,
    /// Views > Show Dependencies.
    pub show_dependencies: bool,
    /// Views > Show Key Times.
    pub show_key_times: bool,
    /// Views > Show Ghosting.
    pub show_ghosting: bool,
    /// Views > xView: the active mesh check and its settings.
    pub xview: crate::xview::XView,
    /// Utilities panel buttons (Configure Button Sets), by utility name.
    pub utility_buttons: Vec<String>,
    /// The button set the Utilities panel shows (Sets): a saved set's name
    /// or the built-in Default.
    pub utility_set: String,
    pub show_vertices: bool,
    pub show_statistics: bool,
    /// Nodes hidden by Isolate Selection (restored on exit).
    pub isolation: Option<Vec<NodeId>>,
    /// The viewport and its view before Isolate Selection zoomed it (restored on exit).
    pub isolation_view: Option<(usize, ViewState)>,
    pub expert_mode: bool,
    /// Tools > Display Floater is open.
    pub display_floater: bool,
    /// Tools > Selection Floater is open.
    pub selection_floater: bool,
    pub show_main_toolbar: bool,
    pub show_ribbon: bool,
    /// Customize > Show UI > Show Command Panel.
    pub show_command_panel: bool,
    /// The Show UI toggles as loaded at startup (Revert to Startup Layout).
    pub startup_ui: crate::settings::UiLayout,
    /// Modify panel: Show End Result, Pin Stack, modifier button set.
    pub show_end_result: bool,
    pub pin_stack: bool,
    pub show_modifier_set: bool,
    pub modifier_set: Vec<String>,
    /// Configure Modifier Sets > Save: the sets saved by name (kept in the settings file).
    pub saved_modifier_sets: Vec<(String, Vec<String>)>,
    /// Modifier clipboard for Cut / Copy / Paste / Paste Instanced in the stack.
    pub modifier_clipboard: Option<(NodeId, usize, loom_scene::ModifierSlot)>,
    /// Channel Info clipboard for Copy / Paste map channels.
    pub channel_clipboard: Option<loom_mesh::half_edge::MapChannel>,
    /// Edit Modifier Stack asked the UI to focus the Modify tab.
    pub focus_modify: bool,
    pub ui_locked: bool,
    pub shade_selected_faces: bool,
    /// Views > Shade Selected: selected objects shaded in wireframe views.
    pub shade_selected: bool,
    /// Viewport Configuration > ViewCube.
    pub viewcube: ViewCubeSettings,
    /// The Viewport Configuration panel to show when the dialog opens next.
    pub config_panel: Option<String>,
    /// ViewCube Home view (Set Current View as Home); None = the default Perspective.
    pub home_view: Option<SavedView>,
    /// Views > Save Active View, one per view label ("Top", "Perspective"...).
    pub saved_views: BTreeMap<String, SavedView>,
    pub selection_brackets: bool,
    pub hide_floating_dialogs: bool,
    pub hide_category: HideCategories,
    pub dialog: Option<Dialog>,
    /// Rendering > Material Editor (M): its own modeless window, open beside
    /// `dialog` so the bitmap chooser its Maps buttons open does not close it.
    pub material_editor_open: bool,
    /// Animation > Parameter Collector (Alt+2): its own modeless window.
    pub parameter_collector_open: bool,
    /// Material Editor > Material/Map Navigator: its own modeless window.
    pub material_navigator_open: bool,
    /// Rendering > Material Explorer is open.
    pub material_explorer_open: bool,
    /// Utilities > Bitmap/Photometric Path Editor is open.
    pub bitmap_path_editor_open: bool,
    /// The Material Editor's current material library (Put to Library, Mtl Library).
    pub material_library: crate::material_library::MaterialLibraryState,
    /// Type button right-click Copy / Cut: what Paste puts back.
    pub material_clip: Option<crate::material::MaterialClip>,
    /// Material Editor > Utilities: the slots (and the materials they held)
    /// before the last Reset / Condense Material Editor Slots, for Restore.
    /// Not saved with the scene, so it outlives File > Reset.
    pub material_slots_buffer: Option<(Vec<Option<loom_scene::MaterialId>>, loom_scene::material::MaterialLibrary)>,
    /// Render asked about missing map coordinates: its path / width / height for Continue.
    pub coords_pending_render: Option<(Option<String>, Option<u32>, Option<u32>)>,
    /// Continue was chosen: the next Render skips the check.
    pub missing_coords_continue: bool,
    /// Make Preview of the active slot waiting for the UI (which draws the samples):
    /// frames, size and the first file of the numbered PNG sequence.
    pub material_preview_request: Option<crate::material::MaterialPreview>,
    /// Bumped by Reload Bitmaps: the viewports read their image files again.
    pub bitmap_generation: u64,
    /// Display panel and viewport display settings (Display Color, statistics, Object Color dialog...).
    pub display: crate::display::DisplaySettings,
    /// What a Select From Scene style dialog is for (Hide/Freeze by Name...).
    pub dialog_purpose: DialogPurpose,
    pub pick_mode: Option<PickMode>,
    /// Target picked for the Align dialog.
    pub align_target: Option<NodeId>,
    /// Normal Align: the source pick while waiting for the target, then both.
    pub normal_align_source: Option<(Vec3, Vec3)>,
    pub normal_align: Option<NormalAlignPicks>,
    /// Spacing Tool > Pick Points: the two picked path ends.
    pub spacing_points: [Option<Vec3>; 2],
    /// Tools > Grids and Snaps > Activate Grid Object: the grid that is the
    /// construction plane (None: the home grid). Read it with `active_grid()`.
    pub active_grid: Option<NodeId>,
    /// Tools > Measure Distance: the first picked point.
    pub measure_from: Option<Vec3>,
    /// Spacing Tool > Pick Path: the picked shape (None: the picked points).
    pub spacing_path: Option<NodeId>,
    /// Clone and Align: the destination objects.
    pub clone_align_destinations: Vec<NodeId>,
    /// Place Highlight: each moved object's position before it began.
    pub place_highlight_from: Vec<(NodeId, Vec3)>,
    pub selection_filter: SelectionFilter,
    /// Main Toolbar > Window/Crossing: true = Window (fully enclosed only).
    pub window_selection: bool,
    pub selection_region: SelectionRegion,
    /// The Scale flyout's button: how Select and Scale scales.
    pub scale_kind: ScaleKind,
    pub coord_system: CoordSystem,
    /// Node whose coordinate system `CoordSystem::Pick` uses.
    pub pick_coord_node: Option<NodeId>,
    /// The four most recently picked systems, newest first (names in the list).
    pub pick_coord_recent: Vec<NodeId>,
    pub center_mode: CenterMode,
    /// The centre is remembered separately for single and multiple selections.
    pub center_single: CenterMode,
    pub center_multi: CenterMode,
    pub axis_constraint: AxisConstraint,
    /// Customize > Preferences values that commands and the UI read.
    pub prefs: Prefs,
    /// Customize > Units Setup.
    pub units: UnitsSetup,
    /// The units Units Setup last set: new and reset scenes start with them
    /// and the settings file keeps them (an opened file's units do not).
    pub default_units: UnitsSetup,
    /// Customize User Interface > Keyboard: the user's shortcut edits.
    pub custom_keys: crate::keymap::CustomKeys,
    /// Customize User Interface > Toolbars, Quads, Menus, Colors and the rollout order.
    pub ui_custom: crate::ui_custom::UiCustom,
    /// `ui_custom` as loaded at startup (Revert to Startup Layout).
    pub startup_custom: crate::ui_custom::UiCustom,
    /// Show Quad Menu asked the UI to open this quad set at the pointer.
    pub quad_request: Option<String>,
    /// File > Recent: opened and saved scenes, newest first.
    pub recent_files: Vec<std::path::PathBuf>,
    /// The render preset files loaded or saved, in the Preset lists of Render
    /// Setup and the Rendered Frame Window (oldest first).
    pub render_presets: Vec<std::path::PathBuf>,
    /// The preset the lists show: the one loaded or saved last.
    pub render_preset: Option<std::path::PathBuf>,
    /// Load Preset: the file Select Preset Categories loads from.
    pub render_preset_pending: Option<String>,
    /// Set when the selection region shape changes so the UI drops a
    /// half-drawn fence/lasso.
    pub region_points_reset: bool,
    /// Select and Manipulate (Main Toolbar): manipulators active.
    pub manipulate: bool,
    /// Reference coordinate system remembered per transform tool
    /// (Preferences > Reference Coordinate System > Constant off).
    pub coord_by_tool: [CoordSystem; 4],
    /// Use Center (single, multiple) and axis constraint remembered per
    /// transform tool, like `coord_by_tool`; the constraint also per level
    /// ([object, sub-object][tool]).
    pub center_by_tool: [(CenterMode, CenterMode); 4],
    pub constraint_by_tool: [[AxisConstraint; 4]; 2],
    /// Which level `axis_constraint` belongs to (true = sub-object).
    pub constraint_level_sub: bool,
    /// Keyboard Shortcut Override Toggle: when off only Main UI shortcuts work.
    pub keyboard_override: bool,
    pub named_sets: BTreeMap<String, Vec<NodeId>>,
    /// Editable Poly > Selection rollout toggles.
    pub select_by_vertex: bool,
    pub ignore_backfacing: bool,
    /// Modify Selection > Loop Mode: a click selects the whole loop.
    pub loop_mode: bool,
    pub preview_selection: PreviewSelect,
    /// Edit Geometry > Named Selections (sub-object).
    pub named_sub_selections: BTreeMap<String, Vec<(NodeId, SubObjectId)>>,
    /// Named Selections > Copy: one object's named sub-object set, for
    /// Paste onto another object at the same level.
    pub named_sub_buffer: Option<NamedSubBuffer>,
    /// Soft Selection > Paint Soft Selection brush mode.
    pub soft_paint: Option<SoftPaint>,
    /// Soft Selection > Shaded Face Toggle.
    pub soft_shaded_faces: bool,
    /// Editable Poly settings-window values.
    pub poly_settings: PolySettings,
    /// Editable Spline > Geometry / Selection rollout settings.
    pub spline_settings: crate::spline::SplineSettings,
    /// Create Line (Spline): the shape the Line tool's next line attaches to.
    pub spline_create_line_target: Option<NodeId>,
    /// Compound Objects rollout settings.
    pub compound_settings: CompoundSettings,
    /// Active Extrude / Chamfer drag mode button.
    pub poly_drag: Option<PolyDrag>,
    /// The last geometry operation, for Repeat Last Operation (;).
    pub last_poly_op: Option<crate::command::Command>,
    /// Biped Xtras > Pick Parent: the biped, the tail and Reorient to Parent.
    pub biped_xtra_pick: Option<(NodeId, String, bool)>,
    /// Light Include/Exclude tool: the light its list shows.
    pub incl_excl_light: Option<NodeId>,
    /// Light Include/Exclude tool, Geometry group: Exclude (else Include).
    pub incl_excl_exclude: bool,
    /// Target Weld / Edit Triangulation first pick.
    pub pick_source: Option<(NodeId, u32)>,
    /// Create (polygon level): vertices picked so far.
    pub create_verts: Vec<(NodeId, u32)>,
    /// Slice Plane gizmo and whether it is shown (Slice Plane mode).
    pub slice_plane: SlicePlane,
    pub slice_plane_mode: bool,
    pub slice_split: bool,
    /// Edit Geometry > Constraints.
    pub poly_constraint: PolyConstraint,
    pub full_interactivity: bool,
    pub preserve_uvs: bool,
    /// QuickSlice / Cut first pick (world point; Cut also the face).
    pub pick_point_a: Option<(NodeId, u32, Vec3)>,
    /// Active Paint Deformation brush.
    pub paint_deform: Option<PaintMode>,
    /// Freeform > PolyDraw > Branches is on.
    pub branches: bool,
    /// Soft selection weights per node, keyed by a hash of what they depend on.
    pub soft_cache: std::cell::RefCell<std::collections::HashMap<NodeId, (u64, Vec<f32>)>>,
    /// Hierarchy > Pivot: Move/Rotate act on the pivot only.
    pub affect_pivot_only: bool,
    /// Hierarchy > Pivot: Move/Rotate act on the object offset only.
    pub affect_object_only: bool,
    /// Hierarchy > Pivot: Rotate/Scale act on the links to the children only.
    pub affect_hierarchy_only: bool,
    /// Hierarchy > Adjust Transform > Don't Affect Children.
    pub dont_affect_children: bool,
    pub working_pivot: WorkingPivot,
    /// Working Pivot > Edit Working Pivot: the transform tools move the working pivot.
    pub edit_working_pivot: bool,
    /// Working Pivot > Use Working Pivot: every transform uses the Working system.
    pub use_working_pivot: bool,
    /// Working Pivot > Place Pivot To > Align To View.
    pub working_pivot_align_to_view: bool,
    /// What Edit / Use Working Pivot restore when they end.
    pub working_pivot_saved: (Option<SavedManagers>, Option<SavedManagers>),
    pub selection_locked: bool,
    pub snaps_on: bool,
    /// The snap point a Rotate / Scale drag turns about (snaps on, Auto Key
    /// off, Use Transform Coordinate Center); set while the drag lasts.
    pub snap_center: Option<Vec3>,
    pub angle_snap_on: bool,
    pub percent_snap_on: bool,
    /// Grid and Snap Settings > Snaps / Options.
    pub snaps: crate::snap::SnapSettings,
    /// Grid and Snap Settings > Home Grid.
    pub home_grid: crate::snap::HomeGrid,
    /// Grid and Snap Settings > User Grids.
    pub user_grids: crate::snap::UserGrids,
    /// The renderer rebuilds its grid buffers when set.
    pub grid_dirty: bool,
    pub auto_key: bool,
    /// Set Key mode, and the history position / node versions its pose started from.
    pub set_key_mode: bool,
    /// Modifier List use counts (the most-used section); the UI loads and saves them.
    pub modifier_usage: crate::modifier_list::Usage,
    /// Selection List: the named selection set Set Keys keys; None = "Selected".
    pub key_selection_list: Option<String>,
    pub set_key_buffer: Option<crate::anim_cmds::SetKeyBuffer>,
    /// Key Filters (which tracks Set Keys keys).
    pub key_filters: crate::anim_cmds::KeyFilters,
    /// Default In / Out tangents for new keys.
    pub default_tangent: (loom_scene::anim::TangentType, loom_scene::anim::TangentType),
    /// Key Mode: , and . jump between keys.
    pub key_step_mode: bool,
    pub playing: bool,
    /// Play Selected: only the selection plays (the rest hidden meanwhile).
    pub play_selected: bool,
    /// The Play flyout shows Play Selected (the last one used).
    pub play_flyout_selected: bool,
    /// Time Slider Capture Toggle: the mouse scrubs the time slider.
    pub time_capture: bool,
    pub playback: crate::anim_cmds::Playback,
    /// Track bar right-click > Filter.
    pub track_bar_filter: crate::anim_cmds::TrackBarFilter,
    /// Show Track Bar Toggle / Show Trajectories Toggle.
    pub show_track_bar: bool,
    pub show_trajectories: bool,
    /// Motion > Trajectories > Sub-Object Keys, and the selected key frames.
    pub trajectory_keys: bool,
    pub trajectory_selected: BTreeSet<i32>,
    /// Editable Spline > Tangent Copy: the copied handle.
    pub tangent_clipboard: Option<Vec3>,
    /// Refine with Connect: the node, its connecting spline once it exists, and
    /// the last connected point (object space).
    pub refine_chain: Option<(NodeId, Option<usize>, Vec3)>,
    /// The Refine prompt's click: node, flat knot, flat segment and parameter.
    pub refine_pending: Option<(NodeId, u32, u32, f32)>,
    /// The "Close spline?" prompt's click: line node, point, Initial Type smooth.
    pub line_close_pending: Option<(NodeId, [f32; 3], bool)>,
    /// What the last File > Import left out (the Import Summary window lists it; empty = nothing to show).
    pub import_report: Vec<String>,
    /// Soft Selection > Edit Soft Selection: viewport drags set Falloff / Pinch / Bubble.
    pub soft_edit: bool,
    /// The Track View window (Curve Editor / Dope Sheet).
    pub track_view: crate::track_view::TrackViewState,
    /// Graph Editors > Saved Track Views: named Track View settings.
    pub saved_track_views: Vec<crate::track_view::TrackViewState>,
    /// Animation Layers > Copy Animation Layer.
    pub anim_layer_clipboard: Option<loom_scene::anim_layers::AnimLayer>,
    /// List controller > Cut: the cut entry (its track's value type and the
    /// entry), until Paste or the List dialog closes.
    pub list_clipboard: Option<(loom_scene::param::ParamType, serde_json::Value)>,
    /// Reaction Manager > Create Mode.
    /// The node and track the open controller dialog (Expression, Noise,
    /// Spring, Audio) edits.
    pub ctl_track: Option<(u64, String)>,
    pub reaction_create_mode: bool,
    /// Parameter Collector > Multiple Edits (off by default).
    pub collector_multiple_edits: bool,
    /// Parameter Collector > Absolute/Relative: on = Relative (off by default).
    pub collector_relative: bool,
    /// Parameter Collector > Collection > Show / Isolate (Selected) Keys in Track Bar.
    pub collector_track_bar: crate::collector::CollectorTrackBar,
    /// Propagate Unhide/Unfreeze > Ask: the layers waiting for an answer
    /// (layer ids, unhide, unfreeze).
    pub pending_layer_propagation: Option<(Vec<u32>, bool, bool)>,
    /// Reaction Manager: the object picked in a viewport, its tracks offered.
    pub reaction_picked_node: Option<NodeId>,
    /// Views > SteeringWheels: the open wheel and its Rewind history.
    pub wheel: crate::steering::WheelState,
    /// The Brush Presets toolbar's active preset.
    pub active_brush_preset: Option<usize>,
    /// Tools > Scene Explorer windows (saved with the scene).
    pub explorers: crate::explorer::Explorers,
    /// Graph Editors > Schematic View windows (saved with the scene).
    pub schematics: crate::schematic::Schematics,
    /// Track bar: each node's tracks and key times, by (version, geom_version).
    pub key_time_cache: crate::anim_cmds::KeyTimeCache,
    /// Summary Info > Last Rendering Time: how long the last finished render took.
    pub last_render_seconds: Option<f32>,
    /// Bone Tools > Bone Edit Mode.
    pub bone_edit_mode: bool,
    /// Bone Tools > Fin Adjustment Tools: Absolute (true) or Relative (false)
    /// — Relative adds the typed change to each selected bone's own value.
    pub bone_fin_absolute: bool,
    /// Bone Tools > Fin Adjustment Tools > Copy: the copied bone and fin settings.
    pub bone_settings_clipboard: Option<Vec<(String, f64)>>,
    /// Hierarchy > IK > Interactive IK: Move turns the moved object's
    /// ancestors so it reaches the cursor.
    pub interactive_ik: bool,
    /// Display Bones: the viewports draw bones only (true) or bones and objects (false).
    pub display_bones_only: bool,
    /// Skin > Edit Envelopes: the selected vertices of the active Skin entry.
    pub skin_selection: BTreeSet<u32>,
    /// The Skin entry (node, stack index) `skin_selection` belongs to.
    pub skin_selection_owner: Option<(NodeId, usize)>,
    /// Skin > Bones list: the current bone (its envelope shows; weights edit it).
    pub skin_bone: Option<NodeId>,
    /// Skin Pose Mode: the live bone transforms, restored when the mode ends.
    pub skin_pose_live: Option<Vec<(NodeId, loom_scene::Transform)>>,
    /// Object Skin Pose Mode (Animation > Skin Pose Mode): the objects'
    /// own transforms, put back when the mode ends.
    pub object_skin_pose_live: Option<Vec<(NodeId, loom_scene::Transform)>>,
    /// Skin Pose rollout > Enabled: Position, Rotation, Scale recorded into
    /// the skin pose in Skin Pose Mode.
    pub skin_pose_enabled: [bool; 3],
    /// Weight Tool custom value.
    pub skin_custom_weight: f32,
    /// Weight Tool > Scale Weight field.
    pub skin_scale_weight: f32,
    /// Weight Tool > Paste-Pos Tolerance.
    pub skin_paste_tolerance: f32,
    /// Weight Properties > Paint Weights: LMB drags brush weights onto the current bone.
    pub skin_paint: bool,
    /// Painter Options and Paint Blend Weights.
    pub skin_painter: crate::skin::Painter,
    /// Edit Envelopes > Select filters (Vertices, Envelopes, Cross Sections) and Backface Cull.
    pub skin_filter_vertices: bool,
    pub skin_filter_envelopes: bool,
    pub skin_filter_cross_sections: bool,
    pub skin_backface_cull: bool,
    /// The selected envelope handle: 0 start, 1 end.
    pub skin_handle: Option<u8>,
    pub skin_clipboard_envelope: Option<loom_scene::skin::Envelope>,
    /// Copied weights: (position in the skinned object's space, weights by bone node).
    pub skin_clipboard_weights: Vec<(Vec3, Vec<(NodeId, f32)>)>,
    /// Skin > Gizmos: the current gizmo index.
    pub skin_gizmo: Option<usize>,
    /// Skin: cross section and lattice selections, pick modes, buffers, the Load Envelopes file.
    pub skin_ui: crate::skin::SkinUi,
    /// Morpher > Channel List: the current channel; Skin Morph: the current morph.
    pub morph_channel: usize,
    pub skin_morph_current: Option<usize>,
    /// Skin Morph list: the highlighted bone (Create Morph acts on it).
    pub skin_morph_bone: Option<NodeId>,
    /// Systems > Bones > IK Chain Assignment: Assign To Children (new chains
    /// get `bones_ik_solver`), Assign To Root (the chain starts at the root
    /// bone, else at its child).
    pub bones_ik_chain: bool,
    pub bones_ik_root: bool,
    pub bones_ik_solver: loom_scene::ik::IkSolver,
    /// Camera Match > Current Camera Error of the last Create / Modify Camera.
    pub camera_match_error: Option<f32>,
    pub current_frame: i32,
    pub frame_range: (i32, i32),
    /// The status bar's time tags (saved with the scene).
    pub time_tags: Vec<crate::time_tags::TimeTag>,
    /// Time Configuration > Time Display and Key Steps (saved with the scene).
    pub time_config: crate::time_display::TimeConfig,
    /// Viewport Configuration > Adaptive Degradation.
    pub degradation: crate::viewport::Degradation,
    /// The file the Units Mismatch dialog is open for.
    pub units_mismatch: Option<std::path::PathBuf>,
    /// Customize > Configure User Paths (saved in the settings file).
    pub paths: crate::paths::UserPaths,
    /// Grab Viewport asked the UI to capture this viewport.
    pub grab_request: Option<usize>,
    /// The label Grab Viewport puts in the picture's lower-right corner.
    pub grab_label: String,
    /// Panorama Exporter > Viewer.
    pub panorama: crate::render_output::PanoramaViewer,
    /// Utilities > IFL Manager.
    pub ifl_manager: crate::render_output::IflManager,
    /// Utilities > Shape Check: the shape being checked.
    pub shape_check: Option<NodeId>,
    /// Utilities > Color Clipboard: the utility's swatches and the open floaters'.
    pub color_clipboards: crate::color_clipboard::ColorClipboards,
    /// The last Make Preview's image file list (View / Rename Animated Sequence File).
    pub preview_file: Option<String>,
    /// New and reset scenes take the saved startup viewport configuration (the app sets it; tests do not).
    pub use_viewport_defaults: bool,
    pub fps: f32,
    /// Status bar coordinate display: Offset mode (vs Absolute).
    pub offset_mode: bool,
    pub status_prompt: String,
    /// FBX Export > Warning manager: the exported file and the conversions
    /// it reports, shown until closed.
    pub export_warnings: Option<(String, Vec<String>)>,
    /// Edit > Hold buffer (in memory until the .loom format lands in phase 4).
    /// Auto Backup clock (`autosave::tick`).
    pub autosave: crate::autosave::AutosaveState,
    /// New / Reset / Open / Exit waiting for the Save Changes prompt's save to finish.
    pub pending_file_action: Option<crate::viewport::PendingFileAction>,
    /// Set by File > Exit (after the prompt); the window closes.
    pub exit_requested: bool,
    /// The Edit UVWs window (Unwrap UVW).
    pub uv_editor: UvEditor,
    /// Unwrap options saved as defaults (Save Current Settings As Default).
    pub uv_defaults: UvEditor,
    /// Point To Point Seam: the last picked vertex.
    pub seam_point: Option<u32>,
    /// Merge dialog: the chosen file and its object names.
    pub merge_pending: Option<(std::path::PathBuf, Vec<String>)>,
    /// The Merge list is choosing objects for File > XRef Objects, not Merge.
    pub merge_as_xref: bool,
    /// When each referenced (XRef) file was last read: its modification time.
    pub xref_seen: std::collections::BTreeMap<String, std::time::SystemTime>,
    /// The reference (path, XRef Scene) an XRef dialog's Browse picks a file for.
    pub xref_browse: Option<(String, bool)>,
    /// When the XRef files were last checked for changes (`xref::tick`).
    pub xref_checked: Option<std::time::Instant>,
    /// The XRef Scene whose Bind waits for the parent pick (`PickMode::XrefBind`).
    pub xref_bind: Option<String>,
    /// FBX / OBJ import and export options (the format dialogs; saved in the settings).
    pub exchange: crate::exchange::ExchangeOptions,
    /// The file an FBX / OBJ options dialog is open for, and whether it exports the selection only.
    pub exchange_pending: Option<(std::path::PathBuf, bool)>,
    /// Customize > Show UI > Show Layers Toolbar.
    pub show_layers_toolbar: bool,
    /// File > File Properties and Summary Info > Description (saved in the scene file).
    pub file_properties: crate::file::FileProperties,
    /// The scene's file (File > Save writes here); None = Untitled.
    pub file: Option<std::path::PathBuf>,
    /// File > Set Project Folder: the project the file dialogs start in (a settings value).
    pub project_folder: Option<std::path::PathBuf>,
    /// Views > Update During Spinner Drag (default on).
    pub update_during_spinner_drag: bool,
    /// File > Replace: the scene file chosen, while the object list is open.
    pub replace_source: Option<std::path::PathBuf>,
    /// Set by commands that changed geometry; the renderer clears it.
    pub mesh_dirty: bool,
    /// A Render waiting for the UI's renderer (the command layer has no GPU).
    pub pending_render: Option<RenderRequest>,
    /// Render To Texture's lit elements, waiting for the UI's renderer.
    pub pending_bake: Option<crate::bake::BakeRequest>,
    /// The Render To Texture dialog is open (modeless, beside other dialogs).
    pub render_to_texture_open: bool,
    /// The Rendered Frame Window, its image and the render in progress.
    pub rendered: crate::render::RenderedFrame,
    /// The Environment and Effects dialog (open panel, exposure preview).
    pub environment_ui: crate::environment::EnvironmentUi,
}

/// A render for the UI's renderer: viewport `viewport` with `settings`
/// (Render Setup at the time of the request), into the Rendered Frame Window.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RenderRequest {
    pub viewport: usize,
    pub settings: loom_scene::render::RenderSettings,
    /// The selection, for Area to Render > Selected.
    pub selection: Vec<NodeId>,
    /// Also write the image here when done.
    pub save_path: Option<String>,
    /// Iterative: Region and Selected keep the rest of the window's image.
    pub iterative: bool,
    /// Exposure Control > Render Preview: into the rollout's thumbnail
    /// (`AppState::environment_ui`), not the Rendered Frame Window.
    pub preview: bool,
    /// Render through this camera instead of the viewport's view (Batch
    /// Render tasks use their own camera).
    pub camera: Option<NodeId>,
    /// A Panorama Exporter cube face from `camera`'s position: 0-5 for
    /// +X, -X, +Y, -Y, +Z, -Z (world axes), a 90 degree square view.
    pub cube_face: Option<u8>,
    /// ActiveShade: into its window's image, not the Rendered Frame Window.
    pub active_shade: bool,
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

impl AppState {
    /// Keeps `pick_order` in step with the selection: deselected objects
    /// leave it, newly selected ones join at the end.
    pub fn sync_pick_order(&mut self) {
        let sel = &self.selection;
        self.pick_order.retain(|id| sel.contains(id));
        let have: std::collections::HashSet<NodeId> = self.pick_order.iter().copied().collect();
        self.pick_order.extend(sel.iter().copied().filter(|id| !have.contains(id)));
    }

    /// The selection in pick order.
    pub fn picked(&self) -> Vec<NodeId> {
        let mut v: Vec<NodeId> = self.pick_order.iter().copied().filter(|id| self.selection.contains(id)).collect();
        let have: std::collections::HashSet<NodeId> = v.iter().copied().collect();
        v.extend(self.selection.iter().copied().filter(|id| !have.contains(id)));
        v
    }

    pub fn new() -> Self {
        Self {
            scene: Scene::new(),
            undo: UndoStack::new(100),
            selection: BTreeSet::new(),
            pick_order: Vec::new(),
            sub_selection: SubSelection::default(),
            mesh_patch: MeshPatchSettings::default(),
            sel_history: Default::default(),
            selection_mode: SelectionMode::Object,
            active_tool: Tool::Select,
            viewports: default_kinds(ViewportLayout::FourGrid).into_iter().map(Viewport::new).collect(),
            active_viewport: 3,
            layout: ViewportLayout::FourGrid,
            splits: LayoutSplits::default(),
            maximized: false,
            nav_mode: NavMode::None,
            walk: WalkThrough::default(),
            show_all_sets_in_list: false,
            use_pivot_points: false,
            track_bar_frame_numbers: true,
            track_bar_selection_range: false,
            track_bar_keyable_only: false,
            track_bar_snap_frames: true,
            track_bar_collector_keys: true,
            track_bar_list_active_only: false,
            track_bar_list_hide_weights: false,
            track_bar_layer_active_only: false,
            track_bar_layer_hide_weights: false,
            batch_optimize: Default::default(),
            show_dependencies: false,
            show_key_times: false,
            show_ghosting: false,
            xview: crate::xview::XView::default(),
            // Resource Collector, IFL Manager, Shape Check, Follow/Bank and Batch ProOptimizer are under More... only.
            utility_buttons: default_utility_buttons(),
            utility_set: DEFAULT_UTILITY_SET.to_owned(),
            show_vertices: false,
            show_statistics: false,
            isolation: None,
            isolation_view: None,
            expert_mode: false,
            display_floater: false,
            selection_floater: false,
            show_main_toolbar: true,
            show_ribbon: true,
            show_command_panel: true,
            startup_ui: crate::settings::UiLayout::DEFAULT,
            show_end_result: false,
            pin_stack: false,
            show_modifier_set: false,
            modifier_set: vec!["XForm".into(), "Normal".into(), "Smooth".into(), "Poly Select".into()],
            saved_modifier_sets: Vec::new(),
            modifier_clipboard: None,
            channel_clipboard: None,
            focus_modify: false,
            ui_locked: false,
            shade_selected_faces: false,
            shade_selected: false,
            viewcube: ViewCubeSettings::default(),
            config_panel: None,
            home_view: None,
            saved_views: BTreeMap::new(),
            selection_brackets: true,
            hide_floating_dialogs: false,
            hide_category: HideCategories::default(),
            dialog: None,
            material_editor_open: false,
            parameter_collector_open: false,
            material_navigator_open: false,
            material_explorer_open: false,
            bitmap_path_editor_open: false,
            material_library: Default::default(),
            material_slots_buffer: None,
            material_clip: None,
            coords_pending_render: None,
            missing_coords_continue: false,
            material_preview_request: None,
            bitmap_generation: 0,
            display: Default::default(),
            dialog_purpose: DialogPurpose::Select,
            pick_mode: None,
            align_target: None,
            normal_align_source: None,
            normal_align: None,
            spacing_points: [None, None],
            active_grid: None,
            measure_from: None,
            spacing_path: None,
            clone_align_destinations: Vec::new(),
            place_highlight_from: Vec::new(),
            selection_filter: SelectionFilter::All,
            window_selection: false,
            selection_region: SelectionRegion::Rectangular,
            scale_kind: ScaleKind::Uniform,
            coord_system: CoordSystem::View,
            pick_coord_node: None,
            pick_coord_recent: Vec::new(),
            center_mode: CenterMode::PivotPoint,
            pivot_cache: std::cell::Cell::new(None),
            center_single: CenterMode::PivotPoint,
            center_multi: CenterMode::Selection,
            axis_constraint: AxisConstraint::XY,
            prefs: Prefs::default(),
            units: UnitsSetup::default(),
            default_units: UnitsSetup::default(),
            custom_keys: Default::default(),
            ui_custom: Default::default(),
            startup_custom: Default::default(),
            quad_request: None,
            recent_files: Vec::new(),
            render_presets: Vec::new(),
            render_preset: None,
            render_preset_pending: None,
            region_points_reset: false,
            manipulate: false,
            coord_by_tool: [CoordSystem::View; 4],
            center_by_tool: [(CenterMode::PivotPoint, CenterMode::Selection); 4],
            constraint_by_tool: [[AxisConstraint::XY; 4]; 2],
            constraint_level_sub: false,
            keyboard_override: true,
            ffd_selection: BTreeSet::new(),
            vertex_paint_brush: false,
            vertex_paint_pick: false,
            vertex_paint_faces: false,
            named_sets: BTreeMap::new(),
            select_by_vertex: false,
            ignore_backfacing: false,
            loop_mode: false,
            preview_selection: PreviewSelect::Off,
            named_sub_selections: BTreeMap::new(),
            named_sub_buffer: None,
            soft_paint: None,
            soft_shaded_faces: false,
            poly_settings: PolySettings::default(),
            spline_settings: crate::spline::SplineSettings::default(),
            spline_create_line_target: None,
            compound_settings: CompoundSettings::default(),
            poly_drag: None,
            last_poly_op: None,
            pick_source: None,
            create_verts: Vec::new(),
            slice_plane: SlicePlane::default(),
            slice_plane_mode: false,
            slice_split: false,
            poly_constraint: PolyConstraint::None,
            full_interactivity: true,
            preserve_uvs: false,
            pick_point_a: None,
            biped_xtra_pick: None,
            incl_excl_light: None,
            incl_excl_exclude: false,
            paint_deform: None,
            branches: false,
            soft_cache: Default::default(),
            affect_pivot_only: false,
            affect_object_only: false,
            affect_hierarchy_only: false,
            dont_affect_children: false,
            working_pivot: WorkingPivot::default(),
            edit_working_pivot: false,
            use_working_pivot: false,
            working_pivot_align_to_view: false,
            working_pivot_saved: (None, None),
            selection_locked: false,
            snaps_on: false,
            snap_center: None,
            angle_snap_on: false,
            percent_snap_on: false,
            snaps: crate::snap::SnapSettings::default(),
            home_grid: crate::snap::HomeGrid::default(),
            user_grids: crate::snap::UserGrids::default(),
            grid_dirty: true,
            auto_key: false,
            set_key_mode: false,
            key_selection_list: None,
            modifier_usage: Default::default(),
            set_key_buffer: None,
            key_filters: Default::default(),
            default_tangent: (loom_scene::anim::TangentType::Auto, loom_scene::anim::TangentType::Auto),
            key_step_mode: false,
            play_selected: false,
            play_flyout_selected: false,
            time_capture: false,
            playing: false,
            playback: Default::default(),
            track_bar_filter: Default::default(),
            show_track_bar: true,
            show_trajectories: false,
            trajectory_keys: false,
            trajectory_selected: BTreeSet::new(),
            tangent_clipboard: None,
            refine_chain: None,
            refine_pending: None,
            line_close_pending: None,
            import_report: Vec::new(),
            soft_edit: false,
            track_view: Default::default(),
            saved_track_views: Vec::new(),
            anim_layer_clipboard: None,
            list_clipboard: None,
            ctl_track: None,
            reaction_create_mode: false,
            collector_multiple_edits: false,
            collector_relative: false,
            collector_track_bar: Default::default(),
            pending_layer_propagation: None,
            reaction_picked_node: None,
            wheel: Default::default(),
            active_brush_preset: None,
            explorers: Default::default(),
            schematics: Default::default(),
            key_time_cache: Default::default(),
            last_render_seconds: None,
            bone_edit_mode: false,
            bone_fin_absolute: true,
            bone_settings_clipboard: None,
            interactive_ik: false,
            display_bones_only: false,
            skin_selection: BTreeSet::new(),
            skin_selection_owner: None,
            skin_bone: None,
            skin_pose_live: None,
            object_skin_pose_live: None,
            skin_pose_enabled: [true; 3],
            skin_custom_weight: 0.5,
            skin_scale_weight: 0.95,
            skin_paste_tolerance: 0.1,
            skin_paint: false,
            skin_painter: crate::skin::Painter::default(),
            skin_filter_vertices: false,
            skin_filter_envelopes: true,
            skin_filter_cross_sections: true,
            skin_backface_cull: false,
            skin_handle: None,
            skin_clipboard_envelope: None,
            skin_clipboard_weights: Vec::new(),
            skin_gizmo: None,
            skin_ui: crate::skin::SkinUi::default(),
            morph_channel: 0,
            skin_morph_current: None,
            skin_morph_bone: None,
            bones_ik_chain: false,
            bones_ik_root: false,
            bones_ik_solver: loom_scene::ik::IkSolver::HI,
            camera_match_error: None,
            time_tags: Vec::new(),
            time_config: Default::default(),
            degradation: Default::default(),
            units_mismatch: None,
            paths: Default::default(),
            grab_request: None,
            grab_label: String::new(),
            panorama: Default::default(),
            ifl_manager: Default::default(),
            color_clipboards: Default::default(),
            shape_check: None,
            preview_file: None,
            use_viewport_defaults: false,
            current_frame: 0,
            frame_range: (0, 100),
            fps: 30.0,
            offset_mode: false,
            status_prompt: "Click or click-and-drag to select objects".to_owned(),
            export_warnings: None,
            autosave: crate::autosave::AutosaveState::default(),
            pending_file_action: None,
            exit_requested: false,
            uv_editor: UvEditor::default(),
            pending_render: None,
            pending_bake: None,
            render_to_texture_open: false,
            rendered: Default::default(),
            environment_ui: Default::default(),
            uv_defaults: UvEditor::default(),
            seam_point: None,
            merge_pending: None,
            merge_as_xref: false,
            xref_seen: Default::default(),
            xref_browse: None,
            xref_checked: None,
            xref_bind: None,
            exchange: Default::default(),
            exchange_pending: None,
            show_layers_toolbar: false,
            file_properties: Default::default(),
            file: None,
            project_folder: None,
            update_during_spinner_drag: true,
            replace_source: None,
            mesh_dirty: false,
        }
    }

    pub fn active(&self) -> &Viewport {
        &self.viewports[self.active_viewport.min(self.viewports.len() - 1)]
    }

    pub fn active_mut(&mut self) -> &mut Viewport {
        let i = self.active_viewport.min(self.viewports.len() - 1);
        &mut self.viewports[i]
    }

    pub fn view_state(&self) -> ViewState {
        let v = self.active();
        ViewState {
            camera: v.camera.clone(),
            view_kind: v.kind,
            fov_radians: v.fov_radians,
        }
    }

    /// Records the active viewport's state for Shift+Z.
    pub fn record_view(&mut self) {
        self.record_view_as("Change");
    }

    /// Records the active view before the change named `what` ("Zoom", "Pan", "Orbit"...).
    pub fn record_view_as(&mut self, what: &str) {
        let before = self.view_state();
        self.active_mut().view_undo.record_as(before, what);
    }

    /// A scene length in the display units (Units Setup), e.g. "2.54m".
    pub fn format_units(&self, v: f32) -> String {
        self.units.format(v, self.prefs.spinner_precision)
    }

    /// Applies the per-single/multiple centre memory after a selection change.
    pub fn refresh_center_mode(&mut self) {
        self.center_mode = if self.selection.len() > 1 { self.center_multi } else { self.center_single };
    }

    /// Viewport label text: the view name, or the camera's name for a camera view.
    pub fn view_label(&self, index: usize) -> String {
        let Some(vp) = self.viewports.get(index) else { return String::new() };
        match vp.kind {
            ViewKind::Camera(id) => self.scene.node(id).map(|n| n.name.clone()).unwrap_or_else(|| "Camera".to_owned()),
            k => k.label().to_owned(),
        }
    }

    /// Whether a node may be selected (visible, not frozen, passes the filter).
    pub fn is_selectable(&self, node: &Node) -> bool {
        let layer_frozen = self.scene.layer(node.layer).is_some_and(|l| l.frozen);
        self.is_visible(node) && !node.frozen && !layer_frozen && self.selection_filter.accepts(node)
    }

    /// What a click on `id` selects: the outermost closed group or closed
    /// Container it belongs to, else the node itself.
    pub fn selection_target(&self, id: NodeId) -> NodeId {
        let container = self.scene.ancestors(id).into_iter().rev().find(|a| self.scene.node(*a).and_then(|n| n.container.as_ref()).is_some_and(|c| !c.open));
        match (self.scene.closed_group_of(id), container) {
            (Some(g), Some(c)) => {
                if self.scene.ancestors(c).contains(&g) {
                    g
                } else {
                    c
                }
            }
            (g, c) => g.or(c).unwrap_or(id),
        }
    }

    /// Whether a node shows in viewports (own flag and Hide by Category).
    /// The node's XRef Scene display options: (Visible, Box); (true, false)
    /// for a node no XRef Scene holds.
    pub fn xref_display(&self, id: loom_scene::NodeId) -> (bool, bool) {
        if self.scene.xrefs.is_empty() {
            return (true, false);
        }
        self.scene.xrefs.iter().find(|r| r.scene && r.nodes.iter().any(|(_, n)| *n == id)).map(|r| (r.visible, r.box_display)).unwrap_or((true, false))
    }

    pub fn is_visible(&self, node: &Node) -> bool {
        // XRef Scenes > Visible off: hidden in the viewports.
        if !self.xref_display(node.id).0 {
            return false;
        }
        if self.playing && self.play_selected && !self.selection.contains(&node.id) {
            return false;
        }
        if node.hidden || self.scene.layer(node.layer).is_some_and(|l| l.hidden) {
            return false;
        }
        // Display > Hide Frozen Objects, Hide by Category > Bone Objects.
        if (self.display.hide_frozen && (node.frozen || self.scene.layer(node.layer).is_some_and(|l| l.frozen))) || (self.display.hide_bones && node.object.is_bone()) {
            return false;
        }
        // A hidden group head hides its members.
        let mut cur = node.parent;
        while let Some(p) = cur {
            let Some(pn) = self.scene.node(p) else { break };
            if pn.object.is_group_head() && pn.hidden {
                return false;
            }
            // A container overriding its objects' properties hides them with it.
            if pn.container.as_ref().is_some_and(|c| c.override_properties) && (pn.hidden || self.scene.layer(pn.layer).is_some_and(|l| l.hidden)) {
                return false;
            }
            cur = pn.parent;
        }
        let c = &self.hide_category;
        // A camera's or light's target goes with its owner's category (looked
        // for only while one of those categories is hidden).
        let owner = if matches!(node.object, ObjectKind::Dummy { .. }) && (c.cameras || c.lights || c.helpers) { target_owner(&self.scene, node.id) } else { None };
        !match owner.unwrap_or(&node.object) {
            ObjectKind::Camera { .. } => c.cameras,
            ObjectKind::Light(_) => c.lights,
            o if o.is_shape() => c.shapes,
            o if hidden_as_helper(o) => c.helpers,
            _ => c.geometry,
        }
    }

    /// World-space bounds of the given nodes (visible ones only).
    pub fn bounds_of(&self, ids: impl Iterator<Item = NodeId>) -> Option<(Vec3, Vec3)> {
        let mut min = Vec3::splat(f32::INFINITY);
        let mut max = Vec3::splat(f32::NEG_INFINITY);
        let mut any = false;
        for id in ids {
            let Some(node) = self.scene.node(id) else { continue };
            if !self.is_visible(node) || self.scene.display_of(node).ignore_extents {
                continue;
            }
            let world = self.scene.object_matrix(id);
            for v in node.cage_mesh().vertices() {
                let p = world.transform_point3(v.position);
                min = min.min(p);
                max = max.max(p);
                any = true;
            }
        }
        any.then_some((min, max))
    }

    pub fn scene_bounds(&self) -> Option<(Vec3, Vec3)> {
        self.bounds_of(self.scene.nodes().map(|n| n.id))
    }

    /// World bounds of one node's mesh regardless of visibility or extents flags.
    pub fn object_bounds(&self, id: NodeId) -> Option<(Vec3, Vec3)> {
        let node = self.scene.node(id)?;
        let world = self.scene.object_matrix(id);
        let mut min = Vec3::splat(f32::INFINITY);
        let mut max = Vec3::splat(f32::NEG_INFINITY);
        let mut any = false;
        for v in node.cage_mesh().vertices() {
            let p = world.transform_point3(v.position);
            min = min.min(p);
            max = max.max(p);
            any = true;
        }
        any.then_some((min, max))
    }

    pub fn selection_bounds(&self) -> Option<(Vec3, Vec3)> {
        if !self.sub_selection.is_empty() {
            let mut min = Vec3::splat(f32::INFINITY);
            let mut max = Vec3::splat(f32::NEG_INFINITY);
            let mut any = false;
            for (node_id, ids) in self.sub_selection.by_node() {
                let Some(node) = self.scene.node(node_id) else { continue };
                let world = self.scene.object_matrix(node_id);
                let mesh = node.cage_mesh();
                for v in crate::execute::vertices_of(&mesh, ids) {
                    if let Some(p) = mesh.vertex_position(v) {
                        let p = world.transform_point3(p);
                        min = min.min(p);
                        max = max.max(p);
                        any = true;
                    }
                }
            }
            return any.then_some((min, max));
        }
        self.bounds_of(self.selection.iter().copied())
    }

    /// Soft selection weight per vertex of a poly node: 0 everywhere when
    /// Use Soft Selection is off; the locked / painted weights when any;
    /// else the falloff curve from the current sub-object selection.
    pub fn soft_weights(&self, id: NodeId) -> Vec<f32> {
        let Some(node) = self.scene.node(id) else { return Vec::new() };
        if let Some(so) = node.edit_spline() {
            // Spline soft selection: straight-line distance to the nearest selected vertex.
            let pts = so.shape.knot_positions();
            if !so.soft.on {
                return vec![0.0; pts.len()];
            }
            let selected: Vec<usize> = crate::execute::selected_vertices(self).into_iter().filter(|(nid, _)| *nid == id).flat_map(|(_, vs)| vs).map(|v| v.0 as usize).collect();
            let s = &so.soft;
            // Edge Distance: only vertices within that many steps along the same spline.
            let near = |i: usize, j: usize| -> bool {
                let Some(n) = s.edge_distance else { return true };
                let (Some((si, ki)), Some((sj, kj))) = (so.shape.knot_at(i), so.shape.knot_at(j)) else { return false };
                if si != sj {
                    return false;
                }
                let sp = &so.shape.splines[si];
                let d = ki.abs_diff(kj);
                let d = if sp.closed { d.min(sp.knots.len() - d) } else { d };
                d <= n as usize
            };
            return pts
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    if selected.contains(&i) {
                        return 1.0;
                    }
                    let d = selected.iter().filter(|j| near(i, **j)).filter_map(|j| pts.get(*j)).map(|q| q.distance(*p)).fold(f32::INFINITY, f32::min);
                    if d.is_finite() { loom_mesh::soft_select::curve(d, s.falloff.get(), s.pinch.get(), s.bubble.get()) } else { 0.0 }
                })
                .collect();
        }
        let Some(poly) = node.edit_poly() else { return Vec::new() };
        let n = poly.mesh.vertex_count();
        if !poly.soft.on {
            return vec![0.0; n];
        }
        if let Some(p) = &poly.soft.painted {
            if p.len() == n {
                return p.clone();
            }
        }
        let selected: Vec<loom_mesh::VertexId> = crate::execute::selected_vertices(self).into_iter().filter(|(nid, _)| *nid == id).flat_map(|(_, vs)| vs).collect();
        if selected.is_empty() {
            return vec![0.0; n];
        }
        let view_dir = {
            let cam = &self.active().camera;
            let world = (cam.target - cam.eye_position()).normalize_or_zero();
            // Face normals are in object space: bring the view there too.
            glam::Mat3::from_mat4(self.scene.object_matrix(id)).transpose() * world
        };
        // Cached per node version + selection + view (the viewports ask every frame).
        let key = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            node.version.hash(&mut h);
            for v in &selected {
                v.0.hash(&mut h);
            }
            view_dir.x.to_bits().hash(&mut h);
            view_dir.y.to_bits().hash(&mut h);
            view_dir.z.to_bits().hash(&mut h);
            poly.soft.affect_backfacing.hash(&mut h);
            poly.soft.edge_distance.hash(&mut h);
            poly.soft.falloff.get().to_bits().hash(&mut h);
            poly.soft.pinch.get().to_bits().hash(&mut h);
            poly.soft.bubble.get().to_bits().hash(&mut h);
            h.finish()
        };
        if let Some((k, w)) = self.soft_cache.borrow().get(&id) {
            if *k == key {
                return w.clone();
            }
        }
        let w = loom_mesh::soft_select::weights(
            &poly.mesh,
            &selected,
            poly.soft.falloff.get(),
            poly.soft.pinch.get(),
            poly.soft.bubble.get(),
            poly.soft.edge_distance,
            poly.soft.affect_backfacing,
            Some(view_dir),
        );
        self.soft_cache.borrow_mut().insert(id, (key, w.clone()));
        w
    }

    /// The first selected node whose active stack entry is an FFD, with the
    /// entry index: the FFD shortcut group is live.
    /// The selected node's Unwrap UVW entry: the active one, else the topmost.
    pub fn unwrap_entry(&self) -> Option<(NodeId, usize)> {
        self.selection.iter().find_map(|id| {
            let n = self.scene.node(*id)?;
            if let Some(a) = n.active_entry {
                if matches!(n.modifiers.get(a)?.modifier, loom_scene::Modifier::UnwrapUVW(_)) {
                    return Some((*id, a));
                }
            }
            n.modifiers.iter().rposition(|s| matches!(s.modifier, loom_scene::Modifier::UnwrapUVW(_))).map(|i| (*id, i))
        })
    }

    /// The Unwrap UVW keyboard group is live while the Edit UVWs window is open.
    pub fn unwrap_active(&self) -> bool {
        self.uv_editor.open && self.unwrap_entry().is_some()
    }

    /// The selected node's Skin entry: the active one, else the topmost.
    pub fn skin_entry(&self) -> Option<(NodeId, usize)> {
        self.selection.iter().find_map(|id| {
            let n = self.scene.node(*id)?;
            if let Some(a) = n.active_entry {
                if matches!(n.modifiers.get(a)?.modifier, loom_scene::Modifier::Skin(_)) {
                    return Some((*id, a));
                }
            }
            n.modifiers.iter().rposition(|s| matches!(s.modifier, loom_scene::Modifier::Skin(_))).map(|i| (*id, i))
        })
    }

    /// Edit Envelopes is on: the Skin entry is active at its Envelope level.
    pub fn skin_active(&self) -> bool {
        self.skin_entry().is_some_and(|(id, a)| self.scene.node(id).is_some_and(|n| n.active_entry == Some(a) && n.modifiers[a].sub_level == 1))
    }

    /// The selected node's UVW Map entry: the active one, else the topmost.
    pub fn uvw_map_entry(&self) -> Option<(NodeId, usize)> {
        self.selection.iter().find_map(|id| {
            let n = self.scene.node(*id)?;
            if let Some(a) = n.active_entry {
                if matches!(n.modifiers.get(a)?.modifier, loom_scene::Modifier::UVWMap { .. }) {
                    return Some((*id, a));
                }
            }
            n.modifiers.iter().rposition(|s| matches!(s.modifier, loom_scene::Modifier::UVWMap { .. })).map(|i| (*id, i))
        })
    }

    pub fn ffd_active(&self) -> Option<(NodeId, usize)> {
        self.selection.iter().find_map(|id| {
            let n = self.scene.node(*id)?;
            let a = n.active_entry?;
            matches!(n.modifiers.get(a)?.modifier, loom_scene::Modifier::FFD { .. }).then_some((*id, a))
        })
    }

    /// An Editable Spline is selected (sub-object levels mean Vertex / Segment / Spline).
    pub fn spline_selected(&self) -> bool {
        self.selection.iter().any(|id| self.scene.node(*id).is_some_and(|n| n.edit_spline().is_some()))
    }

    /// Sub-object level name as the selected object calls it (Editable Spline:
    /// Vertex / Segment / Spline; Editable Poly: Vertex / Edge / Border / Polygon / Element).
    pub fn level_label(&self, mode: SelectionMode) -> &'static str {
        if self.patch_selected() {
            return match mode {
                SelectionMode::Vertex if self.mesh_patch.handle_level => "Handle",
                SelectionMode::Face => "Patch",
                other => other.label(),
            };
        }
        if self.tri_mesh_selected() {
            return match mode {
                SelectionMode::Face if !self.mesh_patch.polygon_level => "Face",
                SelectionMode::Face => "Polygon",
                other => other.label(),
            };
        }
        if self.spline_selected() {
            match mode {
                SelectionMode::Edge | SelectionMode::Border => "Segment",
                SelectionMode::Face | SelectionMode::Element => "Spline",
                other => other.label(),
            }
        } else {
            mode.label()
        }
    }

    /// An Editable Mesh (or an active Edit Mesh entry) is selected.
    pub fn tri_mesh_selected(&self) -> bool {
        self.selection.iter().any(|id| self.scene.node(*id).is_some_and(|n| n.edits_tri_mesh()))
    }

    /// An Editable Patch (or an active Edit Patch entry) is selected.
    pub fn patch_selected(&self) -> bool {
        self.selection.iter().any(|id| self.scene.node(*id).is_some_and(|n| n.edit_patch().is_some()))
    }

    /// A selected node's active stack entry is an Edit Poly: its shortcut group is live.
    pub fn edit_poly_active(&self) -> bool {
        self.selection.iter().any(|id| self.scene.node(*id).is_some_and(|n| n.editing_entry().is_some()))
    }

    /// An Editable Poly is selected, so the Editable Poly shortcut group is live.
    pub fn poly_selected(&self) -> bool {
        self.selection.iter().any(|id| self.scene.node(*id).is_some_and(|n| n.edit_poly().is_some()))
    }

    /// Keyboard resolution: with Keyboard Shortcut Override on, the
    /// Editable Poly group wins while an Editable Poly is selected; the
    /// Main UI group always applies.
    /// Unsaved changes since the last Save / Open / Reset.
    pub fn dirty(&self) -> bool {
        !self.undo.is_saved()
    }

    /// Window title: "name.loom * - 3dLoom".
    pub fn title(&self) -> String {
        let name = self.file.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "Untitled".into());
        let star = if self.dirty() { " *" } else { "" };
        format!("{name}{star} - 3dLoom")
    }

    /// The shortcut groups live in this state, highest priority first; Main UI is last.
    /// With Keyboard Shortcut Override off only Main UI is live.
    pub fn active_keymaps(&self) -> Vec<&crate::keymap::Keymap> {
        let mut groups = Vec::new();
        if self.keyboard_override {
            if crate::normals::entry(self).is_some_and(|(id, i)| self.scene.node(id).is_some_and(|n| n.active_entry == Some(i) && n.modifiers[i].sub_level == 1)) {
                groups.push("Edit Normals");
            }
            // A focused Track View window takes its own group first.
            if self.track_view.open && self.track_view.focused {
                groups.push("Track View");
            }
            if self.unwrap_active() {
                groups.push("Unwrap UVW");
            }
            if self.skin_active() {
                groups.push("Skin");
            }
            if self.spline_selected() {
                groups.push("Editable Spline");
            }
            if self.ffd_active().is_some() {
                groups.push("FFD");
            }
            if self.edit_poly_active() {
                groups.push("Edit Poly");
            }
            // An Editable Patch takes the level keys 1-5 of the group too.
            if self.poly_selected() || self.patch_selected() {
                groups.push("Editable Poly");
            }
        }
        groups.push("Main UI");
        groups.into_iter().map(|g| self.custom_keys.get(g)).collect()
    }

    pub fn hotkey(&self, chord: crate::keymap::Chord) -> Option<&'static str> {
        let action = self.active_keymaps().into_iter().find_map(|km| km.lookup(chord));
        if action == Some("Selection Lock Toggle") && !self.prefs.space_selection_lock {
            return None;
        }
        action
    }

    /// The chord that runs `action` here, as a label ("W", "Ctrl+Z"), from the live
    /// groups in priority order. `None` when no live group binds it.
    pub fn shortcut_label(&self, action: &str) -> Option<String> {
        self.active_keymaps().into_iter().find_map(|km| km.chord_for(action)).map(|c| c.label())
    }

    /// World-space pivot of the current selection (centre of bounds).
    /// The named selection sets the lists show: a set whose objects were
    /// all deleted is left out (it comes back when an undo restores them).
    pub fn live_named_sets(&self) -> impl Iterator<Item = (&String, &Vec<NodeId>)> {
        self.named_sets.iter().filter(|(_, ids)| ids.iter().any(|id| self.scene.node(*id).is_some()))
    }

    pub fn selection_pivot(&self) -> Vec3 {
        if self.slice_plane_mode {
            return self.slice_plane.origin;
        }
        if self.edit_working_pivot {
            return self.working_pivot.origin;
        }
        if let Some(p) = crate::skin::pivot(self) {
            return p;
        }
        if let Some(p) = self.pivot_cache.get() {
            return p;
        }
        self.selection_bounds()
            .map(|(a, b)| (a + b) * 0.5)
            .unwrap_or(Vec3::ZERO)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    /// Screen-right vector of an orbit camera looking at the origin.
    fn screen_right(yaw: f32, pitch: f32) -> Vec3 {
        let cam = OrbitCamera { yaw, pitch, distance: 10.0, target: Vec3::ZERO, roll: 0.0 };
        let forward = (cam.target - cam.eye_position()).normalize();
        forward.cross(Vec3::Z).normalize()
    }

    #[test]
    fn top_and_front_views_put_x_on_screen_right() {
        for kind in [ViewKind::Top, ViewKind::Front, ViewKind::Bottom] {
            let (yaw, pitch) = kind.angles().unwrap();
            let right = screen_right(yaw, pitch);
            assert!(right.abs_diff_eq(Vec3::X, 1e-3), "{kind:?}: right = {right}");
        }
    }
}

/// Edit UVWs > the editor's transform tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum TvMode {
    #[default]
    Move,
    MoveHorizontal,
    MoveVertical,
    Rotate,
    Scale,
    ScaleHorizontal,
    ScaleVertical,
    Freeform,
    Pan,
    Tweak,
}

/// Edit UVWs > sub-object level of the texture coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum TvLevel {
    #[default]
    Vertex,
    Edge,
    Face,
}

/// What the editor draws behind the coordinates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum UvTexture {
    #[default]
    Checker,
    None,
    Bitmap(String),
}

/// Edit UVWs window state and its dialogs' settings (Flatten / Normal /
/// Unfold / Pack / Relax / Stitch / Pelt / Render UVW Template / Options).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UvEditor {
    pub open: bool,
    pub zoom: f32,
    pub pan: [f32; 2],
    pub mode: TvMode,
    pub level: TvLevel,
    pub show_map: bool,
    /// 0 UV, 1 VW, 2 WU.
    pub plane: u32,
    pub texture: UvTexture,
    pub soft_selection: bool,
    pub soft_falloff: f32,
    /// Soft selection falloff measured in XY (3D) space instead of UV.
    pub soft_xy: bool,
    pub soft_edge_distance: bool,
    pub soft_edge_range: u32,
    pub select_element: bool,
    pub sync_selection: bool,
    pub lock_selected: bool,
    pub filter_selected_polygons: bool,
    pub ignore_backfacing: bool,
    pub auto_pin_moved: bool,
    pub always_bring_up: bool,
    pub show_vertex_connections: bool,
    pub show_hidden_edges: bool,
    pub show_shared: bool,
    pub show_counter: bool,
    pub show_edge_distortion: bool,
    pub show_local_distortion: bool,
    pub grid_visible: bool,
    pub snap: bool,
    pub grid_snap: bool,
    pub vertex_snap: bool,
    pub edge_snap: bool,
    pub freeform_snap: bool,
    pub blend_tiles: bool,
    pub brightness_center_tile: bool,
    pub open_edge_mode: bool,
    pub uv_edge_mode: bool,
    pub geom_element_mode: bool,
    pub display_quick_map_gizmo: bool,
    /// Display Seams (in the editor).
    pub display_seams_in_editor: bool,
    /// Map Parameters > Edit Seams mode: viewport edge clicks toggle seams.
    pub edit_seams: bool,
    /// Bumped by Update Map so the editor reloads its bitmap.
    pub map_version: u32,
    /// Pivot offset of the transform gizmo from the selection centre (UV).
    pub pivot: [f32; 2],
    /// Freeform mode: a click inside the gizmo box selects.
    #[serde(default)]
    pub allow_select_inside_gizmo: bool,
    /// Paint Select Mode and its brush radius in pixels.
    #[serde(default)]
    pub paint_select: bool,
    #[serde(default = "default_paint_size")]
    pub paint_size: f32,
    /// Sketch: the tool is waiting for a stroke; the order vertices were picked in.
    #[serde(default)]
    pub sketch: bool,
    #[serde(default)]
    pub sketch_order: Vec<u32>,
    #[serde(default)]
    pub sketch_dialog: bool,
    /// Sketch Tool dialog: Select By 0 Pick, 1 Drag Pick, 2 Use Current Selection.
    #[serde(default)]
    pub sketch_select_by: u32,
    /// Align To: 0 Free Form, 1 Line, 2 Box, 3 Circle.
    #[serde(default)]
    pub sketch_align: u32,
    #[serde(default)]
    pub sketch_show_order: bool,
    #[serde(default)]
    pub sketch_interactive: bool,
    /// Spline Map: 0 Circular, 1 Planar (Normalize Map comes from the modifier).
    #[serde(default)]
    pub spline_map_mapping: u32,
    /// Peel > LSCM Interactive (Peel Mode) toggle.
    #[serde(default)]
    pub lscm_interactive: bool,
    // Options dialog.
    pub weld_threshold: f32,
    pub constant_update: bool,
    pub grid_size: f32,
    pub checker_tiling: f32,
    pub tile_bitmap: bool,
    pub tiles: u32,
    pub tile_brightness: f32,
    pub bitmap_size: [u32; 2],
    // Flatten / Normal / Unfold / Pack / Relax / Stitch / Pelt / Planar.
    pub flatten_angle: f32,
    pub flatten_spacing: f32,
    pub flatten_normalize: bool,
    pub flatten_rotate: bool,
    pub flatten_fill_holes: bool,
    /// 0 Angle, 1 Smoothing Group, 2 Material ID.
    pub flatten_by: u32,
    /// 0 Back/Front, 1 Left/Right, 2 Top/Bottom, 3 Box, 4 Diamond.
    pub normal_kind: u32,
    pub normal_spacing: f32,
    pub normal_normalize: bool,
    pub normal_rotate: bool,
    pub normal_align_width: bool,
    /// 0 Walk to closest face, 1 Walk to farthest face.
    pub unfold_walk: u32,
    pub unfold_normalize: bool,
    /// 0 Linear, 1 Recursive.
    pub pack_method: u32,
    pub pack_spacing: f32,
    pub pack_normalize: bool,
    pub pack_rotate: bool,
    pub pack_fill_holes: bool,
    pub relax_iterations: u32,
    pub relax_amount: f32,
    pub relax_stretch: f32,
    /// 0 Face Angles, 1 Edge Angles, 2 Centers.
    pub relax_by: u32,
    pub relax_keep_boundary: bool,
    pub stitch_bias: f32,
    /// Stitch Tool > Align Clusters / Scale Clusters (both default on).
    pub stitch_align: bool,
    pub stitch_scale: bool,
    pub pelt_iterations: u32,
    pub planar_threshold: f32,
    pub template_width: u32,
    pub template_height: u32,
    /// 0 Wire, 1 Solid.
    pub template_mode: u32,
    /// Copied tvs for Paste (uv per corner of the copied faces).
    pub clipboard: Vec<[f32; 3]>,
    /// Named groups of tvs (Group Selected).
    pub groups: Vec<Vec<u32>>,
}

impl Default for UvEditor {
    fn default() -> Self {
        Self {
            open: false,
            zoom: 1.0,
            pan: [0.0, 0.0],
            mode: TvMode::Move,
            level: TvLevel::Vertex,
            show_map: true,
            plane: 0,
            texture: UvTexture::Checker,
            soft_selection: false,
            soft_falloff: 0.1,
            soft_xy: false,
            soft_edge_distance: false,
            soft_edge_range: 1,
            select_element: false,
            sync_selection: true,
            lock_selected: false,
            filter_selected_polygons: false,
            ignore_backfacing: false,
            auto_pin_moved: true,
            always_bring_up: true,
            show_vertex_connections: false,
            show_hidden_edges: false,
            show_shared: false,
            show_counter: true,
            show_edge_distortion: false,
            show_local_distortion: false,
            grid_visible: true,
            snap: false,
            grid_snap: false,
            vertex_snap: false,
            edge_snap: false,
            freeform_snap: false,
            blend_tiles: false,
            brightness_center_tile: true,
            open_edge_mode: false,
            uv_edge_mode: false,
            geom_element_mode: false,
            display_quick_map_gizmo: false,
            display_seams_in_editor: true,
            edit_seams: false,
            map_version: 0,
            pivot: [0.0, 0.0],
            allow_select_inside_gizmo: false,
            paint_select: false,
            paint_size: 10.0,
            sketch: false,
            sketch_order: Vec::new(),
            sketch_dialog: false,
            sketch_select_by: 2,
            sketch_align: 1,
            sketch_show_order: false,
            sketch_interactive: false,
            spline_map_mapping: 0,
            lscm_interactive: false,
            weld_threshold: 0.01,
            constant_update: false,
            grid_size: 0.1,
            checker_tiling: 1.0,
            tile_bitmap: true,
            tiles: 1,
            tile_brightness: 0.5,
            bitmap_size: [256, 256],
            flatten_angle: 45.0,
            flatten_spacing: 0.02,
            flatten_normalize: true,
            flatten_rotate: true,
            flatten_fill_holes: true,
            flatten_by: 0,
            normal_kind: 0,
            normal_spacing: 0.02,
            normal_normalize: true,
            normal_rotate: true,
            normal_align_width: true,
            unfold_walk: 0,
            unfold_normalize: true,
            pack_method: 1,
            pack_spacing: 0.02,
            pack_normalize: true,
            pack_rotate: true,
            pack_fill_holes: true,
            relax_iterations: 100,
            relax_amount: 0.1,
            relax_stretch: 0.0,
            relax_by: 1,
            relax_keep_boundary: false,
            stitch_bias: 0.5,
            stitch_align: true,
            stitch_scale: true,
            pelt_iterations: 50,
            planar_threshold: 15.0,
            template_width: 1024,
            template_height: 1024,
            template_mode: 0,
            clipboard: Vec::new(),
            groups: Vec::new(),
        }
    }
}

impl UvEditor {
    /// Unwrap Options and dialog values by name (`Set Unwrap Option`).
    pub fn set(&mut self, name: &str, v: f64) -> Result<(), String> {
        let b = v != 0.0;
        let f = v as f32;
        let u = v.max(0.0) as u32;
        match name {
            "Weld Threshold" => self.weld_threshold = f.max(0.0),
            "Spline Map Mapping" => self.spline_map_mapping = (v.max(0.0) as u32).min(1),
            "Paint Select Size" => self.paint_size = f.clamp(1.0, 200.0),
            "Sketch Select By" => self.sketch_select_by = (v.max(0.0) as u32).min(2),
            "Sketch Align" => self.sketch_align = (v.max(0.0) as u32).min(3),
            "Sketch Show Vertex Order" => self.sketch_show_order = v != 0.0,
            "Sketch Interactive Mode" => self.sketch_interactive = v != 0.0,
            "Constant Update" => self.constant_update = b,
            "Grid Size" => self.grid_size = f.max(0.001),
            "Checker Tiling" => self.checker_tiling = f.max(0.01),
            "Tile Bitmap" => self.tile_bitmap = b,
            "Tiles" => self.tiles = u.clamp(1, 10),
            "Tile Brightness" => self.tile_brightness = f.clamp(0.0, 1.0),
            "Bitmap Width" => self.bitmap_size[0] = u.clamp(16, 8192),
            "Bitmap Height" => self.bitmap_size[1] = u.clamp(16, 8192),
            "Soft Selection Falloff" => self.soft_falloff = f.max(0.0),
            "Flatten Angle" => self.flatten_angle = f.clamp(0.0, 180.0),
            "Flatten Spacing" => self.flatten_spacing = f.clamp(0.0, 1.0),
            "Flatten Normalize" => self.flatten_normalize = b,
            "Flatten Rotate Clusters" => self.flatten_rotate = b,
            "Flatten Fill Holes" => self.flatten_fill_holes = b,
            "Flatten By" => self.flatten_by = u.min(2),
            "Normal Mapping" => self.normal_kind = u.min(4),
            "Normal Spacing" => self.normal_spacing = f.clamp(0.0, 1.0),
            "Normal Normalize" => self.normal_normalize = b,
            "Normal Rotate Clusters" => self.normal_rotate = b,
            "Normal Align By Width" => self.normal_align_width = b,
            "Unfold Walk" => self.unfold_walk = u.min(1),
            "Unfold Normalize" => self.unfold_normalize = b,
            "Pack Method" => self.pack_method = u.min(1),
            "Pack Spacing" => self.pack_spacing = f.clamp(0.0, 1.0),
            "Pack Normalize" => self.pack_normalize = b,
            "Pack Rotate Clusters" => self.pack_rotate = b,
            "Pack Fill Holes" => self.pack_fill_holes = b,
            "Relax Iterations" => self.relax_iterations = u.clamp(1, 10000),
            "Relax Amount" => self.relax_amount = f.clamp(0.0, 1.0),
            "Relax Stretch" => self.relax_stretch = f.clamp(0.0, 1.0),
            "Relax By" => self.relax_by = u.min(2),
            "Relax Keep Boundary Points Fixed" => self.relax_keep_boundary = b,
            "Stitch Bias" => self.stitch_bias = f.clamp(0.0, 1.0),
            "Stitch Align Clusters" => self.stitch_align = b,
            "Stitch Scale Clusters" => self.stitch_scale = b,
            "Pelt Iterations" => self.pelt_iterations = u.clamp(1, 10000),
            "Planar Threshold" => self.planar_threshold = f.clamp(0.0, 180.0),
            "Template Width" => self.template_width = u.clamp(16, 8192),
            "Template Height" => self.template_height = u.clamp(16, 8192),
            "Template Mode" => self.template_mode = u.min(1),
            "Zoom" => self.zoom = f.clamp(0.01, 1000.0),
            "Pan U" => self.pan[0] = f,
            "Pan V" => self.pan[1] = f,
            "Pivot U" => self.pivot[0] = f,
            "Pivot V" => self.pivot[1] = f,
            _ => return Err(format!("no Unwrap option {name:?}")),
        }
        Ok(())
    }
}

fn default_paint_size() -> f32 {
    10.0
}

/// Hide by Category > Helpers covers the helper objects (dummies, points,
/// tape, grids, IK goals...); cameras have their own category, and group
/// heads and bipeds stay with Geometry.
pub fn hidden_as_helper(o: &ObjectKind) -> bool {
    o.is_helper() && !matches!(o, ObjectKind::Camera { .. } | ObjectKind::Group { .. } | ObjectKind::Biped(_))
}

/// The camera, light or tape whose target `id` is.
fn target_owner(scene: &loom_scene::Scene, id: NodeId) -> Option<&ObjectKind> {
    scene.nodes().map(|n| &n.object).find(|o| match o {
        ObjectKind::Camera { target, .. } | ObjectKind::Tape { target, .. } => *target == Some(id),
        ObjectKind::Light(l) => l.target == Some(id),
        _ => false,
    })
}
