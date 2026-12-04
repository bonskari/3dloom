//! Rendering > Environment and Effects, saved with the scene: the
//! background, global lighting, exposure control, the atmosphere list and
//! the rendering effects list. Colours are sRGB 0–1; the values the
//! reference animates are `Param`s.

use crate::node::NodeId;
use crate::param::Param;
use glam::Vec3;
use serde::{Deserialize, Serialize};

fn p<T: crate::param::Animatable>(v: T) -> Param<T> {
    Param::new(v)
}

/// The coordinates an environment map uses (Bitmap > Coordinates > Environ).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum EnvMapping {
    /// Stretched over the frame.
    #[default]
    Screen,
    /// Latitude-longitude around the world Z axis.
    Spherical,
    Cylindrical,
    ShrinkWrap,
}

impl EnvMapping {
    pub const ALL: [EnvMapping; 4] = [EnvMapping::Screen, EnvMapping::Spherical, EnvMapping::Cylindrical, EnvMapping::ShrinkWrap];

    pub fn label(self) -> &'static str {
        match self {
            EnvMapping::Screen => "Screen",
            EnvMapping::Spherical => "Spherical Environment",
            EnvMapping::Cylindrical => "Cylindrical Environment",
            EnvMapping::ShrinkWrap => "Shrink-wrap Environment",
        }
    }
}

/// Exposure Control drop-down.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ExposureKind {
    /// <no exposure control>
    #[default]
    None,
    Automatic,
    Linear,
    Logarithmic,
    /// A lighting analysis: illuminance or luminance as false colour.
    PseudoColor,
}

impl ExposureKind {
    pub const ALL: [ExposureKind; 5] = [ExposureKind::None, ExposureKind::Automatic, ExposureKind::Linear, ExposureKind::Logarithmic, ExposureKind::PseudoColor];

    pub fn label(self) -> &'static str {
        match self {
            ExposureKind::None => "<no exposure control>",
            ExposureKind::Automatic => "Automatic Exposure Control",
            ExposureKind::Linear => "Linear Exposure Control",
            ExposureKind::Logarithmic => "Logarithmic Exposure Control",
            ExposureKind::PseudoColor => "Pseudo Color Exposure Control",
        }
    }
}

/// Exposure Control rollout and the chosen control's parameters.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ExposureControl {
    pub kind: ExposureKind,
    pub active: bool,
    /// Process Background and Environment Maps.
    pub process_background: bool,
    /// 0–100 (Logarithmic 0–200), default 50.
    pub brightness: Param<f32>,
    /// 0–100, default 50.
    pub contrast: Param<f32>,
    /// Automatic / Linear: −5 to 5 stops.
    pub exposure_value: Param<f32>,
    /// Logarithmic: 0.01–20, default 1.
    pub mid_tones: Param<f32>,
    /// Physical Scale: a standard light's Multiplier times this is its
    /// intensity in candelas, so a surface lit to 1.0 is lit to this many
    /// lux. Desaturate Low Levels judges dim light by it.
    /// 0.001–200000 candelas, default 1500.
    pub physical_scale: Param<f32>,
    /// Color Correction: shift every colour so `correction_color` comes out
    /// white (the eye adapting to a tinted light). Default off.
    pub color_correction: bool,
    pub correction_color: Param<Vec3>,
    /// Desaturate Low Levels: dimly lit colours render as grey tones, as the
    /// eye sees no colour in dim light. Default off.
    pub desaturate_low: bool,
    /// Pseudo Color Exposure Control's parameters.
    pub pseudo: PseudoColor,
}

/// Pseudo Color Exposure Control: Display Type (Quantity, Style, Scale)
/// and Display Range (Min, Max); Physical Scale is the control's own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PseudoColor {
    /// Quantity: Luminance (light reflected off surfaces, cd/m²); off:
    /// Illuminance (light arriving at them, lux), the default.
    pub luminance: bool,
    /// Style: Grayscale (black to white); off: Colored, the default.
    pub grayscale: bool,
    /// Scale: Linear; off: Logarithmic, the default.
    pub linear: bool,
    /// Display Range: values at Min or below take the first colour, at Max
    /// or above the last.
    pub min: Param<f32>,
    pub max: Param<f32>,
}

