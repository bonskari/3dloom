//! xView (Views menu / [+] menu): mesh checks on the selected Editable Poly
//! and Editable Mesh objects, shown in the viewports as highlighted
//! sub-objects with the test's name and result.

use crate::state::AppState;
use glam::Vec3;
use loom_mesh::Mesh;
use loom_scene::NodeId;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum XViewTest {
    FaceOrientation,
    OverlappingFaces,
    OpenEdges,
    MultipleEdges,
    IsolatedVertices,
    OverlappingVertices,
    TVertices,
    MissingUvw,
    FlippedUvwFaces,
    OverlappedUvwFaces,
}

impl XViewTest {
    pub const ALL: [XViewTest; 10] = [
        XViewTest::FaceOrientation, XViewTest::OverlappingFaces, XViewTest::OpenEdges, XViewTest::MultipleEdges,
        XViewTest::IsolatedVertices, XViewTest::OverlappingVertices, XViewTest::TVertices, XViewTest::MissingUvw,
        XViewTest::FlippedUvwFaces, XViewTest::OverlappedUvwFaces,
    ];

    pub fn label(self) -> &'static str {
        match self {
            XViewTest::FaceOrientation => "Face Orientation",
            XViewTest::OverlappingFaces => "Overlapping Faces",
            XViewTest::OpenEdges => "Open Edges",
            XViewTest::MultipleEdges => "Multiple Edges",
            XViewTest::IsolatedVertices => "Isolated Vertices",
            XViewTest::OverlappingVertices => "Overlapping Vertices",
            XViewTest::TVertices => "T-Vertices",
            XViewTest::MissingUvw => "Missing UVW Coordinates",
            XViewTest::FlippedUvwFaces => "Flipped UVW Faces",
            XViewTest::OverlappedUvwFaces => "Overlapped UVW Faces",
        }
    }

    pub fn parse(s: &str) -> Option<XViewTest> {
        Self::ALL.into_iter().find(|t| t.label().eq_ignore_ascii_case(s.trim()))
    }

    /// The tests with a Tolerance (Configure).
    pub fn configurable(self) -> bool {
        matches!(self, XViewTest::OverlappingFaces | XViewTest::OverlappingVertices)
    }
}

/// What a test flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum XViewKind {
    Vertices,
    Edges,
    Faces,
}

/// xView settings and the active test.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct XView {
    pub test: Option<XViewTest>,
    pub tolerance: f32,
    pub see_through: bool,
    pub auto_update: bool,
    pub display_on_top: bool,
}

impl Default for XView {
    fn default() -> Self {
        Self { test: None, tolerance: 0.001, see_through: false, auto_update: true, display_on_top: false }
    }
}

/// One object's flagged sub-objects (vertex, half-edge or face indices).
#[derive(Debug, Clone, PartialEq)]
pub struct XViewHits {
    pub node: NodeId,
    pub kind: XViewKind,
    pub items: Vec<u32>,
}

/// The kind of sub-object a test flags.
pub fn kind_of(test: XViewTest) -> XViewKind {
    match test {
        XViewTest::OpenEdges | XViewTest::MultipleEdges => XViewKind::Edges,
        XViewTest::IsolatedVertices | XViewTest::OverlappingVertices | XViewTest::TVertices => XViewKind::Vertices,
        _ => XViewKind::Faces,
    }
}

