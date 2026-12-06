//! The command registry. Every user action, hotkey, menu item and MCP tool
//! resolves to one `Command`. Names are the action names.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::OnceLock;

/// Answer to the Save Changes prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SaveChangesReply {
    Yes,
    No,
    Cancel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Group {
    /// The "Main UI" action group.
    MainUI,
    /// The "Editable Poly" action group (active with an Editable Poly selected).
    EditablePoly,
    /// The "FFD" action group (active with an FFD entry active in the stack).
    FFD,
    /// The "Unwrap UVW" action group (active while the Edit UVWs window is open).
    UnwrapUVW,
    /// The "Skin" action group (active with a Skin entry at its Envelope level).
    Skin,
    /// The "Track View" action group (live while a Track View window has focus).
    TrackView,
    /// The "Edit Normals" action group (live at an Edit Normals entry's Normal level).
    EditNormals,
    /// Commands that have no UI action (agent/MCP API, parametric calls).
    Loom,
}

#[derive(Debug, Clone)]
pub struct CommandInfo {
    pub name: &'static str,
    pub group: Group,
    pub description: &'static str,
    /// JSON schema (`{"type":"object","properties":{..},"required":[..]}`).
    pub args_schema: Value,
}

/// Describes how an argument type appears in the JSON schema.
pub trait ArgSchema {
    fn schema() -> Value;
    fn optional() -> bool {
        false
    }
}

macro_rules! schema_for {
    ($($t:ty => $v:expr),* $(,)?) => { $(impl ArgSchema for $t { fn schema() -> Value { $v } })* };
}
schema_for! {
    f32 => json!({"type":"number"}),
    f64 => json!({"type":"number"}),
    u32 => json!({"type":"integer","minimum":0}),
    u64 => json!({"type":"integer","minimum":0}),
    i32 => json!({"type":"integer"}),
    bool => json!({"type":"boolean"}),
    String => json!({"type":"string"}),
    [f32; 3] => json!({"type":"array","items":{"type":"number"},"minItems":3,"maxItems":3}),
    [i32; 2] => json!({"type":"array","items":{"type":"integer"},"minItems":2,"maxItems":2}),
}
impl ArgSchema for loom_scene::render::TimeOutput {
    fn schema() -> Value {
        json!({"type":"string","enum":["Single","ActiveSegment","Range","Frames"]})
    }
}
impl ArgSchema for loom_scene::render::ElementKind {
    fn schema() -> Value {
        json!({"type":"string","enum":["Alpha","Background","Blend","Diffuse","IlluminanceHdr","Lighting","LuminanceHdr","Matte","ObjectId","Reflection","Refraction","SelfIllumination","Shadow","Specular","Velocity","ZDepth"]})
    }
}
impl ArgSchema for loom_scene::render::PngType {
    fn schema() -> Value {
        json!({"type":"string","enum":["Rgb24","Rgb48","Gray8","Gray16"]})
    }
}
impl ArgSchema for crate::render_output::GChannel {
    fn schema() -> Value {
        json!({"type":"string","enum":["ZDepth","ObjectId","NodeRenderId","Normal","Coverage"]})
    }
}
impl ArgSchema for loom_scene::render::AdvancedPlugin {
    fn schema() -> Value {
        json!({"type":"string","enum":["None","LightTracer"]})
    }
}
impl ArgSchema for loom_scene::render::ColorRange {
    fn schema() -> Value {
        json!({"type":"string","enum":["Clamp","Scale"]})
    }
}
impl ArgSchema for loom_scene::MotionBlur {
    fn schema() -> Value {
        json!({"type":"string","enum":["None","Object","Image"]})
    }
}
impl ArgSchema for loom_scene::render::RenderArea {
    fn schema() -> Value {
        json!({"type":"string","enum":["View","Selected","Region","Crop","Blowup"]})
    }
}
impl ArgSchema for loom_scene::PointKind {
    fn schema() -> Value {
        json!({"type":"string","enum":["Corner","Bezier","BezierCorner"]})
    }
}
impl ArgSchema for loom_scene::render::AaFilter {
    fn schema() -> Value {
        json!({"type":"string","enum":["Area","Blackman","CatmullRom","Cubic","MitchellNetravali","Quadratic","Soften"]})
    }
}
impl ArgSchema for loom_scene::render::AoQuality {
    fn schema() -> Value {
        json!({"type":"string","enum":["Low","Medium","High","Ultra"]})
    }
}
impl ArgSchema for loom_scene::render::Tonemapper {
    fn schema() -> Value {
        json!({"type":"string","enum":["None","Reinhard","Aces","AgX","TonyMcMapface","BlenderFilmic"]})
    }
}
impl ArgSchema for loom_scene::environment::EnvMapping {
    fn schema() -> Value {
        json!({"type":"string","enum":["Screen","Spherical","Cylindrical","ShrinkWrap"]})
    }
}
impl ArgSchema for loom_scene::environment::ExposureKind {
    fn schema() -> Value {
        json!({"type":"string","enum":["None","Automatic","Linear","Logarithmic"]})
    }
}
impl ArgSchema for loom_scene::environment::LayerFalloff {
    fn schema() -> Value {
        json!({"type":"string","enum":["Top","Bottom","None"]})
    }
}
impl ArgSchema for loom_scene::environment::BlurType {
    fn schema() -> Value {
        json!({"type":"string","enum":["Uniform","Directional","Radial"]})
    }
}
impl ArgSchema for loom_scene::anim::Ort {
    fn schema() -> Value {
        json!({"type":"string","enum":["Constant","Cycle","Loop","PingPong","Linear","RelativeRepeat"]})
    }
}
impl ArgSchema for crate::track_view::KeyArg {
    fn schema() -> Value {
        json!({"type":"object","properties":{"id":{"type":"integer","minimum":0},"track":{"type":"string"},"comp":{"type":"integer","minimum":0},"time":{"type":"number"}},"required":["id","track","time"]})
    }
}
impl ArgSchema for crate::collector::ParamArg {
    fn schema() -> Value {
        json!({"type":"object","properties":{"id":{"type":"integer","minimum":0},"param":{"type":"string"}},"required":["id","param"]})
    }
}
impl ArgSchema for Value {
    fn schema() -> Value {
        json!({})
    }
}
impl ArgSchema for crate::file::MergeDuplicate {
    fn schema() -> Value {
        json!({"type":"object","properties":{"name":{"type":"string"},"action":{"type":"string","enum":["merge","skip","delete_old","rename","auto_rename"]},"new_name":{"type":"string"}},"required":["name","action"]})
    }
}
impl<T: ArgSchema> ArgSchema for Option<T> {
    fn schema() -> Value {
        T::schema()
    }
    fn optional() -> bool {
        true
    }
}
impl<T: ArgSchema> ArgSchema for Vec<T> {
    fn schema() -> Value {
        json!({"type":"array","items": T::schema()})
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PrimitiveKind {
    Box,
    Cone,
    Sphere,
    GeoSphere,
    Cylinder,
    Tube,
    Torus,
    Pyramid,
    Teapot,
    Plane,
}
impl PrimitiveKind {
    /// Object Type rollout order of the Standard Primitives.
    pub const ALL: [PrimitiveKind; 10] = [
        PrimitiveKind::Box, PrimitiveKind::Cone, PrimitiveKind::Sphere, PrimitiveKind::GeoSphere, PrimitiveKind::Cylinder,
        PrimitiveKind::Tube, PrimitiveKind::Torus, PrimitiveKind::Pyramid, PrimitiveKind::Teapot, PrimitiveKind::Plane,
    ];
    pub fn label(self) -> &'static str {
        match self {
            PrimitiveKind::Box => "Box", PrimitiveKind::Cone => "Cone", PrimitiveKind::Sphere => "Sphere",
            PrimitiveKind::GeoSphere => "GeoSphere", PrimitiveKind::Cylinder => "Cylinder", PrimitiveKind::Tube => "Tube",
            PrimitiveKind::Torus => "Torus", PrimitiveKind::Pyramid => "Pyramid", PrimitiveKind::Teapot => "Teapot",
            PrimitiveKind::Plane => "Plane",
        }
    }
}
impl ArgSchema for PrimitiveKind {
    fn schema() -> Value {
        json!({"type":"string","enum":["box","cone","sphere","geosphere","cylinder","tube","torus","pyramid","teapot","plane"]})
    }
}
/// Create > Shapes > Splines object types (Line is the Line tool's own commands).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ShapeKind {
    Rectangle,
    Circle,
    Ellipse,
    Arc,
    Donut,
    NGon,
    Star,
    Helix,
}
impl ShapeKind {
    /// Object Type rollout order (after Line).
    pub const ALL: [ShapeKind; 8] = [ShapeKind::Rectangle, ShapeKind::Circle, ShapeKind::Ellipse, ShapeKind::Arc, ShapeKind::Donut, ShapeKind::NGon, ShapeKind::Star, ShapeKind::Helix];
    pub fn label(self) -> &'static str {
        match self {
            ShapeKind::Rectangle => "Rectangle", ShapeKind::Circle => "Circle", ShapeKind::Ellipse => "Ellipse", ShapeKind::Arc => "Arc",
            ShapeKind::Donut => "Donut", ShapeKind::NGon => "NGon", ShapeKind::Star => "Star", ShapeKind::Helix => "Helix",
        }
    }
}
impl ArgSchema for ShapeKind {
    fn schema() -> Value {
        json!({"type":"string","enum":["rectangle","circle","ellipse","arc","donut","ngon","star","helix"]})
    }
}

impl ArgSchema for [u32; 2] {
    fn schema() -> Value {
        json!({"type":"array","items":{"type":"integer"},"minItems":2,"maxItems":2})
    }
}

impl ArgSchema for [f32; 2] {
    fn schema() -> Value {
        json!({"type":"array","items":{"type":"number"},"minItems":2,"maxItems":2})
    }
}

impl ArgSchema for [u8; 3] {
    fn schema() -> Value {
        json!({"type":"array","items":{"type":"integer","minimum":0,"maximum":255},"minItems":3,"maxItems":3})
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SelectOp {
    Replace,
    Add,
    Subtract,
}
impl ArgSchema for SaveChangesReply {
    fn schema() -> Value {
        json!({ "type": "string", "enum": ["yes", "no", "cancel"] })
    }
}

impl ArgSchema for SelectOp {
    fn schema() -> Value {
        json!({"type":"string","enum":["replace","add","subtract"]})
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Axis {
    X,
    Y,
    Z,
}
impl Axis {
    pub fn label(self) -> &'static str {
        match self {
            Axis::X => "X",
            Axis::Y => "Y",
            Axis::Z => "Z",
        }
    }
}
impl ArgSchema for crate::snap::SnapMode {
    fn schema() -> Value {
        json!({"type":"string","enum":["Snap2D","Snap25D","Snap3D"]})
    }
}
impl ArgSchema for loom_scene::anim::TangentType {
    fn schema() -> Value {
        json!({"type":"string","enum":["Auto","Smooth","Linear","Step","Fast","Slow","Custom"]})
    }
}
impl ArgSchema for crate::time_display::TimeDisplay {
    fn schema() -> Value {
        json!({"type":"string","enum":["Frames","SMPTE","FrameTicks","MmSsTicks"]})
    }
}
impl ArgSchema for crate::anim_cmds::TrackBarFilter {
    fn schema() -> Value {
        json!({"type":"string","enum":["AllKeys","AllTransformKeys","CurrentTransform","Object","Material"]})
    }
}
impl ArgSchema for crate::anim_cmds::PlayDirection {
    fn schema() -> Value {
        json!({"type":"string","enum":["Forward","Reverse","PingPong"]})
    }
}
impl ArgSchema for crate::state::AlignPoint {
    fn schema() -> Value {
        json!({"type":"string","enum":["Minimum","Center","PivotPoint","Maximum"]})
    }
}
impl ArgSchema for crate::state::PaintMode {
    fn schema() -> Value {
        json!({"type":"string","enum":["PushPull","Relax","Revert"]})
    }
}
impl ArgSchema for u16 {
    fn schema() -> Value {
        json!({"type":"integer","minimum":0,"maximum":65535})
    }
}
impl ArgSchema for crate::state::TessKind {
    fn schema() -> Value {
        json!({"type":"string","enum":["Edge","Face"]})
    }
}
impl ArgSchema for crate::state::ExtrudeKind {
    fn schema() -> Value {
        json!({"type":"string","enum":["Group","LocalNormal","ByPolygon"]})
    }
}
impl ArgSchema for crate::state::MirrorAxis {
    fn schema() -> Value {
        json!({"type":"string","enum":["X","Y","Z","XY","YZ","ZX"]})
    }
}
impl ArgSchema for crate::state::SpacingContext {
    fn schema() -> Value {
        json!({"type":"string","enum":["Centers","Edges"]})
    }
}
impl ArgSchema for crate::state::CloneKind {
    fn schema() -> Value {
        json!({"type":"string","enum":["Copy","Instance","Reference"]})
    }
}
impl ArgSchema for Axis {
    fn schema() -> Value {
        json!({"type":"string","enum":["x","y","z"]})
    }
}

impl ArgSchema for crate::viewport::ViewportLayout {
    fn schema() -> Value {
        json!({"type":"string","enum":["Single","TwoV","TwoH","ThreeLeftBig","ThreeTopBig","ThreeRightBig","ThreeBottomBig","ThreeCols","ThreeRows","FourGrid","FourLeftBig","FourRightBig","FourTopBig","FourBottomBig"]})
    }
}
impl ArgSchema for crate::viewport::Shading {
    fn schema() -> Value {
        json!({"type":"string","enum":["SmoothHighlights","Smooth","FacetsHighlights","Facets","Flat","HiddenLine","LitWireframes","Wireframe","BoundingBox","Realistic"]})
    }
}
impl ArgSchema for crate::state::ViewKind {
    fn schema() -> Value {
        json!({"type":"string","enum":["Top","Bottom","Front","Back","Left","Right","Perspective","Orthographic"]})
    }
}

impl ArgSchema for crate::state::SelectionMode {
    fn schema() -> Value {
        json!({"type":"string","enum":["object","vertex","edge","border","face","element"]})
    }
}
impl ArgSchema for crate::state::SelectionFilter {
    fn schema() -> Value {
        json!({"type":"string","enum":["All","Geometry","Shapes","Lights","Cameras","Helpers","Bone","IKChainObject","Point"]})
    }
}
impl ArgSchema for crate::state::SelectionRegion {
    fn schema() -> Value {
        json!({"type":"string","enum":["Rectangular","Circular","Fence","Lasso","Paint"]})
    }
}
impl ArgSchema for crate::state::ScaleKind {
    fn schema() -> Value {
        json!({"type":"string","enum":["Uniform","NonUniform","Squash"]})
    }
}
impl ArgSchema for crate::state::CoordSystem {
    fn schema() -> Value {
        json!({"type":"string","enum":["View","Screen","World","Parent","Local","Gimbal","Grid","Pick"]})
    }
}
impl ArgSchema for crate::state::CenterMode {
    fn schema() -> Value {
        json!({"type":"string","enum":["PivotPoint","Selection","TransformCoordinate"]})
    }
}
impl ArgSchema for [f32; 4] {
    fn schema() -> Value {
        json!({"type":"array","items":{"type":"number"},"minItems":4,"maxItems":4})
    }
}
impl ArgSchema for [u32; 3] {
    fn schema() -> Value {
        json!({"type":"array","items":{"type":"integer","minimum":0},"minItems":3,"maxItems":3})
    }
}
impl ArgSchema for [bool; 3] {
    fn schema() -> Value {
        json!({"type":"array","items":{"type":"boolean"},"minItems":3,"maxItems":3})
    }
}

/// Declares the `Command` enum and its registry in one place so a variant
/// cannot exist without a name, group and description.
macro_rules! commands {
    ($( $variant:ident => $name:literal, $group:ident, $desc:literal $({ $($field:ident : $ty:ty),* $(,)? })? ; )*) => {
        #[derive(Debug, Clone, Serialize, Deserialize)]
        #[serde(tag = "cmd", content = "args")]
        pub enum Command {
            $( #[serde(rename = $name)] $variant $({ $($field: $ty),* })? , )*
        }

        impl Command {
            pub fn name(&self) -> &'static str {
                match self { $( Command::$variant { .. } => $name, )* }
            }

            /// The command's action group (from the registry).
            pub fn group(&self) -> Group {
                let n = self.name();
                registry().iter().find(|i| i.name == n).map(|i| i.group).unwrap_or(Group::Loom)
            }
        }

        pub fn registry() -> &'static [CommandInfo] {
            static REG: OnceLock<Vec<CommandInfo>> = OnceLock::new();
            // Each schema is built by a function of its own: one function
            // building them all needs a stack frame that grows with the
            // number of commands (unoptimised builds overflowed a test
            // thread's 2 MB stack).
            static TABLE: &[(&str, Group, &str, fn() -> Value)] = &[ $( ($name, Group::$group, $desc, || {
                #[allow(unused_mut)]
                let mut props = serde_json::Map::new();
                #[allow(unused_mut)]
                let mut required: Vec<Value> = Vec::new();
                $( $(
                    props.insert(stringify!($field).to_owned(), <$ty as ArgSchema>::schema());
                    if !<$ty as ArgSchema>::optional() { required.push(json!(stringify!($field))); }
                )* )?
                json!({"type":"object","properties": props, "required": required})
            }), )* ];
            REG.get_or_init(|| TABLE.iter().map(|(name, group, description, schema)| CommandInfo { name, group: *group, description, args_schema: schema() }).collect())
        }
    };
}

commands! {
    // --- File / Edit (Main UI) ---
    NewScene => "New Scene", MainUI, "Clear the scene (Ctrl+N).";
    UndoSceneOperation => "Undo Scene Operation", MainUI, "Undo the last scene change (Ctrl+Z).";
    RedoSceneOperation => "Redo Scene Operation", MainUI, "Redo the last undone scene change (Ctrl+Y).";
    UndoViewportOperation => "Undo Viewport Operation", MainUI, "Undo the last viewport change (Shift+Z).";
    RedoViewportOperation => "Redo Viewport Operation", MainUI, "Redo the last undone viewport change (Shift+Y).";
    UnitsMismatchReply => "Units Mismatch Reply", Loom, "Units Mismatch dialog (opening a file of other system units): `rescale` the file's objects to the system unit scale, or adopt the file's unit scale." { rescale: bool };
    OpenFile => "Open File", MainUI, "Open a .loom scene, or a .max scene read as Import reads it (opened untitled; what it leaves out goes to the Import Summary) (Ctrl+O); without `path` the Open dialog shows. Replaces the scene and clears undo." { path: Option<String> };
    SaveFile => "Save File", MainUI, "Save the scene to its file (Ctrl+S), to `path`, or through the Save As dialog when it has none." { path: Option<String> };
    SaveFileAs => "Save File As", MainUI, "Save the scene to `path` and make that the current file; without `path` the Save As dialog shows." { path: Option<String> };
    SaveFileAsCopy => "Save File As Copy", MainUI, "Write a copy of the scene to `path` without changing the current file; without `path` the dialog shows." { path: Option<String> };
    SaveIncremental => "Save Incremental (+)", MainUI, "Save to the next free numbered name (scene01.loom, scene02.loom…) and make it current.";
    ResetFile => "Reset File", MainUI, "Reset: an empty untitled scene with default viewports, units and time configuration; undo is cleared.";
    Hold => "Hold", MainUI, "Save the scene to the hold file autoback/loomhold.loom (Ctrl+H).";
    Fetch => "Fetch", MainUI, "Restore the scene from the hold file (Alt+Ctrl+F); not undoable.";
    UvwMapModifier => "UVW Map Modifier", MainUI, "Add a UVW Map modifier to the selected objects.";
    UnwrapUvwModifier => "Unwrap UVW Modifier", MainUI, "Add an Unwrap UVW modifier to the selected objects.";
    // --- Unwrap UVW (chart group; active while the Edit UVWs window is open) ---
    EditUvws => "Edit UVW's", UnwrapUVW, "Unwrap UVW > Edit...: open the Edit UVWs window (Ctrl+E).";
    CloseUvws => "Close Edit UVWs", UnwrapUVW, "Close the Edit UVWs window.";
    UnwrapOptions => "Unwrap Options", UnwrapUVW, "Edit UVWs > Options (Ctrl+O): open the Unwrap Options dialog.";
    SetUnwrapOption => "Set Unwrap Option", UnwrapUVW, "Unwrap Options and dialog values by name: Weld Threshold, Constant Update, Grid Size, Checker Tiling, Flatten Angle / Spacing / Normalize / Rotate Clusters / Fill Holes / By, Normal Mapping / Spacing / Normalize / Rotate Clusters / Align By Width, Unfold Walk / Normalize, Pack Method / Spacing / Normalize / Rotate Clusters / Fill Holes, Relax Iterations / Amount / Stretch / By / Keep Boundary Points Fixed, Stitch Bias / Align Clusters / Scale Clusters, Pelt Iterations, Planar Threshold, Template Width / Height / Mode, Soft Selection Falloff, Zoom, Pan U / V, Pivot U / V." { name: String, value: f64 };
    LoadDefaults => "Load Defaults", UnwrapUVW, "Edit UVWs > Options > Load Defaults: the Unwrap options back to their defaults.";
    SaveCurrentSettingsAsDefault => "Save Current Settings As Default", UnwrapUVW, "Edit UVWs > Options > Save Current Settings As Default: the current Unwrap options become the defaults for new editors this session.";
    TvVertexSubobjectMode => "TV Vertex Sub-object Mode", UnwrapUVW, "Edit UVWs: Vertex level.";
    TvEdgeSubobjectMode => "TV Edge Sub-object Mode", UnwrapUVW, "Edit UVWs: Edge level.";
    TvPolygonSubobjectMode => "TV Polygon Sub-object Mode", UnwrapUVW, "Edit UVWs: Face level.";
    PolygonMode => "Polygon Mode", UnwrapUVW, "Edit UVWs: Face level (the Polygon button).";
    PolygonSelect => "Polygon Select", UnwrapUVW, "Edit UVWs: Face level.";
    TvElementMode => "TV Element Mode", UnwrapUVW, "Edit UVWs: Select Element toggle.";
    SelectTv => "Select TV", UnwrapUVW, "Edit UVWs: select texture vertices by index." { ids: Vec<u32>, op: SelectOp };
    SelectTvEdges => "Select TV Edges", UnwrapUVW, "Edit UVWs: select texture edges as [a, b] tv pairs." { edges: Vec<[u32; 2]>, op: SelectOp };
    SelectTvFaces => "Select TV Faces", UnwrapUVW, "Edit UVWs: select faces by id (their tvs)." { faces: Vec<u32>, op: SelectOp };
    SelectTvRegion => "Select TV Region", UnwrapUVW, "Edit UVWs: select the tvs inside a UV rectangle." { min: [f32; 2], max: [f32; 2], op: SelectOp };
    SelectAllTv => "Select All TV", UnwrapUVW, "Edit UVWs > Select All.";
    SelectNoneTv => "Select None TV", UnwrapUVW, "Edit UVWs > Select None.";
    SelectInvertTv => "Select Invert TV", UnwrapUVW, "Edit UVWs > Select Invert.";
    TextureVertexExpandSelection => "Texture Vertex Expand Selection", UnwrapUVW, "Edit UVWs > Expand Selection (NumPad +).";
    TextureVertexContractSelection => "Texture Vertex Contract Selection", UnwrapUVW, "Edit UVWs > Contract Selection (NumPad -).";
    EdgeToVertexSelect => "Edge to Vertex Select", UnwrapUVW, "Edit UVWs: the selected edges' tvs become the vertex selection.";
    EdgeToPolygonSelect => "Edge to Polygon Select", UnwrapUVW, "Edit UVWs: faces with a selected edge become the face selection.";
    PolygonToEdgeSelect => "Polygon to Edge  Select", UnwrapUVW, "Edit UVWs: the selected faces' edges become the edge selection.";
    PolygonToVertexSelect => "Polygon to Vertex Select", UnwrapUVW, "Edit UVWs: the selected faces' tvs become the vertex selection.";
    GetSelectionFromPolygons => "Get Selection From Polygons", UnwrapUVW, "The viewport's face selection becomes the editor's selection (Alt+Shift+Ctrl+P).";
    GetPolygonSelectionFromStack => "Get Polygon Selection From Stack", UnwrapUVW, "The face selection passed up the stack becomes the editor's selection (Alt+Shift+Ctrl+F).";
    SelectByMaterialIdUnwrap => "Select By Material ID (Unwrap)", UnwrapUVW, "Edit UVWs > Select > by Material ID (Selection Parameters > Select MatID).";
    SelectBySmoothingGroupUnwrap => "Select By Smoothing Group (Unwrap)", UnwrapUVW, "Edit UVWs > Select > by Smoothing Group (Selection Parameters > Select SG).";
    SelectInvertedPolygons => "Select Inverted Polygons", UnwrapUVW, "Edit UVWs > Select Inverted Faces.";
    SelectOverlappedPolygons => "Select Overlapped Polygons", UnwrapUVW, "Edit UVWs > Select Overlapped Faces.";
    SelectPinnedVerts => "Select Pinned Verts", UnwrapUVW, "Edit UVWs > Select Pinned.";
    TvLoopSelect => "TV Loop Select", UnwrapUVW, "Edit UVWs > Loop (edge loops from the selected edges).";
    TvRingSelect => "TV Ring Select", UnwrapUVW, "Edit UVWs > Ring (edge rings from the selected edges).";
    TvLoopGrowSelect => "TV Loop Grow Select", UnwrapUVW, "Edit UVWs: grow the edge selection along its loops by one edge.";
    TvLoopShrinkSelect => "TV Loop Shrink Select", UnwrapUVW, "Edit UVWs: shrink the edge selection along its loops by one edge.";
    TvRingGrowSelect => "TV Ring Grow Select", UnwrapUVW, "Edit UVWs: grow the edge selection across its rings by one edge.";
    TvRingShrinkSelect => "TV Ring Shrink Select", UnwrapUVW, "Edit UVWs: shrink the edge selection across its rings by one edge.";
    GeomEdgeLoopSelection => "Geom. Edge Loop Selection", UnwrapUVW, "Selection Parameters > Loop: the viewport edge selection grows to its loops.";
    GeomEdgeRingSelection => "Geom. Edge Ring Selection", UnwrapUVW, "Selection Parameters > Ring: the viewport edge selection grows to its rings.";
    GeomElement => "Geom Element", UnwrapUVW, "Selection Parameters: the viewport selection grows to whole elements.";
    GeomElementSelectMode => "Geom. Element Select Mode", UnwrapUVW, "Selection Parameters > Select By Element toggle.";
    ExpandGeomPolygons => "Expand Geom. Polygons", UnwrapUVW, "Selection Parameters > + : grow the viewport face selection.";
    ContractGeomPolygons => "Contract Geom. Polygons", UnwrapUVW, "Selection Parameters > - : shrink the viewport face selection.";
    FilterSelectedPolygons => "Filter Selected Polygons", UnwrapUVW, "Edit UVWs > Filter Selected Faces toggle (Alt+F).";
    IgnoreBackPolygons => "Ignore Back Polygons", UnwrapUVW, "Selection Parameters > Ignore Backfacing toggle.";
    OpenEdgeSelect => "Open Edge Select", UnwrapUVW, "Edit UVWs: select the open (border) texture edges.";
    OpenEdgeMode => "Open Edge Mode", UnwrapUVW, "Edit UVWs: open-edge selection mode toggle.";
    UvEdgeSelect => "UV Edge Select", UnwrapUVW, "Edit UVWs: select the edges that are seams in UV.";
    UvEdgeMode => "UV Edge Mode", UnwrapUVW, "Edit UVWs: UV-edge selection mode toggle.";
    SyncSelectionMode => "Sync Selection Mode", UnwrapUVW, "Edit UVWs > Sync Selection toggle.";
    SyncTextureSelectionToViewport => "Sync Texture Selection To Viewport", UnwrapUVW, "Edit UVWs: the editor's face selection becomes the viewport's.";
    SyncViewportSelectionToTexture => "Sync Viewport Selection To Texture", UnwrapUVW, "Edit UVWs: the viewport's face selection becomes the editor's.";
    SelectGroup => "Select Group", UnwrapUVW, "Edit UVWs: select the groups the selected tvs belong to.";
    GroupSelected => "Group Selected", UnwrapUVW, "Edit UVWs: the selected tvs become a group.";
    UngroupSelected => "Ungroup Selected", UnwrapUVW, "Edit UVWs: the selected tvs leave their groups.";
    FreezeSelected => "Freeze Selected", UnwrapUVW, "Edit UVWs > Freeze Selected (Ctrl+F).";
    UnfreezeAllUnwrap => "Unfreeze All (Unwrap)", UnwrapUVW, "Edit UVWs > Unfreeze All.";
    HideSelectedUnwrap => "Hide Selected", UnwrapUVW, "Edit UVWs > Hide Selected (Ctrl+H).";
    UnhideAllUnwrap => "Unhide All (Unwrap)", UnwrapUVW, "Edit UVWs > Unhide All.";
    LockSelectedVertices => "Lock selected vertices", UnwrapUVW, "Edit UVWs > Lock Selected Vertices toggle (Space).";
    PinSelected => "Pin Selected", UnwrapUVW, "Edit UVWs > Pin Selected (Relax and Pelt keep pinned tvs).";
    UnpinSelected => "Unpin Selected", UnwrapUVW, "Edit UVWs > Unpin Selected.";
    AutoPinMovedVertices => "Auto-Pin Moved Vertices", UnwrapUVW, "Edit UVWs: moved tvs are pinned, toggle.";
    AlwaysBringUpTheEditWindow => "Always Bring Up The Edit Window", UnwrapUVW, "Unwrap option toggle: adding the modifier opens the editor.";
    ShowSubobjectCounter => "Show Subobject Counter", UnwrapUVW, "Edit UVWs display toggle.";
    ShowSharedSubObjects => "Show Shared Sub-objects", UnwrapUVW, "Edit UVWs display toggle.";
    ShowVertexConnections => "Show Vertex Connections", UnwrapUVW, "Edit UVWs display toggle.";
    ShowHiddenEdges => "Show Hidden Edges", UnwrapUVW, "Edit UVWs display toggle.";
    DisplaySeams => "Display Seams", UnwrapUVW, "Edit UVWs display toggle: seams in the editor.";
    ShowSeamsInViewport => "Show Seams In Viewport", UnwrapUVW, "Unwrap UVW > Show Seams toggle (Alt+E).";
    PeltAlwaysShowSeams => "Pelt Always Show Seams", UnwrapUVW, "Unwrap UVW > Always Show Pelt Seam toggle.";
    ShowMap => "Show Map", UnwrapUVW, "Edit UVWs > Show Map toggle.";
    BlendTilesToBackground => "Blend Tiles To background", UnwrapUVW, "Edit UVWs option toggle.";
    BrightnessAffectsCenterTile => "Brightness Affects Center Tile", UnwrapUVW, "Edit UVWs option toggle.";
    GridVisible => "Grid Visible", UnwrapUVW, "Edit UVWs > Show Grid toggle.";
    Snap => "Snap", UnwrapUVW, "Edit UVWs > Snap toggle (Ctrl+S).";
    SnapToGridVertexEdge => "Snap To Grid/Vertex/Edge", UnwrapUVW, "Edit UVWs: cycle the snap target grid → vertex → edge.";
    GridSnap => "Grid Snap", UnwrapUVW, "Edit UVWs > Grid Snap toggle.";
    VertexSnap => "Vertex Snap", UnwrapUVW, "Edit UVWs > Vertex Snap toggle.";
    EdgeSnap => "Edge Snap", UnwrapUVW, "Edit UVWs > Edge Snap toggle.";
    FreeformSnap => "Freeform Snap", UnwrapUVW, "Edit UVWs > Freeform gizmo snap toggle: a dragged gizmo pivot snaps to texture vertices and the gizmo's corners and centre.";
    AllowSelectionsInsideTranformGizmo => "Allow Selections Inside Tranform Gizmo", UnwrapUVW, "Edit UVWs Freeform mode: a click inside the gizmo box selects instead of moving (toggle).";
    Sketch => "Sketch", UnwrapUVW, "Tools > Sketch Vertices: the next drawing in the Edit UVWs window lines up the selected vertices along it (Sketch Dialog settings) (toggle).";
    SketchDialog => "Sketch Dialog", UnwrapUVW, "Open the Sketch Tool dialog (Select By, Align To, Show Vertex Order, Interactive Mode, Drag Cursor Size).";
    SketchReverseVertexOrder => "Sketch Reverse Vertex Order", UnwrapUVW, "Sketch: reverse the order the picked vertices are placed in.";
    SketchTv => "Sketch TV", Loom, "Sketch: place texture vertices `tvs` (null = the picked order of the selection) evenly along a drawn shape in UV; align 0 Free Form (points = the stroke), 1 Line, 2 Box (two corners), 3 Circle (centre, rim point)." { tvs: Option<Vec<u32>>, align: u32, points: Vec<[f32; 2]> };
    PaintSelectMode => "Paint Select Mode", UnwrapUVW, "Edit UVWs: paint to select texture vertices under the brush (toggle).";
    PaintSelectIncrementCursorSize => "Paint Select Increment Cursor Size", UnwrapUVW, "Paint Select: a larger brush.";
    PaintSelectDecrementCursorSize => "Paint Select Decrement Cursor Size", UnwrapUVW, "Paint Select: a smaller brush.";
    PaintSelectTv => "Paint Select TV", Loom, "Paint Select stroke: the texture vertices within `radius` (UV units) of the stroke points." { points: Vec<[f32; 2]>, radius: f32, op: SelectOp };
    SplineMap => "Spline Map", UnwrapUVW, "Map Parameters > Spline: pick a spline; the selected faces are mapped along it (Edit UVWs Spline Map settings).";
    UnwrapSplineMap => "Unwrap Spline Map", Loom, "Spline mapping of the selected faces along shape `spline`: V runs along it (normalized 0-1 or in scene units), U around it (mapping 0 Circular) or across it (1 Planar)." { spline: u64, mapping: u32, normalize: bool };
    ShowEdgeDistortion => "Show Edge Distortion", UnwrapUVW, "Edit UVWs display: edges coloured by stretch.";
    ShowLocalDistortion => "Show Local Distortion", UnwrapUVW, "Edit UVWs display: faces coloured by stretch.";
    DisplayQuickMapGizmo => "Display Quick Map Gizmo", UnwrapUVW, "Unwrap UVW: show the quick planar map gizmo toggle.";
    UpdateMap => "Update Map", UnwrapUVW, "Edit UVWs: reload the map bitmap (Ctrl+U).";
    PickTexture => "Pick Texture", UnwrapUVW, "Edit UVWs map list > Pick Texture: a bitmap file behind the coordinates." { path: String };
    RemoveTexture => "Remove Texture", UnwrapUVW, "Edit UVWs map list > Remove Texture (back to the checker).";
    CheckerPattern => "CheckerPattern", UnwrapUVW, "Edit UVWs map list > CheckerPattern.";
    UvEditorPlane => "UV Editor Plane", UnwrapUVW, "Edit UVWs: the coordinate pair shown, 0 UV, 1 VW, 2 WU." { plane: u32 };
    UnwrapMapChannel => "Unwrap Map Channel", UnwrapUVW, "Unwrap UVW > Channel: Map Channel 1–99, or 0 for the Vertex Color Channel." { channel: u32 };
    TextureVertexMoveMode => "Texture Vertex Move Mode", UnwrapUVW, "Edit UVWs > Move (W).";
    TextureVertexRotateMode => "Texture Vertex Rotate Mode", UnwrapUVW, "Edit UVWs > Rotate (E).";
    TextureVertexScaleMode => "Texture Vertex Scale Mode", UnwrapUVW, "Edit UVWs > Scale (R).";
    MoveHorizontal => "Move Horizontal", UnwrapUVW, "Edit UVWs > Move Horizontal mode (Alt+Shift+Ctrl+J).";
    MoveVertical => "Move Vertical", UnwrapUVW, "Edit UVWs > Move Vertical mode (Alt+Shift+Ctrl+K).";
    ScaleHorizontal => "Scale Horizontal", UnwrapUVW, "Edit UVWs > Scale Horizontal mode.";
    ScaleVertical => "Scale Vertical", UnwrapUVW, "Edit UVWs > Scale Vertical mode.";
    Rotate => "Rotate", UnwrapUVW, "Edit UVWs > Rotate mode.";
    FreeformMode => "Freeform Mode", UnwrapUVW, "Edit UVWs > Freeform mode.";
    Pan => "Pan", UnwrapUVW, "Edit UVWs > Pan mode (Ctrl+P).";
    MoveTv => "Move TV", UnwrapUVW, "Edit UVWs: move the selected tvs by a UV delta (soft selection applies)." { delta: [f32; 2] };
    RotateTv => "Rotate TV", UnwrapUVW, "Edit UVWs: rotate the selected tvs about the selection pivot." { degrees: f32 };
    ScaleTv => "Scale TV", UnwrapUVW, "Edit UVWs: scale the selected tvs about the selection pivot." { factor: [f32; 2] };
    SetTvPosition => "Set TV Position", UnwrapUVW, "Edit UVWs: type U / V / W for the selection (a null leaves that coordinate)." { u: Option<f32>, v: Option<f32>, w: Option<f32> };
    RotatePlus90 => "Rotate +90", UnwrapUVW, "Edit UVWs > Rotate +90°.";
    RotateMinus90 => "Rotate -90", UnwrapUVW, "Edit UVWs > Rotate -90°.";
    MirrorHorizontal => "Mirror Horizontal", UnwrapUVW, "Edit UVWs > Mirror Horizontal (Alt+Shift+Ctrl+N).";
    MirrorVertical => "Mirror Vertical", UnwrapUVW, "Edit UVWs > Mirror Vertical (Alt+Shift+Ctrl+M).";
    FlipHorizontal => "Flip Horizontal", UnwrapUVW, "Edit UVWs > Flip Horizontal (the selected faces detach, then mirror).";
    FlipVertical => "Flip Vertical", UnwrapUVW, "Edit UVWs > Flip Vertical.";
    BreakSelectedVertices => "Break Selected Vertices", UnwrapUVW, "Edit UVWs > Break (Ctrl+B).";
    BreakBySubobject => "Break By Subobject", UnwrapUVW, "Edit UVWs > Break at the current level (edges split the faces beside them, faces detach).";
    DetachEdgeVerts => "Detach Edge Verts", UnwrapUVW, "Edit UVWs > Detach Edge Verts (D).";
    TextureVertexWeldSelected => "Texture Vertex Weld Selected", UnwrapUVW, "Edit UVWs > Weld Selected (Ctrl+W), within Weld Threshold.";
    TextureVertexTargetWeld => "Texture VertexTarget Weld", UnwrapUVW, "Edit UVWs > Target Weld mode (Ctrl+T): click a tv, then its target.";
    TargetWeldTv => "Target Weld TV", UnwrapUVW, "Edit UVWs: weld tv `from` into tv `to`." { from: u32, to: u32 };
    Stitch => "Stitch", UnwrapUVW, "Edit UVWs > Stitch Selected with the Stitch Tool settings: Align Clusters moves (Scale Clusters also resizes) the far cluster onto the seam; Bias.";
    StitchAverage => "Stitch Average", UnwrapUVW, "Edit UVWs > Stitch: both sides meet half way.";
    StitchToSource => "Stitch To Source", UnwrapUVW, "Edit UVWs > Stitch: the other side moves onto the selection.";
    StitchToTarget => "Stitch To Target", UnwrapUVW, "Edit UVWs > Stitch: the selection moves onto the other side.";
    StitchDialog => "Stitch Dialog", UnwrapUVW, "Edit UVWs > Stitch Tool dialog.";
    AlignHorizontallyToPivot => "Align Horizontally to Pivot", UnwrapUVW, "Edit UVWs: the selected tvs onto the pivot's v.";
    AlignVerticallyToPivot => "Align Vertically to Pivot", UnwrapUVW, "Edit UVWs: the selected tvs onto the pivot's u.";
    AlignSelectionHorizontal => "Align Selection Horizontal", UnwrapUVW, "Edit UVWs > Align Horizontal (average v).";
    AlignSelectionVertical => "Align Selection Vertical", UnwrapUVW, "Edit UVWs > Align Vertical (average u).";
    AlignToEdge => "Align to Edge", UnwrapUVW, "Edit UVWs > Align to Edge: the selection rotates so its first selected edge is horizontal.";
    LinearAlign => "Linear Align", UnwrapUVW, "Edit UVWs > Linear Align (best-fit line).";
    SpaceHorizontally => "Space Horizontally", UnwrapUVW, "Edit UVWs > Space Horizontally.";
    SpaceVertically => "Space Vertically", UnwrapUVW, "Edit UVWs > Space Vertically.";
    StraightenEdges => "Straighten Edges", UnwrapUVW, "Edit UVWs > Straighten Edges.";
    RelaxUnwrap => "Relax (Unwrap)", UnwrapUVW, "Edit UVWs > Relax with the Relax dialog's settings.";
    RelaxDialog => "Relax Dialog", UnwrapUVW, "Edit UVWs > Relax Tool dialog.";
    RelaxOneClick => "Relax One Click", UnwrapUVW, "Edit UVWs > Relax: one iteration pass.";
    Pack => "Pack", UnwrapUVW, "Edit UVWs > Pack UVs with the Pack dialog's settings.";
    PackDialog => "Pack Dialog", UnwrapUVW, "Edit UVWs > Pack UVs dialog.";
    PackButtons => "Pack Buttons", UnwrapUVW, "Edit UVWs > Pack (the toolbar button).";
    PackNormalize => "Pack Normalize", UnwrapUVW, "Edit UVWs > Pack with Normalize.";
    PackRegion => "Pack Region", UnwrapUVW, "Edit UVWs > Pack into the selection's region.";
    PackTogether => "Pack Together", UnwrapUVW, "Edit UVWs > Pack the selected clusters together (no normalize).";
    Rescale => "Rescale", UnwrapUVW, "Edit UVWs > Rescale Elements: each selected cluster scaled to its 3D size.";
    RescaleClusters => "Rescale Clusters", UnwrapUVW, "Edit UVWs > Rescale Clusters (same as Rescale on every cluster).";
    FlattenMap => "Flatten Map", UnwrapUVW, "Edit UVWs > Mapping > Flatten Mapping with the dialog's settings.";
    FlattenMapDialog => "Flatten Map Dialog", UnwrapUVW, "Edit UVWs > Mapping > Flatten Mapping... dialog.";
    FlattenByMaterialId => "Flatten By Material ID", UnwrapUVW, "Flatten Mapping grouped by material id.";
    FlattenByMaterialIds => "Flatten By Material IDs", UnwrapUVW, "Flatten Mapping grouped by material id.";
    FlattenBySmoothingGroup => "Flatten By Smoothing Group", UnwrapUVW, "Flatten Mapping grouped by smoothing group.";
    NormalMap => "Normal Map", UnwrapUVW, "Edit UVWs > Mapping > Normal Mapping with the dialog's settings.";
    NormalMapDialog => "Normal Map Dialog", UnwrapUVW, "Edit UVWs > Mapping > Normal Mapping... dialog.";
    UnfoldMap => "Unfold Map", UnwrapUVW, "Edit UVWs > Mapping > Unfold Mapping with the dialog's settings.";
    UnfoldMapDialog => "Unfold Map Dialog", UnwrapUVW, "Edit UVWs > Mapping > Unfold Mapping... dialog.";
    UnfoldEdge => "Unfold Edge", UnwrapUVW, "Edit UVWs: unfold the faces beside the selected edges.";
    PeltMap => "Pelt Map", UnwrapUVW, "Map Parameters > Pelt: pelt-map the selected faces at the seams.";
    PeltDialog => "Pelt Dialog", UnwrapUVW, "Map Parameters > Pelt > Edit Pelt Map dialog.";
    PeltDialogRunSimulation => "Pelt Dialog Run Simulation", UnwrapUVW, "Pelt dialog > Simulate Pelt Pulling: relax the pelt.";
    PeltDialogResetStretcher => "Pelt Dialog Reset Stretcher", UnwrapUVW, "Pelt dialog > Reset: the pelt back to its boundary circle.";
    PeltDialogRelaxSimulationLight => "Pelt Dialog Relax Simulation Light", UnwrapUVW, "Pelt dialog > Relax (Light): a few relax iterations.";
    PeltDialogRelaxSimulationHeavy => "Pelt Dialog Relax Simulation Heavy", UnwrapUVW, "Pelt dialog > Relax (Heavy): many relax iterations.";
    PeltDialogSelectPeltUvs => "Pelt Dialog Select Pelt UV's", UnwrapUVW, "Pelt dialog > Select Pelt UVs: the pelted faces' tvs.";
    PeltDialogMirrorStretcher => "Pelt Dialog Mirror Stretcher", UnwrapUVW, "Pelt dialog > Mirror Stretcher: mirror the outer boundary loop horizontally.";
    PeltDialogStraightenStretcher => "Pelt Dialog Straighten Stretcher", UnwrapUVW, "Pelt dialog > Straighten Stretcher: space the outer boundary loop evenly on its circle.";
    PeltDialogSelectStretcher => "Pelt Dialog Select Stretcher", UnwrapUVW, "Pelt dialog > Select Stretcher: select the outer boundary loop texture vertices.";
    PeltDialogSnapSeams => "Pelt Dialog Snap Seams", UnwrapUVW, "Pelt dialog > Snap to Seams: cut along seams and snap the outer boundary to the stretcher circle.";
    LscmInteractive => "LSCM Interactive", UnwrapUVW, "Peel > Peel Mode: continuous LSCM relaxation with pinned and moved vertices anchored.";
    LscmReset => "LSCM Reset", UnwrapUVW, "Peel > Reset Peel: cut along seams, unfold and solve LSCM from scratch.";
    LscmSolve => "LSCM Solve", UnwrapUVW, "Peel > Quick Peel: cut along seams and solve Least-Squares Conformal Mapping.";
    TweakUvw => "Tweak UVW", UnwrapUVW, "Edit UVWs > Tweak tool: drag any vertex, edge or face directly without selecting first.";
    PeltEditSeams => "Pelt Edit Seams", UnwrapUVW, "Map Parameters > Edit Seams toggle: viewport edges clicked become seams.";
    PeltExpandSelectionToSeams => "Pelt Expand Selection To Seams", UnwrapUVW, "Map Parameters > Exp. Face Sel To Seams: the face selection grows up to the seams.";
    PeltSeamToEdgeSelAdd => "Pelt Seam to Edge Sel(Add)", UnwrapUVW, "The seams join the viewport edge selection.";
    PeltSeamToEdgeSelReplace => "Pelt Seam to Edge Sel(Replace)", UnwrapUVW, "The seams become the viewport edge selection.";
    EdgeSelToPeltSeamAdd => "Edge Sel to Pelt Seam(Add)", UnwrapUVW, "Map Parameters > Edge Sel To Seams: the viewport edge selection joins the seams.";
    EdgeSelToPeltSeamReplace => "Edge Sel to Pelt Seam(Replace)", UnwrapUVW, "The viewport edge selection becomes the seams.";
    PointToPointEdgeSelection => "Point To Point Edge Selection", UnwrapUVW, "Map Parameters > Point To Point Seam: click vertices; the shortest edge path between each pair becomes a seam.";
    SeamPoint => "Seam Point", UnwrapUVW, "Point To Point Seam pick: a vertex of `node`." { node: u64, vertex: u32 };
    ClearSeams => "Clear Seams", UnwrapUVW, "Unwrap UVW: remove every seam.";
    ToggleSeamEdge => "Toggle Seam Edge", UnwrapUVW, "Edit Seams click: the geometry edge (half-edge id) of `node` becomes a seam, or stops being one." { node: u64, edge: u32 };
    PlanarMapFaces => "Planar map faces/patches", UnwrapUVW, "Map Parameters > Planar (Enter): planar-map the selected faces with the map gizmo.";
    PlanarThreshold => "Planar Threshold", UnwrapUVW, "Selection Parameters > Planar Angle: grow the face selection to faces within the threshold.";
    QuickPlanarMap => "Quick Planar map", UnwrapUVW, "Map Parameters > Quick Planar Map: the selected faces planar-mapped along their average normal into the unit square.";
    BoxMap => "Box Map", UnwrapUVW, "Map Parameters > Box: box-map the selected faces with the map gizmo.";
    CylindricalMap => "Cylindrical Map", UnwrapUVW, "Map Parameters > Cylindrical: cylinder-map the selected faces with the map gizmo.";
    SphericalMap => "Spherical Map", UnwrapUVW, "Map Parameters > Spherical: sphere-map the selected faces with the map gizmo.";
    MappingAlignX => "Mapping Align X", UnwrapUVW, "Map Parameters > Align X: the map gizmo faces the object's X axis.";
    MappingAlignY => "Mapping Align Y", UnwrapUVW, "Map Parameters > Align Y.";
    MappingAlignZ => "Mapping Align Z", UnwrapUVW, "Map Parameters > Align Z.";
    MappingAlignNormal => "Mapping Align Normal", UnwrapUVW, "Map Parameters > Best Align: the gizmo faces the selected faces' average normal.";
    MappingAlignToView => "Mapping Align To View", UnwrapUVW, "Map Parameters > Align To View.";
    MappingCenter => "Mapping Center", UnwrapUVW, "Map Parameters > Center: the gizmo at the selection's centre.";
    MappingFit => "Mapping Fit", UnwrapUVW, "Map Parameters > Fit: the gizmo spans the selected faces.";
    MappingReset => "Mapping Reset", UnwrapUVW, "Map Parameters > Reset: Z alignment, then Fit.";
    PreventReflattening => "Prevent Reflattening", UnwrapUVW, "Unwrap UVW > Prevent Reflattening toggle.";
    OpenRenderTemplateDialog => "Render UVs Dialog", UnwrapUVW, "Edit UVWs > Tools > Render UVW Template...: the Render UVs dialog.";
    RenderUvwTemplate => "Render UVW Template", UnwrapUVW, "Edit UVWs > Tools > Render UVW Template: write a PNG of the texture edges (`mode` wire or solid), at most 8192 px." { path: String, width: u32, height: u32, mode: String };
    SaveUvw => "Save UVW", UnwrapUVW, "Unwrap UVW > Save: write the channel to a .uvw file (Alt+Shift+Ctrl+L loads); without `path` the dialog shows." { path: Option<String> };
    LoadUvw => "Load UVW", UnwrapUVW, "Unwrap UVW > Load a .uvw file onto the same topology; without `path` the dialog shows." { path: Option<String> };
    ResetUvws => "Reset UVWs", UnwrapUVW, "Unwrap UVW > Reset UVWs: the input's mapping comes back.";
    CopyTv => "Copy", UnwrapUVW, "Edit UVWs > Copy the selected faces' coordinates.";
    PasteTv => "Paste", UnwrapUVW, "Edit UVWs > Paste onto the selected faces (same corner count).";
    PasteInstance => "Paste Instance", UnwrapUVW, "Edit UVWs > Paste Instance: paste and weld onto the copied tvs.";
    PasteSymmetrical => "Paste Symmetrical", UnwrapUVW, "Edit UVWs > Paste Symmetrical: paste mirrored horizontally.";
    SoftSelection => "Soft Selection", UnwrapUVW, "Edit UVWs > Soft Selection toggle.";
    SoftSelectionEdgeDistance => "Soft Selection Edge Distance", UnwrapUVW, "Edit UVWs > Soft Selection > Edge Distance toggle.";
    SoftSelectionEdgeDistanceRange1 => "Soft Selection Edge Distance Range 1", UnwrapUVW, "Soft Selection edge distance 1.";
    SoftSelectionEdgeDistanceRange2 => "Soft Selection Edge Distance Range 2", UnwrapUVW, "Soft Selection edge distance 2.";
    SoftSelectionEdgeDistanceRange3 => "Soft Selection Edge Distance Range 3", UnwrapUVW, "Soft Selection edge distance 3.";
    SoftSelectionEdgeDistanceRange4 => "Soft Selection Edge Distance Range 4", UnwrapUVW, "Soft Selection edge distance 4.";
    SoftSelectionEdgeDistanceRange5 => "Soft Selection Edge Distance Range 5", UnwrapUVW, "Soft Selection edge distance 5.";
    SoftSelectionEdgeDistanceRange6 => "Soft Selection Edge Distance Range 6", UnwrapUVW, "Soft Selection edge distance 6.";
    SoftSelectionEdgeDistanceRange7 => "Soft Selection Edge Distance Range 7", UnwrapUVW, "Soft Selection edge distance 7.";
    SoftSelectionEdgeDistanceRange8 => "Soft Selection Edge Distance Range 8", UnwrapUVW, "Soft Selection edge distance 8.";
    PivotSnapToCenter => "Pivot Snap To Center", UnwrapUVW, "Edit UVWs: the transform pivot at the selection centre.";
    PivotSnapUpperLeft => "Pivot Snap Upperr Left", UnwrapUVW, "Edit UVWs: the pivot at the selection's upper left.";
    PivotSnapUpperCenter => "Pivot Snap Upper Center", UnwrapUVW, "Edit UVWs: the pivot at the selection's upper centre.";
    PivotSnapUpperRight => "Pivot Snap Upper Right", UnwrapUVW, "Edit UVWs: the pivot at the selection's upper right.";
    PivotSnapLeftCenter => "Pivot Snap Left Center", UnwrapUVW, "Edit UVWs: the pivot at the selection's left centre.";
    PivotSnapRightCenter => "Pivot Snap Right Center", UnwrapUVW, "Edit UVWs: the pivot at the selection's right centre.";
    PivotSnapLowerLeft => "Pivot Snap Lower Left", UnwrapUVW, "Edit UVWs: the pivot at the selection's lower left.";
    PivotSnapLowerCenter => "Pivot Snap Lower Center", UnwrapUVW, "Edit UVWs: the pivot at the selection's lower centre.";
    PivotSnapLowerRight => "Pivot Snap Lower Right", UnwrapUVW, "Edit UVWs: the pivot at the selection's lower right.";
    ResetPivotOnSelection => "Reset Pivot On Selection", UnwrapUVW, "Edit UVWs: the pivot back to the selection centre on every new selection.";
    ZoomExtentsUv => "Zoom Extents UV", UnwrapUVW, "Edit UVWs > Zoom Extents: fit every tv in the editor.";
    ZoomExtentsSelectedUv => "Zoom Extents Selected UV", UnwrapUVW, "Edit UVWs > Zoom Extents Selected.";
    UvwMapFit => "UVW Map Fit", Loom, "UVW Map > Fit: the gizmo spans the object's bounds along its alignment.";
    UvwMapCenter => "UVW Map Center", Loom, "UVW Map > Center: the gizmo moves to the object's centre.";
    UvwMapBitmapFit => "UVW Map Bitmap Fit", Loom, "UVW Map > Bitmap Fit: the gizmo takes the aspect ratio of an image file." { path: String };
    UvwMapNormalAlign => "UVW Map Normal Align", Loom, "UVW Map > Normal Align: the next clicked face's normal becomes the gizmo's Z.";
    UvwMapViewAlign => "UVW Map View Align", Loom, "UVW Map > View Align: the gizmo faces the active viewport.";
    UvwMapRegionFit => "UVW Map Region Fit", Loom, "UVW Map > Region Fit: two world points (a drag in the viewport) size the gizmo's width and length." { a: [f32; 3], b: [f32; 3] };
    UvwMapReset => "UVW Map Reset", Loom, "UVW Map > Reset: default alignment, then Fit.";
    UvwMapAcquire => "UVW Map Acquire", Loom, "UVW Map > Acquire: copy another object's UVW Map gizmo and parameters (absolute: same world placement)." { node: u64 };
    UvwMapAlignTo => "UVW Map Align To", Loom, "Normal Align's pick: the gizmo's Z along `normal` at `point` (world), then Fit." { point: [f32; 3], normal: [f32; 3] };
    SetTextureDisplay => "Set Texture Display", Loom, "Display > Show Map in Viewport: `kind` none / checker / bitmap (with `path`)." { id: u64, kind: String, path: Option<String> };
    ImportFile => "Import File", MainUI, "Import an FBX, a Wavefront OBJ (each `o` / `g` block an Editable Poly) or a .max scene file (nodes, hierarchy, transforms, pivots, layers, Editable Poly / Mesh with UVs and material ids, Box / Cylinder / Plane, editable splines, Free cameras, Omni / Target Direct lights, Standard and Multi/Sub-Object materials, and the modifiers Loom has with their parameters; what it cannot read goes to the Import Summary), one undo entry; without `path` the Import dialog shows." { path: Option<String> };
    ExportFile => "Export File", MainUI, "Export the visible objects by the file's extension: .fbx (hierarchy, meshes, cameras, bones, skin / morph deformers, animation, materials and textures) or .obj (+ .mtl), with the FBX / OBJ export options (`Set Exchange Option`); without `path` the Export dialog shows, then the format's options dialog." { path: Option<String> };
    ExportSelected => "Export Selected", MainUI, "Export the selected objects to .fbx or .obj as Export File does; without `path` the dialog shows." { path: Option<String> };
    SetExchangeOption => "Set Exchange Option", Loom, "Set one FBX / OBJ import or export option. `dialog`: fbx_export, fbx_import, obj_export or obj_import; `name`: the option's field as `Exchange Options` lists it (e.g. fbx_export triangulate, up_axis \"Y-up\"/\"Z-up\", version 7400/7500, ascii, units_automatic, units; fbx_import file_content \"Add\"/\"Add and update animation\"/\"Update animation\", take; obj_export faces \"Triangles\"/\"Quads\"/\"Polygons\"; obj_import normals, objects [names]), or `preset` with a preset name; `value` any JSON value of the option's type. A change makes the preset \"User defined\"." { dialog: String, name: String, value: Value };
    ExchangeOptions => "Exchange Options", Loom, "The current options and presets of an FBX / OBJ import or export dialog (`dialog`: fbx_export, fbx_import, obj_export, obj_import)." { dialog: String };
    SaveExchangePreset => "Save Exchange Preset", Loom, "Edit/Save preset: save the dialog's current options as a named preset (kept in the settings)." { dialog: String, name: String };
    DeleteExchangePreset => "Delete Exchange Preset", Loom, "Delete a user preset of an FBX / OBJ options dialog." { dialog: String, name: String };
    FbxFileInfo => "FBX File Info", Loom, "The FBX Importer's Statistics for a file: name, folder, version, creator, creation time, axis and units of the file and the system, the units scale factor, frame rates, takes and element counts." { path: String };
    ObjFileInfo => "OBJ File Info", Loom, "The OBJ Importer's file info: the file's objects with their face counts, the total face count and which features it holds (normals, texture coordinates, smoothing groups, materials)." { path: String };
    MergeFile => "Merge File", MainUI, "Merge objects from another .loom or .max file: all of them, or those in `names`; fresh ids, objects keep their layers (by name, created when missing) and materials, one undo entry; what a .max file leaves out goes to the Import Summary. A name the scene already has follows its Duplicate Name answer in `duplicates` (merge keeps both, skip, delete_old, rename to `new_name`, auto_rename = the default). An object in `reparent` whose file parent stays behind links to the scene object of that parent's name (its world transform kept). Without `path` the Merge dialog shows." { path: Option<String>, names: Option<Vec<String>>, duplicates: Option<Vec<crate::file::MergeDuplicate>>, reparent: Option<Vec<String>> };
    XrefObjects => "XRef Objects", MainUI, "File > XRef Objects: reference objects of another .loom or .max file (all, or those in `names`): they come in as Merge brings them, their objects, stacks and materials cannot be edited here, and Update XRefs re-reads them (`automatic`, default on: whenever the file changes on disk). One undo entry. Without `path` the file dialog and then the object list show." { path: Option<String>, names: Option<Vec<String>>, automatic: Option<bool> };
    XrefScene => "XRef Scene", MainUI, "File > XRef Scene: reference every object of another .loom or .max file, frozen in place (not selectable or editable here); Update XRefs re-reads the file, taking in objects it gained and dropping those it lost (`automatic`, default on: whenever the file changes on disk). One undo entry. Without `path` the file dialog shows." { path: Option<String>, automatic: Option<bool> };
    UpdateXrefs => "Update XRefs", Loom, "Re-read the referenced files (all, or the one at `path`): XRef objects take their file's object, stack and material again (XRef Scene objects also their placement). One undo entry per file." { path: Option<String> };
    RemoveXref => "Remove XRef", Loom, "Drop the reference to the file at `path` and the objects it brought, one undo entry." { path: String };
    SetXrefAutomatic => "Set XRef Automatic", Loom, "XRef Scenes / XRef Objects dialog > Automatic: the reference to the file at `path` re-reads it whenever it changes on disk (on) or only on Update Now (off), one undo entry." { path: String, automatic: bool };
    XrefRecords => "XRef Record List", MainUI, "File > XRef Scene... / XRef Objects... open the XRef Scenes / XRef Objects dialog (`scene` picks which): the referenced files with Add / Create XRef Record from File, Remove, All / None / Invert, Automatic and Update Now." { scene: bool };
    SetXrefPath => "Set XRef Path", Loom, "XRef Scenes / XRef Objects dialog path field and Browse: the reference to `path` (None: the one Browse was opened for) of that kind (`scene`) points at `new_path` and reads it (objects matched by name)." { path: Option<String>, scene: bool, new_path: String };
    XrefBrowse => "XRef Browse", Loom, "XRef Scenes / XRef Objects dialog > Browse: the Open File dialog picks the file the reference to `path` points at." { path: String, scene: bool };
    SetXrefEnabled => "Set XRef Enabled", Loom, "XRef Scenes / XRef Objects dialog > Enabled: off removes the reference's objects (the record stays, grey); on reads the file and brings them back. One undo step." { path: String, scene: bool, enabled: bool };
    SetXrefSceneOptions => "Set XRef Scene Options", Loom, "XRef Scenes dialog: Display Options Visible (off hides the objects in the viewports only) and Box (bounding boxes), Ignore Lights / Cameras / Shapes / Helpers (left out with their children) / Animation (frame 0 of the file). Ignore changes re-read the file." { path: String, visible: Option<bool>, box_display: Option<bool>, ignore_lights: Option<bool>, ignore_cameras: Option<bool>, ignore_shapes: Option<bool>, ignore_helpers: Option<bool>, ignore_animation: Option<bool> };
    SetXrefOverlay => "Set XRef Overlay", Loom, "XRef Scenes / XRef Objects dialog > Overlay: a file that references this scene does not bring this reference's objects along. One undo step." { path: String, scene: bool, overlay: bool };
    BindXref => "Bind XRef", Loom, "XRef Scenes dialog > Parent group: Bind the XRef Scene at `path` to the node `parent` (its objects without a parent in the file are linked to it, keep their file placement relative to it and follow it; omitted: pick the parent in a viewport). One undo step." { path: String, parent: Option<u64> };
    UnbindXref => "Unbind XRef", Loom, "XRef Scenes dialog > Parent group > Unbind: the XRef Scene at `path` is freed from its parent, back at its file placement. One undo step." { path: String };
    MergeXref => "Merge XRef", Loom, "XRef Scenes / XRef Objects dialog > Merge: the reference's objects become this scene's own (an XRef Scene's unfrozen) and it leaves the list. One undo step." { path: String, scene: bool };
    ConvertSelectedToXref => "Convert Selected to XRef", Loom, "XRef Scenes dialog > Convert Selected: the selected objects are saved to `path` (None: the Save dialog), deleted here and referenced back as an XRef Scene." { path: Option<String> };
    SaveChangesReply => "Save Changes Reply", Loom, "Answer the open Save Changes prompt: Yes saves (Save As when untitled) and then runs the pending New / Reset / Open / Exit, No runs it without saving, Cancel keeps the scene." { reply: crate::command::SaveChangesReply };
    AutoBackupNow => "Auto Backup Now", Loom, "Write the next Auto Backup file (autoback/<name>NN.loom) now, regardless of the interval.";
    SetAutoBackupName => "Set Auto Backup Name", Loom, "Preferences > Files > Auto Backup File Name." { name: String };
    SelectAll => "Select All", MainUI, "Select all objects or sub-objects (Ctrl+A).";
    SelectNone => "Select None", MainUI, "Deselect everything (Ctrl+D).";
    SelectInvert => "Select Invert", MainUI, "Invert the selection (Ctrl+I).";
    DeleteObjects => "Delete Objects", MainUI, "Delete the selected objects or sub-objects (Delete).";
    Clone => "Clone", MainUI, "Open the Clone Options dialog for the selection (Ctrl+V, Edit > Clone).";
    CloneOptions => "Clone Options", Loom, "Clone the selection as Copy, Instance or Reference. `copies` repeats the clone; each copy applies `offset` (reference system), `rotate_deg` and `scale` factors once more than the previous, as a Shift+drag clone does. `name` names the first copy." { kind: crate::state::CloneKind, copies: u32, name: Option<String>, offset: Option<[f32; 3]>, rotate_deg: Option<[f32; 3]>, scale: Option<[f32; 3]> };
    TransformTypeIn => "Transform Type-In", Loom, "Apply Transform Type-In values for the active tool: Move = position (world for View/Screen, else reference system), Rotate = Euler degrees about the transform centre, Scale = percent (absolute scale is local). `absolute` false applies an offset." { absolute: bool, values: [f32; 3] };
    TransformTypeInDialogToggle => "Transform Type-In Dialog Toggle", MainUI, "Open or close the Transform Type-In dialog (F12).";
    SpinnerSnapToggle => "Spinner Snap Toggle", MainUI, "Toggle spinner snap: every spinner steps by the Preferences snap value.";
    KeepCreatingToggle => "Keep Creating Toggle", MainUI, "Keep Creating (the Create panel's Pin): on, the create tool stays on after each object; off, one object, then the Select tool with the object in the Modify panel.";
    // --- Tools ---
    SelectObject => "Select Object", MainUI, "Activate the Select Object tool (Q).";
    SelectAndMove => "Select and Move", MainUI, "Activate the Select and Move tool (W).";
    SelectAndRotate => "Select and Rotate", MainUI, "Activate the Select and Rotate tool (E).";
    SelectAndScale => "Select and Scale", MainUI, "Activate the Select and Scale tool (R).";
    ScaleCycle => "Scale Cycle", MainUI, "Cycle the Scale flyout: Uniform, Non-Uniform, Squash (Ctrl+E); from another tool it first turns on Scale.";
    ScaleType => "Scale Type", Loom, "Main Toolbar > Scale flyout: Uniform (all axes alike), NonUniform (the handle's axes) or Squash (the handle's axes, the others the opposite way); turns on Scale." { kind: crate::state::ScaleKind };
    SubObjectLevelCycle => "Sub-object Level Cycle", MainUI, "Cycle vertex, edge, face sub-object levels (Insert).";
    SubObjectLevel1 => "Sub-Object Level 1", MainUI, "The first sub-object level of the selected object, or of its active stack entry; again, the top level (1).";
    SubObjectLevel2 => "Sub-Object Level 2", MainUI, "The second sub-object level of the selected object, or of its active stack entry; again, the top level (2).";
    SubObjectLevel3 => "Sub-Object Level 3", MainUI, "The third sub-object level of the selected object, or of its active stack entry; again, the top level (3).";
    SubObjectLevel4 => "Sub-Object Level 4", MainUI, "The fourth sub-object level of the selected object, or of its active stack entry; again, the top level (4).";
    SubObjectLevel5 => "Sub-object Level 5", MainUI, "The fifth sub-object level of the selected object, or of its active stack entry; again, the top level (5).";
    SubObjectSelectionToggle => "Sub-object Selection Toggle", MainUI, "Toggle between object and sub-object level (Ctrl+B).";
    SelectionLockToggle => "Selection Lock Toggle", MainUI, "Lock or unlock the selection (Space).";
    // --- Views ---
    TopView => "Top View", MainUI, "Show the Top view (T).";
    BottomView => "Bottom View", MainUI, "Show the Bottom view (B).";
    FrontView => "Front View", MainUI, "Show the Front view (F).";
    BackView => "Back View", MainUI, "Show the Back view.";
    LeftView => "Left View", MainUI, "Show the Left view (L).";
    RightView => "Right View", MainUI, "Show the Right view.";
    PerspectiveUserView => "Perspective User View", MainUI, "Show the Perspective view (P).";
    OrthographicUserView => "Orthographic User View", MainUI, "Show the Orthographic user view (U).";
    ShapeViewport => "Shape Viewport", MainUI, "Shape view: the active viewport looks square onto the selected shape's local XY plane (local Y up) in an orthographic view zoomed to the shape's extents.";
    ZoomExtents => "Zoom Extents", MainUI, "Frame the whole scene in the active viewport (Alt+Ctrl+Z).";
    ZoomExtentsAll => "Zoom Extents All", MainUI, "Frame the whole scene in all viewports (Shift+Ctrl+Z).";
    ZoomExtentsSelected => "Zoom Extents Selected", MainUI, "Frame the selection (Z).";
    ZoomViewportIn => "Zoom Viewport In", MainUI, "Zoom the viewport in ([).";
    ZoomViewportOut => "Zoom Viewport Out", MainUI, "Zoom the viewport out (]).";
    HideGridsToggle => "Hide Grids Toggle", MainUI, "Show or hide the home grid in the active viewport (G).";
    MaximizeViewportToggle => "Maximize Viewport Toggle", MainUI, "Maximize or restore the active viewport (Alt+W).";
    DisableViewport => "Disable Viewport", MainUI, "Toggle updates of the active viewport (D).";
    RedrawAllViews => "Redraw All Views", MainUI, "Redraw every viewport (`).";
    HomeView => "Home View", MainUI, "ViewCube Home (Alt+Home): the active viewport goes to the Home view, a Perspective view (the default one, or the one Set Current View as Home stored).";
    ZoomIn2X => "Zoom In 2X", MainUI, "Zoom the active viewport in by a factor of two (Alt+Shift+Ctrl+Z).";
    ZoomOut2X => "Zoom Out 2X", MainUI, "Zoom the active viewport out by a factor of two (Alt+Shift+Z).";
    ZoomMode => "Zoom Mode", MainUI, "Toggle the modal Zoom tool (Alt+Z).";
    PanView => "Pan View", MainUI, "Toggle the modal Pan View tool (Ctrl+P).";
    PanViewport => "Pan Viewport", MainUI, "I: pan the active view so `point` (the world point under the cursor) becomes its centre; without a point, toggle the Pan tool." { point: Option<[f32; 3]> };
    OrbitViewMode => "Orbit View Mode", MainUI, "Toggle the modal Orbit tool (Ctrl+R).";
    ZoomRegionMode => "Zoom Region Mode", MainUI, "Toggle the modal Zoom Region tool (Ctrl+W).";
    FieldOfViewMode => "Field-of-View Mode", Loom, "Toggle the modal Field-of-View tool (Perspective viewports).";
    ViewportSafeframesToggle => "Viewport Safeframes Toggle", MainUI, "Show or hide safe frames in the active viewport (Shift+F).";
    ViewportClipping => "Viewport Clipping", MainUI, "General viewport label menu > Viewport Clipping: toggle the near / far clip slider of the active viewport.";
    SetViewportClipping => "Set Viewport Clipping", Loom, "Set a viewport's clip planes (distances from the eye; index omitted = active) and turn Viewport Clipping on." { index: Option<u32>, near: f32, far: f32 };
    ShowMainToolbarToggle => "Show Main Toolbar Toggle", MainUI, "Show or hide the Main Toolbar (Alt+6).";
    EditModifierStack => "Edit Modifier Stack", MainUI, "Focus the Modify panel's modifier stack.";
    AddModifier => "Add Modifier", Loom, "Add a modifier from the Modifier List above the active entry of the selected objects." { name: String };
    DeleteModifier => "Delete Modifier", Loom, "Remove stack entry `index` (0 = bottom) from the selected objects." { index: u32 };
    MoveModifier => "Move Modifier", Loom, "Reorder the stack: entry `from` goes to position `to`." { from: u32, to: u32 };
    MakeReference => "Make Reference", Loom, "Stack right-click > Make Reference: the selected instanced objects become references (modifiers added from now on stay their own).";
    DeleteModifiers => "Delete Modifiers", Loom, "Delete the stack entries `indices` (several selected in the stack) in one undo step." { indices: Vec<u32> };
    SetModifiersEnabled => "Set Modifiers Enabled", Loom, "Turn the stack entries `indices` on or off together." { indices: Vec<u32>, on: bool };
    CopyModifier => "Copy Modifier", Loom, "Shift-drag (copy) / Ctrl-drag (`instance`) in the stack: a copy of entry `from` is inserted so it ends up at position `to` (0 = bottom, up to the stack length)." { from: u32, to: u32, instance: bool };
    ToggleModifier => "Toggle Modifier", Loom, "Modifier on / off (the stack lightbulb)." { index: u32, on: bool };
    ToggleModifierInViewport => "Toggle Modifier In Viewport", Loom, "Modifier on / off in viewports only." { index: u32, on: bool };
    ToggleModifierInRenderer => "Toggle Modifier In Renderer", Loom, "Modifier on / off in the renderer only." { index: u32, on: bool };
    CutModifier => "Cut Modifier", Loom, "Cut stack entry `index` to the modifier clipboard." { index: u32 };
    CopyModifierToClipboard => "Copy Modifier To Clipboard", Loom, "Copy stack entry `index` to the modifier clipboard." { index: u32 };
    PasteModifier => "Paste Modifier", Loom, "Paste the modifier clipboard onto the selected objects (as a copy or `instance`)." { instance: bool };
    RenameModifier => "Rename Modifier", Loom, "Rename a stack entry." { index: u32, name: String };
    GetStackSelection => "Get Stack Selection", Loom, "Edit Poly modifier > Selection > Get Stack Selection: the sub-object selection becomes the one passed up the stack to the active Edit Poly (at its level; nothing selected when none is passed).";
    UseStackSelectionToggle => "Use Stack Selection", Loom, "Edit Poly modifier > Selection > Use Stack Selection: the active Edit Poly uses the sub-object selection passed up the stack and refuses selecting by hand.";
    SelectStackEntry => "Select Stack Entry", Loom, "Make a stack entry current (null = the base object); its rollouts show." { index: Option<u32> };
    SetModifierParameter => "Set Modifier Parameter", Loom, "Set a modifier's rollout value by name; instanced entries edit their source." { index: u32, name: String, value: f64 };
    ModifierSubobjectLevel => "Modifier Sub-object Level", Loom, "Enter a modifier's sub-object level (1-based per its list, 0 = top)." { index: u32, level: u32 };
    ShowEndResultToggle => "Show End Result Toggle", Loom, "Show End Result on / off: the viewport shows the whole stack or only up to the active entry.";
    PinStackToggle => "Pin Stack Toggle", Loom, "Pin Stack: the Modify panel keeps showing this object.";
    MakeUniqueDialog => "Make Unique Dialog", Loom, "Make Unique with several objects selected: ask whether to make them unique with respect to each other (Yes: Make Unique, No: Make Unique Shared).";
    MakeUniqueShared => "Make Unique Shared", Loom, "Make Unique > No: the selected objects' instanced active entry becomes one new instance they share, apart from the other objects.";
    MakeUnique => "Make Unique", Loom, "Make the active instanced modifier (or the instanced object) unique.";
    InstanceModifier => "Instance Modifier", Loom, "Paste Instanced: add an instance of another node's stack entry to the selected objects." { source: u64, index: u32 };
    CollapseTo => "Collapse To", Loom, "Collapse the stack up to entry `index` into the base Editable Poly." { index: u32 };
    CollapseAll => "Collapse All", Loom, "Collapse the whole stack into an Editable Poly.";
    SetBatchOptimizeOption => "Set Batch ProOptimizer Option", Loom, "Utilities > Batch ProOptimizer: set one option (`name` the field, `value` JSON): apply_modifier, source (\"File Selection\" / \"Current Directory\" / \"Selected Directory\"), files, directory, include_subdirectories, automatic, predefined (up to five Vertex %), automatic_count, optimize_hidden, merge_vertices, merge_threshold, number_by_level, auto_rename, prefix, suffix, output (\"Same Directory\" / \"Subdirectory\" / \"Selected Directory\"), output_directory, recreate_tree, convert, format (\"loom\" / \"obj\"), log_file." { name: String, value: Value };
    RunBatchOptimization => "Run Batch Optimization", Loom, "Batch Optimization > Start: optimize every source file at each Vertex % level into new files (the open scene is not changed) and write the log.";
    CollapseSelected => "Collapse Selected", Loom, "Utilities > Collapse > Collapse Selected, one undo step: `output` 0 Modifier Stack Result (each object as its collapsed stack: an Editable Poly, Mesh, Patch or Spline), 1 Mesh (Editable Meshes); with Mesh, `collapse_to` 0 Multiple Objects, 1 Single Object (attached into the first), 2 Boolean (`boolean` 0 Union, 1 Intersection, 2 Subtraction: the first object minus the others) into one Editable Mesh. Objects go in selection (creation) order." { output: u32, collapse_to: u32, boolean: u32 };
    ConfigureModifierSets => "Configure Modifier Sets", Loom, "The modifier button set shown under the Modifier List." { names: Vec<String> };
    SaveModifierSet => "Save Modifier Set", Loom, "Configure Modifier Sets > Save: keep the current button set under `name` (it then shows in the Configure Modifier Sets menu); kept between sessions." { name: String };
    DeleteModifierSet => "Delete Modifier Set", Loom, "Configure Modifier Sets > Delete: drop the saved set `name` (no undo, as in the reference)." { name: String };
    ConfigureModifierSetsDialog => "Configure Modifier Sets Dialog", MainUI, "Open the Configure Modifier Sets dialog.";
    PickModifierNode => "Pick Modifier Node", Loom, "Linked XForm > Pick Control Object / Preserve > Pick Original: the node stack entry `index` follows or references." { index: u32, node: u64 };
    ModifierMoveTo => "Modifier Move To", Loom, "PathDeform (WSM) > Move to Path / PatchDeform (WSM) > Move To Patch on stack entry `index`: the object moves to the start of the path (its deform axis along the path) or onto the patch (its position and orientation); Auto Key keys it." { index: u32 };
    UsePivotPointsToggle => "Use Pivot Points Toggle", Loom, "Modifier List > Use Pivot Points (several objects selected): on, a modifier added works about each object's pivot; off, one modifier works about the selection's centre across all of them.";
    ShowAllSetsInListToggle => "Show All Sets in List Toggle", Loom, "Configure Modifier Sets menu > Show All Sets in List: the Modifier List groups the modifiers under each modifier set's name.";
    ModifierSetButtonsToggle => "Modifier Set Buttons Toggle", Loom, "Show / hide the modifier button set.";
    SwitchToControlPointLevel => "Switch To Control Point Level", FFD, "FFD: enter the Control Points level of the active FFD entry (Alt+Shift+C).";
    SwitchToLatticeLevel => "Switch To Lattice Level", FFD, "FFD: enter the Lattice level of the active FFD entry (Alt+Shift+L).";
    SwitchToSetVolumeLevel => "Switch To Set Volume Level", FFD, "FFD: enter the Set Volume level of the active FFD entry (Alt+Shift+S).";
    SwitchToTopLevel => "Switch To Top Level", FFD, "FFD: leave the sub-object levels of the active FFD entry (Alt+Shift+T).";
    SelectControlPoints => "Select Control Points", Loom, "FFD: select control points of the active FFD entry by lattice index (x + y*nx + z*nx*ny)." { op: SelectOp, indices: Vec<u32> };
    ResetLattice => "Reset Lattice", Loom, "FFD: put every control point back to its rest position.";
    ConformToShape => "Conform To Shape", Loom, "FFD: move each control point along the line to the lattice centre onto the object's surface.";
    VertexPaintBrushToggle => "Vertex Paint Brush", Loom, "VertexPaint: toggle painting in the viewports with the entry's colour, brush size and opacity.";
    VertexPaintPickColorToggle => "Vertex Paint Pick Color", Loom, "VertexPaint > Pick Color From Object: toggle the eyedropper (drag over the object to take its colour).";
    VertexPaintPickColor => "Vertex Paint Pick Color At", Loom, "VertexPaint: the active entry's colour becomes the colour shown at an object-space point of `node`." { node: u64, point: [f32; 3] };
    VertexPaintFaceSelectToggle => "Vertex Paint Face Selection", Loom, "VertexPaint > Face Selection: toggle selecting the faces the brush and Paint All are limited to.";
    VertexPaintSelectFaces => "Vertex Paint Select Faces", Loom, "VertexPaint: select faces of the entry's input (none = paint everywhere)." { ids: Vec<u32>, op: SelectOp };
    VertexPaintPaintAll => "Vertex Paint Paint All", Loom, "VertexPaint > Paint All: fill the selected faces (every face when none is selected) with the entry's colour at its opacity.";
    VertexPaintNewLayer => "Vertex Paint New Layer", Loom, "VertexPaint > Layer > New Layer: another VertexPaint above the active one, named `name`, blending by `mode` (index in the Mode list)." { name: String, mode: u32 };
    AssignVertexColors => "Assign Vertex Colors", Loom, "Utilities > Assign Vertex Colors: bake the scene lights and the diffuse colour into vertex colours (Light Model 0 Lighting + Diffuse, 1 Lighting Only, 2 Diffuse; Color by Vertex or by Face; Shadows). `update` false = Assign To Selected (a new VertexPaint on each selected object), true = the active VertexPaint's Assign." { light_model: u32, by_vertex: bool, shadows: bool, update: bool };
    VertexPaintStroke => "Vertex Paint Stroke", Loom, "VertexPaint: paint the active VertexPaint entry at object-space points (0-255 colour, brush size, opacity)." { node: u64, points: Vec<[f32; 3]>, rgb: [u8; 3], size: f32, opacity: f32 };
    AttachSpline => "Attach (Spline)", MainUI, "Editable Spline > Attach: click a shape to attach it.";
    AttachMultipleSpline => "Attach Multiple (Spline)", MainUI, "Editable Spline > Attach Mult.: the other selected shapes join the first.";
    BreakVerticesSpline => "Break Vertices (Spline)", MainUI, "Editable Spline > Break: split the spline at the selected vertices.";
    ChamferVertexSpline => "Chamfer Vertex (Spline)", MainUI, "Editable Spline > Chamfer the selected vertices by the Chamfer spinner.";
    CloseSpline => "Close (Spline)", MainUI, "Editable Spline > Close the selected open splines.";
    ConnectSpline => "Connect (Spline)", MainUI, "Editable Spline > Connect the two selected end vertices with a segment.";
    CreateLineSpline => "Create Line (Spline)", MainUI, "Editable Spline > Create Line: the next Line drawn joins this shape.";
    CycleVerticesSpline => "Cycle Vertices (Spline)", MainUI, "Editable Spline > Cycle: select the next vertex of the spline.";
    DeleteSegmentSpline => "Delete Segment (Spline)", MainUI, "Editable Spline > Delete the selected segments.";
    DeleteSplineSpline => "Delete Spline (Spline)", MainUI, "Editable Spline > Delete the selected splines.";
    DeleteVertexSpline => "Delete Vertex (Spline)", MainUI, "Editable Spline > Delete the selected vertices.";
    DetachSegmentSpline => "Detach Segment (Spline)", MainUI, "Editable Spline > Detach the selected segments (Same Shp / Reorient / Copy settings).";
    DetachSplineSpline => "Detach Spline (Spline)", MainUI, "Editable Spline > Detach the selected splines (Same Shp / Reorient / Copy settings).";
    DivideSpline => "Divide (Spline)", MainUI, "Editable Spline > Divide the selected segments by the Divisions spinner.";
    ExplodeSpline => "Explode (Spline)", MainUI, "Editable Spline > Explode the selected splines into segments (Splines / Objects setting).";
    FilletSpline => "Fillet (Spline)", MainUI, "Editable Spline > Fillet the selected vertices by the Fillet spinner.";
    FuseVerticesSpline => "Fuse Vertices (Spline)", MainUI, "Editable Spline > Fuse: the selected vertices move to their average.";
    HideSpline => "Hide (Spline)", MainUI, "Editable Spline > Hide the splines of the selection.";
    UnhideAllSpline => "Unhide All (Spline)", Loom, "Editable Spline > Unhide All.";
    InsertSelectionSpline => "Insert Selection (Spline)", MainUI, "Editable Spline > Insert: click a segment to add a vertex and drag it.";
    MakeFirstSpline => "Make First (Spline)", MainUI, "Editable Spline > Make First: the selected vertex becomes the spline's first.";
    MirrorBothSpline => "Mirror Both H&V (Spline)", MainUI, "Editable Spline > Mirror both ways (Copy / About Pivot settings).";
    MirrorHorizontallySpline => "Mirror Horizontally (Spline)", MainUI, "Editable Spline > Mirror horizontally (Copy / About Pivot settings).";
    MirrorVerticallySpline => "Mirror Vertically (Spline)", MainUI, "Editable Spline > Mirror vertically (Copy / About Pivot settings).";
    OutlineSpline => "Outline (Spline)", MainUI, "Editable Spline > Outline the selected splines by the Outline spinner.";
    RefineSpline => "Refine (Spline)", MainUI, "Editable Spline > Refine: click a segment to add a vertex.";
    RefineConnectSpline => "Refine Connect (Spline)", MainUI, "Editable Spline > Refine > Connect toggle.";
    ReverseSpline => "Reverse (Spline)", MainUI, "Editable Spline > Reverse the selected splines.";
    SubtractSpline => "Subtract (Spline)", MainUI, "Editable Spline > Boolean Subtract the second selected closed spline from the first.";
    WeldVerticesSpline => "Weld Vertices (Spline)", MainUI, "Editable Spline > Weld the selected vertices within the Weld threshold.";
    SplineRefine => "Spline Refine", Loom, "Editable Spline: add a knot at parameter `t` of flat segment `segment` of node `node`." { node: u64, segment: u32, t: f32 };
    SplineRefineAtVertex => "Spline Refine At Vertex", Loom, "Editable Spline > Refine with Connect: a click on existing flat knot `knot` (`segment`/`t` is the segment point there) asks Refine / Connect Only, or runs the remembered choice." { node: u64, knot: u32, segment: u32, t: f32 };
    SplineRefineReply => "Spline Refine Reply", Loom, "Answer the open Refine prompt: Connect Only joins the existing vertex to the connection, Refine adds a vertex next to it; `dont_show` remembers the answer." { connect_only: bool, dont_show: bool };
    SplineFilletMode => "Spline Fillet Mode", Loom, "Editable Spline > Geometry > Fillet (or Chamfer) button: dragging on a selected vertex rounds (cuts) the selected vertices." { chamfer: bool };
    SplineFillet => "Spline Fillet", Loom, "Editable Spline: fillet the selected vertices by `amount`." { amount: f32 };
    SplineChamfer => "Spline Chamfer", Loom, "Editable Spline: chamfer the selected vertices by `amount`." { amount: f32 };
    SetVertexType => "Set Vertex Type", Loom, "Editable Spline: Corner / Smooth / Bezier / Bezier Corner for the selected vertices." { kind: String };
    SetKnotHandle => "Set Knot Handle", Loom, "Editable Spline: move the in (side_in) or out Bezier handle of flat knot `knot` to world `point` (Lock Handles moves the selection's alike)." { node: u64, knot: u32, side_in: bool, point: [f32; 3] };
    SplineOutline => "Spline Outline", Loom, "Editable Spline: outline the selected splines by `amount` (`center` splits it both ways)." { amount: f32, center: bool };
    SplineBoolean => "Spline Boolean", Loom, "Editable Spline: Union / Subtract / Intersect the selected closed spline with spline `other` of the same shape." { op: String, other: u32 };
    SplineMirror => "Spline Mirror", Loom, "Editable Spline: mirror the selected splines (axis 0 horizontal, 1 vertical, 2 both)." { axis: u32, copy: bool, about_pivot: bool };
    SplineDivide => "Spline Divide", Loom, "Editable Spline: add `n` vertices along each selected segment." { n: u32 };
    SplineWeld => "Spline Weld", Loom, "Editable Spline: weld selected vertices within `threshold`." { threshold: f32 };
    SplineFuse => "Spline Fuse", Loom, "Editable Spline: move the selected vertices to their average position.";
    SplineConnect => "Spline Connect", Loom, "Editable Spline: a segment between two end knots (flat indices)." { from: u32, to: u32 };
    SplineAttach => "Spline Attach", Loom, "Editable Spline: attach shape `node` to the selected shape." { node: u64, reorient: bool };
    SplineDetach => "Spline Detach", Loom, "Editable Spline: detach the selected segments / splines." { same_shape: bool, reorient: bool, copy: bool };
    SplineExplode => "Spline Explode", Loom, "Editable Spline: explode the selected splines into segments, as splines or objects." { to_objects: bool };
    SplineSettings => "Spline Settings", Loom, "Editable Spline rollout settings by name (Weld Threshold, Fillet, Chamfer, Outline, Outline Center, Divisions, Boolean, Mirror Axis, Mirror Copy, Mirror About Pivot, New Vertex Type, Refine Connect, Refine Linear, Lock Handles, Area Selection, …)." { name: String, value: f64 };
    CreateShapeFromEdges => "Create Shape From Edges", EditablePoly, "Editable Poly > Create Shape From Selection: the selected edges become a new Editable Spline (Smooth or Linear)." { name: Option<String>, smooth: bool };
    ExtrudeAlongSpline => "Extrude Along Spline", Loom, "Editable Poly: sweep the selected polygons along shape `spline`'s first spline: the end scales by 1 + `taper`, `taper_curve` bulges (+) or pinches (−) the middle, `twist` degrees along it, and with `align` the path starts along the face normal, turned `rotation` degrees about it." { spline: u64, segments: u32, taper: f32, taper_curve: f32, twist: f32, rotation: f32, align: bool };
    CreateBoolean => "Create Boolean", Loom, "Compound Objects > Boolean: the selected object (A) and `operand_b` become a Boolean (operation 0 Union, 1 Intersection, 2 A-B, 3 B-A, 4-7 Cut); `move_operand` removes B." { operand_b: u64, operation: u32, move_operand: bool };
    PickOperandB => "Pick Operand B", Loom, "Compound Objects > Boolean > Pick Operand B: click the second object.";
    CreateProBoolean => "Create ProBoolean", Loom, "Compound Objects > ProBoolean: the selected object becomes a ProBoolean base.";
    ProBooleanPickOperand => "ProBoolean Pick Operand", Loom, "ProBoolean > Start Picking: click an operand.";
    ProBooleanAddOperand => "ProBoolean Add Operand", Loom, "ProBoolean: add `node` with operation 0 Union, 1 Intersection, 2 Subtraction, 3 Merge, 4 Attach, 5 Insert." { node: u64, operation: u32, move_operand: bool };
    CreateLoft => "Create Loft", Loom, "Compound Objects > Loft > Get Path: the selected shape is the first cross-section along shape `path`." { path: u64 };
    LoftGetPathMode => "Loft Get Path", Loom, "Loft > Get Path: click the path shape.";
    LoftGetShapeMode => "Loft Get Shape", Loom, "Loft > Get Shape: click a shape to place at the Path percent.";
    LoftAddShape => "Loft Add Shape", Loom, "Loft: add shape `shape` at path `percent` to the selected Loft." { shape: u64, percent: f32 };
    CompoundSettings => "Compound Settings", Loom, "Compound rollout settings: Boolean Operation, Move Operand, ProBoolean Operation, Loft Path (percent)." { name: String, value: f64 };
    SetNumberOfPoints => "Set Number of Points", Loom, "FFD(box) / FFD(cyl): rebuild the lattice with this many points per dimension (cyl: side, radial, height)." { length: u32, width: u32, height: u32 };
    SelectAncestor => "Select Ancestor", MainUI, "Select the parents of the selected objects (PageUp).";
    SelectChild => "Select Child", MainUI, "Select the immediate children of the selected objects (PageDown).";
    SelectChildren => "Select Children", MainUI, "Select every descendant of the selected objects (Ctrl+PageDown).";
    SelectSiblingNext => "Select Sibling - Next", MainUI, "Replace the selection with the next sibling: the next object as far below the nearest branching ancestor as the selected one (hidden, frozen and filtered-out siblings are skipped).";
    SelectSiblingPrevious => "Select Sibling - Previous", MainUI, "Replace the selection with the previous sibling (see Select Sibling - Next).";
    LinkInheritanceSelected => "Link Inheritance (Selected)", Loom, "Utilities > Link Inheritance (Selected): which parent transform components every selected object inherits (true = inherit), one undo step." { move_axes: Option<[bool; 3]>, rotate_axes: Option<[bool; 3]>, scale_axes: Option<[bool; 3]> };
    FreezeTransform => "Freeze Transform", MainUI, "Animation quad > Freeze Transform: the current position and rotation become the objects' rest pose (a List controller: a frozen layer under a zero layer that edits go to).";
    FreezePosition => "Freeze Position", MainUI, "Freeze the selected objects' position only (see Freeze Transform).";
    FreezeRotation => "Freeze Rotation", MainUI, "Freeze the selected objects' rotation only (see Freeze Transform).";
    TransformToZero => "Transform To Zero", MainUI, "Animation quad > Transform To Zero: back to the frozen pose (an object never frozen goes to its parent's origin, unrotated).";
    PositionToZero => "Position To Zero", MainUI, "The selected objects' position back to the frozen one (see Transform To Zero).";
    RotationToZero => "Rotation To Zero", MainUI, "The selected objects' rotation back to the frozen one (see Transform To Zero).";
    SelectSimilar => "Select Similar", MainUI, "Select every object of the same kind as the selection (Ctrl+Q).";
    SelectInstances => "Select Instances", MainUI, "Edit > Select Instances: select every instance of the one selected object.";
    SelectByColorPick => "Select By Color Pick", MainUI, "Edit > Select By > Color: the next clicked object selects every visible, unfrozen object of its object colour.";
    Group => "Group", MainUI, "Group the selected objects under a new group head (Group menu > Group)." { name: Option<String> };
    Ungroup => "Ungroup", MainUI, "Ungroup the selected groups: members keep their place, the head goes.";
    GroupOpen => "Open Group", MainUI, "Open the selected groups so their members can be selected and edited.";
    GroupClose => "Close Group", MainUI, "Close the selected (or the selected members') open groups.";
    GroupAttach => "Attach to Group", MainUI, "Toggle Attach: click a group to add the selected objects to it.";
    GroupDetach => "Detach from Group", MainUI, "Detach the selected members from their open group.";
    Assemble => "Assemble", MainUI, "Group > Assembly > Assemble: group the selected objects under a new Luminaire assembly head of `size` (default 10); Open / Close / Attach / Detach / Disassemble (Ungroup) / Explode work on it as on a group." { name: Option<String>, size: Option<f32> };
    GroupExplode => "Explode Group", MainUI, "Ungroup the selected groups and every nested group inside them.";
    LayerManager => "Layer Manager", MainUI, "Open or close the Layer Manager (Manage Layers button).";
    CreateLayer => "Create Layer", Loom, "Layer Manager > New Layer: a new layer (named or Layer001…) that becomes current; the selection moves onto it." { name: Option<String> };
    DeleteLayer => "Delete Layer", Loom, "Delete an empty layer (never layer 0)." { layer: u32 };
    RenameLayer => "Rename Layer", Loom, "Rename a layer." { layer: u32, name: String };
    SetCurrentLayer => "Set Current Layer", Loom, "Make a layer current: new objects go onto it." { layer: u32 };
    SetLayerHidden => "Set Layer Hidden", Loom, "Hide or unhide every object on a layer." { layer: u32, on: bool };
    SetLayerFrozen => "Set Layer Frozen", Loom, "Freeze or unfreeze every object on a layer." { layer: u32, on: bool };
    MoveToLayer => "Move To Layer", Loom, "Move the selected objects onto a layer." { layer: u32 };
    AddSelectionToCurrentLayer => "Add Selection To Current Layer", Loom, "Layer Manager > Add Selection to Current Layer.";
    SelectLayerObjects => "Select Layer Objects", Loom, "Select every selectable object on a layer." { layer: u32 };
    SelectByLayer => "Select By Layer", Loom, "Edit > Select By > Layer: select the objects on the given layers (several at once); without `layers` the Select By Layer dialog shows." { layers: Option<Vec<u32>> };
    HideSelectionLayer => "Hide Selection's Layer", MainUI, "Display quad > Hide Selection's Layer: hide the layers of the selected objects (one undo step).";
    FreezeSelectionLayer => "Freeze Selection's Layer", MainUI, "Display quad > Freeze Selection's Layer: freeze the layers of the selected objects (one undo step).";
    IsolateSelectionLayer => "Isolate Selection's Layer", MainUI, "Display quad > Isolate Selection's Layer: isolate the objects on the layers of the selected objects (Exit Isolation brings the rest back).";
    SetCurrentLayerToSelection => "Set Current Layer to Selection's Layer", Loom, "Layers toolbar: the layer of the selected objects becomes current (refused when they are on different layers).";
    SetLayerColor => "Set Layer Color", Loom, "Layer Manager > Color: the layer colour (0-255 RGB); objects whose colour is By Layer show it." { layer: u32, rgb: [u8; 3] };
    SetLayerRenderable => "Set Layer Renderable", Loom, "Layer Manager > Render: the layer's Renderable; off, renders leave out its objects whose Rendering Control is By Layer." { layer: u32, on: bool };
    SetAllLayersHidden => "Set All Layers Hidden", Loom, "Layer Manager > Hide/Unhide All Layers." { on: bool };
    SetAllLayersFrozen => "Set All Layers Frozen", Loom, "Layer Manager > Freeze/Unfreeze All Layers." { on: bool };
    SetDisplayByLayer => "Set Display By Layer", Loom, "Object Properties > Display Properties By Layer / By Object for the selection: By Layer draws with the layer's display properties." { on: bool };
    SetRenderByLayer => "Set Render By Layer", Loom, "Object Properties > Rendering Control By Layer / By Object for the selection: By Layer renders with the layer's rendering control (Renderable, shadows, camera visibility)." { on: bool };
    LayerProperties => "Layer Properties", Loom, "Layer Manager: open the Layer Properties dialog of a layer." { layer: u32 };
    SetLayerDisplayProperty => "Set Layer Display Property", Loom, "Layer Properties > Display Properties checkbox by name (as Set Display Property) for objects set By Layer." { layer: u32, name: String, value: bool };
    SetLayerRenderProperty => "Set Layer Render Property", Loom, "Layer Properties > Rendering Control checkbox by name (Renderable, Inherit Visibility, Visible to Camera, Receive Shadows, Cast Shadows) for objects set By Layer." { layer: u32, name: String, value: bool };
    SetColorByLayer => "Set Color By Layer", Loom, "Object Color > By Layer / By Object for the selected objects: By Layer shows the layer's colour." { on: bool };
    ShowLayersToolbarToggle => "Show Layers Toolbar Toggle", Loom, "Customize > Show UI > Show Layers Toolbar (layer list, New Layer, Add Selection to Current Layer, Select Objects in Current Layer, Set Current Layer to Selection's Layer).";
    NewSceneKeep => "New Scene Keep", Loom, "File > New > New Scene dialog: `objects_and_hierarchy` keeps the objects and their links but removes animation keys; `objects` also unlinks them; `all` is New Scene. The scene becomes untitled." { keep: String };
    SaveSelected => "Save Selected", Loom, "File > Save As > Save Selected: the selected objects with their ancestors (and group members) to a new .loom; the current file stays. Without `path` the dialog shows." { path: Option<String> };
    ArchiveFile => "Archive", Loom, "File > Save As > Archive: a .zip of the scene file and every bitmap it uses, or with a .txt path a list of those files. Without `path` the dialog shows." { path: Option<String> };
    SummaryInfo => "Summary Info", Loom, "File > Summary Info: open the dialog with scene totals, the description and the materials list.";
    FileProperties => "File Properties", Loom, "File > File Properties: open the Summary / Contents / Custom dialog.";
    SetFileProperty => "Set File Property", Loom, "File Properties > Summary field (Title, Subject, Author, Manager, Company, Category, Keywords, Comments) or Summary Info > Description; saved with the scene." { name: String, value: String };
    SetCustomFileProperty => "Set Custom File Property", Loom, "File Properties > Custom: add or change a named property; no `value` deletes it." { name: String, value: Option<String> };
    ShowRibbonToggle => "Show Ribbon Toggle", Loom, "Show or hide the Graphite Modeling Tools ribbon (Main Toolbar button, Customize > Show UI > Show Ribbon).";
    LockUserInterfaceToggle => "Lock User Interface Toggle", MainUI, "Lock or unlock the UI layout (Alt+0).";
    DisplayFloater => "Display Floater", MainUI, "Open or close Tools > Display Floater (Hide/Freeze and Object Level tabs).";
    SelectionFloater => "Selection Floater", MainUI, "Open or close Tools > Selection Floater: a modeless object list (find, sort, list types, subtree, influences, dependents, selection sets) whose Select button selects the highlighted objects and stays open.";
    ExpertModeToggle => "Expert Mode Toggle", MainUI, "Toggle Expert Mode: only the viewports are shown (Ctrl+X).";
    DisplayAsSeeThroughToggle => "Display as See-Through Toggle", MainUI, "Toggle see-through display of the selected objects (Alt+X).";
    HideCamerasToggle => "Hide Cameras Toggle", MainUI, "Hide or show all cameras (Shift+C).";
    HideGeometryToggle => "Hide Geometry Toggle", MainUI, "Hide or show all geometry (Shift+G).";
    HideHelpersToggle => "Hide Helpers Toggle", MainUI, "Hide or show all helpers (Shift+H).";
    HideLightsToggle => "Hide Lights Toggle", MainUI, "Hide or show all lights (Shift+L).";
    HideShapesToggle => "Hide Shapes Toggle", MainUI, "Hide or show all shapes (Shift+S).";
    IsolateSelection => "Isolate Selection", MainUI, "Hide everything but the selection, or exit isolation (Alt+Q).";
    ExitIsolation => "Exit Isolation", Loom, "Leave Isolate Selection mode and unhide what it hid.";
    ConfigureViewports => "Configure Viewports", Loom, "Open the Viewport Configuration dialog, optionally on a panel (\"Rendering Method\", \"Layout\", \"Safe Frames\", \"ViewCube\")." { panel: Option<String> };
    CloseDialog => "Close Dialog", Loom, "Close the open modeless dialog.";
    SelectByName => "Select By Name", MainUI, "Open the Select From Scene dialog (H).";
    CameraView => "Camera View", MainUI, "Switch the active viewport to the selected or only camera (C); with several cameras and none selected, open the Select Camera list.";
    ViewCubeToggle => "Show the ViewCube Toggle", MainUI, "Show or hide the ViewCube (Alt+Ctrl+V).";
    SetViewCubeOptions => "Set ViewCube Options", Loom, "Viewport Configuration > ViewCube: show it, in all views or the active one only, size (0 Large, 1 Normal, 2 Small, 3 Tiny), inactive opacity 0-100, compass; Snap to Closest View, Fit-to-View on View Change, Animated Transitions, Keep Scene Upright, Angle of North (degrees)." { show: Option<bool>, all_views: Option<bool>, size: Option<u32>, inactive_opacity: Option<f32>, compass: Option<bool> , snap_to_closest: Option<bool>, fit_to_view: Option<bool>, animated: Option<bool>, keep_upright: Option<bool>, north: Option<f32> };
    SetCurrentViewAsFront => "Set Current View as Front", Loom, "ViewCube menu: the cube's Front face turns to the active view's direction (Angle of North).";
    ResetFront => "Reset Front", Loom, "ViewCube menu: the cube's Front face back to the world's front (Angle of North 0).";
    SetCurrentViewAsHome => "Set Current View as Home", MainUI, "ViewCube menu: the active view becomes the Home view (saved with the scene).";
    SaveActiveView => "Save Active View", MainUI, "Views > Save Active <View> View: store the active view (one slot per view: Top, Front, Perspective...).";
    RestoreActiveView => "Restore Active View", MainUI, "Views > Restore Active <View> View: bring back the view saved for the active view's kind.";
    UpdateDuringSpinnerDragToggle => "Update During Spinner Drag", MainUI, "Views > Update During Spinner Drag: viewports follow a spinner while it is dragged (on, the default) or only when it is released.";
    ShadeSelectedToggle => "Shade Selected", MainUI, "Views > Shade Selected: selected objects are shaded in wireframe viewports.";
    CreateCameraFromView => "Create Camera From View", MainUI, "Views > Create Camera From View (Ctrl+C): a Target camera matching the active Perspective view, which then looks through it; with a camera selected, that camera is moved to match the view.";
    DollyCameraMode => "Dolly Camera Mode", MainUI, "Camera viewport: drag to move the camera along its line of sight.";
    DollyTargetMode => "Dolly Target Mode", MainUI, "Camera viewport: drag to move the target along the line of sight (Target cameras).";
    DollyCameraTargetMode => "Dolly Camera + Target Mode", MainUI, "Camera viewport: drag to move camera and target together (Target cameras).";
    PerspectiveMode => "Perspective Mode", MainUI, "Camera viewport: drag to change FOV and dolly together, keeping the composition.";
    RollCameraMode => "Roll Camera Mode", MainUI, "Camera viewport: drag horizontally to roll the camera about its line of sight.";
    TruckCameraMode => "Truck Camera Mode", MainUI, "Camera viewport: drag to move the camera (and target) parallel to the view plane.";
    OrbitCameraMode => "Orbit Camera Mode", MainUI, "Camera viewport: drag to rotate the camera about its target.";
    PanCameraMode => "Pan Camera Mode", MainUI, "Camera viewport: drag to rotate the target about the camera.";
    NavigateCamera => "Navigate Camera", Loom, "Camera viewport controls on the active viewport's camera (one scene undo step): op dolly / dolly_target / dolly_both / perspective (x = factor on the target distance, < 1 closer), roll (x degrees), truck (x, y world units along the view's right / up), orbit / pan (x degrees about world Z, y degrees vertically), fov (x degrees). In a light view (a light as the camera) the same ops move the light and its target, and hotspot / falloff (x the new angle, or width of a directional light) replace perspective / fov." { op: String, x: f32, y: Option<f32> };
    ViewportBackground => "Viewport Background", MainUI, "Open the Viewport Background dialog (Alt+B).";
    BackgroundLockToggle => "Background Lock Toggle", MainUI, "Lock the background image to the view (Alt+Ctrl+B).";
    UpdateBackgroundImage => "Update Background Image", MainUI, "Reload the active viewport's background image (Alt+Shift+Ctrl+B).";
    ShowFloatingDialogs => "Show Floating Dialogs", MainUI, "Show or hide floating dialogs (Ctrl+`).";
    ViewportLightingToggle => "Viewport Lighting Illuminate with Default / Scene Lights Toggle", MainUI, "Toggle default versus scene lighting in the active viewport (Ctrl+L).";
    ShadeSelectedFacesToggle => "Viewport Selection Shade Selected Faces Toggle", MainUI, "Shade selected faces red in the viewports (F2).";
    SelectionBracketToggle => "Viewport Selection Show Selection Bracket Toggle", MainUI, "Show or hide selection brackets (J).";
    TimeConfiguration => "Time Configuration", Loom, "Open the Time Configuration dialog.";
    SetTimeDisplay => "Set Time Display", Loom, "Time Configuration > Time Display: Frames, SMPTE, FrameTicks or MmSsTicks (the time slider, track bar and time fields)." { mode: crate::time_display::TimeDisplay };
    SetKeySteps => "Set Key Steps", Loom, "Time Configuration > Key Steps: Use TrackBar, Selected Objects Only, Use Current Transform, Position / Rotation / Scale (the keys Key Mode steps between)." { use_track_bar: Option<bool>, selected_only: Option<bool>, use_current_transform: Option<bool>, position: Option<bool>, rotation: Option<bool>, scale: Option<bool> };
    AddTimeTag => "Add Time Tag", Loom, "Time Tag box > Add Tag: tag frame `time` (the current frame when omitted) as `name`; `lock` keeps its frame; `relative_to` makes it follow another tag at the present offset." { name: String, time: Option<i32>, lock: Option<bool>, relative_to: Option<String> };
    EditTimeTag => "Edit Time Tag", Loom, "Edit Time Tag dialog: rename, move (`time`, unless locked), Lock Time, Relative To another tag (empty: none)." { name: String, new_name: Option<String>, time: Option<i32>, lock: Option<bool>, relative_to: Option<String> };
    DeleteTimeTag => "Delete Time Tag", Loom, "Edit Time Tag > Delete; tags relative to it keep their frames." { name: String };
    GoToTimeTag => "Go To Time Tag", Loom, "Time Tag box: jump the time slider to the tag's frame." { name: String };
    SetFrame => "Set Frame", Loom, "Jump the time slider to a frame (clamped to the active time segment)." { frame: i32 };
    SetTimeConfiguration => "Set Time Configuration", Loom, "Time Configuration dialog: active time segment start/end and frame rate." { start: Option<i32>, end: Option<i32>, fps: Option<f32> };
    SetFov => "Set FOV", Loom, "Set the perspective field of view in degrees (Field-of-View button)." { degrees: f32 };
    AbsoluteOffsetToggle => "Absolute/Offset Mode Transform Type-In", Loom, "Status bar coordinate display: toggle between absolute and offset values.";
    OrbitSelectedMode => "Orbit Selected Mode", Loom, "Toggle the modal Orbit Selected tool (orbits around the selection).";
    OrbitSubObjectMode => "Orbit SubObject Mode", Loom, "Toggle the modal Orbit Sub-Object tool (orbits around the sub-object selection).";
    ZoomAll => "Zoom All", Loom, "Toggle the modal Zoom All tool (zooms every viewport).";
    ZoomExtentsAllSelected => "Zoom Extents All Selected", Loom, "Frame the selection in every viewport.";
    ViewportLayout => "Viewport Layout", Loom, "Set one of the 14 Viewport Configuration layouts." { layout: crate::viewport::ViewportLayout };
    ActiveViewport => "Active Viewport", Loom, "Activate a viewport by index." { index: u32 };
    ViewportView => "Viewport View", Loom, "Set the point of view of a viewport by index." { index: u32, kind: crate::state::ViewKind };
    SetViewportRendering => "Set Viewport Rendering", Loom, "Viewport Configuration > Rendering Method with Apply To (`apply_to`: Active Only, All Viewports or All But Active; default Active Only): Rendering Level (`shading`: Smooth + Highlights, Smooth, Facets + Highlights, Facets, Flat, Hidden Line, Wireframe, Bounding Box, Realistic), Edged Faces, Transparency (None, Simple, Best), Disable Textures, Force 2-Sided." { apply_to: Option<String>, shading: Option<String>, edged_faces: Option<bool>, transparency: Option<String>, disable_textures: Option<bool>, force_two_sided: Option<bool> };
    AdaptiveDegradationToggle => "Adaptive Degradation Toggle", MainUI, "Turn Adaptive Degradation on or off (O): while a view is navigated and the frame rate drops under Maintain FPS, views draw at a simpler level.";
    SetAdaptiveDegradation => "Set Adaptive Degradation", Loom, "Viewport Configuration > Adaptive Degradation: the General (inactive views) and Active levels views drop to, Maintain FPS, Never Degrade Selected, Degrade to Default Lighting." { general: Option<String>, active: Option<String>, maintain_fps: Option<f32>, never_degrade_selected: Option<bool>, degrade_to_default_lighting: Option<bool> };
    SetViewportLighting => "Set Viewport Lighting", Loom, "Viewport Configuration > Lighting and Shadows with Apply To (Active Only, All Viewports, All But Active): Illuminate with Scene Lights (`scene_lights`) or the default lights, 1 or 2 default lights, Enable Hardware Shading (`hardware`: the views show Realistic, off: back to Smooth + Highlights), Auto Display Selected Lights (`auto_selected`: with the default lights, selected lights light the shaded view), Enable Exposure Control in Viewport (`exposure`: the Realistic view shows the exposure control)." { apply_to: Option<String>, scene_lights: Option<bool>, default_lights: Option<u32>, hardware: Option<bool>, auto_selected: Option<bool>, exposure: Option<bool> };
    SetRenderRegions => "Set Render Regions", Loom, "Viewport Configuration > Regions: the Sub Region and Blowup Region rectangles [x0, y0, x1, y1] as fractions of the render output (y down)." { region: Option<[f32; 4]>, blowup: Option<[f32; 4]> };
    SaveViewportDefaults => "Save Viewport Defaults", Loom, "Viewport Configuration > Save as Default: new and reset scenes start with this viewport configuration (layout, views, rendering levels, options; saved in the config folder).";
    ViewportShading => "Viewport Shading", Loom, "Set the active viewport's shading mode and edged faces." { shading: crate::viewport::Shading, edged_faces: Option<bool> };
    ResetLayout => "Reset Layout", MainUI, "Right-click a viewport splitter > Reset Layout: the split lines go back to their default places.";
    SetSplits => "Set Splits", Loom, "Move the viewport layout splitters (fractions 0.05–0.95)." { x: Option<f32>, y: Option<f32> };
    SetViewportBackground => "Set Viewport Background", Loom, "Viewport Background dialog OK: the image file (omitted = keep, empty = remove), Use Environment Background (the Environment's background colour or map instead of the file), Aspect Ratio (Match Viewport, Match Bitmap, Match Rendering Output), Lock Zoom/Pan, Display Background, for the active viewport or all of them." { path: Option<String>, use_environment: Option<bool>, aspect: Option<String>, lock: Option<bool>, display: Option<bool>, all_views: Option<bool> };
    ResetBackgroundTransform => "Reset Background Transform", MainUI, "Views > Viewport Background > Reset Background Transform: a locked background image is fitted to the active view again.";
    ShowStatisticsToggle => "Show Statistics Toggle", MainUI, "Show or hide polygon statistics (7).";
    ViewEdgedFacesToggle => "View Edged Faces Toggle", MainUI, "Toggle edged faces (F4).";
    WireframeSmoothHighlightsToggle => "Wireframe / Smooth+Highlights Toggle", MainUI, "Toggle wireframe and shaded display (F3).";
    // --- Align flyout / Mirror ---
    Align => "Align", MainUI, "Align the selection to a picked target object: pick the target, then the Align dialog (Alt+A).";
    QuickAlign => "Quick Align", MainUI, "Move the selection's pivot (or centre of several) onto a picked target's pivot (Shift+A).";
    NormalAlign => "Normal Align ", MainUI, "Pick a face on the source, then a face on the target: the source moves so the normals oppose, then the Normal Align dialog (Alt+N).";
    AlignCamera => "Align Camera", Loom, "Pick a face: the selected camera moves to look down its normal (Align flyout).";
    AlignToView => "Align to View Dialog", Loom, "Open the Align to View dialog (Align flyout).";
    AlignToViewAxis => "Align To View Axis", Loom, "Point the selection's local axis at the active viewport (toward the viewer; flip points away)." { axis: Axis, flip: bool };
    AlignObjects => "Align Objects", Loom, "Align dialog OK: per-axis position in the reference system using Minimum / Center / Pivot Point / Maximum of the current selection and the target, optional orientation and scale match." { target: u64, x: bool, y: bool, z: bool, current: crate::state::AlignPoint, target_pt: crate::state::AlignPoint, orientation: [bool; 3], match_scale: [bool; 3] };
    NormalAlignFaces => "Normal Align Faces", Loom, "Rotate and move the selection so the source normal (world point/normal on the selection) opposes the target normal (flip: matches it), then offset along the target frame and rotate about the normal." { source_point: [f32; 3], source_normal: [f32; 3], target_point: [f32; 3], target_normal: [f32; 3], offset: [f32; 3], angle_deg: f32, flip: bool };
    AlignCameraTo => "Align Camera To", Loom, "Move the selected camera onto the normal through a surface point, looking at the point, keeping its distance." { point: [f32; 3], normal: [f32; 3] };
    PickSurface => "Pick Surface", Loom, "Surface pick for Normal Align / Align Camera: the node, world point and normal under the cursor." { id: u64, point: [f32; 3], normal: [f32; 3] };
    Mirror => "Mirror", MainUI, "Open the Mirror dialog for the selection (Main Toolbar, Tools > Mirror).";
    MirrorObjects => "Mirror Objects", Loom, "Mirror the selection about the transform centre in the reference coordinate system; `clone` None mirrors in place, else Copy / Instance / Reference." { axis: crate::state::MirrorAxis, offset: f32, clone: Option<crate::state::CloneKind> };

    // --- Array / Spacing Tool ---
    Array => "Array", Loom, "Open the Array dialog for the selection (Tools > Array).";
    ArrayObjects => "Array Objects", Loom, "Array dialog OK: `count` = 1D/2D/3D counts; per-member increments `mv` (units), `rotate` (degrees), `scale` (percent) in the reference system about the transform centre, or totals over the row when `totals` [move, rotate, scale]; `row_2d` / `row_3d` incremental row offsets." { mv: [f32; 3], rotate: [f32; 3], scale: [f32; 3], totals: [bool; 3], re_orient: bool, uniform: bool, kind: crate::state::CloneKind, count: [u32; 3], row_2d: [f32; 3], row_3d: [f32; 3] };
    SpacingTool => "Spacing Tool", MainUI, "Open the Spacing Tool dialog (Shift+I).";
    SpacingPickPath => "Spacing Pick Path", Loom, "Spacing Tool > Pick Path: the next clicked shape is the path (all its splines).";
    SpaceAlongPath => "Space Along Path", Loom, "Spacing Tool > Apply: clones of the selection along the shape `path` (each spline) or the line from start to end, placed by Distribution mode `distribution` (0 Free Center … 18 Divide Evenly, No Objects at Ends; see spacing::DISTRIBUTIONS) from count / spacing / offsets; Edges spaces between bounding-box edges; follow turns local X along the path." { path: Option<u64>, start: [f32; 3], end: [f32; 3], distribution: u32, count: u32, spacing: f32, start_offset: f32, end_offset: f32, context: crate::state::SpacingContext, follow: bool, kind: crate::state::CloneKind };
    SpacingPickPoints => "Spacing Pick Points", Loom, "Spacing Tool > Pick Points: start picking the two path ends.";
    PickPoint => "Pick Point", Loom, "Spacing Tool > Pick Points: a world point for the current pick stage." { point: [f32; 3] };
    SpaceObjects => "Space Objects", Loom, "Spacing Tool Apply: distribute `count` clones of the selection along the line from `start` to `end` (offsets shrink the span); `spacing` fixes the step instead of dividing evenly; Edges context measures between bounding boxes; `follow` turns local X along the line." { start: [f32; 3], end: [f32; 3], count: u32, spacing: Option<f32>, start_offset: f32, end_offset: f32, context: crate::state::SpacingContext, follow: bool, kind: crate::state::CloneKind };

    // --- Properties, preferences, units, customize ---
    ObjectProperties => "Object Properties", MainUI, "Open the Object Properties dialog for the selection (Edit menu, quad menu).";
    Preferences => "Preferences", Loom, "Open Customize > Preferences.";
    PaintSelectionSizeUp => "Paint Selection Size Up", MainUI, "Paint Selection Region: a larger brush (Preferences > Paint Selection Brush Size).";
    PaintSelectionSizeDown => "Paint Selection Size Down", MainUI, "Paint Selection Region: a smaller brush.";
    SetPreference => "Set Preference", Loom, "Set a Preferences value by name (booleans as 0/1): Auto Backup Enable, Auto Backup Count, Auto Backup Interval (minutes), Scene Undo Levels, Reference Coordinate System Constant, Auto Window/Crossing by Direction, Paint Selection Brush Size, Spinner Precision, Spinner Snap, Spinner Use Snap, Spinner Wrap Cursor, Viewport Tooltips, Show Cross Hair Cursor, Transform Gizmos, Show Axis Labels, Allow Multiple Gizmos, Gizmo Size, Move Plane Handle Size, Move Plane Handle Offset, Center Box Handle, Rotate Free Rotation, Rotate Show Tripod, Rotate Screen Handle, Rotate Show Pie Slice, Rotate Angle Data, Scale Size, Rotation Increment, Viewport Orbit Snap Angle, Space Locks Selection, Recent Files in File Menu, Keep Creating." { name: String, value: f64 };
    RestoreControllerDefaults => "Restore Controller Defaults", Loom, "Preferences > Animation > Controller Defaults > Restore To Factory Settings: new Bezier keys start with Auto tangents and new TCB keys with Tension, Continuity and Bias 25 and no ease.";
    UnitsSetup => "Units Setup", Loom, "Open Customize > Units Setup.";
    SetUnits => "Set Units", Loom, "Units Setup: `system_unit` Inches/Feet/Millimeters/Centimeters/Meters/Kilometers, `system_scale` units per system unit, `display` Generic / Millimeters / Centimeters / Meters / Kilometers / Fractional Inches / Decimal Inches / Fractional Feet / Decimal Feet / Feet w/ Fractional Inches / Feet w/ Decimal Inches / Custom (with custom_name, custom_value, custom_unit); `fraction` the fractional units' denominator (1, 2, 4, 8, 10, 16, 32, 64, 100); `default_feet` whether a bare number in Feet w/ Inches is feet; System Unit Setup > Respect System Units in Files." { system_unit: Option<String>, system_scale: Option<f32>, display: Option<String>, custom_name: Option<String>, custom_value: Option<f32>, custom_unit: Option<String> , fraction: Option<u32>, default_feet: Option<bool>, respect_system_units: Option<bool> };
    GrabViewport => "Grab Viewport", Loom, "Tools > Grab Viewport ([+] > Create Preview > Still Image): the active viewport's picture goes to the Rendered Frame Window (save it from there); with a Viewport Captures folder it is also written there. `label` (Create Still Image File > Label) shows in the lower-right corner of the picture." { label: Option<String> };
    CreateStillImageFile => "Create Still Image File", Loom, "Tools > Grab Viewport > Create Still Image File: the dialog with Label, Grab and Cancel.";
    CustomUiDefaultsSwitcher => "Custom UI and Defaults Switcher", Loom, "Open Customize > Custom UI and Defaults Switcher (defaults sets and UI schemes).";
    SwitchUiScheme => "Switch UI Scheme", Loom, "Custom UI and Defaults Switcher > Set: the UI scheme Default UI, Modular Toolbars UI (the hidden toolbars docked under the main toolbar), or a .ui scheme saved in the config folder's ui folder." { name: String };
    SwitchDefaults => "Switch Defaults", Loom, "Custom UI and Defaults Switcher > Set: the defaults set for tool options: Default (the program's preferences and units) or a set saved with Save Defaults Set." { name: String };
    SaveDefaultsSet => "Save Defaults Set", Loom, "Custom UI and Defaults Switcher: save the current preferences and units as a defaults set named `name` (config folder, defaults)." { name: String };
    ConfigureUserPaths => "Configure User Paths", Loom, "Open Customize > Configure User Paths (File I/O folders, External Files bitmap folders).";
    SetUserPath => "Set User Path", Loom, "Configure User Paths > File I/O: the folder of `name` (Animations, Archives, Auto Backup, Export, Import, Render Output, Scenes, Viewport Captures) the file dialogs and Auto Backup use; empty: the program's choice." { name: String, path: String };
    SetBitmapPaths => "Set Bitmap Paths", Loom, "Configure User Paths > External Files: the folders, in search order, where a bitmap missing from its path is looked for by name." { paths: Vec<String> };
    CustomizeUserInterface => "Customize User Interface", Loom, "Open Customize > Customize User Interface (Keyboard panel).";
    AssignShortcut => "Assign Shortcut", Loom, "Customize User Interface > Keyboard > Assign: bind `chord` (chart spelling, e.g. Alt+Ctrl+Z, NumPad +) to `action` in `group` (Main UI, Editable Poly, Edit Poly, Editable Spline, FFD, Unwrap UVW, Skin, Track View, Edit Normals); the action that had the chord there loses it. Saved in the settings file." { group: String, action: String, chord: String };
    RemoveShortcut => "Remove Shortcut", Loom, "Customize User Interface > Keyboard > Remove: unbind every shortcut of `action` in `group`." { group: String, action: String };
    ResetShortcuts => "Reset Shortcuts", Loom, "Customize User Interface > Keyboard > Reset: every group back to the default shortcuts.";
    SaveShortcuts => "Save Shortcuts", Loom, "Customize User Interface > Keyboard > Save: write every group's shortcuts to a .kbd file (3dLoom's own JSON format); without `path` the Save dialog shows." { path: Option<String> };
    LoadShortcuts => "Load Shortcuts", Loom, "Customize User Interface > Keyboard > Load: read shortcuts written by Save Shortcuts; the groups in the file replace the current ones. Without `path` the Open dialog shows." { path: Option<String> };
    LoadCustomUiScheme => "Load Custom UI Scheme", MainUI, "Customize > Load Custom UI Scheme: apply a .ui file written by Save Custom UI Scheme (the parts it holds: layout and toolbars, shortcuts, menus and quads, quad options, colours); without `path` the Open dialog shows." { path: Option<String> };
    SaveCustomUiScheme => "Save Custom UI Scheme", MainUI, "Customize > Save Custom UI Scheme: write a .ui file with the Custom Scheme `parts` (Interface Layout, Keyboard, Menus, Quad Options, Colors; all when omitted); without `path` the Save dialog shows." { path: Option<String>, parts: Option<Vec<String>> };
    RevertToStartupUi => "Revert to Startup UI", MainUI, "Customize > Revert to Startup Layout: the Show UI toggles, toolbars, docking and colours as they were when 3dLoom started.";
    NewToolbar => "New Toolbar", Loom, "Customize User Interface > Toolbars > New: a new, empty floating toolbar named `name`." { name: String };
    DeleteToolbar => "Delete Toolbar", Loom, "Customize User Interface > Toolbars > Delete: remove a toolbar the user made." { name: String };
    RenameToolbar => "Rename Toolbar", Loom, "Customize User Interface > Toolbars > Rename: rename a toolbar the user made to `to`." { name: String, to: String };
    ShowToolbar => "Show Toolbar", Loom, "Show (`on` true), hide (false) or toggle (omitted) a toolbar: Command Panel, Main Toolbar, Axis Constraints, Layers, Extras, Snaps or one of the user's toolbars (the toolbar right-click menu, Toolbars panel > Hide)." { name: String, on: Option<bool> };
    DockToolbar => "Dock Toolbar", Loom, "The toolbar right-click menu: dock a toolbar (or the command panel: Left / Right / Float) Top, Bottom, Left, Right, or Float it; `pos` is the floating window's top-left corner." { name: String, dock: String, pos: Option<[f32; 2]> };
    AddToolbarButton => "Add Toolbar Button", Loom, "Toolbars panel: drop `action` (or \"-\" for a separator) onto a user toolbar at `index` (end when omitted)." { toolbar: String, action: String, index: Option<u32> };
    RemoveToolbarButton => "Remove Toolbar Button", Loom, "A user toolbar button's right-click > Delete Button." { toolbar: String, index: u32 };
    MoveToolbarButton => "Move Toolbar Button", Loom, "Alt+drag (move) or Ctrl+drag (`copy`) a button from one user toolbar onto another (or the same one) at `to_index`." { toolbar: String, index: u32, to_toolbar: String, to_index: Option<u32>, copy: bool };
    SetButtonAppearance => "Set Button Appearance", Loom, "Edit Button Appearance for `action` on the user's toolbars: Image Button (`image`) with `icon`, or Text Button with `text`; `tooltip`. Empty strings go back to the action's own." { action: String, image: Option<bool>, text: Option<String>, icon: Option<String>, tooltip: Option<String> };
    SaveToolbars => "Save Toolbars", Loom, "Toolbars panel > Save: the user's toolbars, docking and button looks to a .cui file (3dLoom's own JSON); without `path` the Save dialog shows." { path: Option<String> };
    LoadToolbars => "Load Toolbars", Loom, "Toolbars panel > Load: read a .cui file written by Save Toolbars; without `path` the Open dialog shows." { path: Option<String> };
    ResetToolbars => "Reset Toolbars", Loom, "Toolbars panel > Reset: no user toolbars, every toolbar and the command panel back in its own place.";
    NewQuadSet => "New Quad Set", Loom, "Quads panel > New: a quad set named `name` (open it with Show Quad Menu, e.g. from a Quad Shortcut)." { name: String };
    DeleteQuadSet => "Delete Quad Set", Loom, "Quads panel > Delete: remove a quad set the user made." { name: String };
    RenameQuadSet => "Rename Quad Set", Loom, "Quads panel > Rename: rename a quad set the user made." { name: String, to: String };
    SetQuadLabel => "Set Quad Label", Loom, "Quads panel > Label: the title of `quadrant` (0 upper right, 1 lower right, 2 upper left, 3 lower left) of quad set `set`; empty restores the program's." { set: String, quadrant: u32, label: String };
    AddQuadItem => "Add Quad Item", Loom, "Quads panel: drop an action, a separator (\"-\") or a menu (\"menu:<name>\") into a quadrant at `index` (end when omitted)." { set: String, quadrant: u32, item: String, index: Option<u32> };
    RemoveQuadItem => "Remove Quad Item", Loom, "Quads panel > Delete Menu Item for an entry the user added." { set: String, quadrant: u32, index: u32 };
    HideQuadItem => "Hide Quad Item", Loom, "Quads panel > Delete Menu Item for one of the program's entries (by its label), or bring it back (`hidden` false)." { set: String, quadrant: u32, label: String, hidden: bool };
    RenameQuadItem => "Rename Quad Item", Loom, "Quads panel > Edit Menu Item Name for an entry the user added (empty: its own name)." { set: String, quadrant: u32, index: u32, name: String };
    SetShowAllQuads => "Set Show All Quads", Loom, "Quads panel > Show All Quads: off shows only the quadrant under the pointer." { set: String, on: bool };
    SetQuadShortcut => "Set Quad Shortcut", Loom, "Quads panel > Quad Shortcut: the chord (chart spelling, e.g. Shift+Alt+Q) that opens quad set `set` at the pointer; empty removes it." { set: String, chord: String };
    ShowQuadMenu => "Show Quad Menu", Loom, "Open quad set `set` at the pointer in the viewport under it (what a Quad Shortcut does)." { set: String };
    SetQuadOption => "Set Quad Option", Loom, "Advanced Quad Menu Options: Starting Quadrant, Uniform Quad Width, Mirror Quads, Vertical Margins, Opacity Amount, Reposition Quad When Off Screen, Move Cursor When Repositioned, Return Cursor After Repositioned, Title Font, Title Size, Menu Font, Menu Size, Animation Type (None / Stretch / Fade), Steps, Pause." { name: String, value: String };
    SetQuadColor => "Set Quad Color", Loom, "Advanced Quad Menu Options > Colors: `element` (Title Bar Background, Title Bar Text, Background, Text, Highlighted Text, Disabled Text, Border) in `quadrant`; locked elements set all four quadrants." { element: String, quadrant: u32, color: Option<[u8; 3]>, locked: Option<bool> };
    SaveQuadOptions => "Save Quad Options", Loom, "Advanced Quad Menu Options > Save: a .qop file (3dLoom's JSON); without `path` the Save dialog shows." { path: Option<String> };
    LoadQuadOptions => "Load Quad Options", Loom, "Advanced Quad Menu Options > Load a .qop file; without `path` the Open dialog shows." { path: Option<String> };
    ResetQuadOptions => "Reset Quad Options", Loom, "Advanced Quad Menu Options > Reset to Startup: the program's quad menu options.";
    NewMenu => "New Menu", Loom, "Menus panel > New: an empty menu named `name` (put it on the menu bar, in another menu or in a quad)." { name: String };
    DeleteMenu => "Delete Menu", Loom, "Menus panel > Delete: remove a menu the user made, and the entries that open it." { name: String };
    RenameMenu => "Rename Menu", Loom, "Menus panel > Rename: the title of a menu; & before a letter makes it the Alt accelerator; empty restores the program's." { menu: String, title: String };
    AddMenuItem => "Add Menu Item", Loom, "Menus panel: drop an action, a separator (\"-\") or a menu (\"menu:<name>\") into `menu` at `index` among its added entries (end when omitted)." { menu: String, item: String, index: Option<u32> };
    RemoveMenuItem => "Remove Menu Item", Loom, "Menus panel > Delete Menu Item for an entry the user added." { menu: String, index: u32 };
    HideMenuItem => "Hide Menu Item", Loom, "Menus panel > Delete Menu Item for one of a program menu's own entries (by its label), or bring it back (`hidden` false)." { menu: String, label: String, hidden: bool };
    RenameMenuItem => "Rename Menu Item", Loom, "Menus panel > Edit Menu Item Name for an entry the user added; & marks its accelerator; empty: its own name." { menu: String, index: u32, name: String };
    SetMenuOnBar => "Set Menu On Bar", Loom, "Show a menu the user made on the menu bar (before Help) or take it off." { menu: String, on: bool };
    SaveMenus => "Save Menus", Loom, "Menus / Quads panel > Save: the menu and quad menu edits to a .mnu file (3dLoom's JSON); without `path` the Save dialog shows." { path: Option<String> };
    LoadMenus => "Load Menus", Loom, "Menus / Quads panel > Load a .mnu file; without `path` the Open dialog shows." { path: Option<String> };
    ResetMenus => "Reset Menus", Loom, "Menus / Quads panel > Reset: the program's menus and quad menus.";
    SetUiColor => "Set UI Color", Loom, "Colors panel: set an element's colour (Viewport Background, Perspective Background Top / Bottom, Active Viewport Border, Viewport Label Text, Viewport Statistics Text, Home Grid, Home Grid Major Lines, Home Grid World Axes, Selection, Frozen, X / Y / Z Axis, Active Axis, Position / Rotation / Scale / Other / Selected Keys, Auto Key Background) or a UI Appearance colour of the Custom Colors scheme." { element: String, color: [u8; 3] };
    SetColorScheme => "Set Color Scheme", Loom, "Colors panel > Scheme: Dark, Light or Custom Colors (the UI Appearance colours)." { scheme: String };
    ResetUiColors => "Reset UI Colors", Loom, "Colors panel > Reset: the program's colours.";
    SaveUiColors => "Save UI Colors", Loom, "Colors panel > Save: a .clr file (3dLoom's JSON); without `path` the Save dialog shows." { path: Option<String> };
    LoadUiColors => "Load UI Colors", Loom, "Colors panel > Load a .clr file; without `path` the Open dialog shows." { path: Option<String> };
    SetQuickAccess => "Set Quick Access", Loom, "The Quick Access toolbar's buttons in order (action names, \"-\" for a separator): Customize User Interface > Toolbars > Quick Access, Add Separator." { items: Vec<String> };
    ShowQuickAccessItem => "Show Quick Access Item", Loom, "Customize Quick Access Toolbar drop-down / Remove from Quick Access Toolbar: show or hide one of its buttons." { action: String, on: bool };
    SetQuickAccessBelowRibbon => "Set Quick Access Below Ribbon", Loom, "Customize Quick Access Toolbar > Show Below / Above the Ribbon." { on: bool };
    ShowMenuBarToggle => "Show Menu Bar Toggle", Loom, "Customize Quick Access Toolbar > Hide / Show Menu Bar.";
    SetRolloutOrder => "Set Rollout Order", Loom, "The command panel's rollout order for `panel` (as rollout titles; dragging a rollout title sets it); empty restores the program's order." { panel: String, order: Vec<String> };
    ShowCommandPanelToggle => "Show Command Panel Toggle", MainUI, "Customize > Show UI > Show Command Panel: show or hide the command panel.";
    SelectAndManipulate => "Select and Manipulate", MainUI, "Toggle manipulators: drag the radius / height handles of primitives in viewports.";
    Manipulate => "Manipulate", Loom, "Add `delta` to a float parameter of a node (what a manipulator drag does)." { id: u64, name: String, delta: f64 };

    // --- Editable Poly: Selection rollout (chart "Editable Poly" table) ---
    VertexLevel => "Vertex Level", EditablePoly, "Vertex sub-object level; again returns to the top level (1).";
    EdgeLevel => "Edge Level", EditablePoly, "Edge sub-object level (2).";
    BorderLevel => "Border Level", EditablePoly, "Border sub-object level (3).";
    FaceLevel => "Face Level", EditablePoly, "Polygon sub-object level (4).";
    ElementLevel => "Element Level", EditablePoly, "Element sub-object level (5).";
    ObjectLevel => "Object Level", EditablePoly, "Top (object) level (6).";
    GrowSelection => "Grow Selection", EditablePoly, "Grow the sub-object selection by adjacency (Ctrl+PageUp).";
    ShrinkSelection => "Shrink Selection", EditablePoly, "Shrink the sub-object selection by one ring (Ctrl+PageDown).";
    SelectEdgeRing => "Select Edge Ring", EditablePoly, "Select the ring of the selected edges.";
    SelectEdgeLoop => "Select Edge Loop", EditablePoly, "Select the loop of the selected edges.";
    SelectEdgeRingUp => "Select Edge Ring Up", EditablePoly, "Shift the ring selection one step along its loop.";
    SelectEdgeRingDown => "Select Edge Ring Down", EditablePoly, "Shift the ring selection one step back along its loop.";
    SelectEdgeRingUpAdd => "Select Edge Ring Up Add", EditablePoly, "Ring Up, keeping the current selection.";
    SelectEdgeRingDownAdd => "Select Edge Ring Down Add", EditablePoly, "Ring Down, keeping the current selection.";
    SelectEdgeRingUpSubtract => "Select Edge Ring Up Subtract", EditablePoly, "Ring Up, removing the stepped edges from the selection.";
    SelectEdgeRingDownSubtract => "Select Edge Ring Down Subtract", EditablePoly, "Ring Down, removing the stepped edges from the selection.";
    SelectEdgeLoopUp => "Select Edge Loop Up", EditablePoly, "Shift the loop selection to the neighbouring loop.";
    SelectEdgeLoopDown => "Select Edge Loop Down", EditablePoly, "Shift the loop selection to the neighbouring loop on the other side.";
    SelectEdgeLoopUpAdd => "Select Edge Loop Up Add", EditablePoly, "Loop Up, keeping the current selection.";
    SelectEdgeLoopDownAdd => "Select Edge Loop Down Add", EditablePoly, "Loop Down, keeping the current selection.";
    SelectEdgeLoopUpSubtract => "Select Edge Loop Up SubTract", EditablePoly, "Loop Up, removing the stepped edges from the selection.";
    SelectEdgeLoopDownSubtract => "Select Edge Loop Down Subtract", EditablePoly, "Loop Down, removing the stepped edges from the selection.";
    SelectByVertex => "Select By Vertex", EditablePoly, "Toggle By Vertex: clicking a vertex selects the sub-objects using it.";
    IgnoreBackfacingInSelections => "Ignore Backfacing in Selections", EditablePoly, "Toggle Ignore Backfacing.";
    PreviewSelectMode => "Preview Select Mode", EditablePoly, "Cycle Preview Selection: Off, SubObj, Multi.";
    Hide => "Hide", EditablePoly, "Hide the selected vertices or polygons (Alt+H).";
    Connect => "Connect", EditablePoly, "Vertex level: connect the selected vertex pairs across their polygons. Edge / Border level: Connect Edges with the current settings (Shift+Ctrl+E).";
    Remove => "Remove", EditablePoly, "Vertex level: remove the selected vertices and merge their polygons (Backspace). Edge level: remove the edges (Backspace).";
    Break => "Break", EditablePoly, "Break the selected vertices so every polygon gets its own corner.";
    SplitEdges => "Split Edges", EditablePoly, "Split the mesh along the selected edges (open them into borders).";
    TargetWeldMode => "Target Weld Mode", EditablePoly, "Toggle Target Weld: pick a vertex, then the vertex to weld it onto (Shift+Ctrl+W). Picks arrive as Pick Sub.";
    WeldSettings => "Weld Settings", EditablePoly, "Open the Weld settings window (threshold with live preview).";
    ChamferMode => "Chamfer Mode", EditablePoly, "Toggle Chamfer drag mode: drag a selected vertex or edge to chamfer it (Shift+Ctrl+C).";
    ChamferSettings => "Chamfer Settings", EditablePoly, "Open the Chamfer settings window.";
    ConnectEdgeSettings => "Connect Edge Settings", EditablePoly, "Open the Connect Edges settings window.";
    RemoveIsolatedVertices => "Remove Isolated Vertices", EditablePoly, "Delete vertices that belong to no polygon.";
    RemoveUnusedMapVertices => "Remove Unused Map Vertices", EditablePoly, "Delete map vertices no map face uses (maps arrive in phase 5; until then nothing to remove).";
    InsertVertexMode => "Insert Vertex Mode", EditablePoly, "Toggle Insert Vertex: click an edge or polygon to add a vertex there.";
    Cap => "Cap", EditablePoly, "Cap the selected borders with one polygon each.";
    BridgeSettings => "Bridge Settings", EditablePoly, "Open the Bridge settings window.";
    ExtrudeMode => "Extrude Mode", EditablePoly, "Toggle Extrude drag mode: drag the selection to set the extrusion height (Shift+E).";
    ExtrudeSettings => "Extrude Settings", EditablePoly, "Open the Extrude settings window.";
    ShiftExtrudeEdges => "Shift Extrude Edges", EditablePoly, "Extrude the selected edges or borders into new polygons and select the newly created outer edges for a Shift+Move drag.";
    Turn => "Turn", EditablePoly, "Turn the selected edges between triangles (flip the diagonal).";
    EditTriangulationMode => "Edit Triangulation Mode", EditablePoly, "Toggle Edit Triangulation: pick two vertices of a polygon to add the diagonal.";
    Retriangulate => "Retriangulate", EditablePoly, "Recompute the triangulation of the selected polygons (Loom triangulates on display; no stored diagonals to reset).";
    Create => "Create", EditablePoly, "Vertex level: Create Vertex at clicked points. Polygon level: pick vertices in order (Pick Sub), finish on the first vertex or with Exit Pick Mode.";
    InsetMode => "Inset Mode", EditablePoly, "Toggle Inset drag mode: drag the selected polygons to inset them.";
    InsetSettings => "Inset Settings", EditablePoly, "Open the Inset settings window.";
    BevelMode => "Bevel Mode", EditablePoly, "Toggle Bevel drag mode: drag up/down for height, sideways for outline (Shift+Ctrl+B).";
    BevelSettings => "Bevel Settings", EditablePoly, "Open the Bevel settings window.";
    OutlineMode => "Outline Mode", EditablePoly, "Toggle Outline drag mode: drag the selected polygons to grow or shrink their outline.";
    OutlineSettings => "Outline Settings", EditablePoly, "Open the Outline settings window.";
    HingeFromEdgeMode => "Hinge from Edge Mode", EditablePoly, "Toggle Hinge From Edge: click the hinge edge, then drag to swing the selected polygons.";
    HingeFromEdgeSettings => "Hinge from Edge Settings", EditablePoly, "Open the Hinge From Edge settings window (Pick Hinge, angle, segments).";
    ExtrudeAlongSplineMode => "Extrude along Spline Mode", EditablePoly, "Extrude Along Spline: click a shape to sweep the selected polygons along it.";
    ExtrudeAlongSplineSettings => "Extrude along Spline Settings", EditablePoly, "Extrude Along Spline settings dialog (segments, taper, twist, align).";
    FlipNormals => "Flip Normals", EditablePoly, "Flip the selected polygons' normals (whole elements).";
    MakePlanar => "Make Planar", EditablePoly, "Move the selected sub-objects onto their average plane.";
    ViewAlign => "Align To View", EditablePoly, "View Align: flatten the selection onto the active view's plane.";
    AlignToGrid => "Align To Grid", EditablePoly, "Grid Align: flatten the selection onto the home grid plane.";
    Attach => "Attach", EditablePoly, "Toggle Attach: click another object to attach it to the selected Editable Poly.";
    AttachList => "Attach List", EditablePoly, "Open the Attach List window (pick objects by name).";
    Detach => "Detach", EditablePoly, "Open the Detach window for the selected sub-objects.";
    SlicePlaneMode => "Slice Plane Mode", EditablePoly, "Toggle the Slice Plane gizmo; move / rotate it with the transform tools, then Slice.";
    Slice => "Slice", EditablePoly, "Slice the mesh (or the selected polygons) with the Slice Plane.";
    ResetSlicePlane => "Reset Slice Plane", EditablePoly, "Put the Slice Plane back at the selection's centre, level.";
    QuickSliceMode => "Quickslice Mode", EditablePoly, "Toggle QuickSlice: click two points; the plane through them and the view direction slices the mesh (Shift+Ctrl+Q).";
    Cut => "Cut", EditablePoly, "Toggle Cut: click a start point, then each click cuts on from the last point; right-click ends the cut, a second right-click leaves Cut (Alt+C).";
    MeshSmooth => "MeshSmooth", EditablePoly, "MSmooth the selection with the current settings.";
    MeshSmoothSettings => "MeshSmooth Settings", EditablePoly, "Open the MeshSmooth settings window.";
    Tessellate => "Tessellate", EditablePoly, "Tessellate the selected polygons with the current settings.";
    TessellateSettings => "Tessellate Settings", EditablePoly, "Open the Tessellate settings window.";
    ConstrainToNone => "Constrain to None", EditablePoly, "Transform constraint off.";
    ConstrainToEdges => "Constrain to Edges", EditablePoly, "Constrain sub-object transforms to the adjacent edges (Shift+X toggles).";
    ConstrainToFaces => "Constrain to Faces", EditablePoly, "Constrain sub-object transforms to the surface.";
    ConstrainToNormals => "Constrain to Normals", EditablePoly, "Constrain sub-object transforms to the vertex normals.";
    AutoSmooth => "Auto Smooth", EditablePoly, "Auto Smooth the selected polygons (all when none) with the rollout threshold.";
    PaintDeformPushPull => "Paint Deform Push/Pull", EditablePoly, "Toggle the Push/Pull paint brush (Ctrl inverts, Shift relaxes).";
    PaintDeformRelax => "Paint Deform Relax", EditablePoly, "Toggle the Relax paint brush.";
    RepeatLastOperation => "Repeat Last Operation", EditablePoly, "Repeat the last Editable Poly geometry operation with its settings (;).";
    AffectBackfacing => "Affect Backfacing", EditablePoly, "Toggle Soft Selection > Affect Backfacing.";
    ConvertSelection => "Convert Selection", Loom, "Change the sub-object level converting the selection as a Ctrl-click (touching) or Shift-click (contained) on a level button does." { to: crate::state::SelectionMode, contained: bool };
    NamedSubSelectionCopy => "Named Sub Selection Copy", Loom, "Edit Geometry > Named Selections > Copy: remember the sub-object selection under a name." { name: String };
    NamedSubSelectionPaste => "Named Sub Selection Paste", Loom, "Edit Geometry > Named Selections > Paste: restore a remembered sub-object selection." { name: String };
    NamedSubSelectionBufferCopy => "Copy Named Selection", Loom, "Named Selections > Copy: the selected object's named sub-object set `name` at the current level goes into the copy buffer." { name: String };
    NamedSubSelectionBufferPaste => "Paste Named Selection", Loom, "Named Selections > Paste: each selected object gets the buffered named sub-object set (at the level it was copied at; ids the object does not have are dropped), which is then selected.";

    // --- Editable Poly: Soft Selection rollout ---
    UseSoftSelection => "Use Soft Selection", EditablePoly, "Toggle Soft Selection for the selected Editable Poly.";
    LockSoftSelection => "Lock Soft Selection", EditablePoly, "Lock the current soft selection weights so reselecting does not change them.";
    EditSoftSelectionMode => "Edit Soft Selection Mode", EditablePoly, "Toggle the soft selection paint mode (Paint Soft Selection).";
    PaintSoftSelection => "Paint Soft Selection", EditablePoly, "Paint soft selection weights with a brush (Paint; Blur and Revert are the Loom variants).";
    ShadedFaceToggle => "Shaded Face Toggle", EditablePoly, "Shade faces by soft selection weight instead of only vertices.";
    SoftSelectionSettings => "Soft Selection Settings", Loom, "Soft Selection rollout values for the selected polys; omitted fields keep their value. edge_distance 0 turns Edge Distance off." { falloff: Option<f32>, pinch: Option<f32>, bubble: Option<f32>, edge_distance: Option<u32>, affect_backfacing: Option<bool> };
    PaintSoftSelectionBlur => "Paint Soft Selection Blur", Loom, "Blur brush for the painted soft selection.";
    SoftSelectionRevert => "Soft Selection Revert", Loom, "Revert painted soft selection weights (Paint Soft Selection > Revert).";
    Weld => "Weld", Loom, "Weld selected vertices closer than `threshold` (the Weld button); also sets the Weld threshold." { threshold: f32 };
    Chamfer => "Chamfer", Loom, "Chamfer the selected vertices (amount, open) or edges (amount, segments, open); sets the Chamfer settings." { amount: f32, segments: u32, open: bool };
    ConnectEdges => "Connect Edges", Loom, "Connect the selected edges with `segments` new edges; pinch and slide; sets the Connect settings." { segments: u32, pinch: f32, slide: f32 };
    ConnectVertices => "Connect Vertices", Loom, "Connect the selected vertex pairs that share a polygon.";
    Bridge => "Bridge", Loom, "Bridge two selected borders or two selected polygons; at Edge level the selected border edges pair up in increasing order of id (or the two picked edges with Bridge Specific Edges); sets the Bridge settings; Taper / Bias shape border and polygon bridges." { segments: u32, smooth: f32, bridge_adjacent: f32, twist1: i32, twist2: i32, taper: f32, bias: f32 };
    Extrude => "Extrude", Loom, "Extrude the selection: vertices / edges by height and base width, polygons by height with `kind`; sets the Extrude settings." { height: f32, width: f32, kind: crate::state::ExtrudeKind };
    Inset => "Inset", Loom, "Inset the selected polygons by `amount`, as a group or by polygon; sets the Inset settings." { amount: f32, by_polygon: bool };
    Bevel => "Bevel", Loom, "Bevel the selected polygons: extrude by `height`, then outline by `outline`; sets the Bevel settings." { height: f32, outline: f32, kind: crate::state::ExtrudeKind };
    Outline => "Outline", Loom, "Outline the selected polygons by `amount` (negative shrinks); sets the Outline settings." { amount: f32 };
    HingeFromEdge => "Hinge From Edge", Loom, "Swing the selected polygons `angle` degrees about the hinge edge (raw edge id; omitted = the picked hinge) in `segments` steps." { angle: f32, segments: u32, edge: Option<u32> };
    PickHinge => "Pick Hinge", Loom, "Hinge From Edge > Pick Hinge: the next edge pick (Pick Sub with an edge id) becomes the hinge.";
    MakePlanarAxis => "Make Planar Axis", Loom, "Make Planar X / Y / Z: flatten the selection along one object axis." { axis: Axis };
    AttachNode => "Attach Node", Loom, "Attach a node to the selected Editable Poly (what the Attach click does)." { id: u64 };
    DetachSelection => "Detach Selection", Loom, "Detach the selected polygons (or the polygons of the selected sub-objects) as a new object `name`; `to_element` keeps them in the mesh as an element; `as_clone` leaves the source untouched." { name: Option<String>, to_element: bool, as_clone: bool };
    SetSlicePlane => "Set Slice Plane", Loom, "Place the Slice Plane: world position, Euler rotation in degrees and half-size." { position: Option<[f32; 3]>, rotation_deg: Option<[f32; 3]>, size: Option<f32> };
    SliceSplit => "Slice Split", Loom, "Slice Plane > Split: slicing also tears the mesh." { on: bool };
    QuickSlice => "Quick Slice", Loom, "Slice with the plane through two world points and the active view direction." { a: [f32; 3], b: [f32; 3] };
    PickFacePoint => "Pick Face Point", Loom, "A click on a polygon for Cut / QuickSlice: node, raw face id and world point." { node: u64, face: u32, point: [f32; 3] };
    MSmooth => "MSmooth", Loom, "MeshSmooth: one Catmull-Clark pass over the selected polygons' object; sets the MeshSmooth settings." { smoothness: f32, separate_by_smoothing: bool, separate_by_materials: bool };
    TessellateFaces => "Tessellate Faces", Loom, "Tessellate the selected polygons by `kind` (Edge or Face) with `tension` percent; sets the Tessellate settings." { kind: crate::state::TessKind, tension: f32 };
    Relax => "Relax", Loom, "Relax the selected vertices (or those of the selected sub-objects); sets the Relax settings." { amount: f32, iterations: u32, hold_boundary: bool, hold_outer: bool };
    RelaxSettings => "Relax Settings", Loom, "Open the Relax settings window.";
    FullInteractivity => "Full Interactivity", Loom, "Edit Geometry > Full Interactivity: settings windows preview on every spinner change." { on: bool };
    PreserveUVs => "Preserve UVs", Loom, "Edit Geometry > Preserve UVs toggle (map channels arrive in phase 5; the flag is kept)." { on: bool };
    DeleteIsolatedVertices => "Delete Isolated Vertices", Loom, "Delete vertices no polygon uses (Edit Geometry button).";
    SetMaterialId => "Set Material ID", Loom, "Polygon Properties > Set ID for the selected polygons (1-based)." { id: u16 };
    SelectByMaterialId => "Select By Material ID", Loom, "Select the polygons with material id `id`; `clear` replaces the selection." { id: u16, clear: bool };
    SetSmoothingGroups => "Set Smoothing Groups", Loom, "Set the smoothing groups of the selected polygons to `bits` (bit n = group n+1); `add` keeps the existing bits." { bits: u32, add: bool };
    ClearSmoothingGroups => "Clear Smoothing Groups", Loom, "Clear All: no smoothing groups on the selected polygons.";
    SelectBySmoothingGroup => "Select By Smoothing Group", Loom, "Select the polygons that use any of the groups in `bits`; `clear` replaces the selection." { bits: u32, clear: bool };
    AutoSmoothThreshold => "Auto Smooth Threshold", Loom, "Polygon Properties > Auto Smooth threshold in degrees." { degrees: f32 };
    SetVertexColor => "Set Vertex Color", Loom, "Set the vertex colour (0-255) of the selected vertices, or of the selected polygons' vertices." { rgb: [u8; 3] };
    SetVertexIllumination => "Set Vertex Illumination", Loom, "Set the vertex illumination colour (0-255) of the selection." { rgb: [u8; 3] };
    SetVertexAlpha => "Set Vertex Alpha", Loom, "Set the vertex alpha (0-100 %) of the selection." { alpha: f32 };
    SelectByVertexColor => "Select by Vertex Color", Loom, "Vertex Properties > Select Vertices By colour (or illumination) within an RGB range (0-255 per channel)." { rgb: [u8; 3], range: [u8; 3], illumination: bool };
    SubdivisionSurface => "Subdivision Surface", Loom, "Subdivision Surface rollout values for the selected polys; omitted fields keep their value." { use_nurms: Option<bool>, smooth_result: Option<bool>, isoline_display: Option<bool>, show_cage: Option<bool>, iterations: Option<u32>, smoothness: Option<f32>, separate_by_smoothing: Option<bool>, separate_by_materials: Option<bool> };
    PaintDeformRevert => "Paint Deform Revert", Loom, "Toggle the Revert paint brush (paints back toward the positions before painting).";
    PaintDeformCommit => "Paint Deform Commit", Loom, "Commit the painted deformation (forget the original positions).";
    PaintDeformCancel => "Paint Deform Cancel", Loom, "Cancel the painted deformation: restore the original positions.";
    PaintDeformSettings => "Paint Deform Settings", Loom, "Push/Pull Value, Brush Size, Brush Strength and Push/Pull Direction (OriginalNormals, DeformedNormals, X, Y, Z); omitted fields keep their value." { value: Option<f32>, size: Option<f32>, strength: Option<f32>, direction: Option<String> };
    PaintDeformStroke => "Paint Deform Stroke", Loom, "One brush stroke on a poly: world `points` along the stroke; `mode` PushPull, Relax or Revert; `invert` pushes instead of pulls." { node: u64, points: Vec<[f32; 3]>, mode: crate::state::PaintMode, invert: bool };
    PickSub => "Pick Sub", Loom, "A sub-object pick for the active pick mode (Target Weld, Edit Triangulation, Create: a vertex id; Hinge: an edge id)." { node: u64, id: u32 };
    InsertVertexOnEdge => "Insert Vertex On Edge", Loom, "Insert Vertex: add a vertex on an edge at parameter `t` (0..1 along the half-edge)." { node: u64, edge: u32, t: f32 };
    InsertVertexInFace => "Insert Vertex In Face", Loom, "Insert Vertex: add a vertex inside a polygon at a world point and fan the polygon around it." { node: u64, face: u32, point: [f32; 3] };
    CreateVertex => "Create Vertex", Loom, "Create (vertex level): add an isolated vertex at a world point." { node: u64, point: [f32; 3] };
    PaintSoftSelectionStroke => "Paint Soft Selection Stroke", Loom, "One brush stroke on a poly: `points` are world positions along the stroke, `size` the brush radius (world units), `value` the painted weight, `strength` 0..1." { node: u64, points: Vec<[f32; 3]>, value: f32, size: f32, strength: f32 };

    // --- Snaps / animation ---
    SnapsToggle => "Snaps Toggle", MainUI, "Toggle snaps (S).";
    AngleSnapToggle => "Angle Snap Toggle", MainUI, "Toggle angle snap (A).";
    PercentSnapToggle => "Percent Snap Toggle", MainUI, "Toggle percent snap (Shift+Ctrl+P).";
    CycleActiveSnapType => "Cycle Active Snap Type", MainUI, "Cycle the Snaps Toggle flyout 2D, 2.5D, 3D (Alt+S).";
    CycleSnapHit => "Cycle Snap Hit", MainUI, "Cycle between snap candidates inside the snap radius (Alt+Shift+S).";
    EnableAxisConstraintsInSnapsToggle => "Enable Axis Constraints in Snaps Toggle", MainUI, "Snaps respect the current axis constraints (Alt+D / Alt+F3).";
    SnapToFrozenObjectsToggle => "Snap To Frozen Objects Toggle", MainUI, "Snap to frozen objects (Alt+F2).";
    GridAndSnapSettings => "Grid and Snap Settings", Loom, "Open the Grid and Snap Settings dialog (Tools > Grids and Snaps; right-click a snap toggle).";
    SnapTarget => "Snap Target", Loom, "Turn one Snaps tab target on or off: Grid Points, Pivot, Perpendicular, Vertex, Edge/Segment, Face, Grid Lines, Bounding Box, Tangent, Endpoint, Midpoint, Center Face." { name: String, on: bool };
    SnapMarkerColor => "Snap Marker Color", Loom, "Grid and Snap Settings > Options > Marker > Color: the snap marker's colour (sRGB)." { rgb: [u8; 3] };
    UserGridSettings => "User Grid Settings", Loom, "Grid and Snap Settings > User Grids: Activate grids when creating; AutoGrid in Object space (else World space). Omitted fields keep their value." { activate_when_created: Option<bool>, autogrid_object_space: Option<bool> };
    SnapOverride => "Snap Override", Loom, "Use one snap target for the next snap only (Snaps shortcut menu); \"None\" disables snapping for the next click; omit to clear." { name: Option<String> };
    SnapSettings => "Snap Settings", Loom, "Set Options tab values; omitted fields keep their value." { mode: Option<crate::snap::SnapMode>, marker_display: Option<bool>, marker_size: Option<f32>, preview_radius_px: Option<f32>, radius_px: Option<f32>, angle_deg: Option<f32>, percent: Option<f32>, use_axis_constraints: Option<bool>, show_rubber_band: Option<bool> };
    HomeGrid => "Home Grid", Loom, "Set Home Grid tab values; omitted fields keep their value." { spacing: Option<f32>, major_every: Option<u32>, perspective_extent: Option<u32>, inhibit_subdivision: Option<bool>, inhibit_resize: Option<bool>, dynamic_update_all: Option<bool> };
    AutoKeyModeToggle => "Auto Key Mode Toggle", MainUI, "Toggle Auto Key (N).";
    GoToStartFrame => "Go to Start Frame", MainUI, "Jump to the first frame (Home).";
    GoToEndFrame => "Go to End Frame", MainUI, "Jump to the last frame (End).";
    ForwardTimeOneUnit => "Forward Time One Unit", MainUI, "Step one frame forward (.).";
    BackupTimeOneUnit => "Backup Time One Unit", MainUI, "Step one frame back (,).";
    SetKeyMode => "Set Key Mode", MainUI, "Toggle Set Key mode ('): pose freely, then Set Keys commits the pose as keys; changing frame discards it.";
    KeyMaterialParameter => "Key Material Parameter", Loom, "Shift+right-click a Material Editor spinner: a key at the current frame for the parameter `name` (its label) of the material at the editor's current level (slot omitted = active), its value as it is." { slot: Option<u32>, name: String };
    KeyParameter => "Key Parameter", Loom, "Shift+right-click a spinner: a key for the parameter `name` (its rollout label) of node `id` at the current frame, its value as it is: the object's, or with `modifier` that stack entry's." { id: u64, name: String, modifier: Option<u32> };
    SetKeys => "Set Keys", MainUI, "Key the filtered tracks of the selection at the current frame (K); in Set Key mode, commit the pose.";
    MaterialEditorToggle => "Material Editor Toggle", MainUI, "Open or close the Material Editor (M).";
    Render => "Render", MainUI, "Render Production (Shift+Q): render the Rendered Frame Window's viewport (the active one unless Lock to Viewport) with the Render Setup settings into the Rendered Frame Window, without blocking; `path` also saves the image there (png, jpg, bmp, tga, exr), as Save File does with the Render Output file; `width` x `height` override the output size for this render." { path: Option<String>, width: Option<u32>, height: Option<u32> };
    RenderIterative => "Render Iterative", MainUI, "Render Iterative: render into the Rendered Frame Window without saving a file; Region and Selected keep the rest of the window's image.";
    RenderLast => "Render Last", MainUI, "Render Last (F9): repeat the last render (same viewport and area), without saving a file.";
    RenderSetup => "Render SetUp...", MainUI, "Render Setup > Common: output size (`width`, `height`, 1-8192; with Image Aspect locked one changes the other), `image_aspect` (sets Height), `pixel_aspect`, the two aspect locks, Options `render_hidden` / `force_two_sided` / `atmospherics` / `effects`, Render Output `output` file (empty clears) and `save_file`; with no argument the dialog shows (F10)." { width: Option<u32>, height: Option<u32>, image_aspect: Option<f32>, pixel_aspect: Option<f32>, lock_image_aspect: Option<bool>, lock_pixel_aspect: Option<bool>, render_hidden: Option<bool>, force_two_sided: Option<bool>, atmospherics: Option<bool>, effects: Option<bool>, save_file: Option<bool>, output: Option<String> };
    RenderTimeOutput => "Render Time Output", Loom, "Render Setup > Common > Time Output and Render Output: `time_output` (Single, ActiveSegment, Range, Frames), `range` [from, to], `frames` (\"1,3,5-12\"), `every_nth` (Active Time Segment and Range), `file_number_base` (-99999 to 99999; 0 numbers each file by its frame), `skip_existing` (Skip Existing Images), `rendered_frame_window` (Rendered Frame Window: off renders without showing it), `image_file_list` (Put Image File List in Output Path: a .ifl listing a sequence's files). A Production render of more than one frame renders them in turn, each to the output file numbered (out0012.png). Omitted fields keep their value." { time_output: Option<loom_scene::render::TimeOutput>, range: Option<[i32; 2]>, frames: Option<String>, every_nth: Option<u32>, file_number_base: Option<i32>, skip_existing: Option<bool>, image_file_list: Option<bool>, rendered_frame_window: Option<bool> };
    CreateImageFileList => "Create Image File List", Loom, "Render Setup > Common > Render Output > Put Image File List in Output Path > Create Now: write the .ifl of the Time Output frames beside the output file now (the render writes it too).";
    RenderOptions => "Render Options", Loom, "Render Setup options: `video_color_check` (pixels past the NTSC limit render black), `super_black` (rendered geometry no darker than `super_black_threshold` 0-255, default 15; the background stays black), `force_wireframe` (every surface renders as its polygon edges, in its material's diffuse colour, over the background) and `wire_thickness` (0.1-100 pixels). Omitted fields keep their value." { video_color_check: Option<bool>, super_black: Option<bool>, super_black_threshold: Option<u32>, force_wireframe: Option<bool>, wire_thickness: Option<f32> };
    AddRenderElement => "Add Render Element", Loom, "Render Elements > Add: append a `kind` (Alpha, Background, Diffuse, Lighting, SelfIllumination, Shadow, Specular, ZDepth) named `name` or after its kind; a Production render then also writes it to its own file." { kind: loom_scene::render::ElementKind, name: Option<String> };
    MergeRenderElements => "Merge Render Elements", Loom, "Render Elements > Merge: append every render element of the scene file `path` (.loom or .max) to the list, as one undo step; Matte include / exclude lists are left empty (their objects belong to the other scene)." { path: String };
    DeleteRenderElement => "Delete Render Element", Loom, "Render Elements > Delete: remove list entry `index`." { index: u32 };
    RenderElementParameters => "Render Element Parameters", Loom, "Render Elements list entry `index`: Name, Enable, Enable Filtering (`filtering`: the antialiasing filter applies to the element; off renders it without), its output file `path` (empty: the Render Output file named with _<name>), Z Depth `z_min` (white) and `z_max` (black) in scene units." { index: u32, name: Option<String>, enabled: Option<bool>, filtering: Option<bool>, path: Option<String>, z_min: Option<f32>, z_max: Option<f32> };
    RenderElementOptions => "Render Element Options", Loom, "The element-specific rollout of Render Elements list entry `index`: Diffuse `lighting` (off: the diffuse colour and maps before lighting, the Diffuse Texture look); Lighting `direct`, `indirect` (the ambient and bounced light) and `shadows`; Illuminance / Luminance HDR Data `scale` (Scale Factor, 0.0001-1000); Matte `matte_gbuffer` (G-Buffer ID, negative: off), `matte_objects` (Include list node ids) and `matte_exclude` (the list excludes instead); Blend `blend_parts` (the parts it adds: Diffuse, Specular, Self-Illumination, Reflection, Refraction, Atmosphere, Shadows). One undo step." { index: u32, lighting: Option<bool>, direct: Option<bool>, indirect: Option<bool>, shadows: Option<bool>, scale: Option<f32>, matte_gbuffer: Option<i32>, matte_objects: Option<Vec<u64>>, matte_exclude: Option<bool>, blend_parts: Option<Vec<String>> };
    RenderElements => "Render Elements", Loom, "Render Elements panel: Elements Active (`active`: the elements render) and Display Elements (`display`: each shows in its own window)." { active: Option<bool>, display: Option<bool> };
    SaveRenderPreset => "Save Render Preset", Loom, "Render Setup > Preset > Save Preset: write the Render Setup settings to `path` (a .rps render preset file)." { path: String };
    LoadRenderPreset => "Load Render Preset", Loom, "Render Setup > Preset > Load Preset: take the categories `common`, `renderer`, `elements` (each default on) from the render preset file `path`; one undo step." { path: String, common: Option<bool>, renderer: Option<bool>, elements: Option<bool> };
    SelectPresetCategories => "Select Preset Categories", Loom, "Render Setup > Preset > Load Preset: after the file `path` is chosen, open Select Preset Categories (Common, the renderer, Render Elements) to load from it." { path: String };
    RenderShortcut => "Render Shortcut", Loom, "Render Shortcuts toolbar preset `slot` (0-2: A, B, C): `store` true keeps the current Render Setup settings in it, else they become the slot's (one undo step)." { slot: u32, store: Option<bool> };
    RamPlayer => "RAM Player", Loom, "Rendering > RAM Player: open or close the window that compares two images, channel A and channel B.";
    RamPlayerOpen => "RAM Player Open", Loom, "RAM Player > Open Channel A / B (`channel` 0 or 1): load the image file `path`, or without one the Rendered Frame Window's image (Open Last Rendered Image)." { channel: u32, path: Option<String> };
    RamPlayerConfiguration => "RAM Player Configuration", Loom, "RAM Player Configuration: files load at `width` x `height` (`original` true: their own size), Lock Aspect Ratio (`lock_aspect`: the width sets the size, the file's aspect kept), Filter Input (`filter`: smooth resampling; off: nearest pixel), Alpha > Load Into Other Channels (`alpha_to_other`: the alpha also loads, as grey, into the other channel)." { width: Option<u32>, height: Option<u32>, lock_aspect: Option<bool>, filter: Option<bool>, alpha_to_other: Option<bool>, original: Option<bool> };
    ConfigurePreset => "Configure Preset", Loom, "Render Setup > Output Size preset `button` (0-3; right-click): its `width`, `height` and `pixel_aspect`, or `get_current` (Get Current Settings: Render Setup's)." { button: u32, width: Option<u32>, height: Option<u32>, pixel_aspect: Option<f32>, get_current: Option<bool> };
    RamPlayerSave => "RAM Player Save", Loom, "RAM Player > Save Channel A / B (`channel` 0 or 1) to the image file `path`." { channel: u32, path: String };
    RamPlayerView => "RAM Player View", Loom, "RAM Player display: `split` (0-1, the split line across the width: A left, B right), `compare` (both channels; off: A only), `alpha` (Display Alpha Channel), `clear` a `channel` (0 or 1)." { split: Option<f32>, compare: Option<bool>, alpha: Option<bool>, clear: Option<u32> };
    RenderOutputSetup => "Render Output Setup", Loom, "Render Output File > Setup: the file formats' options, used by renders saving their output and elements. JPEG `jpeg_quality` 1-100; PNG `png_type` (Rgb24, Rgb48, Gray8, Gray16) and `png_alpha` (Alpha Channel); Targa `tga_bits` 24 or 32, `tga_compress` (run-length), `tga_alpha_split` (also a_<name>.tga holding the alpha), `tga_premultiplied`; OpenEXR `exr_full_float` (32-bit floats; off: 16-bit half, the default) and `exr_alpha` (RGBA; off: RGB). One undo step; omitted fields keep their value." { jpeg_quality: Option<u32>, png_type: Option<loom_scene::render::PngType>, png_alpha: Option<bool>, tga_bits: Option<u32>, tga_compress: Option<bool>, tga_alpha_split: Option<bool>, tga_premultiplied: Option<bool>, exr_full_float: Option<bool>, exr_alpha: Option<bool> };
    GammaSettings => "Gamma and LUT Settings", Loom, "Preferences > Gamma and LUT (saved with the scene) and the Render Output File Gamma group: `enabled` (Enable Gamma/LUT Correction), `output_gamma` 0.01-5 (Bitmap Files > Output Gamma, the system default), `override_gamma` 0.01-5 (Override: this output's own gamma) or `use_system` true (Use System Default Gamma). With correction on, saved renders are written for the output gamma (output = intensity ^ (1/gamma); 2.2 writes them as rendered); `display_gamma` 0.1-5 (Display > Gamma) shows the viewports and the Rendered Frame Window for that gamma (2.2: as drawn); `affect_color_selectors` / `affect_material_editor` also show the Color Selector and colour swatches / the Material Editor's sample slots for it; `input_gamma` 0.1-5 (Bitmap Files > Input Gamma) is the gamma loaded bitmaps are read with when their Gamma is the system default (2.2: as stored). One undo step." { enabled: Option<bool>, output_gamma: Option<f32>, override_gamma: Option<f32>, use_system: Option<bool>, display_gamma: Option<f32>, affect_color_selectors: Option<bool>, affect_material_editor: Option<bool>, input_gamma: Option<f32> };
    OutputSizeFormat => "Output Size Format", Loom, "Render Setup > Common > Output Size: the format list (`format`: Custom or a film / video format such as \"HDTV (video)\", \"PAL (video)\", \"NTSC D-1 (video)\", \"35mm 1.85:1 (cine)\", \"70mm Panavision (cine)\") sets the image and pixel aspect, the aperture and (video) the frame size; `aperture_width` (mm, Custom only) changes the cameras' Lens readings, not their views. One undo step." { format: Option<String>, aperture_width: Option<f32> };
    RenderMessageOptions => "Render Message Options", Loom, "Render Message Window right-click / Preferences > Rendering: Show Information Messages (`show_info`; off, the window lists only warnings and errors) and Open Message Window on Error (`open_on_error`; a warning or error opens the window)." { show_info: Option<bool>, open_on_error: Option<bool> };
    RenderMessageLog => "Render Message Log", Loom, "Render Message Window / Preferences > Rendering: Write Messages to File (`write`), the .log file (`path`) and Append to File (`append`; off: the session's first message starts the file anew). Every message written to the window also goes to the file." { write: Option<bool>, path: Option<String>, append: Option<bool> };
    ViewImageFile => "View Image File", MainUI, "Rendering > View Image File: show the image file `path` in the Rendered Frame Window; `sequence` (or a .ifl image file list) also takes the numbered files beside it, stepped through with the frame arrows. Without a path the file dialog shows." { path: Option<String>, sequence: Option<bool> };
    ViewImageFileStep => "View Image File Step", Loom, "Rendered Frame Window frame arrows while viewing a sequence: step `step` files (negative: back), or go to file `index`." { step: Option<i32>, index: Option<u32> };
    RenderedFrameWindowToggleUi => "Rendered Frame Window Toggle UI", MainUI, "Rendered Frame Window > Toggle UI: hide or show the window's toolbars (the image only).";
    RenderedFrameWindowToggleUiOverlays => "Rendered Frame Window Toggle UI Overlays", MainUI, "Rendered Frame Window > Toggle UI Overlays: show or hide the frame of the Region, Crop or Blowup area in the render viewport.";
    RenderedFrameWindowGBuffer => "Rendered Frame Window G-Buffer Channel", Loom, "Rendered Frame Window channel list: show a G-buffer channel of the last Production render (`channel`: ZDepth, ObjectId, NodeRenderId, Normal, Coverage), or omit it for the colour image." { channel: Option<crate::render_output::GChannel> };
    SetObjectChannel => "Set Object Channel", Loom, "Object Properties > G-Buffer > Object Channel (Object ID 0-65535) for the selection: the Object ID element, the Matte element and the G-buffer display tag its pixels with it. One undo step." { channel: u32 };
    BatchRender => "Batch Render", MainUI, "Rendering > Batch Render: open or close the Batch Render dialog (the task queue saved with the scene).";
    BatchRenderAdd => "Batch Render Add", Loom, "Batch Render > Add (or Duplicate task `duplicate`): a new task rendering the viewport, with Render Setup's size and current frame." { duplicate: Option<u32> };
    BatchRenderDelete => "Batch Render Delete", Loom, "Batch Render > Delete: remove task `index`." { index: u32 };
    BatchRenderTask => "Batch Render Task", Loom, "Batch Render > Selected Batch Render Parameters of task `index`: `name`, `enabled`, `camera` (node id; 0: the viewport), `preset` (.rps; empty: none), `override_preset` and its `frames` [start, end], `width`, `height`, `pixel_aspect`, `output` (empty: not saved). One undo step." { index: u32, name: Option<String>, enabled: Option<bool>, camera: Option<u64>, preset: Option<String>, override_preset: Option<bool>, frames: Option<[i32; 2]>, width: Option<u32>, height: Option<u32>, pixel_aspect: Option<f32>, output: Option<String> };
    BatchRenderRun => "Batch Render Run", Loom, "Batch Render > Render: render the enabled tasks in turn. Tasks without an output path, or whose files exist, are listed in the warning (the run waits for `confirm` true: OK); an output folder that does not exist is an error unless `update_path` gives the folder for those tasks (Update Path)." { confirm: Option<bool>, update_path: Option<String> };
    ActiveShadeFloater => "ActiveShade Floater", MainUI, "Rendering > ActiveShade Floater: open or close the ActiveShade window, which renders the render viewport and renders it again as the scene, its lights and materials change (Auto Update).";
    ActiveShadeCommand => "ActiveShade Command", Loom, "ActiveShade quad menu: `action` Initialize (render from scratch), Update (render the changes now), Auto Update (`on`, toggles without it), Toggle Toolbar, Draw Region (`region` [x0, y0, x1, y1] fractions; omitted: the whole view again)." { action: String, on: Option<bool>, region: Option<[f32; 4]> };
    PanoramaExport => "Panorama Exporter Render", Loom, "Utilities > Panorama Exporter > Render: from camera `camera` (node id) render the six cube faces (each `size` pixels square, 64-4096) and join them into a spherical (equirectangular, 2:1) panorama saved to `output` and shown in the Rendered Frame Window." { camera: u64, size: Option<u32>, output: Option<String> };
    PanoramaViewer => "Panorama Viewer", Loom, "Panorama Exporter > Viewer: show the panorama image `path` (default: the last export) looking `yaw` and `pitch` degrees with a horizontal field of view `fov` (10-120) in its viewer window." { path: Option<String>, yaw: Option<f32>, pitch: Option<f32>, fov: Option<f32> };
    RenderMessageWindow => "Render Message Window", Loom, "Rendering > Render Message Window: open or close the log of the renders' information, warnings and errors.";
    ClearRenderMessages => "Clear Render Messages", Loom, "Render Message Window > Clear: empty the log.";
    BevyRendererSettings => "Bevy Renderer Settings", Loom, "Render Setup > Renderer (Bevy). Antialiasing: `antialiasing` on/off, `filter` (Area, Blackman, CatmullRom, Cubic, MitchellNetravali, Quadratic, Soften), `filter_size` 1-10 px, `supersampling` 1-4 (samples per pixel side per pass), `passes` 1-64 (jittered passes added up per bucket). Shadows: `shadows`, `shadow_map_size` 512-8192 (the least any light's map gets in renders), `area_shadows` (soft shadows from the lights' Source Radius). Global illumination: `ambient_occlusion`, `ao_quality` (Low, Medium, High, Ultra), `ao_radius` (scene units, how far occluders reach), `reflections` (screen-space), `sky_lighting` (the ambient light from a sky dome glossy surfaces reflect), `sky_intensity` 0-10, `ground` 0-1 (brightness below the horizon). Exposure Control: `tonemapper` (None, Reinhard, Aces, AgX, TonyMcMapface, BlenderFilmic), `exposure` -10 to 10 stops, `dither`. `background` and `ambient` colours (sRGB 0-1). Omitted fields keep their value." { antialiasing: Option<bool>, filter: Option<loom_scene::render::AaFilter>, filter_size: Option<f32>, supersampling: Option<u32>, passes: Option<u32>, shadows: Option<bool>, shadow_map_size: Option<u32>, area_shadows: Option<bool>, background: Option<[f32; 3]>, ambient: Option<[f32; 3]>, ambient_occlusion: Option<bool>, ao_quality: Option<loom_scene::render::AoQuality>, ao_radius: Option<f32>, reflections: Option<bool>, sky_lighting: Option<bool>, sky_intensity: Option<f32>, ground: Option<f32>, tonemapper: Option<loom_scene::render::Tonemapper>, exposure: Option<f32>, dither: Option<bool> };
    RaytracerSettings => "Raytracer Settings", Loom, "Rendering > Raytracer Settings: the Raytracer Global Parameters. `enabled` (Enable Raytracing: Raytrace materials and maps, Reflect/Refract, Flat Mirror and Thin Wall Refraction maps are traced on the CPU per pixel; off: the renderer's approximations), `max_depth` 0-100 (Maximum Depth), `cutoff` 0-1 (Cutoff Threshold: a ray whose share of the pixel falls below it stops), `max_depth_color` (sRGB 0-1: the colour at Maximum Depth; `max_depth_background` true returns the background instead), `antialias` (Global Ray Antialiaser On), `samples` 2-64 (its rays per traced sample), `blur` 0-45 degrees (the cone the Raytrace reflections and refractions spread over with the antialiaser on), `self_reflect` (Enable Self Reflect/Refract), `exclude` (node ids the rays do not see). Omitted fields keep their value." { enabled: Option<bool>, max_depth: Option<u32>, cutoff: Option<f32>, max_depth_color: Option<[f32; 3]>, max_depth_background: Option<bool>, antialias: Option<bool>, samples: Option<u32>, blur: Option<f32>, self_reflect: Option<bool>, exclude: Option<Vec<u64>> };
    AdvancedLighting => "Advanced Lighting", Loom, "Render Setup > Advanced Lighting: `plugin` (None or LightTracer), `active`, `use_advanced` (Common > Use Advanced Lighting), and the Light Tracer's Parameters: `global_multiplier` and `object_multiplier` 0-1000, `sky_lights_on` and `sky_lights` 0-1000 (regathering from the skylights), `color_bleed` 0-1000, `rays_per_sample` 1-10000, `color_filter` and `extra_ambient` (sRGB 0-1), `filter_size` 0-100 pixels (the traced light is blurred this much), `ray_bias` 0-100 scene units, `bounces` 0-10 (light reflected from lit surfaces), `cone_angle` 33-90 degrees. A render traces the light per pixel on the CPU and adds it to the image. Omitted fields keep their value." { plugin: Option<loom_scene::render::AdvancedPlugin>, active: Option<bool>, use_advanced: Option<bool>, global_multiplier: Option<f32>, object_multiplier: Option<f32>, sky_lights_on: Option<bool>, sky_lights: Option<f32>, color_bleed: Option<f32>, rays_per_sample: Option<u32>, color_filter: Option<[f32; 3]>, extra_ambient: Option<[f32; 3]>, filter_size: Option<f32>, ray_bias: Option<f32>, bounces: Option<u32>, cone_angle: Option<f32> };
    RendererOptions => "Renderer Options", Loom, "Render Setup > Renderer: `auto_reflect` (Auto Reflect/Refract and Mirrors: off leaves Reflect/Refract and Flat Mirror maps out), `reflect_iterations` 1-10 (Auto Reflect/Refract Maps > Rendering Iterations), `filter_maps` (bitmaps filtered; off: nearest texel), Global SuperSampling `disable_all_samplers` and `global_supersampler` (the Supersampling factor applies only with it on and not disabled), Object Motion Blur `object_motion_blur` (Apply), `object_blur_duration` 0-100 frames, `object_blur_samples` and `object_blur_subdivisions` 1-32, Image Motion Blur `image_motion_blur` (Apply), `image_blur_duration` 0-100 frames, `image_blur_environment` (Apply to Environment Map: the background smears with the camera's motion), Color Range Limiting `color_range` (Clamp or Scale), and Common > Options `area_as_points` (Area Lights/Shadows as Points: soft shadows render sharp from the light's centre). Omitted fields keep their value." { area_as_points: Option<bool>, auto_reflect: Option<bool>, reflect_iterations: Option<u32>, filter_maps: Option<bool>, disable_all_samplers: Option<bool>, global_supersampler: Option<bool>, object_motion_blur: Option<bool>, object_blur_duration: Option<f32>, object_blur_samples: Option<u32>, object_blur_subdivisions: Option<u32>, image_motion_blur: Option<bool>, image_blur_duration: Option<f32>, image_blur_environment: Option<bool>, color_range: Option<loom_scene::render::ColorRange> };
    SetMotionBlur => "Set Motion Blur", Loom, "Object Properties > Motion Blur for the selection: `kind` (None, Object, Image), `enabled`, `multiplier` 0-10000 (Image: the streak's length). Object blurs render time slices of the object over the shutter, Image smears it by its velocity (Render Setup > Renderer > Object / Image Motion Blur Apply). One undo step; omitted fields keep their value." { kind: Option<loom_scene::MotionBlur>, enabled: Option<bool>, multiplier: Option<f32> };
    EnvironmentDialogToggle => "Environment Dialog Toggle", MainUI, "Rendering > Environment (8): open or close the Environment and Effects dialog on its Environment panel.";
    RenderingEffects => "Rendering Effects", Loom, "Rendering > Effects: the Environment and Effects dialog on its Effects panel.";
    EnvironmentSettings => "Environment Settings", Loom, "Environment panel > Common Parameters: Background `background` colour, Environment Map `map` (a bitmap file; choosing one turns Use Map on, empty removes it), `use_map`, the map's `mapping` (Screen, Spherical, Cylindrical, ShrinkWrap), Global Lighting `tint`, `level` (multiplies every light but ambient) and `ambient`; colours sRGB 0-1; under Auto Key a change at a nonzero frame keys it." { background: Option<[f32; 3]>, map: Option<String>, use_map: Option<bool>, mapping: Option<loom_scene::environment::EnvMapping>, tint: Option<[f32; 3]>, level: Option<f32>, ambient: Option<[f32; 3]> };
    SetEnvironmentMapGamma => "Set Environment Map Gamma", Loom, "Select Bitmap Image File > Gamma of the Environment Map: `gamma` \"own\" (the gamma the PNG or Targa file holds, else the system Input Gamma), \"system\" (Use system default gamma) or \"override\" with `value` 0.1-5. Applies while Preferences > Gamma and LUT > Enable Gamma/LUT Correction is on." { gamma: String, value: Option<f32> };
    ExposureControl => "Exposure Control", Loom, "Environment panel > Exposure Control: the control `kind` (None, Automatic, Linear, Logarithmic), Active, Process Background and Environment Maps, Brightness 0-100 (Logarithmic 0-200), Contrast 0-100, Exposure Value -5 to 5 (Automatic, Linear), Mid Tones 0.01-20 (Logarithmic), Physical Scale 0.001-200000 candelas (a standard light of Multiplier 1 lights a surface to this many lux), Color Correction with its colour (every colour shifts so that colour comes out white) and Desaturate Low Levels (dimly lit colours render grey, fully below 0.0605 lux and not at all above 60.5 lux)." { kind: Option<loom_scene::environment::ExposureKind>, active: Option<bool>, process_background: Option<bool>, brightness: Option<f32>, contrast: Option<f32>, exposure_value: Option<f32>, mid_tones: Option<f32>, physical_scale: Option<f32>, color_correction: Option<bool>, correction_color: Option<[f32; 3]>, desaturate_low: Option<bool> };
    PseudoColorParameters => "Pseudo Color Parameters", Loom, "Environment panel > Pseudo Color Exposure Control: Quantity `luminance` (light reflected off surfaces, cd/m2; off: Illuminance, light arriving at them, lux), Style `grayscale` (off: Colored, blue-cyan-green-yellow-orange-red), Scale `linear` (off: Logarithmic), Display Range `min` / `max` (values at Min or below take the first colour, at Max or above the last; 0-1000000). Physical Scale is set with Exposure Control." { luminance: Option<bool>, grayscale: Option<bool>, linear: Option<bool>, min: Option<f32>, max: Option<f32> };
    ExposureRenderPreview => "Exposure Render Preview", Loom, "Exposure Control > Render Preview: render the active view small into the rollout's preview thumbnail (with the exposure control applied).";
    AddAtmosphere => "Add Atmosphere", Loom, "Atmosphere > Add: append a `kind` (Fire Effect, Fog, Volume Fog, Volume Light) to the atmosphere list, named `name` or after its kind." { kind: String, name: Option<String> };
    DeleteAtmosphere => "Delete Atmosphere", Loom, "Atmosphere > Delete: remove list entry `index`." { index: u32 };
    AtmosphereEntry => "Atmosphere Entry", Loom, "Atmosphere list entry `index`: its Name, Active, and Move Up / Move Down by `move_by` places (negative is up)." { index: u32, name: Option<String>, active: Option<bool>, move_by: Option<i32> };
    FogParameters => "Fog Parameters", Loom, "Fog atmosphere `index`: Color, Fog Background, Type (`layered`), Standard Exponential / Near % / Far % (0-100, at the camera's environment ranges or the scene's near and far side), Layered Top / Bottom (world units) / Density % / Falloff (Top, Bottom, None)." { index: u32, color: Option<[f32; 3]>, fog_background: Option<bool>, layered: Option<bool>, exponential: Option<bool>, near: Option<f32>, far: Option<f32>, top: Option<f32>, bottom: Option<f32>, density: Option<f32>, falloff: Option<loom_scene::environment::LayerFalloff> };
    VolumeFogParameters => "Volume Fog Parameters", Loom, "Volume Fog atmosphere `index` (fills its gizmos, or the scene without any): Color, Density 0-20, Fog Background." { index: u32, color: Option<[f32; 3]>, density: Option<f32>, fog_background: Option<bool> };
    FireEffectParameters => "Fire Effect Parameters", Loom, "Fire Effect atmosphere `index`: Inner / Outer / Smoke Color (sRGB 0-1), Shape `tendril` (else Fireball), Stretch, Regularity 0-1, Flame Size, Flame Detail 0-10, Density, Samples 1-50, Phase, Drift, Explosion, Smoke, Fury; animatable values are keyed under Auto Key." { index: u32, inner_color: Option<[f32; 3]>, outer_color: Option<[f32; 3]>, smoke_color: Option<[f32; 3]>, tendril: Option<bool>, stretch: Option<f32>, regularity: Option<f32>, flame_size: Option<f32>, flame_detail: Option<f32>, density: Option<f32>, samples: Option<u32>, phase: Option<f32>, drift: Option<f32>, explosion: Option<bool>, smoke: Option<bool>, fury: Option<f32> };
    AtmosphereGizmo => "Atmosphere Gizmo", Loom, "Fire Effect / Volume Fog atmosphere `index` > Gizmos: Pick Gizmo (`add`, an atmospheric apparatus node id) / Remove Gizmo (`remove`)." { index: u32, add: Option<u64>, remove: Option<u64> };
    ApparatusAddAtmosphere => "Apparatus Add Atmosphere", Loom, "Atmospheric apparatus `id` > Atmospheres & Effects > Add (Add Atmosphere dialog): a New atmosphere of `kind` (Fire Effect, Volume Fog), or with `existing` a copy of that atmosphere list entry, with the apparatus as its gizmo, appended to the list (one undo step)." { id: u64, kind: Option<String>, existing: Option<u32> };
    VolumeLightParameters => "Volume Light Parameters", Loom, "Volume Light atmosphere `index`: Pick Light (`add_light`, a light node id) / Remove Light, Fog Color, Density % 0-100." { index: u32, add_light: Option<u64>, remove_light: Option<u64>, fog_color: Option<[f32; 3]>, density: Option<f32> };
    AddEffect => "Add Effect", Loom, "Effects > Add: append a `kind` (Lens Effects (a Glow), Blur, Brightness and Contrast, Color Balance, Film Grain, Depth of Field) to the effects list, named `name` or after its kind." { kind: String, name: Option<String> };
    MergeEffects => "Merge Effects", Loom, "Effects > Merge: append effects `effects` (indexes into the file's Effects list; empty: all) of the scene file `path` (.loom or .max), renamed when their names are taken, as one undo step." { path: String, effects: Vec<u32> };
    MergeAtmospheres => "Merge Atmospheres", Loom, "Atmosphere > Merge: append atmospheres `atmospheres` (indexes into the file's Atmosphere list; empty: all) of the scene file `path` (.loom or .max), renamed when their names are taken, with the gizmo and light objects they point at merged in as File > Merge does, as one undo step." { path: String, atmospheres: Vec<u32> };
    DeleteEffect => "Delete Effect", Loom, "Effects > Delete: remove list entry `index`." { index: u32 };
    EffectEntry => "Effect Entry", Loom, "Effects list entry `index`: its Name, Active, and Move Up / Move Down by `move_by` places (negative is up)." { index: u32, name: Option<String>, active: Option<bool>, move_by: Option<i32> };
    LensElementParameters => "Lens Element Parameters", Loom, "Lens Effects `index`: the Star, Streak or Ray element (`element` \"Star\" / \"Streak\" / \"Ray\"): On, Size (% of the image diagonal), Intensity %, Width (% of the frame), Angle, Taper (tip width %), Sharp 0-10, Qty (Star spokes 0-30, Ray Num 0-1000), Use Source Color 0-100, Radial Color inner / outer; drawn from the centre of each area the Bright filter passes." { index: u32, element: String, on: Option<bool>, size: Option<f32>, intensity: Option<f32>, width: Option<f32>, angle: Option<f32>, taper: Option<f32>, sharp: Option<f32>, qty: Option<u32>, use_source_color: Option<f32>, inner_color: Option<[f32; 3]>, outer_color: Option<[f32; 3]> };
    LensRingParameters => "Lens Ring Parameters", Loom, "Lens Effects `index`: the Ring element: On, Size (radius, % of the image diagonal), Intensity %, Plane (% of the way from the source to the image centre), Thickness (pixels), Use Source Color 0-100, Radial Color inner / outer." { index: u32, on: Option<bool>, size: Option<f32>, intensity: Option<f32>, plane: Option<f32>, thickness: Option<f32>, use_source_color: Option<f32>, inner_color: Option<[f32; 3]>, outer_color: Option<[f32; 3]> };
    LensGlobalsParameters => "Lens Globals Parameters", Loom, "Lens Effects `index` > Lens Effects Globals: Size and Intensity (% applied to every element), Seed (the random elements), Angle (degrees added to the spokes)." { index: u32, size: Option<f32>, intensity: Option<f32>, seed: Option<u32>, angle: Option<f32> };
    LensSecondaryParameters => "Lens Secondary Parameters", Loom, "Lens Effects `index`: the Manual Secondary (`element` \"Manual\": On, Size, Intensity, Plane %) or Auto Secondary (\"Auto\": On, Min, Max, Axis 0-10, Intensity, Qty) flare discs on the line from each bright area through the image centre; Sides 0 (circular) or 3-8, Use Source Color 0-100, Radial Color inner / outer." { index: u32, element: String, on: Option<bool>, size: Option<f32>, min: Option<f32>, max: Option<f32>, axis: Option<f32>, plane: Option<f32>, intensity: Option<f32>, qty: Option<u32>, sides: Option<u32>, use_source_color: Option<f32>, inner_color: Option<[f32; 3]>, outer_color: Option<[f32; 3]> };
    LensElementCurves => "Lens Element Curves", Loom, "Lens Effects `index`: an element's (`element` Star, Streak, Ray, Ring, Manual or Auto) Radial Falloff curve (the weight of the inner Radial Color, centre to edge), Circular Color (four quadrant colours, sRGB 0-1, counter-clockwise from the right) with Mix 0-100 and its Circular Falloff curve, and Radial Size curve (the size round the centre, a full turn counter-clockwise from the right). A curve is a list of [x, y] points, x 0-1 rising, y 0-1; `*_bezier` marks which of a curve's points are Bezier points (smooth through them), the others corners; `*_slopes` gives a Bezier point's handle slope (dy/dx; null: from its neighbours); flags and slopes are given with the points, or kept when their count still matches." { index: u32, element: String, radial_falloff: Option<Vec<[f32; 2]>>, circular: Option<Vec<[f32; 3]>>, mix: Option<f32>, circular_falloff: Option<Vec<[f32; 2]>>, radial_size: Option<Vec<[f32; 2]>>, radial_falloff_bezier: Option<Vec<bool>>, circular_falloff_bezier: Option<Vec<bool>>, radial_size_bezier: Option<Vec<bool>>, radial_falloff_slopes: Option<Vec<Option<f32>>>, circular_falloff_slopes: Option<Vec<Option<f32>>>, radial_size_slopes: Option<Vec<Option<f32>>> };
    GlowParameters => "Glow Parameters", Loom, "Lens Effects Glow `index`: Size (% of the image diagonal), Intensity %, Use Source Color 0-100, Radial Color inner / outer, Bright filter 0-255 (pixels brighter than it glow)." { index: u32, size: Option<f32>, intensity: Option<f32>, use_source_color: Option<f32>, inner_color: Option<[f32; 3]>, outer_color: Option<[f32; 3]>, bright: Option<f32> };
    BlurParameters => "Blur Parameters", Loom, "Blur `index`: Blur Type (Uniform, Directional, Radial), Pixel Radius, Directional U / V Pixel Radius, U / V Trail (-100 to 100), Rotation, Radial Trail and X / Y Origin (pixels), Affect Alpha, Pixel Selections Whole Image or Non-Background, Brighten % and Blend %." { index: u32, blur_type: Option<loom_scene::environment::BlurType>, radius: Option<f32>, u_radius: Option<f32>, v_radius: Option<f32>, u_trail: Option<f32>, v_trail: Option<f32>, rotation: Option<f32>, radial_trail: Option<f32>, origin: Option<[f32; 2]>, affect_alpha: Option<bool>, non_background: Option<bool>, brighten: Option<f32>, blend: Option<f32> };
    BrightnessContrastParameters => "Brightness and Contrast Parameters", Loom, "Brightness and Contrast `index`: Brightness 0-1, Contrast 0-1 (0.5 leaves the image as it is), Ignore Background." { index: u32, brightness: Option<f32>, contrast: Option<f32>, ignore_background: Option<bool> };
    ColorBalanceParameters => "Color Balance Parameters", Loom, "Color Balance `index`: Cyan/Red, Magenta/Green, Yellow/Blue (-100 to 100), Preserve Luminosity, Ignore Background." { index: u32, cyan_red: Option<f32>, magenta_green: Option<f32>, yellow_blue: Option<f32>, preserve_luminosity: Option<bool>, ignore_background: Option<bool> };
    FileOutputParameters => "File Output Parameters", Loom, "File Output `index`: the image at this point of the effects list goes to `path` (empty string: none); Channel 0 Whole Image, 1 Luminance, 2 Alpha; Affect Source Bitmap passes that channel on as the image." { index: u32, path: Option<String>, channel: Option<u32>, affect_source: Option<bool> };
    MotionBlurParameters => "Motion Blur Parameters", Loom, "Motion Blur `index`: Duration (frames the virtual shutter is open, 1 = from one frame to the next) for the objects whose Object Properties Motion Blur is Image." { index: u32, duration: Option<f32> };
    FilmGrainParameters => "Film Grain Parameters", Loom, "Film Grain `index`: Grain 0-10, Ignore Background." { index: u32, grain: Option<f32>, ignore_background: Option<bool> };
    DepthOfFieldParameters => "Depth of Field Parameters", Loom, "Depth of Field `index`: Focal Point Pick Node (`focal_node` id, 0 removes it: Use Camera), Horiz / Vert Focal Loss (pixels), Focal Range and Focal Limit (world units either side of the focal point)." { index: u32, focal_node: Option<u64>, horiz_loss: Option<f32>, vert_loss: Option<f32>, focal_range: Option<f32>, focal_limit: Option<f32> };
    AreaToRender => "Area to Render", Loom, "Rendered Frame Window > Area to Render: View, Selected, Region, Crop or Blowup, and the `region` rectangle [x0, y0, x1, y1] as fractions of the frame (y down) for Region / Crop, or the Blowup one (kept at the output's shape)." { area: Option<loom_scene::render::RenderArea>, region: Option<[f32; 4]> };
    EditRegion => "Edit Region", MainUI, "Rendered Frame Window > Edit Region: toggle editing the render region in the viewport (View and Selected switch to Region).";
    RenderViewport => "Render Viewport", Loom, "Rendered Frame Window / Render Setup: the `viewport` to render (index), Lock to Viewport (`lock`) and the mode: Production or Iterative (`iterative`), or ActiveShade (`active_shade` true; the Render button then opens the ActiveShade window)." { viewport: Option<u32>, lock: Option<bool>, iterative: Option<bool>, active_shade: Option<bool> };
    RenderedFrameWindow => "Rendered Frame Window", MainUI, "Open or close the Rendered Frame Window.";
    SaveRenderedImage => "Save Image", MainUI, "Rendered Frame Window > Save Image: write the rendered image to `path` (png, jpg, bmp, tga, exr by extension); without it the file dialog shows." { path: Option<String> };
    CopyRenderedImage => "Copy Image", MainUI, "Rendered Frame Window > Copy Image: put the image as displayed (channel toggles applied) on the clipboard.";
    CloneRenderedFrameWindow => "Clone Rendered Frame Window", MainUI, "Rendered Frame Window > Clone: a new window holding a copy of the image, to compare with the next render.";
    ClearRenderedFrameWindow => "Clear Rendered Frame Window", MainUI, "Rendered Frame Window > Clear: remove the image from the window.";
    RenderedFrameWindowChannels => "Rendered Frame Window Channels", Loom, "Rendered Frame Window channel toggles: Enable Red / Green / Blue Channel, Display Alpha Channel (`alpha`), Monochrome (`mono`); omitted ones keep their state." { red: Option<bool>, green: Option<bool>, blue: Option<bool>, alpha: Option<bool>, mono: Option<bool> };
    CancelRender => "Cancel Render", MainUI, "Rendering progress > Cancel: stop the render in progress; the buckets done so far stay in the window.";
    PauseRender => "Pause Render", MainUI, "Rendering progress > Pause / Resume.";
    RenderToTexture => "Render To Texture", MainUI, "Rendering > Render To Texture (0): open or close the Render To Texture dialog.";
    RenderToTextureSettings => "Render To Texture Settings", Loom, "Render To Texture dialog values (omitted ones keep theirs): General Settings `output_dir` (empty: the data directory's images folder), `skip_existing`, `rendered_frame_window`; Objects to Bake `objects` (Individual, All Selected, All Prepared), `enable`, `padding` (texels), Projection Mapping `projection`, Mapping Coordinates `auto_unwrap` (off: Use Existing Channel) and `channel` (of the chosen mode, 1-99); Baked Material `output_into_source` (off: Save Source (Create Shell)), `create_new_baked` (off: Duplicate Source To Baked), `render_to_files_only`, `keep_baked` (Clear Shell Materials), Original/Baked `views_baked` / `render_baked`; Automatic Mapping `rotate_clusters`, `threshold_angle`, `fill_holes`, `spacing`, Automatic Map Size `auto_map_scale` (above 0) and `auto_map_pow2` (Nearest power of 2). One undo step." { output_dir: Option<String>, skip_existing: Option<bool>, rendered_frame_window: Option<bool>, objects: Option<String>, enable: Option<bool>, padding: Option<u32>, projection: Option<bool>, auto_unwrap: Option<bool>, channel: Option<u32>, output_into_source: Option<bool>, create_new_baked: Option<bool>, render_to_files_only: Option<bool>, keep_baked: Option<bool>, views_baked: Option<bool>, render_baked: Option<bool>, rotate_clusters: Option<bool>, threshold_angle: Option<f32>, fill_holes: Option<bool>, spacing: Option<f32>, auto_map_scale: Option<f32>, auto_map_pow2: Option<bool> };
    ProjectionOptions => "Projection Options", Loom, "Render To Texture > Projection Options: `use_cage` (off: `offset` units above the surface), Resolve Hit `closest` (off: Furthest), `match_material_id`, `include_working_model`, `ray_miss_check`, `ray_miss_color` (sRGB 0-1), Normal Map Space `normal_space` (World, Screen, Local XYZ, Tangent), `red_flip` (Tangent: Left; others: -X), `green_flip` (Tangent: Up; others: -Y), Height Map `min_height` / `max_height`; omitted ones keep theirs." { use_cage: Option<bool>, offset: Option<f32>, closest: Option<bool>, match_material_id: Option<bool>, include_working_model: Option<bool>, ray_miss_check: Option<bool>, ray_miss_color: Option<[f32; 3]>, normal_space: Option<String>, red_flip: Option<bool>, green_flip: Option<bool>, min_height: Option<f32>, max_height: Option<f32> };
    AddTextureElement => "Add Texture Element", Loom, "Render To Texture > Output > Add: add a texture element (CompleteMap, SpecularMap, DiffuseMap, ShadowsMap, LightingMap, NormalsMap, AlphaMap, HeightMap) to the list." { element: String };
    AmbientOcclusionMapSettings => "Ambient Occlusion Map Settings", Loom, "Render To Texture > AmbientOcclusionMap element `index`'s Unique Settings: `samples` 1-1024 (rays per texel), `spread` (0: along the normal only, 1: the whole hemisphere), `max_distance` (0: occluders at any distance count), `bright` and `dark` (sRGB 0-1: the colours of open and of fully occluded texels). One undo step." { index: u32, samples: Option<u32>, spread: Option<f32>, max_distance: Option<f32>, bright: Option<[f32; 3]>, dark: Option<[f32; 3]> };
    DeleteTextureElement => "Delete Texture Element", Loom, "Render To Texture > Output > Delete: remove element `index` from the list." { index: u32 };
    TextureElementSettings => "Texture Element Settings", Loom, "Render To Texture > Output, Selected Element settings of element `index`: `enabled`, `name`, `file` (File Name and Type; empty: object name + element name), `format` (tga, png, ...), `width` / `height` (1-8192), `auto_size` (Use Automatic Map Size: the Automatic Map Size group sets the size), `target_slot` (a Maps channel, empty for none), `background` (sRGB 0-1), and a Unique Settings `component` (Shadows, Lighting, Direct Light On, Indirect Light On, Output into Normal Bump, Render Height Map into Alpha Channel) set `on`." { index: u32, enabled: Option<bool>, name: Option<String>, file: Option<String>, format: Option<String>, width: Option<u32>, height: Option<u32>, auto_size: Option<bool>, target_slot: Option<String>, background: Option<[f32; 3]>, component: Option<String>, on: Option<bool> };
    BakeTextures => "Bake Textures", Loom, "Render To Texture > Render: bake the enabled elements of the objects (Objects to Bake) to image files in the output folder and, unless Render to Files Only, put them into the baked materials (Shell or source) at their Target Map Slots. Normals, Height and Alpha are written at once; the lit elements (Complete, Specular, Diffuse, Shadows, Lighting) are rendered by the GPU renderer right after.";
    UnwrapOnly => "Unwrap Only", Loom, "Render To Texture > Unwrap Only: give the objects to bake an Automatic Flatten UVs (Unwrap UVW) entry on the automatic unwrap channel without rendering.";
    ClearUnwrappers => "Clear Unwrappers", Loom, "Render To Texture > Clear Unwrappers: remove the Automatic Flatten UVs entries from the objects to bake.";
    PickProjectionTarget => "Pick Projection Target", Loom, "Render To Texture > Projection Mapping > Pick: add node `target` (the high-resolution object) to the Reference Geometry of each object's Projection modifier, adding the modifier (its cage pushed out to enclose the target) when there is none." { target: u64 };
    UpdateBakedMaterials => "Update Baked Materials", Loom, "Render To Texture > Baked Material > Update Baked Materials: build the Shell materials of the objects to bake with the baked maps the current elements write, without rendering.";
    ClearShellMaterials => "Clear Shell Materials", Loom, "Render To Texture > Baked Material > Clear Shell Materials: replace the objects' Shell materials with their source materials, or the baked ones with Keep Baked Materials.";
    MaterialEditorSlot => "Material Editor Slot", Loom, "Make sample slot `slot` (0-23) the active one." { slot: u32 };
    SetMaterialColor => "Set Material Color", Loom, "A colour of a slot's material (slot omitted = active), 0-255 RGB: Ambient, Diffuse, Specular (Ambient follows Diffuse while locked, Diffuse and Specular follow each other while locked), Specular 2 (Multi-Layer), Translucent Color, Self-Illum Color, Filter Color, and the colours of the other material types." { slot: Option<u32>, which: String, rgb: [u8; 3] };
    SetMaterialParameter => "Set Material Parameter", Loom, "A slot's material value by label: Specular Level, Glossiness, Soften, Self-Illumination, Opacity, 2-Sided, Wire, Faceted, Ambient/Diffuse Lock, Show Map in Viewport; the other shaders' Diffuse Level, Roughness, Anisotropy, Orientation, Metalness, Level 2, Glossiness 2, Anisotropy 2, Orientation 2, Backside Specular; Self-Illum Color On, Diffuse/Specular Lock; Extended Parameters Falloff Out, Falloff Amount, Transparency Type (0 Filter, 1 Subtractive, 2 Additive), Index of Refraction, Wire Size, Wire Units, Reflection Dimming, Dim Level, Refl. Level; and the values of the other material types (booleans as 0/1)." { slot: Option<u32>, name: String, value: f64 };
    SetShader => "Set Shader", Loom, "Shader Basic Parameters drop-down: the shader of the Standard material at the Material Editor's current level: Anisotropic, Blinn, Metal, Multi-Layer, Oren-Nayar-Blinn, Phong, Strauss or Translucent Shader." { shader: String };
    SetMaterialMap => "Set Material Map", Loom, "Maps rollout: put a bitmap in a channel (Diffuse Color, Specular Level, Opacity, Bump); no path clears it; amount 0-100 (Bump -999-999)." { slot: Option<u32>, map: String, path: Option<String>, amount: Option<f32> };
    RenameMaterial => "Rename Material", Loom, "Name a slot's material." { slot: Option<u32>, name: String };
    AssignMaterialToSelection => "Assign Material to Selection", Loom, "Assign the active slot's material to the selected objects.";
    GetMaterialFromObject => "Get Material From Object", Loom, "Pick Material From Object: put a node's material (node omitted = the selected one) into the active slot." { node: Option<u64> };
    ResetMaterial => "Reset Material", Loom, "Reset a slot's material to the default Standard material (objects using it change too); at a map level, the map to its defaults." { slot: Option<u32> };
    SetMaterialType => "Set Material Type", Loom, "Type button: make the material at the Material Editor's current level Standard, Multi/Sub-Object or Blend. For a compound type `keep_old` (Replace Material dialog: Keep old material as sub-material) makes the old material the first sub-material; otherwise it is discarded." { kind: String, keep_old: Option<bool> };
    MultiSubSetNumber => "Multi/Sub Set Number", Loom, "Multi/Sub-Object Basic Parameters > Set Number: the number of sub-materials (fewer removes from the end, more adds new Standard ones)." { number: u32 };
    MultiSubAdd => "Multi/Sub Add", Loom, "Multi/Sub-Object > Add: a new Standard sub-material with the next unused material ID.";
    MultiSubDelete => "Multi/Sub Delete", Loom, "Multi/Sub-Object > Delete: remove the sub-material at list position `index` (0-based)." { index: u32 };
    MultiSubSetEntry => "Multi/Sub Set Entry", Loom, "A Multi/Sub-Object list row (0-based `index`): its material ID, Name, On/Off and the colour swatch (the sub-material's Diffuse, 0-255 RGB)." { index: u32, id: Option<u32>, name: Option<String>, enabled: Option<bool>, color: Option<[u8; 3]> };
    MaterialEditorGoToSub => "Material Editor Go To Sub-Material", Loom, "Click a sub-material button (Multi/Sub-Object row `index`, Blend Material 1 = 0 / 2 = 1): edit that sub-material; an empty one gets a new Standard material." { index: u32 };
    MaterialEditorGoToMap => "Material Editor Go To Map", Loom, "Click a map button that holds a map: edit that map (Maps rollout channel, a Blend's Mask, or a map's component: Color #1-#3, Mix Amount, Base, Swirl, Tiles, Grout, Cell Color, Division #1/#2, Map, Mask, Front, Side, Source Map, Layer N, Mask N, Flag #N)." { map: String };
    NewMap => "New Map", Loom, "Material/Map Browser > New for a map button at the current level: put a new map of `kind` (Bitmap, Cellular, Checker, Color Correction, Composite, Dent, Falloff, Gradient, Gradient Ramp, Marble, Mask, Mix, Noise, Normal Bump, Output, Perlin Marble, Planet, RGB Multiply, RGB Tint, Smoke, Speckle, Splat, Stucco, Swirl, Tiles, Vertex Color, Waves, Wood) in slot `map` and go to its level." { map: String, kind: String };
    SetMapType => "Set Map Type", Loom, "Type button at a map level: replace the map by a new one of `kind`; `keep_old` (Replace Map dialog) keeps the old map as the new one's first map component (a Gradient Ramp's Flag #1)." { kind: String, keep_old: Option<bool> };
    MaterialEditorGoToParent => "Go to Parent", Loom, "Material Editor > Go to Parent: up one level in the active slot's material.";
    MaterialEditorGoForwardToSibling => "Go Forward to Sibling", Loom, "Material Editor > Go Forward to Sibling: the next map or sub-material of the same parent.";
    MaterialEditorNavigate => "Material Editor Navigate", Loom, "Material/Map Navigator: go to the level reached by `path` from the active slot's top material; a step is a sub-material list position (\"0\") or a map slot name (\"Diffuse Color\")." { path: Vec<String> };
    SetMapParameter => "Set Map Parameter", Loom, "A value of the map at the current level by label: Offset U/V, Tiling U/V, Mirror U/V, Tile U/V, Angle W, Map Channel, Blur, Apply, Crop, Place, U, V, W, H, Soften, Color 2 Position, Radial, Noise Type (0 Regular, 1 Fractal, 2 Turbulence), Size, Levels, Phase, High, Low, Mix Amount, Use Curve, Upper, Lower, \"<component> Map On\"; 3D Coordinates: Source (0 Object XYZ, 1 World XYZ, 2 Explicit Map Channel, 3 Vertex Color Channel), Offset/Tiling/Angle X/Y/Z, Blur Offset; Output: Invert, Clamp, Alpha from RGB Intensity, Output Amount, RGB Offset, RGB Level, Bump Amount; the procedural maps' spinners by label (Iterations, Strength, Vein Width, Threshold, Thickness, Exponent, Grain Thickness, Radial/Axial Noise, Num Wave Sets, Wave Radius, Wave Len Max/Min, Amplitude, Distribution 2D, Random Seed, Variation, Chips, Spread, Fractal, Mid, Color 1/2 Saturation, Continent Size, Island Factor, Ocean %, Blend Water/Land, Color Contrast, Swirl Intensity/Amount, Twist, Constant Detail, Center Position X/Y, Preset Type, Horiz./Vert. Count, Color/Fade Variance, Horizontal/Vertical Gap, % Holes, Rough, Line/Random Shift, Gradient Type, Interpolation, Noise Amount, Smooth, Falloff Type, Falloff Direction, Front/Side Amount, Index of Refraction, Near/Far Distance, Channels, Red/Green/Blue/Alpha, Hue Shift, Saturation, Hue Tint Strength, Brightness, Contrast, Invert Mask, Alpha From, Sub Channel; lists as their index; Composite: Add Layer, Delete Layer / Duplicate Layer (value: layer number), Layer N Opacity / Blend Mode / Visible, Mask N Visible, Layer N / Mask N Color Correct; Gradient Ramp: Add Flag (value: position 0-100), Delete Flag (flag number), Flag #N Position / Interpolation (booleans as 0/1)." { name: String, value: f64 };
    SetMapColor => "Set Map Color", Loom, "A colour swatch of the map at the current level by its component name (Color #1-#8, Base, Swirl, Tiles, Grout, Cell Color, Division #1/#2, Flag #N, R, G, B, Hue Tint, Front, Side), 0-255 RGB." { which: String, rgb: [u8; 3] };
    SwapMapColors => "Swap Map Colors", Loom, "Checker / Noise / Mix > Swap: Color #1 and #2 (with their maps) trade places.";
    SetMapBitmap => "Set Map Bitmap", Loom, "Bitmap Parameters > Bitmap: the image file of the Bitmap map at the current level; an .ifl file, or `sequence` on a numbered file, makes it an image sequence (Bitmap Time)." { path: String, sequence: Option<bool> };
    RenameCompositeLayer => "Rename Composite Layer", Loom, "Composite map > Rename this layer: layer `layer` (1 = the bottom one) of the Composite map at the current level gets `name`, shown before \"Layer n\"; empty removes it." { layer: u32, name: String };
    SetBitmapGamma => "Set Bitmap Gamma", Loom, "Select Bitmap Image File > Gamma of a Bitmap: channel `map` (Diffuse Color, Bump...) at the current material level, else the map at the current level; `gamma` \"own\" (Use image's own gamma: the one a PNG or Targa file holds, else the system Input Gamma), \"system\" (Use system default gamma) or \"override\" with `value` 0.1-5. Applies while Preferences > Gamma and LUT > Enable Gamma/LUT Correction is on." { map: Option<String>, gamma: String, value: Option<f32> };
    ReloadBitmaps => "Reload Bitmaps", Loom, "Bitmap Parameters > Reload: read the image files again.";
    SetMaterialMapAmount => "Set Material Map Amount", Loom, "Maps rollout Amount of channel `map` at the current material level, whatever the map's type: 0-100 (Bump -999-999)." { map: String, amount: f32 };
    SetMaterialMapEnabled => "Set Material Map Enabled", Loom, "Maps rollout check box of channel `map` at the current material level." { map: String, enabled: bool };
    CopyMap => "Copy Map", Loom, "Drag a map button onto another at the current level: Copy (Instance) Map dialog Copy, or Swap with `swap`." { from: String, to: String, swap: bool };
    CopyMaterialToSlot => "Copy Material To Slot", Loom, "Drag a sample slot onto another: the target slot gets a copy of the material (a new, unassigned material)." { from: u32, to: u32 };
    AssignMaterialToNode => "Assign Material To Node", Loom, "Drag a sample slot (omitted = the active one) onto an object in a viewport: assign its material to that object." { node: u64, slot: Option<u32> };
    AssignMaterialToFaces => "Assign Material To Faces", Loom, "Drag a sample slot (omitted = active) onto selected polygons: builds or extends a Multi/Sub-Object material on the object as the reference does and gives the faces the sub-material's ID." { slot: Option<u32> };
    DropBitmap => "Drop Bitmap", Loom, "Drop an image file on an object in a viewport: a new Standard material with it as the Diffuse Color map (Show Map in Viewport on) goes into the first unused sample slot and onto the object's selected polygons (building a Multi/Sub-Object material), or onto the whole object when none are selected; one undo step. `node` omitted = the selected object." { path: String, node: Option<u64> };
    GetMaterial => "Get Material", Loom, "Material/Map Browser (Browse From Scene / Mtl Editor): put material `material` into the active slot." { material: u32 };
    SetMaterialEditorOption => "Set Material Editor Option", Loom, "Material Editor Options / toolbar: Manual Update (the slots show a change only when clicked), Top Light Multiplier, Back Light Multiplier, Background Intensity, Backlight, Background, Sample UV Tiling (1-4) (these three for the active slot), Slots (6, 15, 24), Antialias, Simple Multi Display Below Top Level, Display Maps as 2D (booleans as 0/1)." { name: String, value: f64 };
    SetMaterialEditorBackgroundFile => "Set Material Editor Background File", Loom, "Material Editor Options > Custom Background: the bitmap file the sample slots show behind the sample (with Custom Background and the Background toggle on) instead of the checker; empty clears it." { path: String };
    SetMaterialEditorLightColor => "Set Material Editor Light Color", Loom, "Material Editor Options: the colour (0-255 RGB) of the sample slots' Top Light, Back Light or Ambient Light (`which`)." { which: String, rgb: [u8; 3] };
    SetSampleType => "Set Sample Type", Loom, "Sample Type flyout: Sphere, Cylinder or Cube for the active slot." { kind: String };
    PickMaterialFromObject => "Pick Material From Object", Loom, "Material Editor eyedropper: the next clicked object's material goes into the active slot (its sub-material when its selected polygons all use one ID).";
    MaterialMapNavigator => "Material/Map Navigator", Loom, "Open or close the Material/Map Navigator.";
    MakeMaterialCopy => "Make Material Copy", Loom, "Material Editor > Make Material Copy: the active slot gets a copy of its material (same name, copies of its sub-materials), no longer the one objects use.";
    MaterialMakeUnique => "Material Make Unique", Loom, "Material Editor > Make Unique: the sub-material at the current level, used in more than one place, gets a copy of its own here.";
    PutMaterialToScene => "Put Material to Scene", Loom, "Material Editor > Put Material to Scene: the objects using a scene material with the active slot material's name get the slot's material.";
    SelectByMaterial => "Select By Material", Loom, "Material Editor > Select By Material: select the objects that use the active slot's material (directly or as a sub-material).";
    ResetMaterialEditorSlots => "Reset Material Editor Slots", Loom, "Material Editor > Utilities > Reset Material Editor Slots: every slot back to a default material; the slots before are kept for Restore Material Editor Slots (not undoable).";
    CondenseMaterialEditorSlots => "Condense Material Editor Slots", Loom, "Material Editor > Utilities > Condense Material Editor Slots: only the slots whose materials objects use stay, moved to the first slots; the others get a default material; the slots before are kept for Restore Material Editor Slots (not undoable).";
    RestoreMaterialEditorSlots => "Restore Material Editor Slots", Loom, "Material Editor > Utilities > Restore Material Editor Slots: the slots as they were before the last Reset / Condense Material Editor Slots (also after File > Reset).";
    CleanMultiMaterial => "Clean MultiMaterial", Loom, "Material Editor > Utilities > Clean MultiMaterial: the Multi/Sub-Object materials with sub-materials no face in the scene uses (by material ID); `apply` removes those sub-materials from `materials` (omitted = every one listed) in one undo step." { materials: Option<Vec<u32>>, apply: bool };
    RenderMap => "Render Map", Loom, "Sample slot right-click > Render Map (at a map level): render the map at the current level over UV 0-1 at `width` x `height` pixels into the Rendered Frame Window, and save it to `path` when given (Save to File)." { width: u32, height: u32, path: Option<String> };
    CopyMaterialColor => "Copy Material Color", Loom, "Drag a colour swatch onto another (Copy or Swap Colors dialog): the swatch `to` gets the colour of `from` (Ambient, Diffuse, Specular, Specular 2, Translucent Color, Self-Illum Color, Filter Color); `swap` trades the two." { from: String, to: String, swap: bool };
    TypeButtonCopy => "Type Button Copy", Loom, "Type button right-click > Copy (or Cut with `cut`): the material or map at the Material Editor's current level to the material clipboard; Cut also clears a sub-material or map (not a slot's top material)." { cut: bool };
    TypeButtonPaste => "Type Button Paste", Loom, "Type button right-click > Paste (Copy) or, with `instance`, Paste (Instance) (materials only): the clipboard's material or map replaces the current level." { instance: bool };
    TypeButtonClear => "Type Button Clear", Loom, "Type button right-click > Clear: the sub-material or map at the current level becomes None.";
    MaterialExplorer => "Material Explorer", MainUI, "Rendering > Material Explorer: open or close it; the result lists the scene's materials (those objects use) with their type and objects.";
    AssignMaterialById => "Assign Material By Id", Loom, "Material Explorer: assign scene material `material` to objects `nodes` (omitted = the selection), one undo step." { material: u32, nodes: Option<Vec<u64>> };
    MissingMapCoordinates => "Missing Map Coordinates", Loom, "The objects to render whose materials' maps use a map channel other than 1 that the object has no mapping coordinates for (Missing Map Coordinates dialog); `proceed` true is the dialog's Continue (renders as asked), false its Cancel." { proceed: Option<bool> };
    MakeMaterialPreview => "Make Material Preview", Loom, "Material Editor > Make Preview (Create Material Preview dialog): the active slot's sample at frames `start`..=`end` (every `every`-th, default 1), `size` pixels square, saved as numbered PNG files from `path` (\"preview.png\" gives preview0000.png, ...); Play Preview is View Image File on the first with sequence." { start: i32, end: i32, every: Option<u32>, size: u32, path: String };
    BitmapPathEditor => "Bitmap/Photometric Path Editor", Loom, "Utilities > Bitmap/Photometric Path Editor: open or close it; the result lists every bitmap file the scene's materials use, whether it is found and how many maps use it.";
    BitmapPathSet => "Bitmap Path Set", Loom, "Bitmap/Photometric Path Editor: every map using bitmap file `from` uses `to` instead (Set Path: a folder keeps the file name; Strip Path: `to` empty keeps only the file name), one undo step." { from: String, to: String };
    MultiSubSort => "Multi/Sub Sort", Loom, "Multi/Sub-Object Basic Parameters: sort the list by `by` = ID, Name or Sub (the sub-materials' names)." { by: String };
    PutToLibrary => "Put to Library", Loom, "Material Editor > Put to Library: the active slot's material (with its sub-materials) into the current material library, under `name` (omitted = the material's name; the same name replaces)." { name: Option<String> };
    GetFromLibrary => "Get From Library", Loom, "Material/Map Browser, Browse From Mtl Library: a copy of the library material `name` goes into the active slot." { name: String };
    DeleteFromLibrary => "Delete From Library", Loom, "Material/Map Browser, Mtl Library: remove the material `name` from the current library." { name: String };
    NewMaterialLibrary => "New Material Library", Loom, "Material/Map Browser, Mtl Library > File: start an empty material library.";
    OpenMaterialLibrary => "Open Material Library", Loom, "Material/Map Browser, Mtl Library > File > Open: read a material library file (.lmat) as the current library." { path: String };
    MergeMaterialLibrary => "Merge Material Library", Loom, "Material/Map Browser, Mtl Library > File > Merge: add a library file's materials (`names` omitted = all) to the current library; the same name replaces." { path: String, names: Option<Vec<String>> };
    SaveMaterialLibrary => "Save Material Library", Loom, "Material/Map Browser, Mtl Library > File > Save / Save As: write the current library to `path` (omitted = the file it came from)." { path: Option<String> };
    SetKeySelectionList => "Set Key Selection List", Loom, "The Selection List beside Auto Key / Set Key: which objects Set Keys keys (a named selection set; none = Selected)." { name: Option<String> };
    SetKeySelected => "Set Key Selected", MainUI, "Key the filtered tracks of the selected objects at the current frame.";
    ClearSetKeyModeBuffer => "Clear Set Key Mode Buffer", MainUI, "Discard the Set Key mode pose.";
    KeyAll => "Key All", MainUI, "Key every track of the selection at the current frame.";
    KeyPosition => "Key Position", MainUI, "Key the selection's Position at the current frame.";
    KeyPositionX => "Key Position X", MainUI, "Key the selection's X Position at the current frame.";
    KeyPositionY => "Key Position Y", MainUI, "Key the selection's Y Position at the current frame.";
    KeyPositionZ => "Key Position Z", MainUI, "Key the selection's Z Position at the current frame.";
    KeyRotation => "Key Rotation", MainUI, "Key the selection's Rotation at the current frame.";
    KeyRotationX => "Key Rotation X", MainUI, "Key the selection's X Rotation at the current frame.";
    KeyRotationY => "Key Rotation Y", MainUI, "Key the selection's Y Rotation at the current frame.";
    KeyRotationZ => "Key Rotation Z", MainUI, "Key the selection's Z Rotation at the current frame.";
    KeyScale => "Key Scale", MainUI, "Key the selection's Scale at the current frame.";
    KeyScaleX => "Key Scale X", MainUI, "Key the selection's X Scale at the current frame.";
    KeyScaleY => "Key Scale Y", MainUI, "Key the selection's Y Scale at the current frame.";
    KeyScaleZ => "Key Scale Z", MainUI, "Key the selection's Z Scale at the current frame.";
    KeyPositionRotationScale => "Key Position, Rotation, Scale", MainUI, "Key the selection's Position, Rotation and Scale at the current frame.";
    CreateKey => "Create Key", MainUI, "Track bar Create Key: copy the transform at Source Time to keys at Destination Time (both default to the current frame)." { source: Option<i32>, destination: Option<i32>, position: Option<bool>, rotation: Option<bool>, scale: Option<bool> };
    CreatePositionLockKey => "Create Position Lock Key", MainUI, "Key Position at the current frame with flat tangents, so it does not drift.";
    CreateRotationLockKey => "Create Rotation Lock Key", MainUI, "Key Rotation at the current frame with flat tangents, so it does not drift.";
    SetKeyAllFilter => "Set Key All Filter", MainUI, "Key Filters: All (turns every filter on, or all off when all are on).";
    SetKeyPositionFilter => "Set Key Position Filter", MainUI, "Key Filters: Position.";
    SetKeyRotationFilter => "Set Key Rotation Filter", MainUI, "Key Filters: Rotation.";
    SetKeyScaleFilter => "Set Key Scale Filter", MainUI, "Key Filters: Scale.";
    SetKeyIkParametersFilter => "Set Key IK Parameters Filter", MainUI, "Key Filters: IK Parameters.";
    SetKeyObjectParamsFilter => "Set Key Object Params Filter", MainUI, "Key Filters: Object Parameters.";
    SetKeyCustomAttributesFilter => "Set Key Custom Attributes Filter", MainUI, "Key Filters: Custom Attributes.";
    SetKeyModifiersFilter => "Set Key Modifiers Filter", MainUI, "Key Filters: Modifiers.";
    SetKeyMaterialsFilter => "Set Key Materials Filter", MainUI, "Key Filters: Materials.";
    SetKeyOtherFilter => "Set Key Other Filter", MainUI, "Key Filters: Other.";
    SetDefaultTangentAsAuto => "Set Default Tangent As Auto", MainUI, "New keys get Auto In/Out tangents.";
    SetDefaultTangentAsFast => "Set Default Tangent As Fast", MainUI, "New keys get Fast In/Out tangents.";
    SetDefaultTangentAsLinear => "Set Default Tangent As Linear", MainUI, "New keys get Linear In/Out tangents.";
    SetDefaultTangentAsSlow => "Set Default Tangent As Slow", MainUI, "New keys get Slow In/Out tangents.";
    SetDefaultTangentAsSmooth => "Set Default Tangent As Smooth", MainUI, "New keys get Smooth In/Out tangents.";
    SetDefaultTangentAsSpline => "Set Default Tangent As Spline", MainUI, "New keys get Custom (spline handle) In/Out tangents.";
    SetDefaultTangentAsStepped => "Set Default Tangent As Stepped", MainUI, "New keys get Step In/Out tangents.";
    SetDefaultTangents => "Set Default Tangents", Loom, "Default In / Out tangent picker: Auto, Smooth, Linear, Step, Fast, Slow or Custom; omitted sides keep their type." { tangent_in: Option<loom_scene::anim::TangentType>, tangent_out: Option<loom_scene::anim::TangentType> };
    PlayAnimation => "Play Animation", MainUI, "Play / stop the animation (/).";
    SetActiveViewportOnly => "Active Viewport Only", Loom, "Time Configuration > Playback > Active Viewport Only: playback shows only in the active view; the others hold the frame it started on." { on: bool };
    PlaySelected => "Play Selected", MainUI, "Play flyout > Play Selected: play only the selected objects (the others hidden while it plays); again stops.";
    TimeSliderCaptureToggle => "Time Slider Capture Toggle", MainUI, "Moving the mouse left and right scrubs the time slider without dragging; the toggle again or any mouse button ends it.";
    NextPreviousKeyModeToggle => "Next/Previous Key Mode Toggle", MainUI, "Key Mode: the previous / next frame buttons (, and .) jump between the selection's keys.";
    GoToNextKey => "Go To Next Key", Loom, "Jump to the selection's next key (Shift+.).";
    GoToPreviousKey => "Go To Previous Key", Loom, "Jump to the selection's previous key (Shift+,).";
    DeleteKeys => "Delete Keys", Loom, "Track bar: delete the keys the track bar shows between two times in frames (inclusive; fractions allowed)." { from: f32, to: f32 };
    MoveKeysInTime => "Move Keys In Time", Loom, "Track bar drag: move the keys the track bar shows between two times by `delta` frames (fractions allowed); keys they land on are replaced." { from: f32, to: f32, delta: f32 };
    CopyKeys => "Copy Keys", Loom, "Track bar Shift-drag: copy the keys the track bar shows between two times `delta` frames away (fractions allowed)." { from: f32, to: f32, delta: f32 };
    SetPlayback => "Set Playback", Loom, "Time Configuration > Playback: Real Time, Loop, Speed (0.25, 0.5, 1, 2, 4) and Direction (Forward, Reverse, PingPong, when Real Time is off)." { real_time: Option<bool>, loop_playback: Option<bool>, speed: Option<f32>, direction: Option<crate::anim_cmds::PlayDirection> };
    RescaleTime => "Re-scale Time", Loom, "Time Configuration > Re-scale Time: stretch every key of the scene from the active segment to the new one." { start: i32, end: i32 };
    TickPlayback => "Tick Playback", Loom, "Advance a playing animation by `seconds` of wall time (Real Time) or one frame." { seconds: f32 };
    SaveAnimation => "Save Animation", MainUI, "Save the selection's animated tracks to an animation clip (.lxaf); without `path` the dialog shows." { path: Option<String> };
    LoadAnimation => "Load Animation", MainUI, "Load an animation clip (.lxaf) onto the objects with the same names (within the selection when there is one), shifted by `offset` frames." { path: Option<String>, offset: Option<i32> };
    // --- Track View (chart group "Track View") ---
    AccessHierarchySelectNameField => "Access Hierarchy Select Name Field", TrackView, "Focus the track-selection name field (lower left).";
    AccessTimeField => "Access Time Field", TrackView, "Focus the selected key's time field.";
    AccessTrackNameField => "Access Track Name Field", TrackView, "Focus the Track View window-name field.";
    AccessValueField => "Access Value Field", TrackView, "Focus the selected key's value field.";
    AddKeys => "Add Keys", TrackView, "Insert Keys mode (A): clicking a curve or track adds a key.";
    AddNoteTrack => "Add Note Track", TrackView, "Add a note track under each highlighted item.";
    AddVisibilityTrack => "Add Visibility Track", TrackView, "Add a visibility track (Bezier Float, 1 = visible) to the highlighted objects.";
    AlignKeys => "Align Keys", TrackView, "Align to Cursor: move the leftmost selected key of each track to the time slider, the others keep their offsets.";
    AssignControllerTrackView => "Assign Controller", TrackView, "Open Assign Controller for the highlighted track (C).";
    AutoExpandAnimated => "Auto Expand Animated", TrackView, "Options > Auto Expand > Animated.";
    AutoExpandKeyable => "Auto Expand Keyable", TrackView, "Options > Auto Expand > Keyable.";
    BreakTangents => "Break Tangents", TrackView, "Let the In and Out handles of the selected keys move independently.";
    CollapseAllTrackView => "Collapse All (Track View)", TrackView, "Collapse every branch under the highlighted items.";
    CollapseObjects => "Collapse Objects", TrackView, "Collapse the object branches under the highlighted items.";
    CollapseTracks => "Collapse Tracks", TrackView, "Collapse the track branches of the highlighted items.";
    CopyController => "Copy Controller", TrackView, "Copy the highlighted track's controller (Ctrl+C).";
    CopyTime => "Copy Time", TrackView, "Dope Sheet: copy the selected block of time from the highlighted tracks.";
    CutTime => "Cut Time", TrackView, "Dope Sheet: cut the selected block of time; later keys move back.";
    DeleteController => "Delete Controller", TrackView, "Delete a deletable controller: a visibility track or a List entry.";
    DeleteNoteTrack => "Delete Note Track", TrackView, "Remove the highlighted note tracks and their keys.";
    DeleteVisibilityTrack => "Delete Visibility Track", TrackView, "Remove the highlighted objects' visibility tracks.";
    DrawCurves => "Draw Curves", TrackView, "Draw Curves mode: sketch a curve on the highlighted track.";
    EditKeysMode => "Edit Keys Mode", TrackView, "Dope Sheet: Edit Keys.";
    EditRangesMode => "Edit Ranges Mode", TrackView, "Dope Sheet: Edit Ranges (range bars move or scale whole tracks).";
    EditTimeMode => "Edit Time Mode", TrackView, "Dope Sheet: Edit Time (work on selected blocks of time).";
    EditTrackSet => "Edit Track Set", TrackView, "Open the Track Sets Editor.";
    ExcludeLeftEndPointToggle => "Exclude Left End Point Toggle", TrackView, "Leave a key at the start of the time block out of Copy / Cut Time.";
    ExcludeRightEndPointToggle => "Exclude Right End Point Toggle", TrackView, "Leave a key at the end of the time block out of Copy / Cut Time.";
    ExpandAll => "Expand All", TrackView, "Expand every branch under the highlighted items.";
    ExpandObjectToggle => "Expand Object Toggle", TrackView, "Expand / collapse the highlighted object (O).";
    ExpandObjects => "Expand Objects", TrackView, "Expand the object branches under the highlighted items.";
    ExpandTrackToggle => "Expand Track Toggle", TrackView, "Expand / collapse the highlighted track (Enter, T).";
    ExpandTracks => "Expand Tracks", TrackView, "Expand the track branches of the highlighted items.";
    FilterAnimatedTracksToggle => "Filter - Animated Tracks Toggle", TrackView, "Show only animated tracks.";
    FilterKeyableTracksToggle => "Filter - Keyable Tracks Toggle", TrackView, "Show only keyable tracks.";
    FilterSelectedObjectsToggle => "Filter - Selected Objects Toggle", TrackView, "Show only the scene selection's tracks.";
    FilterSelectedTracksToggle => "Filter - Selected Tracks Toggle", TrackView, "Show only the tracks highlighted now.";
    FilterUnlockedAttributesToggle => "Filter - Unlocked Attributes Toggle", TrackView, "Show only unlocked tracks.";
    FilterVisibleObjectsToggle => "Filter - Visible Objects Toggle", TrackView, "Leave hidden objects out of the hierarchy.";
    Filters => "Filters", TrackView, "Open the Filters dialog (Q).";
    FrameHorizontalExtents => "Frame Horizontal Extents", TrackView, "Zoom Horizontal Extents: fit the active time segment.";
    FrameHorizontalExtentsKeys => "Frame Horizontal Extents Keys", TrackView, "Zoom Horizontal Extents Keys: fit every key (Alt+X).";
    FrameValueExtents => "Frame Value Extents", TrackView, "Zoom Value Extents: fit the displayed curves vertically.";
    FreezeNonselectedCurves => "Freeze Nonselected Curves", TrackView, "Draw non-highlighted curves dashed and uneditable.";
    FunctionCurvesMode => "Function Curves Mode", TrackView, "Switch Track View to the Curve Editor.";
    InsertTime => "Insert Time", TrackView, "Insert Time mode: drag to add time; later keys slide away.";
    IsolateCurve => "Isolate Curve", TrackView, "Show only the curves with selected keys.";
    KeyablePropertyToggle => "Keyable Property Toggle", TrackView, "Toggle whether the highlighted tracks can be keyed by Set Keys.";
    LockSelection => "Lock Selection", TrackView, "Lock the key selection (Space).";
    LockTangentsToggle => "Lock Tangents Toggle", TrackView, "Dragging one handle changes every selected key's handles (L).";
    Locked => "Locked", TrackView, "Lock / unlock the highlighted tracks: locked tracks reject key edits.";
    MakeControllerUnique => "Make Controller Unique", TrackView, "Make an instanced controller (modifier) unique (U).";
    ModifySubtreeToggle => "Modify Subtree Toggle", TrackView, "Editing a parent item edits the tracks under it.";
    MoveHighlightDown => "Move Highlight Down", TrackView, "Highlight the next hierarchy row (Down Arrow).";
    MoveHighlightUp => "Move Highlight Up", TrackView, "Highlight the previous hierarchy row (Up Arrow).";
    MoveKeys => "Move Keys", TrackView, "Move Keys mode (M).";
    MoveKeysHorizontal => "Move Keys Horizontal", TrackView, "Move Keys constrained to time.";
    MoveKeysVertical => "Move Keys Vertical", TrackView, "Move Keys constrained to value.";
    MoveObjectDown => "Move Object Down", TrackView, "Move the highlighted object down in the hierarchy.";
    MoveObjectUp => "Move Object Up", TrackView, "Move the highlighted object up in the hierarchy.";
    NudgeKeysLeft => "Nudge Keys Left", TrackView, "Move the selected keys one frame earlier (Left Arrow).";
    NudgeKeysRight => "Nudge Keys Right", TrackView, "Move the selected keys one frame later (Right Arrow).";
    PanTrackView => "Pan (Track View)", TrackView, "Pan mode for the key window (Ctrl+P).";
    ParameterCurveOutOfRangeTypes => "Parameter Curve Out-of-Range Types", TrackView, "Open the out-of-range types dialog for the highlighted tracks.";
    PasteController => "Paste Controller", TrackView, "Paste the copied controller onto highlighted tracks of its type (Ctrl+V).";
    PasteTime => "Paste Time", TrackView, "Dope Sheet: paste the copied time at the time selection (absolute).";
    PropertiesTrackView => "Properties", TrackView, "Open Key Info for the selected keys.";
    RegionKeysTool => "Region Keys Tool", TrackView, "Region Tool: a rectangle that moves or scales the enclosed keys.";
    ReverseTime => "Reverse Time", TrackView, "Dope Sheet: reverse the keys inside the time selection.";
    ScaleKeys => "Scale Keys", TrackView, "Scale Keys - Time mode (about the time slider).";
    ScaleTime => "Scale Time", TrackView, "Dope Sheet: Scale Time mode (the block scales from its start).";
    ScaleValues => "Scale Values", TrackView, "Scale Values mode (about the scale origin line).";
    ScrollDown => "Scroll Down", TrackView, "Scroll the hierarchy down (Ctrl+Down Arrow).";
    ScrollUp => "Scroll Up", TrackView, "Scroll the hierarchy up (Ctrl+Up Arrow).";
    SelectAllTrackView => "Select All (Track View)", TrackView, "Highlight every visible hierarchy item.";
    SelectChildrenTrackView => "Select Children (Track View)", TrackView, "Highlight the children of the highlighted items.";
    SelectInvertTrackView => "Select Invert (Track View)", TrackView, "Invert the hierarchy highlight.";
    SelectNoneTrackView => "Select None (Track View)", TrackView, "Clear the hierarchy highlight.";
    SelectTime => "Select Time", TrackView, "Dope Sheet: Select Time mode.";
    SetTangentsToAuto => "Set Tangents to Auto", TrackView, "Selected keys: Auto tangents.";
    SetTangentsToFast => "Set Tangents to Fast", TrackView, "Selected keys: Fast tangents.";
    SetTangentsToLinear => "Set Tangents to Linear", TrackView, "Selected keys: Linear tangents.";
    SetTangentsToSlow => "Set Tangents to Slow", TrackView, "Selected keys: Slow tangents.";
    SetTangentsToSmooth => "Set Tangents to Smooth", TrackView, "Selected keys: Smooth tangents.";
    SetTangentsToSpline => "Set Tangents to Spline", TrackView, "Selected keys: Custom (spline) tangents with editable handles.";
    SetTangentsToStepped => "Set Tangents to Stepped", TrackView, "Selected keys: Step tangents.";
    ShowKeysOnFrozenCurves => "Show Keys on Frozen Curves", TrackView, "Draw key markers on frozen curves.";
    ShowSelectedKeyStats => "Show Selected Key Stats", TrackView, "Draw frame and value next to each selected key.";
    ShowTangentsToggle => "Show Tangents Toggle", TrackView, "Show or hide the tangent handles.";
    SimplifyCurve => "Simplify Curve", TrackView, "Open Reduce Keys for the highlighted tracks.";
    SlideKeys => "Slide Keys", TrackView, "Slide Keys mode: the selection and every key toward the drag move.";
    SnapFrames => "Snap Frames", TrackView, "Moved and scaled keys land on whole frames (S).";
    TrackViewUtilities => "Track View Utilities", TrackView, "Open Track View Utilities.";
    UnifyTangents => "Unify Tangents", TrackView, "Rejoin the broken handles of the selected keys.";
    UnlockedAttributesToggle => "Unlocked Attributes Toggle", TrackView, "Show only unlocked tracks (as Filter - Unlocked Attributes Toggle).";
    ViewAllTangents => "View All Tangents", TrackView, "Show the handles of every key, not only the selected ones.";
    Zoom => "Zoom", TrackView, "Zoom mode: time and value (Alt+Z).";
    ZoomRegion => "Zoom Region", TrackView, "Zoom Region mode (Ctrl+W).";
    ZoomSelectedObject => "Zoom Selected Object", TrackView, "Scroll the hierarchy to the selected object.";
    ZoomTime => "Zoom Time", TrackView, "Zoom mode: time only.";
    ZoomValues => "Zoom Values", TrackView, "Zoom mode: values only (Curve Editor).";
    ApplyEaseCurve => "Apply Ease Curve", TrackView, "Curves > Apply Ease Curve: add a time-warping Ease Curve to the highlighted tracks.";
    ApplyMultiplierCurve => "Apply Multiplier Curve", TrackView, "Curves > Apply Multiplier Curve: add a value-scaling Multiplier Curve to the highlighted tracks.";
    DeleteEaseMultiplierCurve => "Delete Ease/Multiplier Curve", TrackView, "Curves > Delete Ease/Multiplier Curve: remove Ease and Multiplier curves from the highlighted tracks.";
    EaseCurveOutOfRangeTypes => "Ease Curve Out-of-Range Types", TrackView, "Curves > Ease Curve Out-of-Range Types: open Out-of-Range Types for the highlighted tracks' Ease Curves.";
    MultiplierCurveOutOfRangeTypes => "Multiplier Curve Out-of-Range Types", TrackView, "Curves > Multiplier Curve Out-of-Range Types: open Out-of-Range Types for the highlighted tracks' Multiplier Curves.";
    EaseMultiplierCurveEnableToggle => "Ease/Multiplier Curve Enable Toggle", TrackView, "Curves > On/Off Ease/Multiplier Curve: toggle Ease and Multiplier Curves on the highlighted tracks.";
    EaseIn => "Ease In", TrackView, "Set the selected keys' In tangent to Slow (ease in).";
    EaseOut => "Ease Out", TrackView, "Set the selected keys' Out tangent to Slow (ease out).";
    Linear => "Linear", TrackView, "Set the selected keys' In and Out tangents to Linear.";
    RetimeTool => "Retime Tool", TrackView, "Retime Tool mode: scale or shift timing on the active curve.";
    RetimeAllTool => "Retime All Tool", TrackView, "Retime All Tool mode: retime all visible tracks together.";
    RetimeMoveLeft => "Retime Move Left", TrackView, "Move the selected keys (or keys from the current frame) one frame earlier.";
    RetimeMoveRight => "Retime Move Right", TrackView, "Move the selected keys (or keys from the current frame) one frame later.";
    AutoExpandUnlocked => "Auto Expand - Unlocked", TrackView, "Options > Auto Expand > Unlocked.";
    AutoExpandLimits => "Auto Expand Limits", TrackView, "Options > Auto Expand > Limits.";
    CopyLimitOnly => "Copy Limit Only", TrackView, "Controller > Limit > Copy Limit Only: copy the highlighted track's upper and lower limits.";
    PasteLimitOnly => "Paste Limit Only", TrackView, "Controller > Limit > Paste Limit Only: paste the copied limits onto the highlighted tracks.";
    RemoveLimit => "Remove Limit", TrackView, "Controller > Limit > Remove Limit: clear upper and lower limits on the highlighted tracks.";
    SetLowerLimit => "Set Lower Limit", TrackView, "Controller > Limit > Set Lower Limit: set the lower limit of the highlighted tracks to their current value.";
    SetUpperLimit => "Set Upper Limit", TrackView, "Controller > Limit > Set Upper Limit: set the upper limit of the highlighted tracks to their current value.";
    ToggleLimit => "Toggle Limit", TrackView, "Controller > Limit > Toggle Limit: enable or disable limits on the highlighted tracks.";
    FilterActiveLayerToggle => "Filter - Active Layer Toggle", TrackView, "Show only objects on the active layer.";
    PositionRangesMode => "Position Ranges Mode", TrackView, "Dope Sheet > Position Ranges: decouple range bars from the keys.";
    RespectAnimationRange => "Respect Animation Range", TrackView, "Controller > Respect Animation Range: clamp track evaluation to its animation range.";
    IgnoreAnimationRange => "Ignore Animation Range", TrackView, "Controller > Ignore Animation Range: evaluate the track across all time.";
    // --- Track View window and agent API ---
    TrackViewFloater => "Track View Floater", MainUI, "Open the Track View (Curve Editor).";
    OpenCurveEditor => "Open Curve Editor", Loom, "Graph Editors > Track View - Curve Editor.";
    NewTrackView => "New Track View", MainUI, "Graph Editors > New Track View: a Track View with its default settings (Untitled n).";
    SaveTrackView => "Save Track View", Loom, "Track View name field + Enter: keep this Track View's settings under `name` (Graph Editors > Saved Track Views lists it)." { name: String };
    OpenSavedTrackView => "Open Saved Track View", Loom, "Graph Editors > Saved Track Views: open the Track View saved as `name`." { name: String };
    DeleteTrackView => "Delete Track View", Loom, "Graph Editors > Delete Track View: forget the Track View saved as `name`." { name: String };
    OpenDopeSheet => "Open Dope Sheet", Loom, "Graph Editors > Track View - Dope Sheet.";
    CloseTrackView => "Close Track View", Loom, "Close the Track View window.";
    TrackViewHighlight => "Track View Highlight", Loom, "Highlight hierarchy items by id: \"12\" (object), \"12:Transform\" (group), \"12:Position\" (track by name), \"12:note:0\"." { items: Vec<String>, op: SelectOp };
    TrackViewSelectKeys => "Track View Select Keys", Loom, "Select keys by node, track name, component (0 X, 1 Y, 2 Z) and frame." { keys: Vec<crate::track_view::KeyArg>, op: SelectOp };
    TrackViewSelectKeysInRange => "Track View Select Keys In Range", Loom, "Region-select the highlighted tracks' keys between two frames (and values)." { start: f32, end: f32, low: Option<f32>, high: Option<f32>, op: SelectOp };
    TrackViewInsertKey => "Track View Insert Key", Loom, "Insert Keys: a key on a track at a frame (value defaults to the curve's)." { id: u64, track: String, time: f32, value: Option<f32>, comp: Option<u32> };
    TrackViewMoveKeys => "Track View Move Keys", Loom, "Move the selected keys by frames / value (Snap Frames, Soft Selection apply)." { dt: f32, dv: f32 };
    TrackViewSlideKeys => "Track View Slide Keys", Loom, "Slide the selected keys and every key toward the move." { dt: f32 };
    TrackViewScaleKeys => "Track View Scale Keys", Loom, "Scale the selected keys in time about `origin` (default the time slider)." { factor: f32, origin: Option<f32> };
    TrackViewScaleValues => "Track View Scale Values", Loom, "Scale the selected keys' values about `origin`." { factor: f32, origin: f32 };
    TrackViewDeleteKeys => "Track View Delete Keys", Loom, "Delete the selected keys (Delete).";
    TrackViewSetTangents => "Track View Set Tangents", Loom, "Set the selected keys' tangents; `side` \"in\", \"out\" or both." { tangent: loom_scene::anim::TangentType, side: Option<String> };
    TrackViewSetKeyValues => "Track View Set Key Values", Loom, "Key Stats / Current Value Editor: type the selected keys' time and value, absolute or relative." { time: Option<f32>, value: Option<f32>, relative: Option<bool> };
    TrackViewSetKeyInfo => "Track View Set Key Info", Loom, "Key Info (Basic / Advanced): tangent types and slopes, TCB tension / continuity / bias / ease (0-50)." { in_type: Option<loom_scene::anim::TangentType>, out_type: Option<loom_scene::anim::TangentType>, in_tan: Option<f32>, out_tan: Option<f32>, tension: Option<f32>, continuity: Option<f32>, bias: Option<f32>, ease_to: Option<f32>, ease_from: Option<f32> };
    TrackViewNormalizeTime => "Track View Normalize Time", Loom, "Key Info > Advanced > Normalize Time: space the selected keys of each track evenly between the first and last.";
    TrackViewSetConstantVelocity => "Track View Set Constant Velocity", Loom, "Key Info > Advanced > Constant Velocity of the selected keys." { on: bool };
    TrackViewSetOrt => "Track View Set Out-of-Range Types", Loom, "Parameter Curve Out-of-Range Types of the highlighted tracks." { before: loom_scene::anim::Ort, after: loom_scene::anim::Ort };
    TrackViewReduceKeys => "Track View Reduce Keys", Loom, "Reduce Keys on the highlighted tracks within `threshold`." { threshold: f32 };
    TrackViewDrawCurve => "Track View Draw Curve", Loom, "Draw Curves: keys along [frame, value] points, replacing the keys in that span." { id: u64, track: String, comp: u32, points: Vec<[f32; 2]> };
    TrackViewSelectTime => "Track View Select Time", Loom, "Dope Sheet: select a block of time." { start: f32, end: f32 };
    TrackViewInsertTime => "Track View Insert Time", Loom, "Insert `amount` frames at `at` in the highlighted tracks." { at: f32, amount: f32 };
    TrackViewScaleTime => "Track View Scale Time", Loom, "Scale the time selection from its start; later keys follow." { factor: f32 };
    TrackViewDeleteTime => "Track View Delete Time", Loom, "Delete the time selection and its keys (later keys move back).";
    TrackViewPasteTime => "Track View Paste Time", Loom, "Paste copied time at `at`, Absolute or Relative." { at: Option<f32>, relative: Option<bool> };
    TrackViewMoveRange => "Track View Move Range", Loom, "Edit Ranges: move the highlighted tracks' range bars (all their keys)." { dt: f32 };
    TrackViewScaleRange => "Track View Scale Range", Loom, "Edit Ranges: scale the highlighted tracks' range bars about `origin`." { factor: f32, origin: f32 };
    AddNoteKey => "Add Note Key", Loom, "A note key on a note track." { note: u32, time: f32, text: String };
    SetNoteKey => "Set Note Key", Loom, "Notes dialog: a note key's text, time or Lock Key." { note: u32, index: u32, text: Option<String>, time: Option<f32>, locked: Option<bool> };
    DeleteNoteKey => "Delete Note Key", Loom, "Delete a note key." { note: u32, index: u32 };
    TrackSetCreate => "Track Set Create", Loom, "Store the highlighted tracks as a named track set." { name: String };
    TrackSetDelete => "Track Set Delete", Loom, "Delete a track set." { name: String };
    TrackSetSelect => "Track Set Select", Loom, "Highlight a track set's tracks (Add / Subtract like Ctrl / Alt)." { name: String, op: SelectOp };
    TrackSetAddHighlighted => "Track Set Add Highlighted", Loom, "Track Sets Editor: add the highlighted tracks to a set." { name: String };
    TrackSetRemoveHighlighted => "Track Set Remove Highlighted", Loom, "Track Sets Editor: remove the highlighted tracks from a set." { name: String };
    TrackViewFilter => "Track View Filter", Loom, "Filters dialog: Transforms, Base Objects, Modified Objects, Note Tracks, Visibility Tracks, Controller Types, Animated Tracks, Selected Objects, Selected Tracks, Visible Objects, Keyable Tracks, Unlocked Attributes." { name: String, on: bool };
    TrackViewOption => "Track View Option", Loom, "Options menu: Interactive Update, Sync Cursor Time, Manual Navigation, Hide / Show Non-Selected Curves, Use Soft Select, Auto Expand Animated / Keyable, Modify Subtree." { name: String, on: bool };
    TrackViewSoftSelection => "Track View Soft Selection", Loom, "Soft Selection Settings: Soft, Range (frames), Falloff." { soft: Option<bool>, range: Option<f32>, falloff: Option<f32> };
    TrackViewSetView => "Track View Set View", Loom, "The key window's visible time and value range." { start: f32, end: f32, low: f32, high: f32 };
    RandomizeKeys => "Randomize Keys", Loom, "Track View Utilities > Randomize Keys: random +/- time and value offsets of the selected keys." { time: f32, value: f32, seed: u32 };
    CreateOutOfRangeKeys => "Create Out of Range Keys", Loom, "Track View Utilities: bake the out-of-range motion of the highlighted tracks into keys." { before: i32, after: i32, samples: u32 };
    SelectKeysByTime => "Select Keys By Time", Loom, "Track View Utilities: select the highlighted tracks' keys between two frames." { start: f32, end: f32, clear: bool };
    EulerFilter => "Euler Filter", Loom, "Track View Utilities: remove ±360° flips from the highlighted Euler rotation tracks." { start: Option<i32>, end: Option<i32> };
    CollapseController => "Collapse Controller", Loom, "Controller > Collapse: bake the highlighted tracks to keys every `samples` frames." { start: Option<i32>, end: Option<i32>, samples: Option<u32> };
    ViewportShadowsToggle => "Viewport Shadows Toggle", MainUI, "Lighting and Shadows > Shadows: the active shaded view draws the shadow of its first spot or directional scene light.";
    SetViewportShadows => "Set Viewport Shadows", Loom, "Viewport Configuration > Lighting and Shadows: Shadows on/off, Hard / Soft and Shadow Intensity (0-1) of the active view (omitted ones stay)." { on: Option<bool>, soft: Option<bool>, intensity: Option<f32> };
    SetViewportAmbientOcclusion => "Set Viewport Ambient Occlusion", Loom, "Viewport Configuration > Lighting and Shadows > Ambient Occlusion of the active view: on/off, Radius (world units), Intensity (0-1); omitted ones stay." { on: Option<bool>, radius: Option<f32>, intensity: Option<f32> };
    ViewportAmbientOcclusionToggle => "Viewport Ambient Occlusion Toggle", MainUI, "Lighting and Shadows > Ambient Occlusion: the active shaded view darkens creases and contacts.";
    XViewTest => "xView Test", MainUI, "Views > xView: run the mesh check `test` (Face Orientation, Overlapping Faces, Open Edges, Multiple Edges, Isolated Vertices, Overlapping Vertices, T-Vertices, Missing UVW Coordinates, Flipped UVW Faces, Overlapped UVW Faces) on the selected Editable Poly / Mesh objects; null turns xView off. Returns the result." { test: Option<String> };
    XViewSelectResults => "xView Select Results", MainUI, "xView > Select Results: the flagged sub-objects become the sub-object selection (at their level).";
    XViewOption => "xView Option", Loom, "xView > See-Through, Auto Update, Display On Top: on / off." { name: String, on: bool };
    XViewConfigure => "xView Configure", MainUI, "xView > Configure: the dialog with the active test's Tolerance (Overlapping Vertices / Faces).";
    XViewTolerance => "xView Tolerance", Loom, "xView > Configure: the Tolerance (world units) of Overlapping Vertices / Overlapping Faces." { value: f32 };
    ShowGhostingToggle => "Show Ghosting Toggle", MainUI, "Views > Show Ghosting: wireframe copies of the selected objects at frames before (yellow) and/or after (cyan) the current one (Preferences > Viewports > Ghosting).";
    ShowKeyTimesToggle => "Show Key Times Toggle", MainUI, "Views > Show Key Times: frame numbers beside the key points of the shown trajectories.";
    ShowDependenciesToggle => "Show Dependencies Toggle", MainUI, "Views > Show Dependencies: with the Modify panel open, the objects that share the edited object's base object or its current modifier (instances, references) show magenta.";
    SetUtilityButtons => "Set Utility Buttons", Loom, "Configure Button Sets > OK: the utilities the Utilities panel shows as buttons, in order (unknown names are dropped)." { names: Vec<String> };
    SaveUtilityButtonSet => "Save Utility Button Set", Loom, "Configure Button Sets > Save: keep the buttons `names` as the button set `name` (kept in the settings; a set of that name is replaced) and show it on the Utilities panel." { name: String, names: Vec<String> };
    DeleteUtilityButtonSet => "Delete Utility Button Set", Loom, "Configure Button Sets > Delete: remove the saved button set `name` (not undoable); the Utilities panel goes back to the Default set when it showed it." { name: String };
    UseUtilityButtonSet => "Use Utility Button Set", Loom, "Utilities panel > Sets: show the button set `name` (Default: the built-in set)." { name: String };
    TrackBarShowFrameNumbersToggle => "Track Bar Show Frame Numbers Toggle", Loom, "Track bar right-click > Configure > Show Frame Numbers: the frame numbers along the track bar on / off.";
    TrackBarKeyableOnlyToggle => "Track Bar Keyable Tracks Only Toggle", Loom, "Track bar right-click > Filter > Keyable Tracks Only: keys of tracks Track View made not keyable are left off the track bar.";
    TrackBarCollectorKeysToggle => "Track Bar Parameter Collector Keys Toggle", Loom, "Track bar right-click > Filter > Parameter Collector Keys: off, the Parameter Collector's Show / Isolate Keys in Track Bar options leave the track bar alone (it shows the selection's keys).";
    TrackBarListActiveOnlyToggle => "Track Bar List Controller Active Only Toggle", Loom, "Track bar right-click > Filter > List Controller – Active Only: of a List controller the track bar shows only the active entry's keys.";
    TrackBarListHideWeightsToggle => "Track Bar List Controller Hide Weights Toggle", Loom, "Track bar right-click > Filter > List Controller – Hide Weights: a List controller's weight keys stay off the track bar.";
    TrackBarLayerActiveOnlyToggle => "Track Bar Layer Controller Active Only Toggle", Loom, "Track bar right-click > Filter > Layer Controller – Active Only: of an object with animation layers the track bar shows only the active layer's keys.";
    TrackBarLayerHideWeightsToggle => "Track Bar Layer Controller Hide Weights Toggle", Loom, "Track bar right-click > Filter > Layer Controller – Hide Weights: the animation layers' weight keys stay off the track bar.";
    TrackBarShowSelectionRangeToggle => "Track Bar Show Selection Range Toggle", Loom, "Track bar right-click > Configure > Show Selection Range: with several keys selected, a bar under the track bar spans them; dragging its ends scales them, its middle moves them.";
    TrackBarSnapToFramesToggle => "Track Bar Snap to Frames Toggle", Loom, "Track bar right-click > Configure > Snap to Frames: keys moved on the track bar land on whole frames; off, they can sit between frames.";
    RescaleKeysInTime => "Rescale Keys In Time", Loom, "Track bar selection range drag: the keys the track bar shows at `frames` spread from their first to their last time over `start`..`end`, on whole frames while Snap to Frames is on; keys they land on are replaced. One undo step." { frames: Vec<f32>, start: f32, end: f32 };
    SetTrackBarFilter => "Set Track Bar Filter", Loom, "Track bar right-click > Filter: All Keys, All Transform Keys, Current Transform, Object, Material." { filter: crate::anim_cmds::TrackBarFilter };
    ShowTrackBarToggle => "Show Track Bar Toggle", MainUI, "Show or hide the track bar under the time slider.";
    ShowTrajectoriesToggle => "Show Trajectories Toggle", MainUI, "Draw the selection's motion paths in the viewports.";
    ToggleLimits => "Toggle Limits", MainUI, "Animation > Toggle Limits: every track with a limit in the scene; all on turns them off, otherwise they all turn on.";
    DeleteSelectedAnimation => "Delete Selected Animation", MainUI, "Animation > Delete Selected Animation: every animated track of the selection becomes a constant at the current frame.";
    StartConstraintPick => "Start Constraint Pick", Loom, "Animation > Constraints > … / Motion panel Add Target: the next clicked object becomes the target (Path, Position, Attachment, LookAt, Orientation or Link Constraint)." { kind: String };
    TrajectoryConvertTo => "Trajectory Convert To", Loom, "Motion > Trajectories > Convert To: a spline through the selection's path, one knot per sample." { start: Option<i32>, end: Option<i32>, samples: Option<u32> };
    TrajectoryConvertFrom => "Trajectory Convert From", Loom, "Motion > Trajectories > Convert From: position keys for the selection from a spline." { shape: u64, start: Option<i32>, end: Option<i32>, samples: Option<u32> };
    TrajectoryCollapse => "Trajectory Collapse", Loom, "Motion > Trajectories > Collapse: bake the selection's transform (constraints, controllers) to keys." { start: Option<i32>, end: Option<i32>, samples: Option<u32>, position: Option<bool>, rotation: Option<bool>, scale: Option<bool> };
    TrajectorySubObjectKeys => "Trajectory Sub-Object Keys", Loom, "Motion > Trajectories > Sub-Object Keys: edit position keys on the drawn path.";
    TrajectorySelectKeys => "Trajectory Select Keys", Loom, "Sub-Object Keys: select trajectory keys by frame." { frames: Vec<i32>, op: SelectOp };
    TrajectoryMoveKeys => "Trajectory Move Keys", Loom, "Sub-Object Keys: move the selected trajectory keys by a world offset." { delta: [f32; 3] };
    // --- Edit Normals (chart group "Edit Normals") ---
    AverageMode => "Average Mode", EditNormals, "Edit Normals > Average: Use Threshold toggle.";
    AverageNormals => "Average Normals", EditNormals, "Edit Normals > Average Selected: the selected normals take their mean direction.";
    BreakNormals => "Break Normals", EditNormals, "Edit Normals > Break: each corner of the selected normals gets its own normal (B).";
    CopyNormal => "Copy Normal", EditNormals, "Edit Normals > Copy Value (Ctrl+C).";
    EdgeLevelEditNormals => "Edge Level (Edit Normals)", EditNormals, "Edit Normals > Select By Edge (Ctrl+3).";
    FaceLevelEditNormals => "Face Level (Edit Normals)", EditNormals, "Edit Normals > Select By Face (Ctrl+4).";
    MakeExplicit => "Make Explicit", EditNormals, "Edit Normals > Make Explicit: the selected normals keep their direction (E).";
    NormalLevel => "Normal Level", EditNormals, "Edit Normals > Normal sub-object level, Select By Normal (Ctrl+1).";
    ObjectLevelEditNormals => "Object Level (Edit Normals)", EditNormals, "Edit Normals: leave the Normal level (Ctrl+0).";
    PasteNormal => "Paste Normal", EditNormals, "Edit Normals > Paste Value onto the selected normals (Ctrl+V).";
    ResetNormals => "Reset Normals", EditNormals, "Edit Normals > Reset: the selected normals follow the smoothing groups again (R).";
    SpecifyNormals => "Specify Normals", EditNormals, "Edit Normals > Specify: the selected normals average only their own faces (S).";
    UnifyNormals => "Unify Normals", EditNormals, "Edit Normals > Unify: the selected normals at each vertex become one (U).";
    VertexLevelEditNormals => "Vertex Level (Edit Normals)", EditNormals, "Edit Normals > Select By Vertex (Ctrl+2).";
    EditNormalsSelect => "Edit Normals Select", Loom, "Edit Normals: select normals by id under Select By (normal ids, vertex ids, edge ids or face ids)." { ids: Vec<u32>, op: SelectOp };
    EditNormalsSelectBy => "Edit Normals Select By", Loom, "Edit Normals > Select By: 0 Normal, 1 Vertex, 2 Edge, 3 Face." { level: u32 };
    EditNormalsSetNormal => "Edit Normals Set Normal", Loom, "Edit Normals: the selected normals point along `direction` (explicit)." { direction: [f32; 3] };
    EditNormalsRotate => "Edit Normals Rotate", Loom, "Edit Normals: rotate the selected normals about a world axis (explicit)." { axis: [f32; 3], degrees: f32 };
    SplineSelectSet => "Spline Select Set", Loom, "Spline Select: select knots (level 1, flat index), segments (2) or splines (3) of the active Spline Select entry." { level: u32, ids: Vec<u32>, op: SelectOp };
    BindSpline => "Bind (Spline)", MainUI, "Editable Spline > Bind: click a segment; the selected end vertices sit on its middle and follow it.";
    UnbindSpline => "Unbind (Spline)", MainUI, "Editable Spline > Unbind: the selected vertices are free again.";
    TrimSpline => "Trim (Spline)", MainUI, "Editable Spline > Trim: click a piece of a spline to cut it back to the crossings.";
    ExtendSpline => "Extend (Spline)", MainUI, "Editable Spline > Extend: click near an open end to lengthen it to the next spline it meets.";
    CrossInsertSpline => "Cross Insert (Spline)", MainUI, "Editable Spline > Cross Insert: click where two splines cross to add a vertex on both.";
    EditSoftSelection => "Edit Soft Selection", MainUI, "Soft Selection > Edit: drag in the viewport to set Falloff (Ctrl: Pinch, Shift: Bubble).";
    SplineTrim => "Spline Trim", Loom, "Editable Spline: trim the piece nearest `point` (world) back to its crossings." { point: [f32; 3] };
    SplineExtend => "Spline Extend", Loom, "Editable Spline: extend the open end nearest `point` (world) to the next spline it meets." { point: [f32; 3] };
    SplineCrossInsert => "Spline Cross Insert", Loom, "Editable Spline: a vertex on both splines where they cross within `threshold` height: the crossing nearest world `point`, or every crossing when `point` is absent." { threshold: f32, point: Option<[f32; 3]> };
    SplineBind => "Spline Bind", Loom, "Editable Spline: bind end vertex `knot` (flat) to segment `segment` (flat)." { knot: u32, segment: u32 };
    SplineCrossSection => "Spline Cross Section", Loom, "Editable Spline > Cross Section: splines through the vertices of the listed splines in order (kind 0 Linear, 1 Smooth, 2 Bezier, 3 Bezier Corner)." { splines: Vec<u32>, kind: u32 };
    SplineTangentCopy => "Spline Tangent Copy", Loom, "Editable Spline > Tangent Copy: copy the in (side_in) or out handle of flat knot `knot`." { knot: u32, side_in: bool };
    SplineTangentPaste => "Spline Tangent Paste", Loom, "Editable Spline > Tangent Paste: paste the copied handle's angle onto flat knot `knot` (`length` = Paste Length: its length too)." { knot: u32, side_in: bool, length: bool };
    HsdsSubdivide => "HSDS Subdivide", Loom, "HSDS > Subdivide: the polygons `faces` of the finest level (null = the current polygon selection) split into a new level." { faces: Option<Vec<u32>> };
    HsdsAdaptiveSubdivide => "HSDS Adaptive Subdivide", Loom, "HSDS > Adaptive Subdivision: up to `max_level` new levels, each splitting the polygons with an edge sharper than `max_angle` degrees." { max_level: u32, max_angle: f32 };
    HsdsSelectLevel => "HSDS Select Level", Loom, "HSDS > level of detail list: edit level `level` (0 = Base Level); the sub-object levels pick on its polygons." { level: u32 };
    HsdsDisplay => "HSDS Display", Loom, "HSDS > Display next to a level: the result shows only up to `level` (0 = Base Level; the finest level shows every level)." { level: u32 };
    PointCacheRecord => "Point Cache Record", Loom, "Point Cache > Record: the stack below entry `index` from frame `start` to `end` into the .pc2 file `path` (world positions for the WSM), then plays it." { index: u32, path: String, start: i32, end: i32 };
    PointCacheLoad => "Point Cache Load", Loom, "Point Cache > Load: play back the .pc2 file `path` on entry `index`." { index: u32, path: String };
    PointCacheUnload => "Point Cache Unload", Loom, "Point Cache > Unload: entry `index` stops playing its file." { index: u32 };
    SplineIkControlCreateHelpers => "Spline IK Control Create Helpers", Loom, "Spline IK Control > Create Helpers: a Point helper at every knot, linked by Link Types; the knots follow them.";
    FilletChamferApply => "Fillet/Chamfer Apply", Loom, "Fillet/Chamfer modifier: fillet (Radius) or chamfer (Distance) its selected vertices." { fillet: bool };
    TrimExtendPick => "Trim/Extend Pick", Loom, "Trim/Extend modifier: trim (or `extend`) the spline piece nearest `point` (world)." { point: [f32; 3], extend: bool };
    AssignController => "Assign Track Controller", Loom, "Assign Controller on one track (`track` = its name, e.g. \"Position\", \"Height\", \"Bend / Angle\"): Position XYZ, Bezier / TCB / Linear / Noise Position, Position List, Path / Position Constraint, Attachment; Euler XYZ, TCB Rotation, LookAt / Orientation Constraint…; Bezier / TCB / Linear / Noise Float, Float List." { id: u64, track: String, controller: String };
    CreateRingArray => "Create Ring Array", Loom, "Create > Systems > Ring Array: a Dummy at `position` with four boxes evenly spaced on a ring of `radius` around it (each box's position controller keeps it on the ring)." { position: [f32; 3], radius: f32 };
    SetRingArray => "Set Ring Array", Loom, "Ring Array (Motion panel of a box, or the dummy): Radius, Amplitude, Cycles, Phase (animatable with Auto Key) or Number (boxes added / removed)." { id: u64, name: String, value: f64 };
    ControllerProperties => "Controller Properties", Loom, "Open the properties dialog of a track's Expression, Noise, Spring, Audio or List controller." { id: u64, track: String };
    ExpressionCreateVariable => "Expression Create Variable", Loom, "Expression controller > Create: a scalar (or `vector`) variable named `name`." { id: u64, track: String, name: String, vector: bool };
    ExpressionDeleteVariable => "Expression Delete Variable", Loom, "Expression controller > Delete: remove variable `name`." { id: u64, track: String, name: String };
    ExpressionRenameVariable => "Expression Rename Variable", Loom, "Expression controller > Rename: variable `name` becomes `new_name`." { id: u64, track: String, name: String, new_name: String };
    ExpressionAssignConstant => "Expression Assign Constant", Loom, "Expression controller > Assign To Constant: variable `name` holds `value` (a scalar uses the first component)." { id: u64, track: String, name: String, value: [f32; 3] };
    ExpressionAssignController => "Expression Assign Controller", Loom, "Expression controller > Assign To Controller: variable `name` reads track `source_track` of node `source_id`." { id: u64, track: String, name: String, source_id: u64, source_track: String };
    ExpressionSetTickOffset => "Expression Tick Offset", Loom, "Expression controller > Tick Offset of variable `name` (4800 ticks a second)." { id: u64, track: String, name: String, ticks: i32 };
    ExpressionSet => "Expression Evaluate", Loom, "Expression controller > Evaluate: set the `expression` (checked; a syntax error is refused) and/or the `description`." { id: u64, track: String, expression: Option<String>, description: Option<String> };
    ExpressionSave => "Expression Save", Loom, "Expression controller > Save: write the expression text to an .xpr file." { id: u64, track: String, path: String };
    ExpressionLoad => "Expression Load", Loom, "Expression controller > Load: read the expression text from an .xpr file (variables are not part of it)." { id: u64, track: String, path: String };
    ExpressionFileDialog => "Expression File Dialog", Loom, "Expression controller > Save / Load: pick the .xpr file." { save: bool };
    NoiseSetParameter => "Noise Set Parameter", Loom, "Noise controller: Seed, Frequency, Strength / >0 (component `index`), Ramp In, Ramp Out, Fractal Noise, Roughness." { id: u64, track: String, name: String, value: f64, index: Option<u32> };
    SpringSetParameter => "Spring Set Parameter", Loom, "Spring controller: Mass, Drag, Tension / Dampening (spring `index`, 0 = Self Influence; `relative` adds), Start Frame, Iterations, X / Y / Z Effect." { id: u64, track: String, name: String, value: f64, index: Option<u32>, relative: Option<bool> };
    SpringAddSpring => "Spring Add", Loom, "Spring controller > Springs > Add: object `source_id`'s motion acts as a spring." { id: u64, track: String, source_id: u64 };
    SpringRemoveSpring => "Spring Remove", Loom, "Spring controller > Springs > Remove spring `index` (1 = the first added; Self Influence stays)." { id: u64, track: String, index: u32 };
    SpringPickSprings => "Spring Pick Springs", Loom, "Spring controller > Springs > Add: toggle picking spring objects in the viewports.";
    AudioSetParameter => "Audio Set Parameter", Loom, "Audio controller: Absolute Value, Threshold, Oversampling, Base / Target (component `index`), Channel (0 Left, 1 Right, 2 Mix)." { id: u64, track: String, name: String, value: f64, index: Option<u32> };
    AudioChooseSound => "Audio Choose Sound", Loom, "Audio controller > Choose Sound: the WAV file at `path` (none = Remove Sound)." { id: u64, track: String, path: Option<String> };
    AudioSoundDialog => "Audio Sound Dialog", Loom, "Audio controller > Choose Sound: pick the WAV file.";
    ListAddController => "List Add Controller", Loom, "List controller: add a controller of type `controller` to the Available slot." { id: u64, track: String, controller: String };
    ListSetWeight => "List Set Weight", Loom, "List controller: an entry's weight (percent)." { id: u64, track: String, index: u32, weight: f32 };
    ListSetActive => "List Set Active", Loom, "List controller: Set Active — the entry interactive edits go to (the list keeps its order)." { id: u64, track: String, index: u32 };
    ListRenameController => "List Rename Controller", Loom, "List controller: the name field — rename entry `index`." { id: u64, track: String, index: u32, name: String };
    ListCutController => "List Cut Controller", Loom, "List controller > Cut: take entry `index` out into the controller clipboard (the last entry stays)." { id: u64, track: String, index: u32 };
    ListPasteController => "List Paste Controller", Loom, "List controller > Paste: the cut entry goes in above entry `index`; the clipboard is empty after." { id: u64, track: String, index: u32 };
    ListSetOption => "List Set Option", Loom, "List controller: Average Weights (Position and Scale Lists: the weighted sum divided by the sum of the weights) or Pose to Pose (Rotation Lists: each entry blends from the result above it to its own pose by its weight) on or off." { id: u64, track: String, option: String, on: bool };
    ListDeleteController => "List Delete Controller", Loom, "List controller: delete an entry (the last one stays)." { id: u64, track: String, index: u32 };
    PathConstraint => "Path Constraint", Loom, "Animation > Constraints > Path Constraint: the selection follows the shape `target` (% Along Path keyed 0 → 100 over the active segment; another path adds a weighted target)." { target: u64 };
    PositionConstraint => "Position Constraint", Loom, "Animation > Constraints > Position Constraint: add `target` (weight 50) to the selection's position targets." { target: u64 };
    SurfaceConstraint => "Surface Constraint", Loom, "Animation > Constraints > Surface Constraint: the selection moves on the surface of `target` (a Sphere, Cylinder, Torus, Plane or Quad Patch) at U / V Position." { target: u64 };
    AttachmentConstraint => "Attachment Constraint", Loom, "Animation > Constraints > Attachment Constraint: stick the selection to face `face` of `target` at barycentric A, B (Align to Surface on)." { target: u64, face: Option<u32>, a: Option<f32>, b: Option<f32> };
    LookAtConstraint => "LookAt Constraint", Loom, "Animation > Constraints > LookAt Constraint: aim the selection's X axis at `target` (more targets blend by weight)." { target: u64 };
    OrientationConstraint => "Orientation Constraint", Loom, "Animation > Constraints > Orientation Constraint: add `target` to the selection's orientation targets." { target: u64 };
    LinkConstraint => "Link Constraint", Loom, "Link Constraint > Add Link at the current frame: from here on the selection hangs from `target` (none = Link to World)." { target: Option<u64> };
    SetConstraintParameter => "Set Constraint Parameter", Loom, "A constraint rollout value: % Along Path, Follow, Bank, Bank Amount, Smoothness, Allow Upside Down, Constant Velocity, Loop, Relative, Axis (0 X, 1 Y, 2 Z), Flip, Keep Initial Offset, Align to Surface, Face, A, B." { id: u64, name: String, value: f64 };
    SetConstraintWeight => "Set Constraint Weight", Loom, "A constraint target's weight (0-100); `rotation` picks the rotation constraint, else the position one." { id: u64, rotation: bool, index: u32, weight: f32 };
    DeleteConstraintTarget => "Delete Constraint Target", Loom, "Remove a target from the position (or `rotation`) constraint." { id: u64, rotation: bool, index: u32 };
    DeleteLink => "Delete Link", Loom, "Link Constraint: remove a link from the list." { id: u64, index: u32 };
    AssignPrsController => "Assign Position/Rotation/Scale Controller", Loom, "Animation > Transform Controllers > Position/Rotation/Scale: the selection's transform controller becomes Position/Rotation/Scale again (a Link Constraint and its links are dropped; the object's own Position, Rotation and Scale tracks drive it).";
    SetLinkStartTime => "Set Link Start Time", Loom, "Link Constraint Start Time: move link `index` of node `id` to `frame` (the node does not jump there)." { id: u64, index: u32, frame: f32 };
    SetLinkKeyMode => "Set Link Key Mode", Loom, "Link Constraint Key Modes of node `id`: `mode` no_key, key_nodes or key_hierarchy; `parents` keys the targets too (else the child only)." { id: u64, mode: String, parents: Option<bool> };
    // --- Display ---
    HideSelection => "Hide Selection", MainUI, "Hide the selected objects.";
    HideUnselected => "Hide Unselected", MainUI, "Hide every unselected object.";
    UnhideAll => "Unhide All", MainUI, "Unhide every object.";
    FreezeSelection => "Freeze Selection", MainUI, "Freeze the selected objects.";
    FreezeUnselected => "Freeze Unselected", Loom, "Freeze every unselected object (Display > Freeze > Freeze Unselected).";
    UnfreezeAll => "Unfreeze All", MainUI, "Unfreeze every object.";
    // --- Loom (agent API, no UI action) ---
    State => "State", Loom, "Scene snapshot: nodes, selection, tool, view and camera.";
    CreateExtendedPrimitive => "Create Extended Primitive", Loom, "Create an Extended Primitive (Hedra, ChamferBox, OilTank, Spindle, Gengon, Prism, Torus Knot, ChamferCyl, Capsule, L-Ext, C-Ext) at a base position with a size (width X, length Y, height Z) its dimensions follow." { kind: String, position: [f32; 3], size: [f32; 3] };
    CreateExtendedShape => "Create Extended Shape", Loom, "Create an Extended Shape (WRectangle, Channel, Angle, Tee, Wide Flange) centred at `position` with `size` (width X, length Y; thickness a fifth of the smaller)." { kind: String, position: [f32; 3], size: [f32; 3] };
    CreatePrimitive => "Create Primitive", Loom, "Create a standard primitive at a base-centre position with a size (width X, length Y, height Z); radii derive from the size." { kind: PrimitiveKind, position: [f32; 3], size: [f32; 3] };
    CreateShape => "Create Shape", Loom, "Create > Shapes: a parametric shape at `position` (size: [width, length, height] of its bounds)." { kind: ShapeKind, position: [f32; 3], size: [f32; 3] };
    ConvertToEditableSpline => "Convert to Editable Spline", Loom, "Convert the selected shapes to Editable Splines (quad menu > Convert To).";
    LineStart => "Line Start", Loom, "Line tool: start a new Line with its first knot at `point` (world space)." { point: [f32; 3] };
    LineAddKnot => "Line Add Knot", Loom, "Line tool: add a knot at `point`; `smooth` makes a Smooth vertex, else a Corner." { node: u64, point: [f32; 3], smooth: bool };
    LineSetHandle => "Line Set Handle", Loom, "Line tool: dragging after a click makes the last knot Bezier with its out handle at `point`." { node: u64, point: [f32; 3] };
    LineSmoothLastKnot => "Line Smooth Last Knot", Loom, "Line tool: Drag Type Smooth makes the knot just added a Smooth vertex." { node: u64 };
    LineRemoveLastKnot => "Line Remove Last Knot", Loom, "Line tool: Backspace removes the last knot." { node: u64 };
    LineEnd => "Line End", Loom, "Line tool: the line ends; a line with fewer than two knots is removed." { node: u64 };
    LineClose => "Line Close", Loom, "Line tool: clicking the first knot closes the spline." { node: u64 };
    LineCloseAsk => "Line Close Ask", Loom, "Line tool: a click on the first knot asks \"Close spline?\"; `point`/`smooth` are the knot a No adds there." { node: u64, point: [f32; 3], smooth: bool };
    LineCloseReply => "Line Close Reply", Loom, "Answer \"Close spline?\": Yes closes the line (the Line tool then ends it), No adds the clicked knot and drawing goes on." { close: bool };
    CreateCamera => "Create Camera", Loom, "Create a camera at the active viewport's eye looking at its target (Target camera gets a target node)." { target: bool };
    CamPointScreen => "CamPoint Screen Coordinates", Loom, "Camera Match > Input Screen Coordinates: where CamPoint `id` shows in the background image, in pixels of the render output (x right, y down); none clears it." { id: u64, screen: Option<[f32; 2]> };
    CameraMatch => "Camera Match", Loom, "Camera Match > Create Camera (or, with `modify`, Modify Camera on the selected camera): the camera that sees every used CamPoint at its screen coordinates (at least 5), solved in at most `iterations` (default 500) steps; `freeze_fov` keeps the camera's FOV. Returns the Current Camera Error (root mean square, pixels)." { modify: bool, iterations: Option<u32>, freeze_fov: Option<bool> };
    CreateCameraAt => "Create Camera At", Loom, "Create > Cameras: a camera at `position` looking at `look_at`; a Target camera puts its target node there, a Free camera keeps the gap as its Target Distance." { target: bool, position: [f32; 3], look_at: [f32; 3] };
    CameraType => "Camera Type", Loom, "Camera Parameters > Type: make a camera a Target camera (adds a target at Target Distance) or a Free camera (removes its target, keeps its aim)." { id: u64, target: bool };
    CreateLight => "Create Light", Loom, "Create > Lights > Standard: a light at `position`. Target Spot / Target Direct put their target node at `target`; Free Spot / Free Direct aim at `target` and keep the gap as Target Distance; Omni and Skylight ignore it." { kind: crate::light::LightKind, position: [f32; 3], target: [f32; 3] };
    LightType => "Light Type", Loom, "General Parameters > Light Type and Targeted: make a standard light an Omni, Spot or Directional light, with or without a target (a new target goes at Target Distance; removing one keeps the aim)." { id: u64, light_type: crate::light::LightTypeArg, targeted: bool };
    SetLightExclusion => "Set Light Exclusion", Loom, "Exclude/Include dialog: the objects light `id` excludes (or, with `include`, the only ones it affects) for `scope` 0 Illumination, 1 Shadow Casting, 2 Both." { id: u64, include: bool, scope: u32, nodes: Vec<u64> };
    SetLightProjectorMap => "Set Light Projector Map", Loom, "Advanced Effects > Projector Map: the bitmap light `id` projects (none clears it)." { id: u64, path: Option<String> };
    LightLister => "Light Lister...", Loom, "Tools > Light Lister: a dialog with every light's main settings.";
    LightIncludeExcludeTool => "Light Include/Exclude Tool", Loom, "The modeless Light Include/Exclude dialog: include or exclude the selected objects light by light (no menu entry by default; add it with Customize User Interface).";
    LightIncludeExcludeAssign => "Light Include/Exclude Assign", Loom, "Light Include/Exclude > Assign to Light: the selected objects are excluded from (`exclude`) or included again in light `light`'s illumination and shadows; the dialog then lists that light." { light: u64, exclude: bool };
    SpotDirectionalLightView => "Spot/Directional Light View", MainUI, "Switch the active viewport to the view from the selected (or only) spot or directional light (Shift+4).";
    LightBitmapFit => "Light Bitmap Fit", Loom, "Spotlight / Directional Parameters > Bitmap Fit: a rectangular light `id` takes the aspect ratio (width / height) of the image file at `path`." { id: u64, path: String };
    PhotometricWebFile => "Photometric Web File", Loom, "Distribution (Photometric Web) > Choose Photometric File: read the photometric web (.ies) at `path` into photometric light `id`, set its distribution to Photometric Web and its intensity to the web's peak candela." { id: u64, path: String };
    PhotometricTemplate => "Photometric Template", Loom, "Templates rollout: give photometric light `id` template `index` (0 40W Bulb, 1 60W Bulb, 2 75W Bulb, 3 100W Bulb, 4 Halogen Spotlight): its distribution, intensity, lamp colour and beam." { id: u64, index: u32 };
    CreateSunlight => "Create Sunlight System", Loom, "Create > Systems > Sunlight (or Daylight with `daylight`): a compass of `radius` at `position` with a sun (a free directional light with shadows) as its child, placed for today at noon in San Francisco `orbital_scale` (default 4 × radius) from the compass; Daylight adds a Skylight." { daylight: bool, position: [f32; 3], radius: f32, orbital_scale: Option<f32> };
    SunlightParameters => "Sunlight Parameters", Loom, "A sun's Control Parameters (`id` the sun or its compass): `location` a city of the Geographic Location list (sets latitude, longitude, time zone), latitude, longitude (east positive), time_zone (hours from GMT), year, month, day, hour, minute, dst, north (North Direction degrees: turns the compass), orbital_scale. The sun moves to the solar position; returns its azimuth and altitude." { id: u64, location: Option<String>, latitude: Option<f32>, longitude: Option<f32>, time_zone: Option<f32>, year: Option<i32>, month: Option<u32>, day: Option<u32>, hour: Option<u32>, minute: Option<u32>, dst: Option<bool>, north: Option<f32>, orbital_scale: Option<f32> };
    AddDefaultLightsToScene => "Add Default Lights to Scene", MainUI, "Views > Add Default Lights to Scene: the active viewport's default key and fill lights become omni lights (DefaultKeyLight, DefaultFillLight) out from the scene's centre by its size × `distance_scale`; the viewport then uses scene lights. Without arguments the dialog shows." { key: Option<bool>, fill: Option<bool>, distance_scale: Option<f32> };
    LightHotspotMode => "Light Hotspot Mode", MainUI, "Light viewport: drag to widen or narrow the light's hotspot.";
    LightFalloffMode => "Light Falloff Mode", MainUI, "Light viewport: drag to widen or narrow the light's falloff.";
    ReplaceFile => "Replace", Loom, "File > Replace: objects of the scene named like objects in the .loom file `path` take that object's geometry and modifier stack (their instances follow; transforms and hierarchy stay); `names` limits it to some of them; with `materials` they also take its material. One undo step. Without `path` the file dialog shows; with only `path` the list of matching objects shows (pass `materials` to replace them all at once)." { path: Option<String>, names: Option<Vec<String>>, materials: Option<bool> };
    SetProjectFolder => "Set Project Folder", Loom, "File > Set Project Folder: make the project folders (scenes, import, export, renderoutput, sceneassets/images, autoback...) under `path`; the file dialogs start there (kept in the settings), and `scenes/startup.loom` there is the scene a new session and Reset start from. Without `path` the folder dialog shows." { path: Option<String> };
    ShapeCheckPickObject => "Shape Check Pick Object", Loom, "Utilities > Shape Check > Pick Object: the next clicked shape is checked.";
    ShapeCheck => "Shape Check", Loom, "Utilities > Shape Check: check shape `id` for self-intersecting segments and keep showing them (red boxes) in the viewports as it changes; returns the crossing points (world). Without `id` the check ends." { id: Option<u64> };
    FollowBank => "Follow Bank", Loom, "Utilities > Follow/Bank > Apply Follow: rotation keys that turn the selected objects to follow their own motion (X axis along it, Z up) over frames `start` to `end`, `samples` keys evenly spaced; the rotation keys already in that range are deleted first. With `bank` they roll into turns by `bank_amount`; `smoothness` 0-1 widens the turn they look at; `allow_upside_down` lets them turn over on vertical loops." { bank: bool, bank_amount: f32, smoothness: f32, allow_upside_down: bool, start: i32, end: i32, samples: u32 };
    ColorClipboardSet => "Color Clipboard Set", Loom, "Utilities > Color Clipboard: set swatch `slot` (0-11) of board `board` (0 the utility's, others New Floater floaters) to `rgb` (0-255)." { board: u32, slot: u32, rgb: [u8; 3] };
    ColorClipboardNewFloater => "Color Clipboard New Floater", Loom, "Utilities > Color Clipboard > New Floater: open another clipboard of 12 swatches (starting as the utility's); returns its board number.";
    ColorClipboardCloseFloater => "Color Clipboard Close Floater", Loom, "Close Color Clipboard floater `board`; its colours are lost." { board: u32 };
    ColorClipboardSave => "Color Clipboard Save", Loom, "Color Clipboard floater > Save: write board `board`'s 12 swatches to the .ccb file `path` (one \"R G B\" line each, 0-255)." { board: u32, path: String };
    ColorClipboardOpen => "Color Clipboard Open", Loom, "Color Clipboard floater > Open: read board `board`'s 12 swatches from the .ccb file `path` (its first 12 lines of three numbers)." { board: u32, path: String };
    IflManagerSelect => "IFL Manager Select", Loom, "Utilities > IFL Manager > Select: take the numbered image file `path`; Start and End become the first and last number of the files beside it with its prefix and extension." { path: String };
    IflManagerSettings => "IFL Manager Settings", Loom, "Utilities > IFL Manager spinners: `start`, `end` (Start above End lists the files in reverse), `every_nth` (1 or more) and `multiplier` (1 or more: each file is held that many frames)." { start: Option<i32>, end: Option<i32>, every_nth: Option<u32>, multiplier: Option<u32> };
    IflManagerCreate => "IFL Manager Create", Loom, "Utilities > IFL Manager > Create: write the image file list of the selected sequence to the .ifl file `path`." { path: String };
    ResourceCollector => "Resource Collector", Loom, "Utilities > Resource Collector: copy every bitmap and photometric web file the scene uses into the folder `output` (made when missing). `include_scene` also writes the scene there; `compress` packs the files (and the scene) into one .zip there instead; `update` points the scene's references at the copies (one undo step)." { output: String, include_scene: bool, compress: bool, update: bool };
    AssetTracking => "Asset Tracking", Loom, "File > Asset Tracking: every file the scene names (bitmaps, photometric webs, point caches, referenced scenes) with its status OK / Missing; opens the Asset Tracking dialog.";
    RepathAsset => "Repath Asset", Loom, "Asset Tracking > Set Path: every reference to the file `from` names `to` instead (one undo step)." { from: String, to: String };
    FindMissingXrefs => "Find Missing XRefs", Loom, "Missing XRef Paths > Browse: every missing referenced (XRef) file that is in `folder` (by file name) is referenced from there and read again." { folder: String };
    FindMissingFiles => "Find Missing Files", Loom, "Missing External Files > Browse: every missing file the scene names that is in `folder` (by file name) is repathed there." { folder: String };
    SelectTarget => "Select Target", MainUI, "Quad menu > Select Target: select the target of the selected target camera or light.";
    ViewportDefaultLights => "Viewport Default Lights", Loom, "Viewport Configuration > Lighting: the active viewport's default lighting uses `count` 1 or 2 lights." { count: u32 };
    CreateBiped => "Create Biped", Loom, "Systems > Biped: a biped standing with its feet at `position`, `height` tall (default 1.8 m in scene units), root named `name` (default Bip001, Bip002, ...), with optional Structure values. Only the centre of mass is selected; Figure Mode is on." { position: [f32; 3], height: Option<f32>, name: Option<String>, arms: Option<bool>, neck_links: Option<u32>, spine_links: Option<u32>, leg_links: Option<u32>, tail_links: Option<u32>, fingers: Option<u32>, finger_links: Option<u32>, toes: Option<u32>, toe_links: Option<u32>, body_type: Option<String>, ponytail1_links: Option<u32>, ponytail2_links: Option<u32>, prop1: Option<bool>, prop2: Option<bool>, prop3: Option<bool>, ankle_attach: Option<f32>, triangle_pelvis: Option<bool>, triangle_neck: Option<bool>, forefeet: Option<bool>, knuckles: Option<bool>, short_thumb: Option<bool>, twists: Option<bool>, upper_arm_twists: Option<u32>, forearm_twists: Option<u32>, thigh_twists: Option<u32>, calf_twists: Option<u32>, horse_link_twists: Option<u32> };
    SetBipedStructure => "Set Biped Structure", Loom, "Biped Structure rollout (Figure Mode only) of the biped `id` (its root or any part): Height, Arms, Neck Links 1-25, Spine Links 1-10, Leg Links 3-4, Tail Links 0-25, Fingers 0-5, Finger Links 1-4, Toes 1-5, Toe Links 1-3, Body Type (Skeleton / Male / Female / Classic), Ponytail1/2 Links 0-25, Props 1/2/3, Ankle Attach 0-1, Triangle Pelvis, Triangle Neck, ForeFeet, Knuckles (sets Fingers 5, Finger Links 4, Short Thumb on; excludes ForeFeet), Short Thumb, Twists and the twist links per limb 0-10 (Horse Link needs four leg links). Parts are rebuilt with their names kept." { id: u64, height: Option<f32>, arms: Option<bool>, neck_links: Option<u32>, spine_links: Option<u32>, leg_links: Option<u32>, tail_links: Option<u32>, fingers: Option<u32>, finger_links: Option<u32>, toes: Option<u32>, toe_links: Option<u32>, body_type: Option<String>, ponytail1_links: Option<u32>, ponytail2_links: Option<u32>, prop1: Option<bool>, prop2: Option<bool>, prop3: Option<bool>, ankle_attach: Option<f32>, triangle_pelvis: Option<bool>, triangle_neck: Option<bool>, forefeet: Option<bool>, knuckles: Option<bool>, short_thumb: Option<bool>, twists: Option<bool>, upper_arm_twists: Option<u32>, forearm_twists: Option<u32>, thigh_twists: Option<u32>, calf_twists: Option<u32>, horse_link_twists: Option<u32> };
    BipedCreateXtra => "Biped Create Xtra", Loom, "Structure > Xtras > Create Xtra on the biped `id` (its root or any part): a tail named `name` (default Xtra01, Xtra02, ...) of `links` links (default 1) on the centre of mass. Figure Mode only." { id: u64, name: Option<String>, links: Option<u32> };
    BipedDeleteXtra => "Biped Delete Xtra", Loom, "Structure > Xtras > Delete Xtra `name`; tails parented to it go to the centre of mass without moving." { id: u64, name: String };
    BipedCreateOppositeXtra => "Biped Create Opposite Xtra", Loom, "Structure > Xtras > Create Opposite Xtra: the mirror image of the tail `name` on the other side (named <name>Opp)." { id: u64, name: String };
    BipedSetXtra => "Biped Set Xtra", Loom, "Structure > Xtras: rename the tail `name` to `new_name`, set its Links 1-25, or give it the part `parent` (a node of the same biped; its root = the centre of mass); `reorient` (default on) moves the tail to the end of the new parent and along it." { id: u64, name: String, new_name: Option<String>, links: Option<u32>, parent: Option<u64>, reorient: Option<bool> };
    BipedSaveFile => "Biped Save File", Loom, "Biped rollout > Save File in Figure Mode: write the selected biped's structure and figure pose to the figure file `path` (.fig, a 3dLoom JSON format); without `path` the Save dialog shows." { path: Option<String> };
    BipedLoadFile => "Biped Load File", Loom, "Biped rollout > Load File in Figure Mode: replace the selected biped's structure and figure pose with the figure file `path` (.fig); without `path` the Open dialog shows. The root name, place and animation stay." { path: Option<String> };
    BipedFootstepMode => "Biped Footstep Mode", Loom, "Biped rollout > Footstep Mode of the selected biped: toggles it, or sets it with `on`. Turning it on leaves Figure Mode." { on: Option<bool> };
    BipedFootstepCreation => "Biped Footstep Creation", Loom, "Footstep Creation rollout (Footstep Mode): the gait (Walk, Run, Jump) and its timing in frames: Walk Footstep, Double Support, Run Footstep, Airborne (run), 2 Feet Down and Airborne (jump)." { gait: Option<String>, walk_footstep: Option<u32>, double_support: Option<u32>, run_footstep: Option<u32>, run_airborne: Option<u32>, jump_two_feet_down: Option<u32>, jump_airborne: Option<u32> };
    BipedCreateMultipleFootsteps => "Biped Create Multiple Footsteps", Loom, "Footstep Creation > Create Multiple Footsteps (Footstep Mode): `count` (default 4) inactive footsteps of the `gait` (default the rollout's) from where the biped stands, or after its last footstep (`at_current_frame`: start at the current frame). Start Left (default on), Alternate (run and jump; walks always alternate), Parametric Stride Width (pelvis widths, default 1), Parametric Stride Length (leg lengths; default walk 0.75, run 1.5, jump 2.4), Actual Stride Height (units per footstep). Jumps put both feet down together." { gait: Option<String>, count: Option<u32>, start_left: Option<bool>, alternate: Option<bool>, stride_width: Option<f32>, stride_length: Option<f32>, stride_height: Option<f32>, at_current_frame: Option<bool> };
    BipedAppendFootstep => "Biped Create Footsteps (Append)", Loom, "Footstep Creation > Create Footsteps (append) (Footstep Mode): an inactive footstep at `position` after the last one, timed by the gait; sides alternate starting with the right foot (`left` overrides). Without `position` the next viewport clicks place footsteps." { position: Option<[f32; 3]>, left: Option<bool> };
    BipedActivateFootsteps => "Biped Create Keys for Inactive Footsteps", Loom, "Footstep Operations > Create Keys for Inactive Footsteps: keys the centre of mass and the legs of the selected biped for its whole footstep sequence (a procedural gait) and activates every footstep. Not in Figure Mode.";
    BipedDeactivateFootsteps => "Biped Deactivate Footsteps", Loom, "Footstep Operations > Deactivate Footsteps: removes the keys the footsteps made; the footsteps stay, inactive.";
    BipedDeleteFootsteps => "Biped Delete Footsteps", Loom, "Footstep Operations > Delete Footsteps: deletes the selected biped's footsteps and the keys they made.";
    BipedPickXtraParent => "Biped Pick Xtra Parent", Loom, "Structure > Xtras > Pick Parent for the tail `name` of the selected biped: the next clicked part becomes its parent (Reorient to Parent = `reorient`, default on)." { name: String, reorient: Option<bool> };
    BipedFigureMode => "Biped Figure Mode", Loom, "Biped rollout > Figure Mode of the selected biped: toggles it, or sets it with `on`. On shows the figure pose, off brings back the animated pose." { on: Option<bool> };
    BipedRootName => "Biped Root Name", Loom, "Create Biped > Root Name: renames the centre of mass of the biped `id` and every part with it." { id: u64, name: String };
    CreateBoneChain => "Create Bone Chain", Loom, "Systems > Bones: a chain of bones through the points (local +X along each bone) plus a nub at the end; the chain becomes the selection." { points: Vec<[f32; 3]>, name: Option<String> };
    BoneTools => "Bone Tools...", MainUI, "Animation > Bone Tools... dialog.";
    BoneOptions => "Bone Options", MainUI, "The Bone Tools dialog (Object Properties rollout).";
    BoneEditModeToggle => "Bone Edit Mode Toggle", Loom, "Bone Tools > Bone Edit Mode: moving a bone stretches and re-aims its parent bone instead of moving the hierarchy.";
    RefineBone => "Refine Bone", Loom, "Bone Tools > Refine: split a bone at a fraction of its length; the new bone takes the children." { id: u64, t: f32 };
    MirrorBones => "Mirror Bones", Loom, "Bone Tools > Mirror: copy the selected bones mirrored across a world plane (axis 0 X, 1 Y, 2 Z) at offset; flip 0 none / 1 X / 2 Y / 3 Z." { axis: u32, offset: f32, flip: u32 };
    ReassignRoot => "Reassign Root", Loom, "Bone Tools > Reassign Root: the bone becomes the root of its chain (the chain reverses)." { id: u64 };
    DeleteBone => "Delete Bone", Loom, "Bone Tools > Remove: delete a bone; its children link to its parent, and a parent bone turns and stretches to reach where it ended (its children, else its tip); IK chains through it stay, one bone shorter." { id: u64 };
    BoneToolsDelete => "Bone Tools Delete", Loom, "Bone Tools > Delete: delete a bone with its parent / child links (the children stay where they are, unlinked) and end its parent bone with a nub; IK chains that included it become invalid and are removed with their goals." { id: u64 };
    ConnectBones => "Connect Bones", Loom, "Bone Tools > Connect: a new bone from one bone's tip to another bone's base, which becomes its child." { id: u64, to: u64 };
    CreateEndBone => "Create End Bone", Loom, "Bone Tools > Create End: a nub bone at the tip of the bone." { id: u64 };
    SetBoneFins => "Set Bone Fins", Loom, "Bone Tools > Fin Adjustment Tools: side / front / back fins on the selected bones." { side: Option<bool>, front: Option<bool>, back: Option<bool> };
    BoneFinMode => "Bone Fin Mode", Loom, "Bone Tools > Fin Adjustment Tools: Absolute (`absolute` true) sets the same value on every selected bone, Relative adds the change to each bone's own value." { absolute: bool };
    BoneCopySettings => "Bone Copy Settings", Loom, "Bone Tools > Fin Adjustment Tools > Copy: copy the first selected bone's bone and fin settings.";
    BonePasteSettings => "Bone Paste Settings", Loom, "Bone Tools > Fin Adjustment Tools > Paste: paste the copied bone and fin settings onto the selected bones (one undo step).";
    BoneRealign => "Bone Realign", Loom, "Bone Tools > Object Properties > Realign: turn each selected bone so its own axis points at its children's average pivot; the children keep their world placement.";
    BoneResetStretch => "Bone Reset Stretch", Loom, "Bone Tools > Object Properties > Reset Stretch: stretch each selected bone to reach its children's average pivot.";
    BoneResetScale => "Bone Reset Scale", Loom, "Bone Tools > Object Properties > Reset Scale: reset each selected bone's scale to 100 % on each axis.";
    BoneApplyGradient => "Bone Apply Gradient", Loom, "Bone Tools > Bone Editing Tools > Apply Gradient: colour the selected chain from `start` at its highest parent to `end` at its last child." { start: [u8; 3], end: [u8; 3] };
    CreateHelper => "Create Helper", Loom, "Helpers > Dummy / Point / Protractor / Compass / Grid / Atmospheric Apparatus / Camera Match CamPoint / Assembly Heads Luminaire (or an IK goal): kind \"dummy\", \"point\", \"campoint\", \"luminaire\" (size = its box; lights linked below it take its Dimmer and Filter Color), \"protractor\", \"compass\" (size = radius), \"grid\" (size = length and width), Atmospheric Apparatus \"boxgizmo\" / \"spheregizmo\" / \"cylgizmo\" (size = every dimension), \"ikgoal\"." { kind: String, position: [f32; 3], size: f32 };
    CreateTape => "Create Tape", Loom, "Helpers > Tape: Tape## at position and Tape##.Target at target; returns id and target." { position: [f32; 3], target: [f32; 3] };
    CreateManipulator => "Create Manipulator", Loom, "Create > Helpers > Manipulators: `kind` slider, plane angle or cone angle. A Plane Angle / Cone Angle stands at `position` turned as the view it is dragged in (`view_rotation`, a quaternion x, y, z, w: its lever along the view's up, its cone pointing away from the viewer), `distance` long; a Slider sits at `screen` (fractions of the viewport, from the top left)." { kind: String, position: [f32; 3], view_rotation: [f32; 4], distance: f32, screen: [f32; 2] };
    SetManipulatorLabel => "Set Manipulator Label", Loom, "Slider manipulator > Parameters > Label: the name the slider shows in the viewport." { id: u64, label: String };
    HelperReadout => "Helper Readout", Loom, "A Tape's Length and World Space Angles (to X/Y/Z axis, to XY/YZ/ZX plane) or a Protractor's object names and Angle." { id: u64 };
    ProtractorPickObject => "Protractor Pick Object", Loom, "Protractor > Pick Object 1 / 2: the next clicked object (which 1 or 2)." { which: u32 };
    SetProtractorObject => "Set Protractor Object", Loom, "Set a protractor's object 1 or 2 (null clears it)." { id: u64, which: u32, object: Option<u64> };
    ActivateGridObject => "Activate Grid Object", Loom, "Tools > Grids and Snaps > Activate Grid Object: the selected grid helper becomes the construction plane in every viewport.";
    AlignGridToView => "Align Grid to View", Loom, "Tools > Grids and Snaps > Align Grid to View: the active grid object turns to lie in the active view's plane, its top at the top of the view.";
    NudgeGridUp => "Nudge Grid Up", Loom, "Move the active grid object along its normal by Preferences > Viewports > Grid Nudge Distance.";
    NudgeGridDown => "Nudge Grid Down", Loom, "Move the active grid object against its normal by the Grid Nudge Distance.";
    ActivateHomeGrid => "Activate Home Grid", Loom, "Tools > Grids and Snaps > Activate Home Grid: the home grid is the construction plane again.";
    SnapshotDialog => "Snapshot Dialog", Loom, "Tools > Snapshot: open the Snapshot dialog for the selection.";
    Snapshot => "Snapshot", Loom, "Tools > Snapshot: clone the selection as it is at the current frame (range false) or at `copies` frames spread from `from` to `to`; method 0 Copy, 1 Instance, 2 Reference, 3 Mesh. Returns the created ids." { range: bool, from: i32, to: i32, copies: u32, method: u32 };
    CloneAndAlignDialog => "Clone and Align Dialog", Loom, "Tools > Align > Clone and Align: open the modeless Clone and Align dialog.";
    CloneAndAlignPick => "Clone and Align Pick", Loom, "Clone and Align > Pick: toggles picking destination objects in the viewports.";
    CloneAndAlignSetDestinations => "Clone and Align Set Destinations", Loom, "Clone and Align > Pick List / Clear All: set the destination objects (sources are left out)." { ids: Vec<u64> };
    CloneAndAlign => "Clone and Align", Loom, "Clone and Align > Apply: clone the selection onto each destination, aligning position / orientation on the chosen world axes with offsets in the destination's local axes; link makes each clone a child of its destination." { destinations: Vec<u64>, kind: crate::state::CloneKind, link: bool, position: [bool; 3], position_offset: [f32; 3], orientation: [bool; 3], orientation_offset: [f32; 3], match_scale: [bool; 3] };
    PlaceHighlight => "Place Highlight", Loom, "Align flyout > Place Highlight: toggles the mode; dragging over a surface places the selection on the reflected view ray.";
    PlaceHighlightAt => "Place Highlight At", Loom, "Place Highlight at a surface point with its normal, for a view ray direction: the selection moves onto the reflected ray at its original distance and aims its -Z at the point." { point: [f32; 3], normal: [f32; 3], ray: [f32; 3] };
    MeasureDistance => "Measure Distance", Loom, "Tools > Measure Distance: click two points; the status bar shows the distance and the X / Y / Z deltas.";
    Dummy => "Dummy", MainUI, "Create a Dummy helper at the origin (Dummy create mode).";
    HistoryIndependentIkSolver => "History-Independent IK Solver", MainUI, "Animation > IK Solvers > HI Solver: an IK chain from the first selected bone to the last, with a goal at the end joint.";
    HistoryDependentIkSolver => "History-Dependent IK Solver", MainUI, "Animation > IK Solvers > HD Solver: a history-dependent IK chain from the first selected bone to the last, with a goal at the end joint.";
    IkLimbSolver => "IK Limb Solver", MainUI, "Animation > IK Solvers > IK Limb Solver: a two-bone chain on the selected bones.";
    SplineIkSolver => "Spline IK Solver", MainUI, "Animation > IK Solvers > Spline IK Solver: the selected bones follow a shape (Pick Spline IK Shape).";
    BonesIkChain => "Bones IK Chain", MainUI, "Systems > Bones with IK Chain Assignment: toggles Assign To Children (an IK chain on every new bone chain; turning it on turns Assign To Root on).";
    BonesIkAssignment => "Bones IK Chain Assignment", Loom, "Systems > Bones > IK Chain Assignment: the IK `solver` for new bone chains (hi, hd, limb), Assign To `children` (on also turns Assign To Root on) and Assign To `root` (the chain starts at the root bone, else at its child)." { solver: Option<String>, children: Option<bool>, root: Option<bool> };
    IkSolverToggle => "IK Solver Toggle", MainUI, "Hierarchy > IK > Enabled: toggles the selected goal's (or bone's) chain.";
    IkChainFkSnap => "IK Chain FK Snap", MainUI, "Writes the solved IK rotations into the chain's bones (FK matches IK).";
    IkChainIkSnap => "IK Chain IK Snap", MainUI, "Moves the goal to the chain's FK end joint (IK matches FK).";
    IkChainSnapAction => "IK Chain Snap Action", MainUI, "FK snap then IK snap on the selected chain.";
    IkTerminatorToggle => "IK Terminator Toggle", MainUI, "The selected bone becomes the start (terminator) of its chain.";
    CreateIkChain => "Create IK Chain", Loom, "An IK chain from bone `start` to bone `end` with a goal node; solver \"hi\", \"limb\" or \"spline\"." { start: u64, end: u64, solver: String, name: Option<String> };
    SetIkChainParameter => "Set IK Chain Parameter", Loom, "Hierarchy > IK rollouts: Enabled, IK For FK Pose, Swivel Angle, Threshold, Iterations." { chain: u32, name: String, value: f64 };
    InteractiveIkToggle => "Interactive IK", MainUI, "Hierarchy > IK > Interactive IK: Move turns the moved object's ancestors (up to a Terminator or the root, which stays put) so the object reaches the cursor.";
    SetIkObjectParameters => "Set IK Object Parameters", Loom, "Hierarchy > IK > Object Parameters on node `id`: Terminator, Bind to Follow Object (`follow` node id), Unbind." { id: u64, terminator: Option<bool>, follow: Option<u64>, unbind: Option<bool> };
    ApplyIk => "Apply IK", Loom, "Hierarchy > IK > Inverse Kinematics > Apply IK: for each frame `start`..`end` (default the active segment) the chains of the selection's hierarchy turn so each bound end effector reaches its follow object, keying their rotations; `only_keys` solves only on the follow objects' key frames, `clear_keys` first removes the chains' old move and rotate keys." { start: Option<i32>, end: Option<i32>, only_keys: Option<bool>, clear_keys: Option<bool> };
    PickSplineIkShape => "Pick Spline IK Shape", Loom, "Spline IK Solver > Pick Shape: the shape node the chain follows." { chain: u32, node: u64 };
    SkinModifier => "Skin Modifier", Skin, "Add a Skin modifier to the selection (bind bones with Add Bones).";
    SkinMorphModifier => "Skin Morph Modifier", Skin, "Add a Skin Morph modifier to the selection.";
    SkinWrapModifier => "Skin Wrap Modifier", Skin, "Add a Skin Wrap modifier to the selection.";
    SkinWrapPatchModifier => "Skin Wrap Patch Modifier", Skin, "Add a Skin Wrap Patch modifier to the selection (a patch object deforms it after Pick Patch).";
    AddBonesSkin => "Add Bones (Skin)", Skin, "Skin > Bones > Add: pick bones from the scene (Select From Scene dialog).";
    SkinAddBones => "Skin Add Bones", Loom, "Skin > Bones > Add by id: bind the bones at their current pose." { ids: Vec<u64> };
    RemoveMultipleBonesSkin => "Remove Multiple Bones (Skin)", Skin, "Skin > Bones > Remove: the selected bone leaves the list; its weights go to the others.";
    SkinRemoveBone => "Skin Remove Bone", Loom, "Skin > Bones > Remove by id." { id: u64 };
    SkinSelectBone => "Skin Select Bone", Loom, "Skin > Bones list: the current bone (envelope shown, Weight Tool target)." { id: u64 };
    SkinSelectVertices => "Skin Select Vertices", Loom, "Skin > Edit Envelopes: select vertices by id (replace / add / subtract)." { ids: Vec<u32>, op: SelectOp };
    SkinSetVertexWeight => "Skin Set Vertex Weight", Loom, "Weight Tool: set (absolute) or add (relative) the current bone's weight on the selected vertices." { weight: f32, absolute: bool };
    SkinSetEnvelope => "Skin Set Envelope", Loom, "Envelope Properties of the current bone: inner / outer radii at the start and end, falloff 0 Linear 1 Sinual 2 Fast Out 3 Slow Out, Abs. Effect, Squash." { inner_start: Option<f32>, inner_end: Option<f32>, outer_start: Option<f32>, outer_end: Option<f32>, falloff: Option<u32>, abs_effect: Option<f32>, squash: Option<f32> };
    SkinSetCustomWeight => "Skin Set Custom Weight", Loom, "Weight Tool: the value Set Weight Custom / Scale Weight Custom use." { value: f32 };
    SkinNormalize => "Skin Normalize", Loom, "Weight Properties > Normalize: every selected vertex's weights sum to 1.";
    SkinRigidToggle => "Skin Rigid Toggle", Loom, "Weight Properties > Rigid: the selected vertices follow their strongest bone only.";
    SkinBakeSelectedVerts => "Skin Bake Selected Verts", Loom, "Weight Properties > Bake Selected Verts: the envelope weights become hand-set weights.";
    AddCrossSectionSkin => "Add Cross Section (Skin)", Skin, "Envelope > Add: a cross section halfway along the current bone's envelope.";
    RemoveCrossSectionSkin => "Remove Cross Section (Skin)", Skin, "Envelope > Remove: the last added cross section of the current bone.";
    AddWeightSkin => "Add Weight (Skin)", Skin, "Weight Tool +: the current bone gains 0.05 on the selected vertices.";
    SubtractWeightSkin => "Subtract Weight (Skin)", Skin, "Weight Tool -: the current bone loses 0.05 on the selected vertices.";
    ScaleWeightUpSkin => "Scale Weight Up (Skin)", Skin, "Weight Tool > Scale Weight +: the current bone's weight ×1.05 on the selected vertices.";
    ScaleWeightDownSkin => "Scale Weight Down (Skin)", Skin, "Weight Tool > Scale Weight -: the current bone's weight ×0.95 on the selected vertices.";
    ScaleWeightCustomSkin => "Scale Weight Custom (Skin)", Skin, "Weight Tool > Scale Weight: the current bone's weight × the Scale Weight field on the selected vertices.";
    SetWeightCustomSkin => "Set Weight Custom (Skin)", Skin, "Weight Tool: the current bone's weight = the custom value on the selected vertices.";
    SetWeightTo00Skin => "Set Weight To 0.0 (Skin)", Skin, "Weight Tool 0.";
    SetWeightTo010Skin => "Set Weight To 0.10 (Skin)", Skin, "Weight Tool .1.";
    SetWeightTo025Skin => "Set Weight To 0.25 (Skin)", Skin, "Weight Tool .25.";
    SetWeightTo05Skin => "Set Weight To 0.5 (Skin)", Skin, "Weight Tool .5.";
    SetWeightTo075Skin => "Set Weight To 0.75 (Skin)", Skin, "Weight Tool .75.";
    SetWeightTo090Skin => "Set Weight To 0.90 (Skin)", Skin, "Weight Tool .9.";
    SetWeightTo10Skin => "Set Weight To 1.0 (Skin)", Skin, "Weight Tool 1.";
    BlendWeightsSkin => "Blend Weights (Skin)", Skin, "Weight Tool > Blend: the selected vertices take the average of their neighbours' weights.";
    SetSkinPose => "Set Skin Pose", Skin, "Store every bone's current transform as the skin pose.";
    AssumeSkinPose => "Assume Skin Pose", Skin, "Move every bone back to the stored skin pose.";
    SkinPoseModeOnOffToggle => "Skin Pose Mode, On/Off Toggle", Skin, "Skin Pose Mode: the bones show the skin pose; leaving it restores the live pose.";
    BackfaceCullVerticesSkin => "Backface Cull Vertices (Skin)", Skin, "Edit Envelopes > Backface Cull Vertices toggle.";
    DrawCrossSectionsOnTopSkin => "Draw CrossSections On Top (Skin)", Skin, "Display > Draw Cross Sections On Top toggle.";
    DrawEnvelopeOnTopSkin => "Draw Envelope On Top (Skin)", Skin, "Display > Draw Envelope On Top toggle.";
    FilterCrossSectionsSkin => "Filter Cross Sections (Skin)", Skin, "Select > Cross Sections filter toggle.";
    FilterEnvelopesSkin => "Filter Envelopes (Skin)", Skin, "Select > Envelopes filter toggle.";
    FilterVerticesSkin => "Filter Vertices (Skin)", Skin, "Select > Vertices filter toggle.";
    ExcludeVertsSkin => "Exclude Verts (Skin)", Skin, "Exclude the selected vertices from the current bone.";
    IncludeVertsSkin => "Include Verts (Skin)", Skin, "Include the selected vertices in the current bone again.";
    SelectExcludedVertsSkin => "Select Excluded Verts (Skin)", Skin, "Select the vertices excluded from the current bone.";
    GrowSelectionSkin => "Grow Selection (Skin)", Skin, "Grow the vertex selection by one ring of neighbours.";
    ShrinkSelectionSkin => "Shrink Selection (Skin)", Skin, "Shrink the vertex selection by its border.";
    LoopSelectionSkin => "Loop Selection (Skin)", Skin, "Extend the vertex selection along edge loops.";
    RingSelectionSkin => "Ring Selection (Skin)", Skin, "Extend the vertex selection along edge rings.";
    SkinGrow => "Skin Grow", Skin, "Grow the vertex selection.";
    SkinShrink => "Skin Shrink", Skin, "Shrink the vertex selection.";
    SkinLoop => "Skin Loop", Skin, "Loop the vertex selection.";
    SkinRing => "Skin Ring", Skin, "Ring the vertex selection.";
    SkinElement => "Skin Element", Skin, "Select the whole elements the selected vertices belong to.";
    SelectVerticesByBoneSkin => "Select Vertices By Bone (Skin)", Skin, "Select every vertex the current bone weights.";
    SelectNextBoneSkin => "Select Next Bone (Skin)", Skin, "The next bone in the list becomes current.";
    SelectPreviousBoneSkin => "Select Previous Bone (Skin)", Skin, "The previous bone in the list becomes current.";
    SelectParentBoneSkin => "Select Parent Bone (Skin)", Skin, "The current bone's parent (when in the list) becomes current.";
    SelectChildBoneSkin => "Select Child Bone (Skin)", Skin, "The current bone's first child in the list becomes current.";
    SelectNextSiblingBoneSkin => "Select Next Sibling Bone (Skin)", Skin, "The next bone sharing the current bone's parent becomes current.";
    SelectPreviousSiblingBoneSkin => "Select Previous Sibling Bone (Skin)", Skin, "The previous bone sharing the current bone's parent becomes current.";
    SelectStartPointSkin => "Select Start Point (Skin)", Skin, "Select the current envelope's start handle.";
    SelectEndPointSkin => "Select End Point (Skin)", Skin, "Select the current envelope's end handle.";
    CopyEnvelopeSkin => "Copy Envelope (Skin)", Skin, "Copy the current bone's envelope.";
    PasteEnvelopeSkin => "Paste Envelope (Skin)", Skin, "Paste the copied envelope onto the current bone.";
    PasteToAllEnvelopesSkin => "Paste To All Envelopes (Skin)", Skin, "Paste the copied envelope onto every bone.";
    CopyWeightsSkin => "Copy Weights (Skin)", Skin, "Copy the selected vertices' weights (with their positions).";
    PasteWeightsSkin => "Paste Weights (Skin)", Skin, "Paste the copied weights onto the selected vertices by order.";
    PasteWeightsByPosSkin => "Paste Weights By Pos(Skin)", Skin, "Weight Tool > Paste-Pos: each selected vertex takes the weights of the nearest copied vertex within the Paste-Pos Tolerance.";
    RemoveZeroWeightsSkin => "Remove Zero Weights (Skin)", Skin, "Drop weights at or below the Remove Zero Limit (0.0005).";
    ZoomToSelectedBoneSkin => "Zoom To Selected Bone (Skin)", Skin, "Frame the current bone in the active viewport.";
    ZoomToSelectedGizmoSkin => "Zoom To Selected Gizmo (Skin)", Skin, "Frame the current gizmo's bone in the active viewport.";
    GizmoResetResetRotationPlaneSkin => "Gizmo Reset Reset Rotation Plane (Skin)", Skin, "Gizmos > Reset: the current gizmo's keys start over from the bones' current angle.";
    WeightTableDialogSkin => "Weight Table Dialog (Skin)", Skin, "Skin > Weight Table dialog.";
    WeightToolDialogSkin => "Weight Tool Dialog (Skin)", Skin, "Skin > Weight Tool dialog.";
    MirrorModeSkin => "Mirror Mode (Skin)", Loom, "Skin > Mirror Parameters > Mirror Mode toggle (green = negative side, blue = positive).";
    PasteGreenToBlue => "Paste Green to Blue", Loom, "Skin > Mirror Parameters: weights of the negative side land on the positive side, bones swapped.";
    PasteBlueToGreen => "Paste Blue to Green", Loom, "Skin > Mirror Parameters: weights of the positive side land on the negative side, bones swapped.";
    MirrorPaste => "Mirror Paste", Loom, "Skin > Mirror Parameters: the selected vertices' weights land on their mirrored vertices.";
    SkinAddGizmo => "Skin Add Gizmo", Loom, "Skin > Gizmos > Add: a Joint Angle (\"joint\") or Bulge Angle (\"bulge\") deformer between the current bone and its parent, with a key at the current angle." { kind: String };
    SkinRemoveGizmo => "Skin Remove Gizmo", Loom, "Skin > Gizmos > Remove the current gizmo.";
    SkinSelectGizmo => "Skin Select Gizmo", Loom, "Skin > Gizmos list: the current gizmo." { index: u32 };
    SkinAddGizmoKey => "Skin Add Gizmo Key", Loom, "Skin > Gizmos > Add Key: a key at the bones' current angle.";
    SkinSetGizmoKey => "Skin Set Gizmo Key", Loom, "Skin > Gizmos: a key's bulge amount / angle." { key: u32, bulge: Option<f32>, angle: Option<f32> };
    SkinSetGizmoDelta => "Skin Set Gizmo Delta", Loom, "Joint Angle Deformer > Edit Lattice: the delta (child-bone frame) of a vertex at the current key." { key: u32, vertex: u32, delta: [f32; 3] };
    SkinSetGizmoOption => "Skin Set Gizmo Option", Loom, "Skin > Gizmos: Influence or Enabled of the current gizmo." { name: String, value: f64 };
    SkinSetVertexWeights => "Skin Set Vertex Weights", Loom, "Weight Table: one bone's weight on the given vertices (the other bones share the rest)." { vertices: Vec<u32>, bone: u64, weight: f32 };
    SkinSetScaleWeight => "Skin Set Scale Weight", Loom, "Weight Tool > Scale Weight field: the factor Scale Weight Custom uses (default 0.95)." { value: f32 };
    SkinSetPasteTolerance => "Skin Set Paste Tolerance", Loom, "Weight Tool > Paste-Pos Tolerance: Paste-Pos fills only vertices this close to a copied one (default 0.1)." { value: f32 };
    SkinSelectBoneByName => "Skin Select Bone By Name", Loom, "Parameters > bone name field: the first bone whose name starts with the text (* is a wildcard) becomes current." { name: String };
    SkinEnvelopeVisibility => "Skin Envelope Visibility", Loom, "Envelope Properties > Envelope Visibility: the current bone's envelope stays drawn while another bone is current (toggle).";
    SkinPaintWeightsToggle => "Skin Paint Weights", Loom, "Weight Properties > Paint Weights: LMB drags brush weight onto the current bone (Alt erases, Ctrl+Shift drag sizes the brush, Alt+Shift drag sets its strength, right-click ends).";
    SkinPaintStroke => "Skin Paint Stroke", Loom, "Paint Weights: one brush dab per world point on the current bone, with the Painter Options (erase takes weight away); `pressure` per point (0..1, a tablet pen's) scales strength and/or size with Enable Pressure Sensitivity." { points: Vec<[f32; 3]>, erase: bool, pressure: Option<Vec<f32>> };
    SkinSetPainterOption => "Skin Set Painter Option", Loom, "Painter Options: Min / Max Strength, Min / Max Size, Additive, Falloff (0 Linear 1 Smooth 2 Slow 3 Fast 4 Flat, sets the curve), Draw Ring, Enable Pressure Sensitivity, Pressure Affects (0 None 1 Strength 2 Size 3 Size and Strength), Mirror, Mirror Axis (0 X 1 Y 2 Z), Mirror Offset; Paint Blend Weights." { name: String, value: f64 };
    SkinPainterOptionsDialog => "Skin Painter Options", Loom, "Weight Properties > Painter Options... dialog.";
    SkinSetEnvelopeMode => "Skin Set Envelope Mode", Loom, "Envelope Properties > Absolute / Relative of the current bone's envelope: a Relative envelope gives full weight only inside its inner radius and does not scale partial weights up to 1." { relative: bool };
    PasteToMultipleBonesSkin => "Paste To Multiple Bones (Skin)", Loom, "Envelope Properties > Paste to Multiple Bones: a dialog picks the bones that take the copied envelope.";
    SkinPasteToBones => "Skin Paste To Bones", Loom, "Paste to Multiple Bones: the copied envelope onto the bones `ids` (node ids in the Skin's list)." { ids: Vec<u64> };
    SkinSetPainterCurve => "Skin Set Painter Curve", Loom, "Painter Options > falloff graph: the brush curve as points (distance from the centre 0..1, strength 0..1); the falloff buttons set it too." { points: Vec<[f32; 2]> };
    SkinSetExclusion => "Skin Set Exclusion", Loom, "Weight Table > Show Exclusions: exclude (or include again) the vertex from the bone (node id)." { vertex: u32, bone: u64, excluded: bool };
    SkinAddVertexSet => "Skin Add Vertex Set", Loom, "Weight Table > Vertex Sets > Create: a named set of the selected vertices (a set of that name is replaced)." { name: String };
    SkinSelectVertexSet => "Skin Select Vertex Set", Loom, "Weight Table > vertex set drop-down: select the set's vertices." { name: String };
    SkinRemoveVertexSet => "Skin Remove Vertex Set", Loom, "Weight Table > Vertex Sets > Delete the named set." { name: String };
    SkinRigidHandlesToggle => "Skin Rigid Handles", Loom, "Weight Properties > Rigid Handles: the handles of the selected patch vertices follow the vertex's strongest bone only.";
    SkinResetSelectedVerts => "Skin Reset Selected Verts", Loom, "Advanced Parameters > Reset Selected Verts: the selected vertices go back to their envelope weights.";
    SkinResetSelectedBone => "Skin Reset Selected Bone", Loom, "Advanced Parameters > Reset Selected Bone: the vertices the current bone weights go back to their envelope weights.";
    SkinResetAllBones => "Skin Reset All Bones", Loom, "Advanced Parameters > Reset All Bones: every vertex goes back to its envelope weights.";
    SkinSaveEnvelopes => "Skin Save Envelopes", Loom, "Advanced Parameters > Save: envelopes, cross sections, exclusions and vertex weights to a file (.env, JSON); without `path` the dialog shows." { path: Option<String> };
    SkinLoadEnvelopes => "Skin Load Envelopes", Loom, "Advanced Parameters > Load: read an envelope file (.env) and show the Load Envelopes dialog to match its bones to the current ones; without `path` the file dialog shows." { path: Option<String> };
    SkinApplyLoadedEnvelopes => "Skin Apply Loaded Envelopes", Loom, "Load Envelopes > OK: `incoming` gives each current bone (list order) the incoming bone index loaded onto it (-1 none); Load End Points / Cross Sections / Vertex Data / Exclusion Lists; vertices by index (else by nearest position)." { incoming: Vec<i32>, end_points: bool, cross_sections: bool, vertex_data: bool, exclusions: bool, by_index: bool };
    SkinSelectCrossSection => "Skin Select Cross Section", Loom, "Edit Envelopes: select a cross section of the current envelope (0 = start, last = end) by its inner or outer ring; Radius edits it." { index: u32, outer: bool };
    SkinSetCrossSectionRadius => "Skin Set Cross Section Radius", Loom, "Envelope Properties > Radius of the selected cross section ring." { radius: f32 };
    SkinAddCrossSectionAt => "Skin Add Cross Section At", Loom, "Cross Sections > Add, then a click on the bone: a cross section at `u` (0 start … 1 end) with the envelope's radii there." { u: f32 };
    SkinMoveEnvelopePoint => "Skin Move Envelope Point", Loom, "Edit Envelopes: move the current envelope's start (0) or end (1) point to a world position." { end: u32, position: [f32; 3] };
    SkinSelectElementToggle => "Skin Select Element", Loom, "Select > Select Element: while on, picking a vertex selects its whole element.";
    PasteGreenToBlueBones => "Paste Green to Blue Bones", Loom, "Skin > Mirror Parameters: the envelopes of the green (negative side) bones land on their blue partners, mirrored.";
    PasteBlueToGreenBones => "Paste Blue to Green Bones", Loom, "Skin > Mirror Parameters: the envelopes of the blue (positive side) bones land on their green partners, mirrored.";
    SkinMirrorUpdate => "Skin Mirror Update", Loom, "Mirror Parameters > Update: with Manual Update on, the side colours are worked out again.";
    SkinCopyGizmo => "Skin Copy Gizmo", Loom, "Gizmos > Copy: the current gizmo into the buffer.";
    SkinPasteGizmo => "Skin Paste Gizmo", Loom, "Gizmos > Paste: the buffer's keys and settings onto the current gizmo (same deformer type only).";
    SkinRenameGizmo => "Skin Rename Gizmo", Loom, "Gizmo Parameters > Name field of the current gizmo." { name: String };
    SkinGizmoAddFromStack => "Skin Gizmo Add From Stack", Loom, "Morph Angle Deformer > Add From Stack: the stack's top result is the target at the bones' current angle.";
    SkinGizmoAddFromNode => "Skin Gizmo Add From Node", Loom, "Morph Angle Deformer > Add From Node: another object (same vertex count) is the target at the bones' current angle." { id: u64 };
    SkinGizmoDeleteTarget => "Skin Gizmo Delete Target", Loom, "Morph Angle Deformer > Delete: the target (key) of the current gizmo." { key: u32 };
    SkinGizmoRenameTarget => "Skin Gizmo Rename Target", Loom, "Morph Angle Deformer > naming field." { key: u32, name: String };
    SkinEditLatticeToggle => "Skin Edit Lattice", Loom, "Gizmo Parameters > Edit Lattice: the current gizmo's lattice points pick and move in the viewports (offsets keyed at the bones' current angle).";
    SkinSelectLatticePoints => "Skin Select Lattice Points", Loom, "Edit Lattice: select lattice points by index." { indices: Vec<u32>, op: SelectOp };
    SkinSetLatticeOffset => "Skin Set Lattice Offset", Loom, "Edit Lattice: a lattice point's offset (lattice bone frame) at a key of the current gizmo." { key: u32, point: u32, offset: [f32; 3] };
    SkinAngleKeysCurvesDialog => "Skin Edit Angle Keys Curves", Loom, "Gizmo Parameters > Edit Angle Keys Curves: the selected lattice points' offsets against the angle.";
    SkinHighlightVertex => "Skin Highlight Vertex", Loom, "Weight Table: a double-click on a vertex ID shows the vertex in pink in the viewports (None clears)." { vertex: Option<u32> };
    MorpherModifier => "Morpher Modifier", MainUI, "Add a Morpher modifier to the selection.";
    DisplayBones => "Display Bones", MainUI, "Viewports show bones only (other geometry hidden from display).";
    DisplayBonesAndObjects => "Display Bones and Objects", MainUI, "Viewports show bones and objects (the default).";
    MorpherPickTarget => "Morpher Pick Target", Loom, "Morpher > Channel Parameters > Pick Object From Scene: channel `channel` (0-based) takes the node as its target." { channel: u32, node: u64 };
    MorpherCaptureCurrentState => "Morpher Capture Current State", Loom, "Morpher > Capture Current State: the stack's current output becomes the channel's target." { channel: u32 };
    MorpherSetChannel => "Morpher Set Channel", Loom, "Morpher channel settings: Value, Active, Use Limits, Min, Max, Tension." { channel: u32, name: String, value: f64 };
    MorpherRenameChannel => "Morpher Rename Channel", Loom, "Morpher: the channel's name." { channel: u32, name: String };
    MorpherDeleteChannel => "Morpher Delete Channel", Loom, "Morpher > Delete: the channel empties." { channel: u32 };
    MorpherAddProgressiveTarget => "Morpher Add Progressive Target", Loom, "Morpher > Progressive Morph > Pick: another target on the channel (percent evenly spaced until set)." { channel: u32, node: u64 };
    MorpherSetProgressivePercent => "Morpher Set Progressive Percent", Loom, "Morpher > Progressive Morph: the percent at which a target is reached." { channel: u32, target: u32, percent: f32 };
    MorpherReload => "Morpher Reload", Loom, "Morpher: every target re-captures its scene object.";
    MorpherExtractTarget => "Morpher Extract Target", Loom, "Morpher > Extract: a new object from the channel's full target." { channel: u32 };
    MorpherSetGlobal => "Morpher Set Global", Loom, "Morpher > Global Parameters: Use Vertex Selection, Spinner Min, Spinner Max." { name: String, value: f64 };
    SkinMorphAddBones => "Skin Morph Add Bones", Loom, "Skin Morph > Add Bone: bones whose angles drive the morphs." { ids: Vec<u64> };
    SkinMorphRemoveBone => "Skin Morph Remove Bone", Loom, "Skin Morph > Remove Bone." { id: u64 };
    SkinMorphCreateMorph => "Skin Morph Create Morph", Loom, "Skin Morph > Create Morph: a morph keyed at the bone's current angle." { bone: u64 };
    SkinMorphSetVertexDelta => "Skin Morph Set Vertex Delta", Loom, "Skin Morph > Edit: a vertex's delta (bone frame) for a morph." { morph: u32, vertex: u32, delta: [f32; 3] };
    SkinMorphSetMorph => "Skin Morph Set Morph", Loom, "Skin Morph > Local Properties: Enabled, Angle, Influence Angle, Falloff (0 Linear, 1 Sinual, 2 Fast, 3 Slow, 4 Custom), Reload Only Selected Verts." { morph: u32, name: String, value: f64 };
    SkinMorphRenameMorph => "Skin Morph Rename Morph", Loom, "Skin Morph: the morph's name." { morph: u32, name: String };
    SkinMorphDeleteMorph => "Skin Morph Delete Morph", Loom, "Skin Morph > Delete Morph." { morph: u32 };
    SkinMorphReload => "Skin Morph Reload", Loom, "Skin Morph > Reset Orientation: the morph's pose becomes the bone's current orientation." { morph: u32 };
    SkinMorphSelect => "Skin Morph Select", Loom, "Skin Morph list: the highlighted bone (yellow in the viewports) and morph (null clears)." { bone: Option<u64>, morph: Option<u32> };
    SkinMorphPickBone => "Skin Morph Pick Bone", Loom, "Skin Morph > Pick Bone: toggles picking bones in the viewports (each click adds one; right-click ends).";
    SkinMorphSelectPoints => "Skin Morph Select Points", Loom, "Skin Morph Points level: select vertices by id (replace / add / subtract)." { ids: Vec<u32>, op: SelectOp };
    SkinMorphSelectionTool => "Skin Morph Selection Tool", Loom, "Skin Morph > Selection: Ring, Loop, Shrink or Grow the Points selection." { tool: String };
    SkinMorphSetOption => "Skin Morph Set Option", Loom, "Skin Morph Selection / Copy and Paste / Options settings: Use Soft Selection, Radius, Use Edge Limit, Edge Limit, Mirror Plane (0 X 1 Y 2 Z), Mirror Offset, Mirror Threshold, Show Mirror Plane, Preview Bone, Preview Vertices, Beginner Mode, Show Driver Bone Matrix, Show Morph Bone Matrix, Show Current Angle, Show Edges, Matrix Size, Bone Size." { name: String, value: f64 };
    SkinMorphSetCurve => "Skin Morph Set Curve", Loom, "Skin Morph graphs: `graph` \"Soft Selection\" or \"Falloff\" (the morph's Custom Falloff); points [x, y] with x 0..1 in order." { graph: String, morph: Option<u32>, points: Vec<[f32; 2]> };
    SkinMorphResetGraph => "Skin Morph Reset Graph", Loom, "Skin Morph > Selection > Reset Graph: the soft selection graph returns to its default.";
    SkinMorphEdit => "Skin Morph Edit", Loom, "Skin Morph > Edit: toggles shaping the morph; the bone is posed at the morph and transforming Points makes its deltas." { morph: u32 };
    SkinMorphClearVerts => "Skin Morph Clear Verts", Loom, "Skin Morph > Clear Verts: the selected vertices stay in the morph with zero deltas." { morph: u32 };
    SkinMorphRemoveVerts => "Skin Morph Remove Verts", Loom, "Skin Morph > Remove Verts: the selected vertices leave the morph." { morph: u32 };
    SkinMorphSetJointType => "Skin Morph Set Joint Type", Loom, "Skin Morph > Joint Type of a bone: Ball Joint (all rotation) or Planar Joint (rotation in the parent's plane)." { bone: u64, planar: bool };
    SkinMorphSetExternal => "Skin Morph Set External Mesh", Loom, "Skin Morph > External Mesh: the morph's target object (null = none)." { morph: u32, node: Option<u64> };
    SkinMorphPickExternal => "Skin Morph Pick External Mesh", Loom, "Skin Morph > External Mesh button: the next clicked object becomes the current morph's target.";
    SkinMorphReloadTarget => "Skin Morph Reload Target", Loom, "Skin Morph > Reload Target: the morph's deltas from its External Mesh (only the selected vertices with Reload Only Selected Verts)." { morph: u32 };
    SkinMorphPasteMirror => "Skin Morph Paste Mirror", Loom, "Skin Morph > Paste Mirror: the bone's morphs copied to the bone on the other side of the mirror plane." { bone: u64 };
    SkinWrapAddBase => "Skin Wrap Add Base", Loom, "Skin Wrap > Add: a base object the wrapped mesh follows (binds now)." { id: u64 };
    SkinWrapRemoveBase => "Skin Wrap Remove Base", Loom, "Skin Wrap > Remove a base object." { id: u64 };
    SkinWrapSetOption => "Skin Wrap Set Option", Loom, "Skin Wrap settings: Deformation Engine 0 Face / 1 Vertex, Falloff, Distance Influence, Face Limit, Threshold, Weight All Points, Blend To Base Mesh, Blend Distance (these rebind); Show Mirror Data, Mirror Plane, Mirror Offset, Mirror Threshold, Display Loops, Display Axis, Display Face Limit, Display Unassigned Points, Display Control Verts." { name: String, value: f64 };
    SkinWrapReset => "Skin Wrap Reset", Loom, "Skin Wrap > Reset: every control vertex's local values go back to 1.0 and the mesh rebinds to the control objects' current pose.";
    SkinWrapPickControl => "Skin Wrap Pick Control", Loom, "Skin Wrap > Add: toggles picking control objects in the viewports (each click adds one; right-click ends).";
    SkinWrapSelectControlVerts => "Skin Wrap Select Control Verts", Loom, "Skin Wrap Control Vertices level: select control vertices as [control object index, vertex] pairs." { ids: Vec<[u32; 2]>, op: SelectOp };
    SkinWrapSetLocal => "Skin Wrap Set Local", Loom, "Skin Wrap local parameters of the selected control vertices (rebinds): Local Strength, Local Scale Mult, Local X, Local Y, Local Z." { name: String, value: f64 };
    SkinWrapMirrorSelected => "Skin Wrap Mirror Selected", Loom, "Skin Wrap > Mirror Selected: each selected control vertex's local settings go to the control vertices near its mirror image.";
    SkinWrapBakeControlVerts => "Skin Wrap Bake Control Verts", Loom, "Skin Wrap > Bake Control Verts: local strength / scale and Falloff, Distance Infl., Face Limit are stored on the control objects.";
    SkinWrapRetrieveControlVerts => "Skin Wrap Retrieve Control Verts", Loom, "Skin Wrap > Retrieve Control Verts: the settings baked on the control objects come back (rebinds).";
    SkinWrapPatchPick => "Skin Wrap Patch Pick", Loom, "Skin Wrap Patch > Pick Patch: the patch object that deforms the mesh (samples it now)." { node: u64 };
    SkinWrapPatchSetSampleRate => "Skin Wrap Patch Set Sample Rate", Loom, "Skin Wrap Patch > Sample Rate: samples per patch edge (resamples)." { rate: u32 };
    SkinWrapPatchResample => "Skin Wrap Patch Resample", Loom, "Skin Wrap Patch > Resample: rebind to the patch as it is now.";
    SkinWrapConvertToSkin => "Skin Wrap Convert To Skin", Loom, "Skin Wrap > Convert To Skin: a Skin modifier with the base's bones and weights blended from the bound faces; the wrap turns off.";
    SetParameter => "Set Parameter", Loom, "Set a parametric object's rollout parameter by its name (e.g. \"Height Segs\", \"Radius 1\", \"Slice On\"). On any object, Bone Tools > Object Properties names (\"Bone On\", \"Freeze Length\", \"Stretch\", \"Stretch Axis\", \"Flip\", \"Auto-Align\", \"Correct Negative Stretch\") set its bone behaviour." { id: u64, name: String, value: f64 };
    ConvertToEditablePoly => "Convert to Editable Poly", Loom, "Collapse the selected objects to Editable Poly (quad menu > Convert To).";
    ConvertToEditableMesh => "Convert to Editable Mesh", Loom, "Collapse the selected objects to Editable Mesh: triangles, the polygons' own edges visible and their cuts invisible (quad menu > Convert To).";
    ConvertToEditablePatch => "Convert to Editable Patch", Loom, "Collapse the selected objects to Editable Patch: tri / quad patches over the faces, or the patches flowing up the stack (quad menu > Convert To).";
    CreatePatchGrid => "Create Patch Grid", Loom, "Create > Patch Grids: a Quad Patch (`quad` true) or a Tri Patch centred at `position`, `length` along Y and `width` along X." { quad: bool, position: [f32; 3], length: f32, width: f32 };
    SubObjectLevel => "Sub-object Level", Loom, "Enter the selected object's sub-object level by its 1-based place in its list (Editable Mesh / Edit Mesh: Vertex, Edge, Face, Polygon, Element; Editable Patch / Edit Patch: Vertex, Handle, Edge, Patch, Element; Editable Poly: Vertex, Edge, Border, Polygon, Element); 0 = top level." { level: u32 };
    MeshPatchSetting => "Mesh Patch Setting", Loom, "Editable Mesh / Editable Patch rollout settings by name: Ignore Visible Edges, Planar Thresh, Auto Edge Threshold, Auto Edge Mode (0 Set and Clear, 1 Set, 2 Clear), Explode Angle, Explode To Objects, Tension, Face-Center, Extrude, Outline, Patch Extrude, Patch Outline, Patch Weld Threshold, Relax Value, Relax Iterations, Keep Boundary Points Fixed, Weld Target Pixels, Tangent Length (Copy Length / Paste Length), Detach Reorient, Attach Reorient, Propagate (Subdivide), Bevel Smoothing Start / Finish (0 Smooth, 1 Linear, 2 None)." { name: String, value: f64 };
    MeshEdgeVisibility => "Mesh Edge Visibility", Loom, "Editable Mesh > Surface Properties (Edge): Visible / Invisible on the selected edges." { visible: bool };
    MeshAutoEdge => "Mesh Auto Edge", Loom, "Editable Mesh > Surface Properties (Edge) > Auto Edge on the selected edges (Threshold and Set and Clear / Set / Clear settings).";
    MeshTurnEdge => "Mesh Turn Edge", Loom, "Editable Mesh > Edit Geometry (Edge) > Turn: the edges (the selected ones when `edges` is empty) become the other diagonal of their two triangles." { edges: Vec<u32> };
    MeshDivide => "Mesh Divide", Loom, "Editable Mesh > Edit Geometry > Divide: the selected edges split at their middle (Edge level), or the selected faces at their centre (Face levels); the new edges are invisible.";
    MeshExplode => "Mesh Explode", Loom, "Editable Mesh > Edit Geometry > Explode: the selected faces (all when none) split by the Explode angle into objects named after `name` (default Object) or into elements, per the setting." { name: Option<String> };
    MeshTessellate => "Mesh Tessellate", Loom, "Editable Mesh > Edit Geometry (Face) > Tessellate the selected faces by Edge or by Face-Center, lifted by Tension.";
    MeshExtrude => "Mesh Extrude", Loom, "Editable Mesh > Edit Geometry (Face) > Extrude the selected faces by `amount` along their normals." { amount: f32 };
    MeshBevel => "Mesh Bevel", Loom, "Editable Mesh > Edit Geometry (Face) > Bevel: Extrude the selected faces by `height`, then grow their outline by `outline`." { height: f32, outline: f32 };
    MeshFlipNormals => "Mesh Flip Normals", Loom, "Editable Mesh > Surface Properties (Face) > Flip: the selected faces (whole elements) turn over.";
    MeshUnifyNormals => "Mesh Unify Normals", Loom, "Editable Mesh > Surface Properties (Face) > Unify: the elements of the selected faces turn to face outward.";
    PatchAddTri => "Patch Add Tri", Loom, "Editable Patch > Geometry (Edge) > Add Tri: a tri patch on each selected open edge.";
    PatchAddQuad => "Patch Add Quad", Loom, "Editable Patch > Geometry (Edge) > Add Quad: a quad patch on each selected open edge.";
    PatchWeld => "Patch Weld", Loom, "Editable Patch > Geometry (Vertex) > Weld Selected: selected vertices within the Weld Threshold merge.";
    PatchDelete => "Patch Delete", Loom, "Editable Patch > Geometry > Delete: the patches of the selected vertices, edges or patches go.";
    PatchExtrude => "Patch Extrude", Loom, "Editable Patch > Geometry (Patch) > Extrude & Bevel: the selected patches extrude by `amount` along their normals and their outline grows by `outline`." { amount: f32, outline: f32 };
    PatchRelax => "Patch Relax", Loom, "Editable Patch > Surface > Relax: the selected vertices (all when none) move toward their neighbours by Relax Value, Iterations times (Keep Boundary Points Fixed).";
    PatchFlipNormals => "Patch Flip Normals", Loom, "Editable Patch > Surface Properties (Patch) > Flip: the selected patches turn over.";
    PatchBreak => "Patch Break", Loom, "Editable Patch > Geometry (Vertex) > Break: each selected vertex splits into one per patch using it, so the patches come apart there.";
    PatchDetach => "Patch Detach", Loom, "Editable Patch > Geometry (Patch / Element) > Detach: the selected patches become a new Editable Patch named `name` (default Object##); with `copy` the originals stay." { name: Option<String>, copy: bool };
    PatchHide => "Patch Hide", Loom, "Editable Patch > Geometry > Hide: the selected patches, or the patches of the selected vertices / edges, are hidden (one patch at least stays shown).";
    PatchUnhideAll => "Patch Unhide All", Loom, "Editable Patch > Geometry > Unhide All: every hidden patch is shown again.";
    PatchWeldTargetMode => "Patch Weld Target Mode", Loom, "Editable Patch > Geometry (Vertex) > Weld > Target: toggle the mode where a drag from one vertex to another (within the pixels spinner) welds the dragged vertex to the target.";
    PatchWeldTarget => "Patch Weld Target", Loom, "Editable Patch > Weld > Target: vertex `from` of patch object `node` fuses to its vertex `to`." { node: u64, from: u32, to: u32 };
    PatchBindMode => "Patch Bind Mode", Loom, "Editable Patch > Geometry (Vertex) > Bind: toggle the mode where a drag from an edge-based vertex to an open edge of another patch binds the vertex to the edge.";
    PatchBind => "Patch Bind", Loom, "Editable Patch > Bind: the edge-based vertex `vertex` of patch object `node` is held on its open edge `edge` (lattice index) where the edge passes closest; the two sides meet without a gap." { node: u64, vertex: u32, edge: u32 };
    PatchUnbind => "Patch Unbind", Loom, "Editable Patch > Geometry (Vertex) > Unbind: the selected bound vertices are let go.";
    PatchCreateMode => "Patch Create Mode", Loom, "Editable Patch > Geometry (Vertex / Patch / Element) > Create: toggle the mode where, at the Vertex level, each click adds a vertex; at the Patch and Element levels clicks on vertices or in free space make a new patch (a quad at the fourth click, a tri on clicking a vertex of the sequence or right-clicking after three).";
    PatchShiftMoveHandles => "Patch Shift Move Handles", Loom, "Editable Patch (Vertex / Handle): Shift+Move of a handle; the vertices of the selected handles become Corner so the handle moves on its own (with Lock Handles on, they still move together).";
    PatchSubdivide => "Patch Subdivide", Loom, "Editable Patch > Geometry (Edge / Patch / Element) > Subdivide: the selected patches split into four, the patches along the selected edges in two; with Propagate (Mesh Patch Setting) their neighbours split too so no crack opens.";
    PatchCreatePoint => "Patch Create Point", Loom, "Editable Patch > Create: the next corner of the new patch on object `node`, existing vertex `vertex` or a new vertex at world `point`; at the Vertex level a new vertex at `point`." { node: u64, vertex: Option<u32>, point: [f32; 3] };
    PatchTangentCopyMode => "Patch Tangent Copy Mode", Loom, "Editable Patch > Geometry (Vertex / Handle) > Tangent > Copy: toggle the mode where a click on a handle end copies its direction (and its length with Copy Length) and ends the mode.";
    PatchTangentPasteMode => "Patch Tangent Paste Mode", Loom, "Editable Patch > Tangent > Paste: toggle the mode where each click on a handle end pastes the copied direction (and length with Paste Length) onto it.";
    PatchTangentCopy => "Patch Tangent Copy", Loom, "Editable Patch > Tangent > Copy: handle `handle` (lattice index) of patch object `node` goes to the tangent buffer." { node: u64, handle: u32 };
    PatchTangentPaste => "Patch Tangent Paste", Loom, "Editable Patch > Tangent > Paste: handle `handle` of patch object `node` takes the copied direction (and length with Copy Length / Paste Length on)." { node: u64, handle: u32 };
    PatchVertexType => "Patch Vertex Type", Loom, "Editable Patch (Vertex) quad menu > Coplanar / Corner: the selected vertices' type (`corner` false: Coplanar, the default; a moved handle turns the others with it)." { corner: bool };
    PatchLockHandles => "Patch Lock Handles", Loom, "Editable Patch > Selection > Lock Handles (Vertex level): on, moving one handle of a Corner vertex moves all of them; set on the selected patch objects." { on: bool };
    PatchSmooth => "Patch Smooth", Loom, "Editable Patch > Geometry > Patch Smooth: the handles of the selected sub-objects' vertices (all at the object level) turn into each vertex's tangent plane, a third of their edge long; again changes nothing.";
    PatchUnify => "Patch Unify", Loom, "Editable Patch > Surface Properties (Patch / Element) > Unify: the patches of each element turn the same way, a closed element outward.";
    PatchFlipNormalMode => "Patch Flip Normal Mode", Loom, "Editable Patch > Surface Properties > Flip Normal Mode: toggle the mode where each patch clicked turns over.";
    PatchFlipPatch => "Patch Flip Patch", Loom, "Editable Patch > Flip Normal Mode: patch `patch` of object `node` turns over." { node: u64, patch: u32 };
    PatchSetId => "Patch Set ID", Loom, "Editable Patch > Surface Properties > Set ID: the selected patches take material ID `id` (1-65535)." { id: u32 };
    PatchSetSmoothing => "Patch Set Smoothing", Loom, "Editable Patch > Surface Properties > Smoothing Groups: the selected patches take the group bits `bits` (`add`: in addition to theirs); Clear All is bits 0." { bits: u32, add: bool };
    PatchSelectBySmoothing => "Patch Select By Smoothing", Loom, "Editable Patch > Surface Properties > Select By SG: the patches in any of the groups `bits` (`clear`: instead of the selection)." { bits: u32, clear: bool };
    PatchCreateShape => "Patch Create Shape", Loom, "Editable Patch > Geometry (Edge) > Create Shape: a new Editable Spline named `name` (default Shape##) with one spline per selected edge (every edge when none is selected), the patch handles as its Bezier handles." { name: Option<String> };
    PatchSelectOpenEdges => "Patch Select Open Edges", Loom, "Patch Select / Editable Patch at the Edge level > Select Open Edges: adds the edges used by one patch only.";
    PatchGetSelection => "Patch Get Selection", Loom, "Patch Select > Get from Other Levels: adds the sub-objects of the current level that contain the last selection made at level `from` (1 Vertex, 3 Edge, 4 Patch)." { from: u32 };
    PatchSelectById => "Patch Select By ID", Loom, "Patch Select / Editable Patch at the Patch or Element level > Select by Material ID: the patches with material ID `id` (`op` add keeps the selection, subtract removes them)." { id: u32, op: SelectOp };
    SelectionFilter => "Selection Filter", Loom, "Main Toolbar > Selection Filter list: which object kinds the viewport can select." { filter: crate::state::SelectionFilter };
    WindowCrossingSelectionToggle => "Window/Crossing Selection Toggle", Loom, "Main Toolbar > Window/Crossing: region selection takes fully enclosed objects only (Window) or anything touched (Crossing).";
    CycleSelectionMethod => "Cycle Selection Method", MainUI, "Cycle the Selection Region flyout: Rectangular, Circular, Fence, Lasso, Paint (Ctrl+F).";
    SelectionRegion => "Selection Region", Loom, "Main Toolbar > Selection Region flyout: Rectangular, Circular, Fence, Lasso or Paint." { shape: crate::state::SelectionRegion };
    ReferenceCoordinateSystem => "Reference Coordinate System", Loom, "Main Toolbar > Reference Coordinate System list (View, Screen, World, Parent, Local, Gimbal, Grid, Pick); Pick waits for a clicked object (Pick Hit)." { system: crate::state::CoordSystem };
    UseCenter => "Use Center", Loom, "Main Toolbar > Use Center flyout: Pivot Point, Selection or Transform Coordinate centre." { mode: crate::state::CenterMode };
    KeyboardShortcutOverrideToggle => "Keyboard Shortcut Override Toggle", Loom, "Main Toolbar: when off, only Main UI shortcuts are active (sub-object level keys 1–5 are a group shortcut).";
    SelectAndLink => "Select and Link", Loom, "Main Toolbar > Select and Link: the next clicked object becomes the parent of the selection.";
    UnlinkSelection => "Unlink Selection", Loom, "Main Toolbar > Unlink Selection: unlink the selected objects from their parents.";
    NamedSelectionSet => "Named Selection Set", Loom, "Create or update a named selection set from the current selection." { name: String };
    SelectNamedSet => "Select Named Set", Loom, "Select the objects of a named selection set; `op` Add (Ctrl+click in the list) adds them to the selection, Subtract (Alt+click) removes them, default Replace." { name: String, op: Option<SelectOp> };
    NamedSetAddSelected => "Named Set Add Selected", Loom, "Named Selection Sets > Add Selected Objects: the selected objects join set `name`." { name: String };
    NamedSetSubtractSelected => "Named Set Subtract Selected", Loom, "Named Selection Sets > Subtract Selected Objects: the selected objects leave set `name`." { name: String };
    DeleteNamedSet => "Delete Named Set", Loom, "Delete a named selection set." { name: String };
    EditNamedSelectionSets => "Edit Named Selection Sets", Loom, "Open the Named Selection Sets dialog.";
    NewSceneExplorer => "New Scene Explorer", Loom, "Tools > New Scene Explorer: open another Scene Explorer window (Scene Explorer 1, 2, ...) with the default setup.";
    OpenSceneExplorer => "Open Explorer", Loom, "Tools > Open Explorer / Saved Scene Explorers: reopen a Scene Explorer by name (omitted: the most recently used; with none, a new one)." { name: Option<String> };
    CloseSceneExplorer => "Close Scene Explorer", Loom, "Close a Scene Explorer window (omitted: the most recently used); it stays saved in the scene." { name: Option<String> };
    SceneExplorerOption => "Scene Explorer Option", Loom, "A Scene Explorer toggle by name: the Display types (Geometry, Shapes, Lights, Cameras, Helpers, Bones, Groups, Frozen, Hidden; Display All / Display None / Invert Display), Display Children, Sync Selection, Select Children, Find Case Sensitive, Find Using Wildcards, Find Using Regular Expressions, Lock Cell Editing." { explorer: Option<String>, option: String, on: bool };
    SceneExplorerColumns => "Scene Explorer Columns", Loom, "Configure Columns: the explorer's columns in order by name (Name, Type, Color, Faces, Hidden, Frozen, Renderable, See-Through, Display as Box, Cull Back Faces, Edges Only, Vertex Ticks, Trajectory, Ignore Extents, Show Frozen in Gray, Display Vertex Channel, Cast Shadows, Receive Shadows, Has Material, Material, Layer)." { explorer: Option<String>, columns: Vec<String> };
    SceneExplorerSort => "Scene Explorer Sort", Loom, "Sort a Scene Explorer by a column (a click on its heading); add keeps the earlier sort columns as further levels (Sort Ascending / Sort Descending). Hierarchies stay together." { explorer: Option<String>, column: String, ascending: bool, add: Option<bool> };
    SceneExplorerSearch => "Scene Explorer Search", Loom, "Advanced Search: highlight the listed objects meeting all (match_all) or any of the terms {property: Name / Type / Hidden / Frozen / Renderable / Has Material / Faces / Layer, condition, value}." { explorer: Option<String>, terms: Vec<crate::explorer::SearchTerm>, match_all: bool };
    RenameSceneExplorer => "Rename Scene Explorer", Loom, "Manage Scene Explorer > Rename, or the explorer's View field." { explorer: Option<String>, name: String };
    DeleteSceneExplorer => "Delete Scene Explorer", Loom, "Manage Scene Explorer > Delete." { explorer: String };
    SetDefaultSceneExplorer => "Set Default Scene Explorer", Loom, "Manage Scene Explorer > Set as Default: new explorers take this one's setup." { explorer: String };
    ManageSceneExplorer => "Manage Scene Explorer", Loom, "Tools > Manage Scene Explorer: list, rename, delete and set the default Scene Explorer.";
    SetNodesProperty => "Set Nodes Property", Loom, "Set an on/off object property on several objects at once, one undo step: Hidden, Frozen, a Display Property (See-Through, Display as Box, Backface Cull, Edges Only, Vertex Ticks, Trajectory, Ignore Extents, Show Frozen in Gray, Vertex Color) or a Rendering Control (Renderable, Inherit Visibility, Visible to Camera, Receive Shadows, Cast Shadows)." { ids: Vec<u64>, name: String, value: bool };
    RenameNodes => "Rename Nodes", Loom, "Rename several objects at once, one undo step: the first takes the name, the others numbered versions of it (name01, name02, ...)." { ids: Vec<u64>, name: String };
    DeleteNodes => "Delete Nodes", Loom, "Delete objects by id (with their group members), one undo step." { ids: Vec<u64> };
    NewSchematicView => "New Schematic View", Loom, "Graph Editors > New Schematic View: open another Schematic View window.";
    OpenSchematicView => "Schematic View (Open)", Loom, "Main Toolbar > Schematic View / Graph Editors > Saved Schematic Views: reopen a Schematic View by name (omitted: the most recent; with none, a new one)." { name: Option<String> };
    CloseSchematicView => "Close Schematic View", Loom, "Close a Schematic View window (omitted: the most recent); it stays saved in the scene." { name: Option<String> };
    DeleteSchematicView => "Delete Schematic View", Loom, "Graph Editors > Delete Schematic View." { name: String };
    RenameSchematicView => "Rename Schematic View", Loom, "The Schematic View name field." { view: Option<String>, name: String };
    SchematicOption => "Schematic View Option", Loom, "A Schematic View toggle by name: Hierarchy Mode, References Mode, Always Arrange, Sync Selection, Move Children, Show Grid, and the Display floater's Base Objects, Modifier Stack, Materials, Controllers; Free All, Free Selected and Arrange Selected act once." { view: Option<String>, option: String, on: bool };
    SchematicSelect => "Schematic View Select", Loom, "Select Schematic View entities by key (obj:<id>, base:<id>, mod:<id>:<index>, mat:<id>, xf:<id>, ctl:<id>:<Position|Rotation|Scale>); with Sync Selection the objects are selected in the scene too." { view: Option<String>, keys: Vec<String>, op: SelectOp };
    SchematicConnect => "Schematic View Connect", Loom, "The Connect tool's drag from an entity to an object: an object becomes its child, a material is assigned to it." { from: String, to: String };
    SchematicUnlinkSelected => "Schematic View Unlink Selected", Loom, "Unlink the selected object entities from their parents, one undo step." { view: Option<String> };
    SchematicDeleteSelected => "Schematic View Delete", Loom, "Delete the objects selected in the Schematic View from the scene." { view: Option<String> };
    HideNodes => "Hide Nodes", Loom, "Hide objects by id." { ids: Vec<u64> };
    UnhideNodes => "Unhide Nodes", Loom, "Unhide objects by id." { ids: Vec<u64> };
    FreezeNodes => "Freeze Nodes", Loom, "Freeze objects by id." { ids: Vec<u64> };
    UnfreezeNodes => "Unfreeze Nodes", Loom, "Unfreeze objects by id." { ids: Vec<u64> };
    AffectPivotOnly => "Affect Pivot Only", Loom, "Toggle Hierarchy > Pivot > Affect Pivot Only: Move/Rotate act on the pivot, the mesh stays (Scale has no effect).";
    AffectObjectOnly => "Affect Object Only", Loom, "Toggle Hierarchy > Pivot > Affect Object Only: Move/Rotate act on the object, the pivot stays.";
    CenterPivotToObject => "Center to Object", Loom, "Move the selected objects' pivots to their bounds centre (Hierarchy > Pivot > Center to Object).";
    AffectHierarchyOnly => "Affect Hierarchy Only", Loom, "Toggle Hierarchy > Pivot > Affect Hierarchy Only: Rotate/Scale swing and stretch the links to the children; no object turns or resizes.";
    AlignPivotToWorld => "Align to World", Loom, "Hierarchy > Pivot > Align to World: turn the pivot (Affect Pivot Only) or, with Affect Object Only, the object to the world axes.";
    AlignPivotToObject => "Align to Object", Loom, "Hierarchy > Pivot > Align to Object (Affect Pivot Only): turn the pivot to the object's own axes; the mesh stays.";
    CenterObjectToPivot => "Center to Pivot", Loom, "Hierarchy > Pivot > Center to Pivot (Affect Object Only): move the object so its bounds centre is at the pivot.";
    AlignObjectToPivot => "Align to Pivot", Loom, "Hierarchy > Pivot > Align to Pivot (Affect Object Only): turn the object to the pivot's axes.";
    DontAffectChildren => "Don't Affect Children", Loom, "Toggle Hierarchy > Adjust Transform > Don't Affect Children: transforms leave the children where they are.";
    ResetTransform => "Reset Transform", Loom, "Hierarchy > Adjust Transform > Reset: Transform: the local axes turn to the world; the mesh and the children stay.";
    EditWorkingPivot => "Edit Working Pivot", Loom, "Toggle Hierarchy > Working Pivot > Edit Working Pivot: the transform tools move and turn the working pivot (Local system at first).";
    UseWorkingPivot => "Use Working Pivot", Loom, "Toggle Hierarchy > Working Pivot > Use Working Pivot: every transform uses the Working system about the working pivot.";
    WorkingPivotAlignToView => "Working Pivot Align To View", Loom, "Hierarchy > Working Pivot > Align To View: the working pivot's XY plane faces the active view.";
    WorkingPivotReset => "Working Pivot Reset", Loom, "Hierarchy > Working Pivot > Reset: the working pivot goes to the selected object's pivot (sub-objects: their centre).";
    PlacePivotToView => "Place Pivot To View", Loom, "Hierarchy > Working Pivot > Place Pivot To: View: the next click places the working pivot in the screen plane through it.";
    PlacePivotToSurface => "Place Pivot To Surface", Loom, "Hierarchy > Working Pivot > Place Pivot To: Surface: the next click places the working pivot on the surface, Z along its normal.";
    PlacePivotAlignToViewToggle => "Place Pivot Align To View", Loom, "Toggle Hierarchy > Working Pivot > Place Pivot To > Align To View: placing also aligns the working pivot to the view.";
    SetWorkingPivot => "Set Working Pivot", Loom, "Place the working pivot: world position and/or Euler XYZ rotation in degrees." { position: Option<[f32; 3]>, rotation_deg: Option<[f32; 3]> };
    ResetScale => "Reset Scale", Loom, "Hierarchy > Adjust Transform > Reset: Scale: the node scale becomes 100 % with no visual change (the object takes the scale).";
    ResetPivot => "Reset Pivot", Loom, "Reset the selected objects' pivots to the object origin (Hierarchy > Pivot > Reset Pivot).";
    SetPivot => "Set Pivot", Loom, "Set a node's pivot (node transform) without moving the mesh." { id: u64, position: Option<[f32; 3]>, rotation_deg: Option<[f32; 3]> };
    SetNodeLocks => "Set Node Locks", Loom, "Hierarchy > Link Info > Locks: per-axis move/rotate/scale locks (true = locked)." { id: u64, move_axes: Option<[bool; 3]>, rotate_axes: Option<[bool; 3]>, scale_axes: Option<[bool; 3]> };
    SetNodeInherit => "Set Node Inherit", Loom, "Hierarchy > Link Info > Inherit: which parent transform components the node inherits (true = inherit)." { id: u64, move_axes: Option<[bool; 3]>, rotate_axes: Option<[bool; 3]>, scale_axes: Option<[bool; 3]> };
    SetSelectionDisplayProperty => "Set Selection Display Property", Loom, "Display > Display Properties checkbox by name on every selected object, one undo step." { name: String, value: bool };
    SetDisplayProperty => "Set Display Property", Loom, "Display > Display Properties / Link Display checkbox by name: See-Through, Display as Box, Backface Cull, Edges Only, Vertex Ticks, Trajectory, Ignore Extents, Show Frozen in Gray, Vertex Color, Vertex Color Shaded, Display Links, Link Replaces Object." { id: u64, name: String, value: bool };
    SetRenderProperty => "Set Render Property", Loom, "Object Properties > Rendering Control checkbox by name for the selection: Renderable, Inherit Visibility, Visible to Camera, Receive Shadows, Cast Shadows." { name: String, value: bool };
    SetObjectVisibility => "Set Object Visibility", Loom, "Object Properties > Rendering Control > Visibility (0–1) for the selection: sets (and under Auto Key keys) the visibility track." { value: f32 };
    SetUserProperties => "Set User Properties", Loom, "Object Properties > User Defined: the object's free-text user properties." { id: u64, text: String };
    SetDisplayColor => "Set Display Color", Loom, "Display > Display Color: Wireframe and Shaded each \"Object Color\" or \"Material Color\"." { wireframe: Option<String>, shaded: Option<String> };
    HideFrozenObjectsToggle => "Hide Frozen Objects Toggle", Loom, "Display > Hide > Hide Frozen Objects: frozen objects leave the viewports.";
    HideBoneObjectsToggle => "Hide Bone Objects Toggle", Loom, "Display > Hide by Category > Bone Objects.";
    SetStatistics => "Set Statistics", Loom, "Viewport Configuration > Statistics: Polygon / Triangle / Edge / Vertex Count, Frames Per Second, scope Total, Selection or Total + Selection; default_settings restores the defaults first." { polygons: Option<bool>, triangles: Option<bool>, edges: Option<bool>, vertices: Option<bool>, fps: Option<bool>, scope: Option<String>, default_settings: Option<bool> };
    SetFastView => "Set Fast View", Loom, "Viewport Configuration > Rendering Method > Fast View Nth Faces: on, the viewports draw only every Nth face (`nth`, 1 or more)." { on: Option<bool>, nth: Option<u32> };
    DisplaySelectedEdgedFacesToggle => "Display Selected with Edged Faces Toggle", Loom, "Viewport Configuration > Rendering Method: shaded viewports draw the edges of selected objects.";
    SetSafeFrames => "Set Safe Frames", Loom, "Viewport Configuration > Safe Frames: Live Area, Action / Title / User Safe (insets in percent, horizontal and vertical), 12-Field Grid (4x3 or 12x9)." { live_area: Option<bool>, action_safe: Option<bool>, title_safe: Option<bool>, user_safe: Option<bool>, grid: Option<bool>, action: Option<[f32; 2]>, title: Option<[f32; 2]>, user: Option<[f32; 2]>, grid_4x3: Option<bool> , lock: Option<Vec<bool>>, region: Option<bool>, default_settings: Option<bool> };
    ObjectColorDialog => "Object Color Dialog", Loom, "Open the Object Color dialog (the object colour swatch).";
    SetObjectColor => "Set Object Color", Loom, "Object Color dialog OK: colour the selection (one undo step); the colour becomes the current colour for new objects." { rgb: [u8; 3] };
    SetAssignRandomColors => "Set Assign Random Colors", Loom, "Object Color dialog > Assign Random Colors: new objects get palette colours in turn; off, the current colour." { on: bool };
    SetCustomColor => "Set Custom Color", Loom, "Object Color dialog > Custom Colors slot (0-15)." { index: u32, rgb: [u8; 3] };
    SelectByColor => "Select By Color", Loom, "Select the visible, unfrozen objects whose object colour is `rgb`." { rgb: [u8; 3] };
    HideByHit => "Hide By Hit", Loom, "Display > Hide > Hide by Hit: the next clicked object is hidden (right-click ends the mode).";
    FreezeByHit => "Freeze By Hit", Loom, "Display > Freeze > Freeze by Hit: the next clicked object is frozen.";
    UnfreezeByHit => "Unfreeze By Hit", Loom, "Display > Freeze > Unfreeze by Hit: the next clicked frozen object is unfrozen.";
    PickHit => "Pick Hit", Loom, "Apply the active by-Hit mode to a node (what a viewport click does)." { id: u64 };
    HideByHitTree => "Hide By Hit (Children)", Loom, "Hide by Hit with Ctrl held: hide the clicked node and all of its children." { id: u64 };
    ExitPickMode => "Exit Pick Mode", Loom, "Leave the by-Hit pick mode (right-click).";
    HideByName => "Hide By Name", Loom, "Open the Select From Scene dialog to hide objects by name.";
    UnhideByName => "Unhide By Name", Loom, "Open the Select From Scene dialog to unhide objects by name.";
    FreezeByName => "Freeze By Name", Loom, "Open the Select From Scene dialog to freeze objects by name.";
    UnfreezeByName => "Unfreeze By Name", Loom, "Open the Select From Scene dialog to unfreeze objects by name.";
    ResetXForm => "Reset XForm", Loom, "Utilities > Reset XForm > Reset Selected: the node's rotation and scale (and pivot offset) move into a new XForm modifier on top of the stack, the node keeps only its position; collapse the stack to bake them.";
    RescaleWorldUnits => "Rescale World Units", Loom, "Utilities > Rescale World Units: scale the whole scene (or with selection on, the selected objects) by a factor about the world origin." { factor: f32, selection: Option<bool> };
    Measure => "Measure", Loom, "Utilities > Measure: object name (or Multiple Objects Selected), dimensions, surface area, volume (volume_open: the mesh has holes), solid centre of mass and shape length of the selection.";
    MeasureNodes => "Measure Nodes", Loom, "Utilities > Measure with Lock Selected: the same read-outs for the given nodes." { ids: Vec<u64> };
    MeasureCreateCenterPoint => "Measure Create Center Point", Loom, "Utilities > Measure > Create Center Point: a Point helper at the selection's centre of mass.";
    SetWireColor => "Set Wire Color", Loom, "Set a node's object colour (Name and Color rollout)." { id: u64, rgb: [u8; 3] };
    SetTransform => "Set Transform", Loom, "Set a node's local position, rotation (degrees, Euler XYZ) and/or scale." { id: u64, position: Option<[f32; 3]>, rotation_deg: Option<[f32; 3]>, scale: Option<[f32; 3]> };
    MoveSelection => "Move Selection", Loom, "Translate the selection; the delta is in the reference coordinate system (`system`, default the toolbar's)." { delta: [f32; 3], system: Option<crate::state::CoordSystem> };
    RotateSelection => "Rotate Selection", Loom, "Rotate the selection around an axis of the reference coordinate system about the transform centre (Use Center)." { axis: Axis, degrees: f32, system: Option<crate::state::CoordSystem> };
    ScaleSelection => "Scale Selection", Loom, "Scale the selection along the reference coordinate system's axes about the transform centre." { factors: [f32; 3], system: Option<crate::state::CoordSystem> };
    RotateSelectionFree => "Rotate Selection Free", Loom, "Rotate the selection by a world-space quaternion [x,y,z,w] about the transform centre (trackball / screen handle)." { quat: [f32; 4] };
    TransformGizmoXConstraint => "Transform Gizmo X Constraint", MainUI, "Restrict transforms to X (F5).";
    TransformGizmoYConstraint => "Transform Gizmo Y Constraint", MainUI, "Restrict transforms to Y (F6).";
    TransformGizmoZConstraint => "Transform Gizmo Z Constraint", MainUI, "Restrict transforms to Z (F7).";
    TransformGizmoToggle => "Transform Gizmo Toggle", MainUI, "Show or hide the transform gizmos (Shift+Ctrl+X).";
    TransformGizmoSizeUp => "Transform Gizmo Size Up", MainUI, "Grow the transform gizmo by 2 % of the viewport (=).";
    TransformGizmoSizeDown => "Transform Gizmo Size Down", MainUI, "Shrink the transform gizmo by 2 % of the viewport (-).";
    TransformGizmoPlaneConstraintCycle => "Transform Gizmo Plane Constraint Cycle", MainUI, "Cycle the plane constraint XY, YZ, ZX (F8).";
    SetAxisConstraint => "Set Axis Constraint", Loom, "Axis Constraints toolbar: restrict transforms to X, Y, Z, or the XY, YZ or ZX plane." { constraint: String };
    PickCoordinateSystem => "Pick Coordinate System", Loom, "Use a node's coordinate system as the reference coordinate system (Pick)." { id: u64 };
    SelectionMode => "Selection Mode", Loom, "Set object or sub-object selection level; clears the selection." { mode: crate::state::SelectionMode };
    SelectNodes => "Select Nodes", Loom, "Select nodes by id." { ids: Vec<u64>, op: SelectOp };
    SelectSub => "Select Sub", Loom, "Select sub-objects of a node by index in the current sub-object level." { node: Option<u64>, ids: Vec<u32>, op: SelectOp };
    TestRoom => "Test Room", Loom, "Replace the scene with a five-wall test room (floor plus four inward-facing walls).";
    SelectFacesFacing => "Select Faces Facing", Loom, "Select faces whose normal points along a direction." { node: Option<u64>, direction: [f32; 3], tolerance: f32 };
    EdgeRing => "Edge Ring", Loom, "Grow the selected edges into their rings.";
    EdgeLoop => "Edge Loop", Loom, "Grow the selected edges into their loops.";
    ExtrudeFaces => "Extrude Faces", Loom, "Extrude the selected faces along their normals." { distance: f32 };
    DissolveEdges => "Dissolve Edges", Loom, "Remove the selected edges, merging their faces.";
    CleanRemove => "Clean Remove", Loom, "Ctrl+Remove at Edge level (also Ctrl+Backspace): remove the selected edges and the vertices they leave with only two edges.";
    SwiftLoopMode => "Swift Loop Mode", Loom, "Toggle Swift Loop: each click on the surface inserts an edge loop across the ring of the nearest edge; right-click exits.";
    SwiftLoop => "Swift Loop", Loom, "Insert the edge loop through raw edge `edge` of `node`, `t` along it from its canonical origin (what a Swift Loop click does)." { node: u64, edge: u32, t: f32 };
    LoopMode => "Loop Mode", Loom, "Toggle Modify Selection > Loop Mode: a clicked edge selects its loop (Alt deselects it); two adjacent vertices or polygons select their loop.";
    SelectByHalf => "Select By Half", Loom, "Selection > By Half: select the sub-objects whose centre is on the positive side of the pivot along `axis`; `invert` selects the negative side (Invert Axis)." { axis: Axis, invert: bool };
    BranchesMode => "Branches", Loom, "Freeform > PolyDraw > Branches on / off: drag from a polygon (Shift: from the selected polygons) to grow a tapering branch.";
    Branch => "Branch", Loom, "Grow a branch from polygons `faces` of `node` through the world points `path` (the first is where the drag started): one segment per further point, the end scaled by 1 + `taper`." { node: u64, faces: Vec<u32>, path: Vec<[f32; 3]>, taper: f32 };
    BranchSettings => "Branch Settings", Loom, "PolyDraw settings: Branch Taper and Minimum Distance (pixels between branch segments); omitted fields keep their value." { taper: Option<f32>, min_distance: Option<f32> };
    BridgeSpecificEdges => "Bridge Specific Edges", Loom, "Bridge Edges dialog: on bridges the two picked edges (Pick Edge 1 / 2), off bridges the edge selection (Use Edge Selection)." { on: bool };
    PickBridgeEdge => "Pick Bridge Edge", Loom, "Bridge Edges dialog > Pick Edge 1 (`which` 1) / Pick Edge 2 (2): the next edge pick (Pick Sub) becomes that edge." { which: u32 };
    DeletePolygons => "Delete Polygons", Loom, "Delete the selected polygons; `delete_isolated` also deletes the vertices left with no polygon (the answer to the Delete prompt)." { delete_isolated: bool };
    Collapse => "Collapse", Loom, "Collapse the selected sub-objects to their centre.";
    ConnectEdgeRing => "Connect Edge Ring", Loom, "Connect the selected edge ring with a new loop.";
    RenameObjectsDialog => "Rename Objects", Loom, "Open Tools > Rename Objects.";
    RenameObjects => "Rename Objects Apply", Loom, "Tools > Rename Objects: rename `ids` (the selection when omitted): Base Name replaces the name, Remove First / Last drop characters, Prefix and Suffix are added, Base Number (+ Step per object) is appended." { ids: Option<Vec<u64>>, base_name: Option<String>, prefix: Option<String>, remove_first: Option<u32>, suffix: Option<String>, remove_last: Option<u32>, base_number: Option<i32>, step: Option<i32> };
    CreateAnimatedSequenceFile => "Create Animated Sequence File...", MainUI, "Open the Make Preview dialog (Shift+V / Tools > Grab Viewport > Create Animated Sequence File...).";
    ViewAnimatedSequenceFile => "View Animated Sequence File", MainUI, "Tools > Grab Viewport > View Animated Sequence File: show the last preview (its image file list) in the Rendered Frame Window, stepped with the frame arrows.";
    RenameAnimatedSequenceFile => "Rename Animated Sequence File", Loom, "Tools > Grab Viewport > Rename Animated Sequence File: give the last preview's files the name `name` (in its folder), so the next preview does not overwrite them." { name: String };
    MakePreview => "Make Preview", Loom, "Make Preview: record an animated preview sequence over `start..=end` (default active time segment), every `every_nth` frame, at `percent` % of the render output size." { start: Option<i32>, end: Option<i32>, every_nth: Option<u32>, percent: Option<u32>, path: Option<String> };
    ManageSceneStates => "Manage Scene States...", MainUI, "Tools > Manage Scene States: open the Manage Scene States dialog.";
    SaveSceneState => "Save Scene State", Loom, "Tools > Manage Scene States > Save: capture the chosen scene parts (`parts`; default all 9 parts) under `name`." { name: String, parts: Option<Vec<String>> };
    RestoreSceneState => "Restore Scene State", Loom, "Tools > Manage Scene States > Restore: restore the chosen scene parts (`parts`; default all saved in `name`) from `name`." { name: String, parts: Option<Vec<String>> };
    DeleteSceneState => "Delete Scene State", Loom, "Tools > Manage Scene States > Delete: delete the scene state `name`." { name: String };
    WalkThroughViewMode => "Walk Through View Mode", MainUI, "Toggle Walkthrough navigation mode in Perspective and Camera viewports (WASD/Arrow keys move, Q/Z up/down, LMB drag turns the view around the eye).";
    WalkThroughAccelerateToggle => "Walk Through Accelerate Toggle", Loom, "Walkthrough (Q): steps four times as long until pressed again (turns Decelerate off).";
    WalkThroughDecelerateToggle => "Walk Through Decelerate Toggle", Loom, "Walkthrough (Z): steps a quarter as long until pressed again (turns Accelerate off).";
    WalkThroughIncreaseStepSize => "Walk Through Increase Step Size", Loom, "Walkthrough (]): each press makes the step 1.25 times longer.";
    WalkThroughDecreaseStepSize => "Walk Through Decrease Step Size", Loom, "Walkthrough ([): each press makes the step 1.25 times shorter.";
    WalkThroughResetStepSize => "Walk Through Reset Step Size", Loom, "Walkthrough (Alt+[): the step back to its default.";
    WalkThroughLevel => "Walk Through Level", Loom, "Walkthrough (Shift+Space): the active view loses its tilt and roll, looking level from the same eye point.";
    WalkThroughLockVerticalToggle => "Walk Through Lock Vertical Rotation", Loom, "Walkthrough (Space): dragging turns the view left / right only.";
    WalkThroughLockHorizontalToggle => "Walk Through Lock Horizontal Rotation", Loom, "Walkthrough (no default key): dragging tilts the view up / down only.";
    WalkThroughInvertVerticalToggle => "Walk Through Invert Vertical Rotation Toggle", Loom, "Walkthrough (no default key): the view tilts the way the mouse drags (off: like tilting a camera, against it).";
    WalkThroughIncreaseRotationSensitivity => "Walk Through Increase Rotation Sensitivity", Loom, "Walkthrough (no default key): each press turns the view 1.25 times as far per drag; saved with the scene.";
    WalkThroughDecreaseRotationSensitivity => "Walk Through Decrease Rotation Sensitivity", Loom, "Walkthrough (no default key): each press turns the view 1.25 times less per drag; saved with the scene.";
    WalkThroughStep => "Walk Through Step", Loom, "Walkthrough mode step: move the active Perspective or Camera view along its horizontal forward, right, and world up axes." { forward: f32, right: f32, up: f32 };
    ChannelInfo => "Channel Info", Loom, "Utilities > Channel Info: return the geometry, vertex colour/alpha/illumination, and UV map channels of the selected objects.";
    ChannelInfoClear => "Channel Info Clear", Loom, "Utilities > Channel Info > Clear: clear UV map channel `channel` (1..=99) on object `id`." { id: u64, channel: u32 };
    ChannelInfoCopy => "Channel Info Copy", Loom, "Utilities > Channel Info > Copy: copy UV map channel `channel` of object `id` to the channel clipboard." { id: u64, channel: u32 };
    ChannelInfoPaste => "Channel Info Paste", Loom, "Utilities > Channel Info > Paste: paste the copied UV map channel into channel `channel` of object `id`." { id: u64, channel: u32 };
    ChannelInfoName => "Channel Info Name", Loom, "Utilities > Channel Info > Name: name channel `channel_id` (poly, 0:vc, or N:map as the table lists it) of object `id`; an empty name gives back the default. No modifier; one undo step." { id: u64, channel_id: String, name: String };
    ChannelInfoAdd => "Channel Info Add", Loom, "Utilities > Channel Info > Add: add the next free UV map channel to object `id`." { id: u64 };
    UvwRemove => "UVW Remove", Loom, "Utilities > UVW Remove: `mode` \"uvw\" removes UVW modifiers and extra map channels from the selection; \"materials\" clears assigned materials (with `set_gray`, sets wire colour to grey)." { mode: String, set_gray: bool };
    SetJointLimits => "Set Joint Limits", Loom, "Hierarchy > IK > Rotational / Sliding Joints: set joint parameters on node `id`, `sliding` (false = Rotational, true = Sliding), `axis` (0 = X, 1 = Y, 2 = Z)." { id: u64, sliding: bool, axis: u32, active: Option<bool>, limited: Option<bool>, ease: Option<bool>, from: Option<f32>, to: Option<f32>, preferred: Option<f32>, spring_back: Option<bool>, spring_back_val: Option<f32>, spring_tension: Option<f32>, damping: Option<f32> };
    SetPrefAngles => "Set Pref Angles", MainUI, "Pose quad > Set Pref Angles: each selected object's current rotation (Euler XYZ) becomes its IK preferred angles.";
    AssumePrefAngles => "Assume Pref Angles", MainUI, "Pose quad > Assume Pref Angles: each selected object takes its IK preferred angles as its rotation.";
    SetAsSkinPose => "Set as Skin Pose", MainUI, "Pose quad > Set as Skin Pose: store each selected object's position, rotation and scale as its skin pose.";
    AssumeSkinPoseObjects => "Assume Skin Pose (Objects)", MainUI, "Pose quad > Assume Skin Pose: the selected objects take their stored skin pose.";
    ObjectSkinPoseMode => "Skin Pose Mode (Objects)", MainUI, "Animation > Skin Pose Mode (Hierarchy > Pivot > Skin Pose): every object with a stored skin pose shows it; edits then change only the skin pose (the Enabled transforms), not the animation, and leaving the mode returns the objects to their pose at the current frame.";
    SkinPoseEnabled => "Skin Pose Enabled", Loom, "Hierarchy > Pivot > Skin Pose > Enabled: which transforms Skin Pose Mode records into the skin pose." { position: Option<bool>, rotation: Option<bool>, scale: Option<bool> };
    BrushPresetManager => "Brush Preset Manager", MainUI, "Brush Presets toolbar > Brush Preset Manager: list, add, duplicate, rename, delete, save and load brush presets.";
    AddBrushPreset => "Add Brush Preset", Loom, "Brush Presets > Add New Preset: the current brush (Painter Options and the paint tool's settings) as preset `name` (at most 50)." { name: Option<String> };
    ApplyBrushPreset => "Apply Brush Preset", Loom, "Brush Presets toolbar: click preset `index` to use it (clicked again: deactivated, its settings stay)." { index: u32 };
    DuplicateBrushPreset => "Duplicate Brush Preset", Loom, "Brush Preset Manager > Duplicate." { index: u32, name: Option<String> };
    DeleteBrushPreset => "Delete Brush Preset", Loom, "Brush Preset Manager > Delete." { index: u32 };
    RenameBrushPreset => "Rename Brush Preset", Loom, "Brush Preset Manager: rename preset `index`." { index: u32, name: String };
    SaveBrushPresets => "Save Brush Presets", Loom, "Brush Preset Manager > Save: all presets to a .bpr file (this build's JSON)." { path: String };
    LoadBrushPresets => "Load Brush Presets", Loom, "Brush Preset Manager > Load: a .bpr file replaces the presets." { path: String };
    SetBrushIconRange => "Brush Icon Size Range", Loom, "Brush Preset Manager > Icon Size Min / Max: the brush sizes the toolbar icons depict." { min: f32, max: f32 };
    PropagateLayerAnswer => "Propagate to Layers", Loom, "The Propagate Unhide/Unfreeze question: `yes` also unhides / unfreezes the objects' layers." { yes: bool };
    ToggleSteeringWheels => "Toggle SteeringWheels", MainUI, "Views > SteeringWheels > Toggle SteeringWheels (Shift+W): show or hide the wheel at the cursor.";
    SteeringWheel => "SteeringWheel", Loom, "Views > SteeringWheels / the Wheel menu: show `wheel` (View Object, Tour Building, Full Navigation, or Mini ... of each)." { wheel: String };
    SteeringWheelTool => "SteeringWheel Tool", Loom, "A wheel tool on the active view: `tool` (Zoom, Pan, Orbit, Rewind, Forward, Look, Up/Down, Walk) by a drag of `dx` / `dy` pixels; `begin` at the press (a Rewind entry), `click` for a click (Zoom / Forward 25%)." { tool: String, dx: f32, dy: f32, begin: Option<bool>, click: Option<bool> };
    SteeringWheelRelease => "SteeringWheel Release", Loom, "The wheel tool's button is released: a camera / light view's drag becomes one undo step.";
    SteeringWheelCenter => "SteeringWheel Center", Loom, "Center tool: the view turns to `point` (on an object), the pivot for Orbit and Forward." { point: [f32; 3] };
    SteeringWheelRewind => "SteeringWheel Rewind", Loom, "Rewind tool: back `steps` views in the wheel's history." { steps: u32 };
    SteeringWheelRestoreCenter => "Restore Original Center", MainUI, "Wheel menu > Restore Original Center: the view pans to the world centre (0,0,0).";
    SteeringWheelWalkSpeed => "SteeringWheel Walk Speed", Loom, "Wheel menu > Increase / Decrease Walk Speed: doubles or halves the Walk tool's speed." { increase: bool };
    SetSteeringWheelPrefs => "SteeringWheels Settings", Loom, "Viewport Configuration > SteeringWheels: big / mini wheel size (0 small, 1 normal, 2 large) and opacity (percent), tool messages, tool tips, pinned on start, Look Invert Vertical Axis, Walk Constrain to Ground Plane and Speed Factor (0.1-10), Incremental Zoom-in, Orbit Keep the Scene Upright and Selection Sensitivity." { big_size: Option<u32>, big_opacity: Option<f32>, mini_size: Option<u32>, mini_opacity: Option<f32>, tool_messages: Option<bool>, tool_tips: Option<bool>, pinned_on_start: Option<bool>, look_invert: Option<bool>, walk_constrain: Option<bool>, walk_speed: Option<f32>, incremental_zoom: Option<bool>, orbit_upright: Option<bool>, orbit_selection: Option<bool> };
    ReactionManager => "Reaction Manager", MainUI, "Animation > Reaction Manager: open the Reaction Manager dialog.";
    AddReactionMaster => "Add Reaction Master", Loom, "Reaction Manager > Add Master: parameter `param` of node `node` (e.g. \"Position X\", an object parameter) drives slaves. Returns its reaction index." { node: u64, param: String };
    AddReactionSlave => "Add Reaction Slave", Loom, "Reaction Manager > Add Slave: parameter `param` of node `node` reacts to master `reaction`; its first state pairs the master's and the slave's current values." { reaction: u32, node: u64, param: String };
    MoveReactionStates => "Move Reaction States", Loom, "Reaction Manager graph: the selected states `states` of a slave move by `master_delta` / `slave_delta`, then their slave values scale by `value_scale` (default 1), as one undo step." { reaction: u32, slave: u32, states: Vec<u32>, master_delta: f32, slave_delta: f32, value_scale: Option<f32> };
    SetReactionState => "Set Reaction State", Loom, "Reaction Manager > States: state `state` of slave `slave` of reaction `reaction` (null: a new state) pairs `master_value` with `slave_value` (omitted: the current values)." { reaction: u32, slave: u32, state: Option<u32>, master_value: Option<f32>, slave_value: Option<f32> };
    SetReactionSlaveCurve => "Reaction Slave Curve", Loom, "Reaction Manager > Curve column: slave `slave` of reaction `reaction` follows the graph curve (true) or blends its states by Strength / Influence / Falloff (false)." { reaction: u32, slave: u32, curve: bool };
    RenameReactionState => "Rename Reaction State", Loom, "Reaction Manager > States: rename state `state` of slave `slave` (an empty name goes back to StateNN)." { reaction: u32, slave: u32, state: u32, name: String };
    SetReactionSlaveRange => "Reaction Slave Range", Loom, "Reaction Manager > Start / End columns: the frames slave `slave` of reaction `reaction` is driven in (omitted ends keep their value)." { reaction: u32, slave: u32, start: Option<i32>, end: Option<i32> };
    SetReactionPoint => "Reaction Graph Point", Loom, "Reaction Manager > graph: state `state`'s point type (Corner, Bezier, BezierCorner) and its in / out handles as (master, value) offsets from the point; a Bezier's handles stay in line." { reaction: u32, slave: u32, state: u32, kind: Option<loom_scene::PointKind>, in_handle: Option<[f32; 2]>, out_handle: Option<[f32; 2]> };
    SetReactionStateBlend => "Reaction State Blend", Loom, "Reaction Manager > States: a state's Strength, Influence (master distance; 0 = all states' span) and Falloff, used with Curve off." { reaction: u32, slave: u32, state: u32, strength: Option<f32>, influence: Option<f32>, falloff: Option<f32> };
    SetReactionCreateMode => "Reaction Create Mode", Loom, "Reaction Manager > Create Mode: while on, slaves stop following so master and slaves can be posed for Create State." { on: bool };
    ReactionPickFromViewport => "Reaction Pick From Viewport", MainUI, "Reaction Manager > Add Master / Add Slave: pick an object in a viewport, then one of its tracks.";
    DeleteReactionState => "Delete Reaction State", Loom, "Reaction Manager > Delete State." { reaction: u32, slave: u32, state: u32 };
    AnimationLayers => "Animation Layers", MainUI, "Animation > Animation Layers: open the Animation Layers toolbar for the selected objects.";
    EnableAnimLayers => "Enable Anim Layers", Loom, "Animation Layers > Enable Anim Layers: put a Layer controller on the selected objects' `position` / `rotation` / `scale` tracks (the Base Layer)." { position: bool, rotation: bool, scale: bool };
    AddAnimLayer => "Add Anim Layer", Loom, "Animation Layers > Add Animation Layer: a new layer (`name`, default AnimLayerNN) on the selected objects; it becomes active." { name: Option<String> };
    DeleteAnimLayer => "Delete Anim Layer", Loom, "Animation Layers > Delete Animation Layer: the active layer.";
    SetActiveAnimLayer => "Set Active Anim Layer", Loom, "Animation Layers > the layer list: make layer `index` (0 = Base Layer) active; transforms then edit it." { index: u32 };
    SetAnimLayerProperty => "Set Anim Layer Property", Loom, "Animation Layers: layer `index`'s `name` On (light bulb), Locked, Output (in the output track) as 0/1, or Weight in percent (animatable)." { index: u32, name: String, value: f32 };
    CopyAnimLayer => "Copy Anim Layer", Loom, "Animation Layers > Copy Animation Layer: the active layer.";
    PasteActiveAnimLayer => "Paste Active Anim Layer", Loom, "Animation Layers > Paste Active Animation Layer: the copied layer replaces the active one.";
    PasteNewAnimLayer => "Paste New Anim Layer", Loom, "Animation Layers > Paste New Layer: the copied layer as a new layer (`name`)." { name: Option<String> };
    CollapseAnimLayer => "Collapse Anim Layer", Loom, "Animation Layers > Collapse Animation Layer: the active layer merges into the one below it.";
    DisableAnimLayers => "Disable Anim Layers", Loom, "Animation Layers > Disable Anim Layer: remove the Layer controller (only the Base Layer left).";
    DeleteReaction => "Delete Reaction", Loom, "Reaction Manager > Delete Selected: a master (with its slaves; `slave` omitted) or one slave." { reaction: u32, slave: Option<u32> };
    ParameterWiringDialog => "Parameter Wiring Dialog...", MainUI, "Open the Parameter Wiring dialog (Ctrl+5 / Animation > Wire Parameters > Wire Parameters...).";
    WireParameter => "Wire Parameter", Loom, "Animation > Wire Parameters: connect `source_param` on `source_node` to `target_param` on `target_node` (`two_way`, `scale`, `offset`, `expression`)." { source_node: u64, source_param: String, target_node: u64, target_param: String, two_way: Option<bool>, scale: Option<f32>, offset: Option<f32>, expression: Option<String> };
    DisconnectWireParameter => "Disconnect Wire Parameter", Loom, "Animation > Wire Parameters > Disconnect: remove parameter wire `index`." { index: u32 };
    AddCustomAttributesDialog => "Add Custom Attributes...", MainUI, "Animation > Add Custom Attributes: open the Add Parameter dialog.";
    ParameterCollector => "Parameter Collector", MainUI, "Animation > Parameter Collector (Alt+2): open the Parameter Collector window.";
    AddCustomAttribute => "Add Custom Attribute", Loom, "Animation > Add Custom Attributes: add a custom attribute (`name`, `attr_type` \"float\"|\"integer\"|\"boolean\", `value`, `min`, `max`) to `id` (or the selection); `current_modifier` (Add to Type: Selected Object's Current Modifier) adds it to the current Attribute Holder instead." { id: Option<u64>, name: String, attr_type: Option<String>, value: Option<f32>, min: Option<f32>, max: Option<f32>, current_modifier: Option<bool> };
    SetCustomAttribute => "Set Custom Attribute", Loom, "Set custom attribute `name` on node `id` to `value`." { id: u64, name: String, value: f32 };
    SetParameterNotes => "Set Parameter Notes", Loom, "Parameter Collector > Notes (right-click a parameter's select button) for custom attribute `name` of node `id`: Parameter Name (the name Parameter Collector shows; empty: its own), URL and Notes; omitted fields keep their text." { id: u64, name: String, display_name: Option<String>, url: Option<String>, notes: Option<String> };
    DeleteCustomAttribute => "Delete Custom Attribute", Loom, "Remove custom attribute `name` from node `id`." { id: u64, name: String };
    CollectorNewCollection => "Parameter Collector New Collection", Loom, "Parameter Collector > New Collection: a new, empty, unnamed collection becomes current (the current one needs a name).";
    CollectorDuplicateCollection => "Parameter Collector Duplicate Collection", Loom, "Parameter Collector > Duplicate Collection: an unnamed copy of the current (named) collection becomes current.";
    CollectorDeleteCollection => "Parameter Collector Delete Collection", Loom, "Parameter Collector > Delete Collection: remove the current (named) collection.";
    CollectorNameCollection => "Parameter Collector Name Collection", Loom, "Parameter Collector's collection name field (Enter): names an unnamed current collection; a named one is duplicated under `name`." { name: String };
    CollectorChooseCollection => "Parameter Collector Choose Collection", Loom, "Parameter Collector's collection list: make collection `index` current." { index: u32 };
    CollectorAddParameters => "Parameter Collector Add Parameters", Loom, "Parameter Collector > Add to Selected Rollout / Add to New Rollout (`new_rollout`): collect `params` (node id and single-value track name, e.g. \"Position X\")." { params: Vec<crate::collector::ParamArg>, new_rollout: bool };
    CollectorSelectParameter => "Parameter Collector Select Parameter", Loom, "Parameter Collector: the Select Parameter button of parameter `index` of rollout `rollout` (toggles; `on` sets)." { rollout: u32, index: u32, on: Option<bool> };
    CollectorSelectRollout => "Parameter Collector Select Rollout", Loom, "Parameter Collector: the bar under rollout `rollout`'s title selects it (only one at a time; again deselects)." { rollout: u32 };
    CollectorSelect => "Parameter Collector Select", Loom, "Parameter Collector > Edit > Select All / Select All Rollout / Select None / Select Invert (`mode`: all, rollout, none, invert)." { mode: String };
    CollectorDeleteSelected => "Parameter Collector Delete Selected", Loom, "Parameter Collector > Delete Selected: the selected parameters.";
    CollectorDeleteAll => "Parameter Collector Delete All", Loom, "Parameter Collector > Delete All: every parameter and rollout.";
    CollectorSetMode => "Parameter Collector Set Mode", Loom, "Parameter Collector > Multiple Edits and Absolute/Relative (`relative` on = Relative)." { multiple_edits: Option<bool>, relative: Option<bool> };
    CollectorSetValue => "Parameter Collector Set Value", Loom, "Parameter Collector: set parameter `index` of rollout `rollout` to `value` (Relative mode: add it); with Multiple Edits the selected parameters of the same kind change by the same amount." { rollout: u32, index: u32, value: f32 };
    CollectorMoveParameters => "Parameter Collector Move Parameters", Loom, "Parameter Collector > Move Up / Move Down / Move Up By Rollout / Move Down By Rollout (`direction`: up, down, up_rollout, down_rollout) for the selected parameters." { direction: String };
    CollectorKey => "Parameter Collector Key", Loom, "Parameter Collector > Key All (`all`) / Key Selected: key the parameters at the current frame (Auto Key on)." { all: bool };
    CollectorReset => "Parameter Collector Reset", Loom, "Parameter Collector > Reset All (`all`) / Reset Selected: numeric parameters to 0." { all: bool };
    CollectorNewRollout => "Parameter Collector New Rollout", Loom, "Parameter Collector > Rollout > New Rollout (with copies of the selected parameters: `selected_parameters`)." { selected_parameters: bool };
    CollectorRenameRollout => "Parameter Collector Rename Rollout", Loom, "Parameter Collector > Rollout > Rename Rollout: the selected rollout." { name: String };
    CollectorDeleteRollout => "Parameter Collector Delete Rollout", Loom, "Parameter Collector > Rollout > Delete Rollout (`move_to` up / down: its parameters go to the rollout above / below)." { move_to: Option<String> };
    CollectorMoveRollout => "Parameter Collector Move Rollout", Loom, "Parameter Collector: drag rollout `from`'s title bar to place `to`." { from: u32, to: u32 };
    CollectorRolloutOpen => "Parameter Collector Rollout Open", Loom, "Parameter Collector: expand or collapse rollout `rollout` (a click on its title bar)." { rollout: u32, open: bool };
    CollectorSetNotes => "Parameter Collector Set Notes", Loom, "Parameter Collector > Notes: Parameter Name (shown instead of the track name; empty: its own), URL and Notes for one parameter (`rollout`, `index`) or all selected ones (Edit > Edit Notes); omitted fields keep their text." { rollout: Option<u32>, index: Option<u32>, display_name: Option<String>, url: Option<String>, notes: Option<String> };
    CollectorTrackBarKeys => "Parameter Collector Track Bar Keys", Loom, "Parameter Collector > Collection > Show Keys / Isolate Keys / Show Selected Keys / Isolate Selected Keys in Track Bar (`option`: show, isolate, show_selected, isolate_selected)." { option: String, on: bool };
    CollectorPutToObject => "Parameter Collector Put to Object", Loom, "Parameter Collector > Put to Object / Link to Object (`link`: the stored copy follows every change): store the current collection on object `id`." { id: u64, link: bool };
    CollectorGetFromObject => "Parameter Collector Get from Object", Loom, "Parameter Collector > Get from Object: collection `index` stored on object `id` becomes current." { id: u64, index: u32 };
    CollectorRemoveFromObject => "Parameter Collector Remove from Object", Loom, "Parameter Collector > Remove from Object: delete collection `index` stored on object `id`." { id: u64, index: u32 };
    CreateContainer => "Create Container", MainUI, "Tools > Containers > Create Container from Selection: wrap the selected objects in a Container node." { name: Option<String>, path: Option<String> };
    SaveContainer => "Save Container", Loom, "Tools > Containers > Save Container: save the selected Container to its definition file (`path`)." { id: Option<u64>, path: Option<String> };
    UnloadContainer => "Unload Container", Loom, "Tools > Containers > Unload Container: save and unload the selected Container's contents." { id: Option<u64> };
    ReloadContainer => "Reload Container", Loom, "Tools > Containers > Reload Container: reload an unloaded Container's contents; a loaded one goes back to its most recently saved definition." { id: Option<u64> };
    SetContainerOpen => "Set Container Open", Loom, "Tools > Containers > Open / Close Container: open or close the selected Container; Close saves its definition and its contents then select as the Container." { id: Option<u64>, open: bool };
    SetContainerDisplayStatus => "Set Container Display Status", Loom, "Container Display rollout > Status: the container `id` (else the selected one) shows its status (Open, Closed, Unloaded, Unsaved) in the viewports; Preferences > Containers > Display Status in Viewports can show or hide every container's." { id: Option<u64>, on: bool };
    SetContainerExpandBoundingBox => "Set Container Expand Bounding Box", Loom, "Container Display rollout > Expand Bounding Box: the selected container `id` (else the selected one) is bracketed with its contents, not only its helper." { id: Option<u64>, on: bool };
    SetContainerOverrideProperties => "Set Container Override Object Properties", Loom, "Container Display rollout > Contents > Override Obj Properties: the objects in container `id` (else the selected one) show, hide and render by the container helper's display colour, display properties, hidden state and Renderable." { id: Option<u64>, on: bool };
    InheritContainer => "Inherit Container", Loom, "File > References > Inherit Container: bring a saved Container definition (`path`) into the scene, closed; without `path` the file dialog shows." { path: Option<String> };
    AddToContainer => "Add Selected To Container", Loom, "Tools > Containers > Add Selected To Container: link `nodes` (else the selected objects) to the open Container `id` (else the selected one)." { id: Option<u64>, nodes: Option<Vec<u64>> };
    RemoveFromContainer => "Remove Selected From Container", Loom, "Tools > Containers > Remove Selected From Container: unlink `nodes` (else the selection) from their open Container." { nodes: Option<Vec<u64>> };
    SelectContentsContainer => "Select Content's Container", Loom, "Tools > Containers > Select Content's Container: select the Container each selected object is in.";
    MakeContainerUnique => "Make All Content Unique", Loom, "Tools > Containers > Make All Content Unique: the Container `id` (else the selected one) opens and no longer references its definition file; its contents become local." { id: Option<u64> };
    MergeContainerSource => "Merge Container Source", Loom, "Tools > Containers > Inherited Content > Merge Container Source: the Container `id` (else the selected one) takes its definition file's most recently saved contents as local content, opens, and no longer references the file." { id: Option<u64> };
    Rename => "Rename", Loom, "Rename a node." { id: u64, name: String };
    SetParent => "Set Parent", Loom, "Link a node to a parent (null unlinks), keeping its world transform." { id: u64, parent: Option<u64> };
    Orbit => "Orbit", Loom, "Set the orbit camera (degrees for angles; roll turns the view about its line of sight)." { yaw: Option<f32>, pitch: Option<f32>, distance: Option<f32>, target: Option<[f32; 3]>, roll: Option<f32> };
    Hotkey => "Hotkey", Loom, "Press a keyboard shortcut by name, e.g. \"W\", \"Ctrl+Z\", \"Alt+Ctrl+Z\"." { chord: String };
    Overlays => "Overlays", Loom, "Toggle edge and vertex overlays." { edges: Option<bool>, vertices: Option<bool> };
}

/// Editable Poly chart actions a later phase implements (the plan id).
pub const DEFERRED_POLY: &[(&str, &str)] = &[];

/// Chart "(Spline)" rows left for phase 9 (Trim / Extend / Cross Insert /
/// Bind need the geometry helpers that phase adds).
/// Chart "Unwrap UVW" rows this program does not implement: 2012+ tools
/// (LSCM, Tweak, Sketch's redesign), Paint Select, Spline Map and the
/// pelt stretcher springs (the pelt here relaxes a boundary circle).
pub const DEFERRED_UNWRAP: &[(&str, &str)] = &[];

/// Chart "Unwrap UVW" rows whose names collide with Main UI / Editable
/// Poly actions: registered with an "(Unwrap)" suffix.
pub const UNWRAP_ALIASES: &[(&str, &str)] = &[
    ("Relax", "Relax (Unwrap)"),
    ("Unhide All", "Unhide All (Unwrap)"),
    ("Unfreeze All", "Unfreeze All (Unwrap)"),
    ("Select By Material ID", "Select By Material ID (Unwrap)"),
    ("Select By Smoothing Group", "Select By Smoothing Group (Unwrap)"),
];

/// Track View chart rows Loom does not implement, with the reason.
pub const DEFERRED_TRACK_VIEW: &[(&str, &str)] = &[];

/// Edit Normals rows whose chart names are taken by other groups' commands.
pub const EDIT_NORMALS_ALIASES: &[(&str, &str)] = &[
    ("Edge Level", "Edge Level (Edit Normals)"),
    ("Face Level", "Face Level (Edit Normals)"),
    ("Object Level", "Object Level (Edit Normals)"),
    ("Vertex Level", "Vertex Level (Edit Normals)"),
];

/// Track View rows whose chart names are taken by other groups' commands.
pub const TRACK_VIEW_ALIASES: &[(&str, &str)] = &[
    ("Collapse All", "Collapse All (Track View)"),
    ("Pan", "Pan (Track View)"),
    ("Select All", "Select All (Track View)"),
    ("Select Children", "Select Children (Track View)"),
    ("Select Invert", "Select Invert (Track View)"),
    ("Select None", "Select None (Track View)"),
];

pub const DEFERRED_SPLINE: &[(&str, &str)] = &[];

/// Actions that this program deliberately does not implement, with the
/// spec section that excludes them.
pub const OUT_OF_SCOPE: &[(&str, &str)] = &[
    ("Hide Particle Systems Toggle", "3"),
    ("Hide Space Warps Toggle", "3"),
    ("Sound Toggle", "3"),
    // Legacy OpenGL-driver-only feature, not in the spec's viewport list.
    ("Virtual Viewport Pan Down", "6.1"),
    ("Virtual Viewport Pan Left", "6.1"),
    ("Virtual Viewport Pan Right", "6.1"),
    ("Virtual Viewport Pan Up", "6.1"),
    ("Virtual Viewport Toggle", "6.1"),
    ("Virtual Viewport Zoom In", "6.1"),
    ("Virtual Viewport Zoom Out", "6.1"),
];

/// Actions that later plans implement; each names its plan.
pub const DEFERRED: &[(&str, &str)] = &[];