impl Default for PseudoColor {
    /// Quantity, Style and Scale as the reference states; the reference
    /// gives no Min / Max defaults: 1 and 1000 here.
    fn default() -> Self {
        Self { luminance: false, grayscale: false, linear: false, min: p(1.0), max: p(1000.0) }
    }
}

impl Default for ExposureControl {
    fn default() -> Self {
        Self {
            kind: ExposureKind::None,
            active: true,
            process_background: false,
            brightness: p(50.0),
            contrast: p(50.0),
            exposure_value: p(0.0),
            mid_tones: p(1.0),
            physical_scale: p(1500.0),
            color_correction: false,
            correction_color: p(Vec3::ONE),
            desaturate_low: false,
            pseudo: PseudoColor::default(),
        }
    }
}

/// Fog > Layered > Falloff.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum LayerFalloff {
    Top,
    Bottom,
    #[default]
    None,
}

/// Fog Parameters.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Fog {
    pub color: Param<Vec3>,
    pub fog_background: bool,
    /// Type: Standard (false) or Layered.
    pub layered: bool,
    /// Standard: density grows exponentially with distance instead of linearly.
    pub exponential: bool,
    /// Standard: density (%) at the near and far environment range.
    pub near: Param<f32>,
    pub far: Param<f32>,
    /// Layered: the layer's extent in world units and its density (%).
    pub top: Param<f32>,
    pub bottom: Param<f32>,
    pub density: Param<f32>,
    pub falloff: LayerFalloff,
}

impl Default for Fog {
    fn default() -> Self {
        Self { color: p(Vec3::ONE), fog_background: true, layered: false, exponential: false, near: p(0.0), far: p(100.0), top: p(50.0), bottom: p(0.0), density: p(50.0), falloff: LayerFalloff::None }
    }
}

/// Volume Fog Parameters: without gizmos the fog fills the scene; with
/// atmospheric apparatus picked it fills them. Without noise its density is
/// even, so it is drawn exactly, with no steps to set.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VolumeFog {
    pub color: Param<Vec3>,
    /// 0–20.
    pub density: Param<f32>,
    pub fog_background: bool,
    /// Gizmos > Pick Gizmo: atmospheric apparatus nodes.
    pub gizmos: Vec<NodeId>,
}

impl Default for VolumeFog {
    fn default() -> Self {
        Self { color: p(Vec3::ONE), density: p(5.0), fog_background: true, gizmos: Vec::new() }
    }
}

/// Fire Effect Parameters: flames, fireballs or an explosion inside the
/// picked atmospheric apparatus (nothing renders without one).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FireEffect {
    pub gizmos: Vec<NodeId>,
    pub inner_color: Param<Vec3>,
    pub outer_color: Param<Vec3>,
    pub smoke_color: Param<Vec3>,
    /// Shape: Tendril (true) or Fireball.
    pub tendril: bool,
    pub stretch: Param<f32>,
    /// 0–1.
    pub regularity: Param<f32>,
    pub flame_size: Param<f32>,
    /// 0–10.
    pub flame_detail: Param<f32>,
    pub density: Param<f32>,
    pub samples: Param<u32>,
    pub phase: Param<f32>,
    pub drift: Param<f32>,
    pub explosion: bool,
    pub smoke: bool,
    pub fury: Param<f32>,
}

impl Default for FireEffect {
    fn default() -> Self {
        let c = |r: f32, g: f32, b: f32| p(Vec3::new(r, g, b) / 255.0);
        Self {
            gizmos: Vec::new(),
            inner_color: c(252.0, 202.0, 0.0),
            outer_color: c(225.0, 30.0, 30.0),
            smoke_color: c(26.0, 26.0, 26.0),
            // Flame Type: Fireball.
            tendril: false,
            stretch: p(1.0),
            regularity: p(0.2),
            flame_size: p(35.0),
            flame_detail: p(3.0),
            density: p(15.0),
            samples: p(15),
            phase: p(0.0),
            drift: p(0.0),
            explosion: false,
            smoke: true,
            fury: p(1.0),
        }
    }
}