/// Runs `test` on one mesh (object space; the tolerance is in its units).
pub fn check(mesh: &Mesh, test: XViewTest, tolerance: f32, eye: Option<Vec3>) -> Vec<u32> {
    let hes = mesh.half_edges();
    match test {
        XViewTest::OpenEdges => (0..hes.len())
            .filter(|i| hes[*i].face.is_some() && hes[hes[*i].twin.0 as usize].face.is_none())
            .map(|i| i as u32)
            .collect(),
        // A half-edge structure holds each edge between at most two faces.
        XViewTest::MultipleEdges => Vec::new(),
        XViewTest::IsolatedVertices => mesh.vertices().iter().enumerate().filter(|(_, v)| v.he.is_none()).map(|(i, _)| i as u32).collect(),
        XViewTest::OverlappingVertices => {
            let vs = mesh.vertices();
            let mut out = Vec::new();
            for i in 0..vs.len() {
                if vs.iter().enumerate().any(|(j, w)| j != i && (w.position - vs[i].position).length() <= tolerance) {
                    out.push(i as u32);
                }
            }
            out
        }
        XViewTest::OverlappingFaces => {
            let faces: Vec<(Vec3, Vec3, Vec<Vec3>)> = (0..mesh.face_count())
                .filter_map(|f| {
                    let pts = mesh.face_positions(loom_mesh::FaceId(f as u32))?;
                    let n = mesh.face_normal(loom_mesh::FaceId(f as u32));
                    Some((n, pts[0], pts))
                })
                .collect();
            let mut out = Vec::new();
            for (i, (n, p0, pts)) in faces.iter().enumerate() {
                // Another face coplanar with this one and with a vertex of it inside this face.
                let hit = faces.iter().enumerate().any(|(j, (m, q0, qs))| {
                    j != i && n.cross(*m).length() < 1e-4 && (*q0 - *p0).dot(*n).abs() <= tolerance && qs.iter().any(|q| inside(pts, *n, *q) && !pts.iter().any(|p| (*p - *q).length() <= tolerance))
                });
                if hit {
                    out.push(i as u32);
                }
            }
            out
        }
        // An inner vertex where three edges meet, two of them running on in a
        // straight line through it (the stem of a T); border vertices are left out.
        XViewTest::TVertices => {
            let mut nbrs: Vec<Vec<u32>> = vec![Vec::new(); mesh.vertex_count()];
            let mut border = vec![false; mesh.vertex_count()];
            for h in hes {
                let (a, b) = (h.origin.0, hes[h.twin.0 as usize].origin.0);
                if h.face.is_none() || hes[h.twin.0 as usize].face.is_none() {
                    border[a as usize] = true;
                }
                if !nbrs[a as usize].contains(&b) {
                    nbrs[a as usize].push(b);
                }
            }
            let vs = mesh.vertices();
            (0..vs.len())
                .filter(|v| {
                    let n = &nbrs[*v];
                    if border[*v] {
                        return false;
                    }
                    let dirs: Vec<Vec3> = n.iter().map(|w| (vs[*w as usize].position - vs[*v].position).normalize_or_zero()).collect();
                    n.len() == 3 && (0..3).any(|i| (i + 1..3).any(|j| dirs[i].dot(dirs[j]) < -0.9999))
                })
                .map(|v| v as u32)
                .collect()
        }
        // Faces whose UV polygon covers part of another face's (touching edges do not count).
        XViewTest::OverlappedUvwFaces => {
            let tris: Vec<Vec<[glam::Vec2; 3]>> = (0..mesh.face_count())
                .map(|f| {
                    let uv: Vec<glam::Vec2> = mesh.face_corners(loom_mesh::FaceId(f as u32)).unwrap_or_default().iter().filter_map(|c| mesh.corner_uv(1, *c)).map(|u| u.truncate()).collect();
                    (1..uv.len().saturating_sub(1)).map(|k| [uv[0], uv[k], uv[k + 1]]).collect()
                })
                .collect();
            (0..tris.len())
                .filter(|i| (0..tris.len()).any(|j| j != *i && tris[*i].iter().any(|a| tris[j].iter().any(|b| uv_tris_overlap(a, b)))))
                .map(|i| i as u32)
                .collect()
        }
        // Faces whose back is toward the viewer.
        XViewTest::FaceOrientation => match eye {
            Some(e) => (0..mesh.face_count())
                .filter(|f| {
                    let id = loom_mesh::FaceId(*f as u32);
                    mesh.face_positions(id).is_some_and(|p| mesh.face_normal(id).dot(e - p[0]) < 0.0)
                })
                .map(|f| f as u32)
                .collect(),
            None => Vec::new(),
        },
        XViewTest::MissingUvw => match mesh.map(1) {
            None => (0..mesh.face_count() as u32).collect(),
            Some(_) => (0..mesh.face_count())
                .filter(|f| mesh.face_corners(loom_mesh::FaceId(*f as u32)).is_some_and(|cs| cs.iter().any(|c| mesh.corner_uv(1, *c).is_none())))
                .map(|f| f as u32)
                .collect(),
        },
        XViewTest::FlippedUvwFaces => (0..mesh.face_count())
            .filter(|f| {
                let Some(cs) = mesh.face_corners(loom_mesh::FaceId(*f as u32)) else { return false };
                let uv: Vec<Vec3> = cs.iter().filter_map(|c| mesh.corner_uv(1, *c)).collect();
                if uv.len() != cs.len() || uv.len() < 3 {
                    return false;
                }
                // Signed area in UV: negative winding is flipped.
                let area: f32 = (0..uv.len()).map(|k| uv[k].x * uv[(k + 1) % uv.len()].y - uv[(k + 1) % uv.len()].x * uv[k].y).sum();
                area < 0.0
            })
            .map(|f| f as u32)
            .collect(),
    }
}