/// Volume Light Parameters.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VolumeLight {
    /// Pick Light: the lights whose volume glows.
    pub lights: Vec<NodeId>,
    pub fog_color: Param<Vec3>,
    /// Density in percent (2–6 looks natural).
    pub density: Param<f32>,
}

impl Default for VolumeLight {
    fn default() -> Self {
        Self { lights: Vec::new(), fog_color: p(Vec3::ONE), density: p(5.0) }
    }
}

/// File Output Parameters: the image as it is at this point of the
/// effects list goes to a file. Channel: 0 Whole Image, 1 Luminance,
/// 2 Alpha; Affect Source Bitmap passes that channel on as the image.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FileOutput {
    pub path: Option<String>,
    pub channel: u32,
    pub affect_source: bool,
}

impl FileOutput {
    pub const CHANNELS: [&'static str; 3] = ["Whole Image", "Luminance", "Alpha"];
}

// A handful of entries in a list: boxing the larger kinds buys nothing.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum AtmosphereKind {
    Fire(FireEffect),
    Fog(Fog),
    VolumeFog(VolumeFog),
    VolumeLight(VolumeLight),
}

impl AtmosphereKind {
    /// Add Atmospheric Effect list names.
    pub const NAMES: [&'static str; 4] = ["Fire Effect", "Fog", "Volume Fog", "Volume Light"];
    /// The kinds an atmospheric apparatus takes (Add Atmosphere dialog).
    pub const GIZMO_NAMES: [&'static str; 2] = ["Fire Effect", "Volume Fog"];

    pub fn new(name: &str) -> Option<Self> {
        match name {
            "Fire Effect" => Some(Self::Fire(FireEffect::default())),
            "Fog" => Some(Self::Fog(Fog::default())),
            "Volume Fog" => Some(Self::VolumeFog(VolumeFog::default())),
            "Volume Light" => Some(Self::VolumeLight(VolumeLight::default())),
            _ => None,
        }
    }

    pub fn type_name(&self) -> &'static str {
        match self {
            Self::Fire(_) => "Fire Effect",
            Self::Fog(_) => "Fog",
            Self::VolumeFog(_) => "Volume Fog",
            Self::VolumeLight(_) => "Volume Light",
        }
    }

    /// The atmospheric apparatus a Fire Effect or Volume Fog fills.
    pub fn gizmos(&self) -> Option<&Vec<NodeId>> {
        match self {
            Self::Fire(f) => Some(&f.gizmos),
            Self::VolumeFog(v) => Some(&v.gizmos),
            _ => None,
        }
    }

    pub fn gizmos_mut(&mut self) -> Option<&mut Vec<NodeId>> {
        match self {
            Self::Fire(f) => Some(&mut f.gizmos),
            Self::VolumeFog(v) => Some(&mut v.gizmos),
            _ => None,
        }
    }
}

/// One entry of the Atmosphere list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Atmosphere {
    pub name: String,
    pub active: bool,
    pub kind: AtmosphereKind,
}

/// Lens Effects Glow (Image source Whole, Bright filter).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Glow {
    /// Size as a percentage of the image's diagonal.
    pub size: Param<f32>,
    /// Brightness and opacity, percent.
    pub intensity: Param<f32>,
    /// 0: the radial colours only; 100: the glowing pixels' own colour.
    pub use_source_color: Param<f32>,
    /// Radial Color: inner (at the source) and outer.
    pub inner_color: Param<Vec3>,
    pub outer_color: Param<Vec3>,
    /// Image Filters > Bright: pixels brighter than this (0–255) glow.
    pub bright: Param<f32>,
    /// The Star and Streak elements of the same Lens Effects entry (Image
    /// Centers: one per bright area, at its centre).
    pub star: StarElement,
    pub streak: StarElement,
    /// Ray element: `qty` (Num) thin rays, randomly spaced, of random lengths.
    pub ray: StarElement,
    pub ring: RingElement,
    /// Lens Effects Globals > Parameters: Size and Intensity (%) scale every
    /// element, Angle turns the Star / Streak / Ray spokes, Seed varies the
    /// random elements (Ray, Auto Secondary).
    pub globals: LensGlobals,
    pub manual_secondary: ManualSecondary,
    pub auto_secondary: AutoSecondary,
}