/// Whether two UV triangles share some area (separating axis test; a shared
/// edge or corner is no overlap).
fn uv_tris_overlap(a: &[glam::Vec2; 3], b: &[glam::Vec2; 3]) -> bool {
    let area = |t: &[glam::Vec2; 3]| (t[1] - t[0]).perp_dot(t[2] - t[0]).abs();
    if area(a) < 1e-10 || area(b) < 1e-10 {
        return false;
    }
    for t in [a, b] {
        for k in 0..3 {
            let e = t[(k + 1) % 3] - t[k];
            let axis = glam::Vec2::new(-e.y, e.x);
            let span = |u: &[glam::Vec2; 3]| u.iter().map(|p| p.dot(axis)).fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), d| (lo.min(d), hi.max(d)));
            let ((a0, a1), (b0, b1)) = (span(a), span(b));
            let eps = 1e-6 * axis.length().max(1e-12);
            if a1 <= b0 + eps || b1 <= a0 + eps {
                return false;
            }
        }
    }
    true
}

/// Whether `q` lies inside the convex-or-not polygon `pts` (normal `n`), by winding.
fn inside(pts: &[Vec3], n: Vec3, q: Vec3) -> bool {
    let mut angle = 0.0;
    for k in 0..pts.len() {
        let (a, b) = (pts[k] - q, pts[(k + 1) % pts.len()] - q);
        if a.length() < 1e-6 || b.length() < 1e-6 {
            return false;
        }
        angle += a.cross(b).dot(n).atan2(a.dot(b));
    }
    angle.abs() > std::f32::consts::PI
}