impl Default for Glow {
    fn default() -> Self {
        Self {
            size: p(5.0),
            intensity: p(100.0),
            use_source_color: p(100.0),
            inner_color: p(Vec3::ONE),
            outer_color: p(Vec3::ONE),
            bright: p(200.0),
            star: StarElement::star(),
            streak: StarElement::streak(),
            ray: StarElement::ray(),
            ring: RingElement::default(),
            globals: LensGlobals::default(),
            manual_secondary: ManualSecondary::default(),
            auto_secondary: AutoSecondary::default(),
        }
    }
}

/// Lens Effects Globals > Parameters.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LensGlobals {
    /// % applied to every element's size.
    pub size: Param<f32>,
    /// % applied to every element's intensity.
    pub intensity: Param<f32>,
    pub seed: u32,
    /// Degrees added to the elements' angles.
    pub angle: Param<f32>,
}

impl Default for LensGlobals {
    fn default() -> Self {
        Self { size: p(100.0), intensity: p(100.0), seed: 1357, angle: p(0.0) }
    }
}

/// Manual Secondary element: one flare disc on the line from the source
/// through the image centre.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ManualSecondary {
    pub on: bool,
    /// Radius, % of the image diagonal.
    pub size: Param<f32>,
    pub intensity: Param<f32>,
    /// % of the way from the source to the image centre (200: mirrored through it).
    pub plane: Param<f32>,
    pub use_source_color: Param<f32>,
    /// 0 circular, else 3 to 8 sides.
    pub sides: u32,
    pub inner_color: Param<Vec3>,
    pub outer_color: Param<Vec3>,
    pub curves: LensCurves,
}

impl Default for ManualSecondary {
    /// Intensity, Plane, Use Source Color and Sides as the reference's
    /// rollout; Size is this build's (its scale differs from the reference's).
    fn default() -> Self {
        Self { on: false, size: p(5.0), intensity: p(30.0), plane: p(150.0), use_source_color: p(20.0), sides: 0, inner_color: p(Vec3::ONE), outer_color: p(Vec3::ONE), curves: LensCurves::default() }
    }
}

/// Auto Secondary element: Qty flare discs of sizes between Min and Max
/// spread along the line from the source through the image centre; Axis
/// sets how far (1: to the source mirrored through the centre).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AutoSecondary {
    pub on: bool,
    /// Smallest and largest radius, % of the image diagonal.
    pub min: Param<f32>,
    pub max: Param<f32>,
    /// 0 to 10.
    pub axis: Param<f32>,
    pub intensity: Param<f32>,
    pub qty: u32,
    pub use_source_color: Param<f32>,
    /// 0 circular, else 3 to 8 sides.
    pub sides: u32,
    pub inner_color: Param<Vec3>,
    pub outer_color: Param<Vec3>,
    pub curves: LensCurves,
}

impl Default for AutoSecondary {
    /// Intensity, Qty, Use Source Color and Sides as the reference's rollout;
    /// Min, Max and Axis are this build's (their scale differs from the
    /// reference's).
    fn default() -> Self {
        Self { on: false, min: p(1.0), max: p(5.0), axis: p(1.0), intensity: p(30.0), qty: 12, use_source_color: p(20.0), sides: 0, inner_color: p(Vec3::ONE), outer_color: p(Vec3::ONE), curves: LensCurves::default() }
    }
}

/// The curves and Circular Color of a lens element: the Radial Falloff,
/// Circular Falloff and Radial Size dialogs edit the curves, each a list of
/// points (x 0–1 left to right, y 0–1) joined by straight lines.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LensCurves {
    /// Radial Falloff: the weight of the inner Radial Color from the centre
    /// (x 0) to the edge (x 1); the outer colour takes the rest. The
    /// reference's default: 1 at the centre fading to 0 at the edge.
    pub radial_falloff: Vec<[f32; 2]>,
    /// Circular Color: the four quadrant colours, counter-clockwise from
    /// the right (sRGB 0–1).
    pub circular: [Vec3; 4],
    /// Mix: 0 the Radial Color only, 100 the Circular Color only.
    pub mix: f32,
    /// Circular Falloff: across each quadrant (x 0–1), the weight of its
    /// colour against the next quadrant's.
    pub circular_falloff: Vec<[f32; 2]>,
    /// Radial Size: the element's size around its centre (x 0–1 a full
    /// turn counter-clockwise from the right), as a fraction of Size. The
    /// reference's default: 1 all the way round.
    pub radial_size: Vec<[f32; 2]>,
    /// Which points of each curve are Bezier points (the curve passes
    /// through them smoothly) rather than corner points; index-aligned with
    /// the points, missing entries are corners.
    pub radial_falloff_bezier: Vec<bool>,
    pub circular_falloff_bezier: Vec<bool>,
    pub radial_size_bezier: Vec<bool>,
    /// A Bezier point's handle: the slope (dy/dx) the curve passes through
    /// it with, its two handles in line; None (or missing) takes the slope
    /// between its neighbours.
    pub radial_falloff_slopes: Vec<Option<f32>>,
    pub circular_falloff_slopes: Vec<Option<f32>>,
    pub radial_size_slopes: Vec<Option<f32>>,
}

impl Default for LensCurves {
    /// The curves as the reference describes them; the Circular Color
    /// swatches (white) and Mix (0) are this build's.
    fn default() -> Self {
        let fade = vec![[0.0, 1.0], [1.0, 0.0]];
        Self { radial_falloff: fade.clone(), circular: [Vec3::ONE; 4], mix: 0.0, circular_falloff: fade, radial_size: vec![[0.0, 1.0], [1.0, 1.0]], radial_falloff_bezier: Vec::new(), circular_falloff_bezier: Vec::new(), radial_size_bezier: Vec::new(), radial_falloff_slopes: Vec::new(), circular_falloff_slopes: Vec::new(), radial_size_slopes: Vec::new() }
    }
}

impl LensCurves {
    /// The value of curve `points` at `x` (straight between points, held
    /// past the ends).
    pub fn at(points: &[[f32; 2]], x: f32) -> f32 {
        let Some(first) = points.first() else { return 1.0 };
        if x <= first[0] {
            return first[1];
        }
        for w in points.windows(2) {
            if x <= w[1][0] {
                let span = w[1][0] - w[0][0];
                let k = if span > 1e-6 { (x - w[0][0]) / span } else { 1.0 };
                return w[0][1] + (w[1][1] - w[0][1]) * k;
            }
        }
        points.last().unwrap()[1]
    }