/// The active test on every selected Editable Poly / Mesh object (others are
/// unsupported), with the message the viewport shows.
pub fn results(state: &AppState, eye: Option<Vec3>) -> (Vec<XViewHits>, String) {
    let Some(test) = state.xview.test else { return (Vec::new(), String::new()) };
    if state.selection.is_empty() {
        return (Vec::new(), "No selection".into());
    }
    let mut hits = Vec::new();
    for id in &state.selection {
        let Some(n) = state.scene.node(*id) else { continue };
        if !matches!(n.object, loom_scene::ObjectKind::EditablePoly(_) | loom_scene::ObjectKind::EditableMesh(_)) {
            continue;
        }
        let mesh = n.cage_mesh();
        let local_eye = eye.map(|e| state.scene.object_matrix(*id).inverse().transform_point3(e));
        hits.push(XViewHits { node: *id, kind: kind_of(test), items: check(&mesh, test, state.xview.tolerance, local_eye) });
    }
    if hits.is_empty() {
        return (hits, "Unsupported object type".into());
    }
    let count: usize = hits.iter().map(|h| h.items.len()).sum();
    let what = match kind_of(test) {
        XViewKind::Vertices => "Vertices",
        XViewKind::Edges => "Edges",
        XViewKind::Faces => "Faces",
    };
    (hits, format!("{count} {what}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_edges_isolated_and_overlapping_vertices() {
        // A plane's four border edges are open; a box has none.
        let plane = loom_mesh::standard_primitives::plane_segmented(10.0, 10.0, 1, 1);
        assert_eq!(check(&plane, XViewTest::OpenEdges, 0.001, None).len(), 4);
        let bx = loom_mesh::box_primitive(Vec3::splat(5.0));
        assert!(check(&bx, XViewTest::OpenEdges, 0.001, None).is_empty());
        assert!(check(&bx, XViewTest::IsolatedVertices, 0.001, None).is_empty());
        assert!(check(&bx, XViewTest::OverlappingVertices, 0.001, None).is_empty());
        assert_eq!(check(&bx, XViewTest::OverlappingVertices, 100.0, None).len(), 8, "every corner within 100 of another");
        // Seen from straight above the centre, every face but the top turns its back.
        assert_eq!(check(&bx, XViewTest::FaceOrientation, 0.001, Some(Vec3::new(0.0, 0.0, 100.0))).len(), 5, "the four sides (seen from inside their planes) and the bottom");
    }

    #[test]
    fn t_vertices_and_overlapped_uvw_faces() {
        // One face below, two above: the inner vertex at (1, 1) meets the edges
        // to (0, 1), (2, 1) (in line) and (1, 2); the border's (1, 2) is no T.
        let p = |x: f32, y: f32| Vec3::new(x, y, 0.0);
        let t = loom_mesh::standard_primitives::build_merged(&[
            vec![p(0.0, 0.0), p(2.0, 0.0), p(2.0, 1.0), p(1.0, 1.0), p(0.0, 1.0)],
            vec![p(0.0, 1.0), p(1.0, 1.0), p(1.0, 2.0), p(0.0, 2.0)],
            vec![p(1.0, 1.0), p(2.0, 1.0), p(2.0, 2.0), p(1.0, 2.0)],
        ]);
        let hit = check(&t, XViewTest::TVertices, 0.001, None);
        assert_eq!(hit.len(), 1, "{hit:?}");
        assert_eq!(t.vertices()[hit[0] as usize].position, p(1.0, 1.0));
        let plane = loom_mesh::standard_primitives::plane_segmented(10.0, 10.0, 3, 3);
        assert!(check(&plane, XViewTest::TVertices, 0.001, None).is_empty(), "a grid's inner vertices meet four edges");
        let bx = loom_mesh::box_primitive(Vec3::splat(5.0));
        assert!(check(&bx, XViewTest::TVertices, 0.001, None).is_empty(), "a box's corners meet three edges, none in line");
        // A plane's UVs lie side by side; the same UVs on every face overlap.
        let mut plane = loom_mesh::standard_primitives::plane_segmented(10.0, 10.0, 2, 2);
        assert!(check(&plane, XViewTest::OverlappedUvwFaces, 0.001, None).is_empty(), "a plane's faces sit side by side in UV");
        let corners: Vec<Vec<loom_mesh::HalfEdgeId>> = (0..plane.face_count()).map(|f| plane.face_corners(loom_mesh::FaceId(f as u32)).unwrap()).collect();
        let square = [Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 0.0), Vec3::new(0.0, 1.0, 0.0)];
        for cs in &corners[..2] {
            for (c, uv) in cs.iter().zip(square) {
                plane.set_corner_uv(1, *c, uv);
            }
        }
        let mut hit = check(&plane, XViewTest::OverlappedUvwFaces, 0.001, None);
        hit.sort();
        assert_eq!(hit, vec![0, 1], "the two faces given the same square");
    }
}