    /// The value of curve `points` at `x` with its Bezier points: a segment
    /// with a Bezier end is a cubic whose slope there is the point's handle
    /// slope (`slopes`), else the slope between that point's neighbours (an
    /// end point's: its segment's); a corner point keeps its segment's
    /// straight slope. Held past the ends.
    pub fn at_curve(points: &[[f32; 2]], bezier: &[bool], slopes: &[Option<f32>], x: f32) -> f32 {
        let smooth = |i: usize| bezier.get(i).copied().unwrap_or(false);
        let Some(first) = points.first() else { return 1.0 };
        if x <= first[0] {
            return first[1];
        }
        let slope = |a: [f32; 2], b: [f32; 2]| if (b[0] - a[0]).abs() > 1e-6 { (b[1] - a[1]) / (b[0] - a[0]) } else { 0.0 };
        for i in 0..points.len().saturating_sub(1) {
            let (p0, p1) = (points[i], points[i + 1]);
            if x <= p1[0] {
                let span = p1[0] - p0[0];
                if span <= 1e-6 {
                    return p1[1];
                }
                let k = (x - p0[0]) / span;
                let straight = slope(p0, p1);
                if !smooth(i) && !smooth(i + 1) {
                    return p0[1] + (p1[1] - p0[1]) * k;
                }
                let tangent = |j: usize| -> f32 {
                    if !smooth(j) {
                        return straight;
                    }
                    if let Some(s) = slopes.get(j).copied().flatten() {
                        return s;
                    }
                    let a = points[j.saturating_sub(1)];
                    let b = points[(j + 1).min(points.len() - 1)];
                    slope(a, b)
                };
                let (m0, m1) = (tangent(i) * span, tangent(i + 1) * span);
                let (k2, k3) = (k * k, k * k * k);
                return (2.0 * k3 - 3.0 * k2 + 1.0) * p0[1] + (k3 - 2.0 * k2 + k) * m0 + (-2.0 * k3 + 3.0 * k2) * p1[1] + (k3 - k2) * m1;
            }
        }
        points.last().unwrap()[1]
    }
}

/// Lens Effects Star / Streak element: spokes from each bright area's centre
/// (a Streak is a band through it: two opposite spokes).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StarElement {
    pub on: bool,
    /// Spoke length, % of the image diagonal.
    pub size: Param<f32>,
    /// Brightness and opacity, percent.
    pub intensity: Param<f32>,
    /// Spoke width, % of the frame (its diagonal).
    pub width: Param<f32>,
    /// Starting angle of the spokes, degrees.
    pub angle: Param<f32>,
    /// Tip width as % of the base width: 0 a sharp point, over 100 flared.
    pub taper: Param<f32>,
    /// Sharpness 0-10: higher is crisper, lower glows.
    pub sharp: Param<f32>,
    /// Number of spokes (Star only; 6 by default).
    pub qty: u32,
    pub use_source_color: Param<f32>,
    pub inner_color: Param<Vec3>,
    pub outer_color: Param<Vec3>,
    pub curves: LensCurves,
}

impl StarElement {
    /// This build's starting values (the reference documents only Qty 6).
    pub fn star() -> Self {
        Self { on: false, size: p(10.0), intensity: p(100.0), width: p(1.0), angle: p(0.0), taper: p(0.0), sharp: p(8.0), qty: 6, use_source_color: p(0.0), inner_color: p(Vec3::ONE), outer_color: p(Vec3::ONE), curves: LensCurves::default() }
    }

    pub fn streak() -> Self {
        Self { size: p(30.0), width: p(0.5), taper: p(100.0), qty: 2, ..Self::star() }
    }

    pub fn ray() -> Self {
        Self { size: p(20.0), width: p(0.15), qty: 100, ..Self::star() }
    }
}

/// Lens Effects Ring element: a colour band round each bright area's centre.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RingElement {
    pub on: bool,
    /// Radius, % of the image diagonal.
    pub size: Param<f32>,
    pub intensity: Param<f32>,
    /// Where the ring sits on the line from the source through the image
    /// centre: % of that distance (0 at the source; this build's unit).
    pub plane: Param<f32>,
    /// Band thickness, pixels.
    pub thickness: Param<f32>,
    pub use_source_color: Param<f32>,
    pub inner_color: Param<Vec3>,
    pub outer_color: Param<Vec3>,
    pub curves: LensCurves,
}

impl Default for RingElement {
    /// This build's starting values.
    fn default() -> Self {
        Self { on: false, size: p(5.0), intensity: p(100.0), plane: p(0.0), thickness: p(4.0), use_source_color: p(0.0), inner_color: p(Vec3::ONE), outer_color: p(Vec3::ONE), curves: LensCurves::default() }
    }
}

impl Default for StarElement {
    fn default() -> Self {
        Self::star()
    }
}

/// Blur > Blur Type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum BlurType {
    #[default]
    Uniform,
    Directional,
    Radial,
}

/// Blur Parameters (Pixel Selections: Whole Image or Non-Background).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Blur {
    pub blur_type: BlurType,
    /// Uniform and Radial Pixel Radius, in pixels.
    pub radius: Param<f32>,
    /// Directional: U / V Pixel Radius (pixels), Trail (−100 to 100), Rotation (degrees).
    pub u_radius: Param<f32>,
    pub v_radius: Param<f32>,
    pub u_trail: Param<f32>,
    pub v_trail: Param<f32>,
    pub rotation: Param<f32>,
    /// Radial: Trail (−100 to 100) and the X / Y Origin in output pixels.
    pub radial_trail: Param<f32>,
    pub origin: [f32; 2],
    pub affect_alpha: bool,
    /// Pixel Selections: Non-Background instead of Whole Image.
    pub non_background: bool,
    /// Brighten and Blend (percent) of the selection.
    pub brighten: Param<f32>,
    pub blend: Param<f32>,
}

impl Default for Blur {
    fn default() -> Self {
        Self {
            blur_type: BlurType::Uniform,
            radius: p(2.0),
            u_radius: p(2.0),
            v_radius: p(2.0),
            u_trail: p(0.0),
            v_trail: p(0.0),
            rotation: p(0.0),
            radial_trail: p(0.0),
            origin: [320.0, 240.0],
            affect_alpha: true,
            non_background: false,
            brighten: p(0.0),
            blend: p(0.0),
        }
    }
}

/// Brightness and Contrast Parameters.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BrightnessContrast {
    /// 0–1, 0.5 leaves the image as it is.
    pub brightness: Param<f32>,
    pub contrast: Param<f32>,
    pub ignore_background: bool,
}

impl Default for BrightnessContrast {
    fn default() -> Self {
        Self { brightness: p(0.5), contrast: p(0.5), ignore_background: false }
    }
}

/// Color Balance Parameters.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ColorBalance {
    /// −100 to 100 each.
    pub cyan_red: Param<f32>,
    pub magenta_green: Param<f32>,
    pub yellow_blue: Param<f32>,
    pub preserve_luminosity: bool,
    pub ignore_background: bool,
}

impl Default for ColorBalance {
    fn default() -> Self {
        Self { cyan_red: p(0.0), magenta_green: p(0.0), yellow_blue: p(0.0), preserve_luminosity: false, ignore_background: false }
    }
}

/// Film Grain Parameters.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FilmGrain {
    /// 0–10.
    pub grain: Param<f32>,
    pub ignore_background: bool,
}

impl Default for FilmGrain {
    fn default() -> Self {
        Self { grain: p(0.2), ignore_background: false }
    }
}

/// Motion Blur Parameters: the objects with Image Motion Blur smeared over
/// Duration frames (the virtual shutter) at this place in the effects list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MotionBlurEffect {
    pub duration: Param<f32>,
}

impl Default for MotionBlurEffect {
    fn default() -> Self {
        Self { duration: p(1.0) }
    }
}

/// Depth of Field Parameters (Focal Parameters: Custom).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DepthOfField {
    /// Focal Point: Pick Node; None uses the camera's target distance.
    pub focal_node: Option<NodeId>,
    /// Horiz / Vert Focal Loss: the largest blur, in pixels.
    pub horiz_loss: Param<f32>,
    pub vert_loss: Param<f32>,
    /// Focal Range: in focus this far either side of the focal point (world units).
    pub focal_range: Param<f32>,
    /// Focal Limit: the blur is at its largest this far either side.
    pub focal_limit: Param<f32>,
}

impl Default for DepthOfField {
    fn default() -> Self {
        Self { focal_node: None, horiz_loss: p(10.0), vert_loss: p(10.0), focal_range: p(100.0), focal_limit: p(200.0) }
    }
}

// A handful of entries in a list: boxing the larger kinds buys nothing.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum EffectKind {
    Glow(Glow),
    Blur(Blur),
    BrightnessContrast(BrightnessContrast),
    ColorBalance(ColorBalance),
    FilmGrain(FilmGrain),
    DepthOfField(DepthOfField),
    FileOutput(FileOutput),
    MotionBlur(MotionBlurEffect),
}

impl EffectKind {
    /// Add Effect list names.
    pub const NAMES: [&'static str; 8] = ["Lens Effects", "Blur", "Brightness and Contrast", "Color Balance", "File Output", "Film Grain", "Motion Blur", "Depth of Field"];

    pub fn new(name: &str) -> Option<Self> {
        match name {
            "Lens Effects" | "Glow" => Some(Self::Glow(Glow::default())),
            "Blur" => Some(Self::Blur(Blur::default())),
            "Brightness and Contrast" => Some(Self::BrightnessContrast(BrightnessContrast::default())),
            "Color Balance" => Some(Self::ColorBalance(ColorBalance::default())),
            "Film Grain" => Some(Self::FilmGrain(FilmGrain::default())),
            "Depth of Field" => Some(Self::DepthOfField(DepthOfField::default())),
            "File Output" => Some(Self::FileOutput(FileOutput::default())),
            "Motion Blur" => Some(Self::MotionBlur(MotionBlurEffect::default())),
            _ => None,
        }
    }

    pub fn type_name(&self) -> &'static str {
        match self {
            Self::Glow(_) => "Lens Effects",
            Self::Blur(_) => "Blur",
            Self::BrightnessContrast(_) => "Brightness and Contrast",
            Self::ColorBalance(_) => "Color Balance",
            Self::FilmGrain(_) => "Film Grain",
            Self::DepthOfField(_) => "Depth of Field",
            Self::FileOutput(_) => "File Output",
            Self::MotionBlur(_) => "Motion Blur",
        }
    }
}

/// One entry of the Effects list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RenderEffect {
    pub name: String,
    pub active: bool,
    pub kind: EffectKind,
}

/// The Environment and Effects dialog's values.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Environment {
    /// Background > Color.
    pub background: Param<Vec3>,
    /// Background > Environment Map (a bitmap file) and Use Map.
    pub background_map: Option<String>,
    pub use_map: bool,
    pub map_mapping: EnvMapping,
    /// The Environment Map's Select Bitmap Image File > Gamma choice.
    pub map_gamma: crate::material::BitmapGamma,
    /// Global Lighting: Tint and Level multiply every light except ambient.
    pub tint: Param<Vec3>,
    pub level: Param<f32>,
    /// Global Lighting > Ambient.
    pub ambient: Param<Vec3>,
    pub exposure: ExposureControl,
    pub atmospheres: Vec<Atmosphere>,
    pub effects: Vec<RenderEffect>,
}

impl Default for Environment {
    fn default() -> Self {
        Self {
            background: p(Vec3::ZERO),
            background_map: None,
            use_map: false,
            map_mapping: EnvMapping::Screen,
            map_gamma: crate::material::BitmapGamma::System,
            tint: p(Vec3::ONE),
            level: p(1.0),
            // Black, as the reference: what no light reaches renders black.
            ambient: p(Vec3::ZERO),
            exposure: ExposureControl::default(),
            atmospheres: Vec::new(),
            effects: Vec::new(),
        }
    }
}

impl Environment {
    /// The environment map a render draws behind the scene (Use Map on and a file chosen).
    pub fn map(&self) -> Option<&str> {
        self.background_map.as_deref().filter(|_| self.use_map)
    }

    /// A list name not used yet: `base`, then "base 1", "base 2", ...
    pub fn unique_name(names: &[&str], base: &str) -> String {
        if !names.contains(&base) {
            return base.to_owned();
        }
        (1..).map(|i| format!("{base} {i}")).find(|n| !names.contains(&n.as_str())).expect("unbounded")
    }
}
