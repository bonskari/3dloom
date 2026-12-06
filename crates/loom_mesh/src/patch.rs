//! Editable Patch: bicubic Bezier patches over a lattice of vertices and
//! handles (edge vectors). Quad patches are tensor-product cubics, tri
//! patches cubic triangles; the interior control points are automatic
//! (a quad's are the bicubic Coons interior of its four edges, so a patch
//! with straight handles is flat). A patch mesh is tessellated by Steps
//! for display and rendering.

use crate::indexed::{IndexedFace, IndexedMesh};
use crate::{FaceId, Mesh};
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// An edge between two vertices with its two handles: `vec[0]` next to
/// `v[0]`, `vec[1]` next to `v[1]` (indices into `PatchMesh::vecs`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PatchEdge {
    pub v: [u32; 2],
    pub vec: [u32; 2],
}

/// A tri (3 corners) or quad (4 corners) patch, corners counter-clockwise
/// seen from the side its normal points to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Patch {
    pub v: Vec<u32>,
    #[serde(default = "one_u32")]
    pub smoothing_groups: u32,
    #[serde(default = "one_u16")]
    pub material_id: u16,
    /// Geometry > Hide: the patch is not drawn, rendered or picked.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
}

fn one_u32() -> u32 {
    1
}
fn one_u16() -> u16 {
    1
}

impl Patch {
    pub fn new(v: Vec<u32>) -> Self {
        Self { v, smoothing_groups: 1, material_id: 1, hidden: false }
    }
    pub fn is_quad(&self) -> bool {
        self.v.len() == 4
    }
}

/// Geometry > Bind: vertex `vert` held on the edge `a`–`b` of another
/// patch at `t` along it from `a` (Unbind lets it go).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PatchBind {
    pub vert: u32,
    pub a: u32,
    pub b: u32,
    pub t: f32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PatchMesh {
    pub verts: Vec<Vec3>,
    pub vecs: Vec<Vec3>,
    pub edges: Vec<PatchEdge>,
    pub patches: Vec<Patch>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub binds: Vec<PatchBind>,
    /// Vertices of type Corner; every other vertex is Coplanar (the default).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub corner: Vec<u32>,
    /// Selection > Lock Handles: moving one handle of a Corner vertex moves
    /// all of its handles.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lock_handles: bool,
    /// Vertices Create made at the Vertex level that no patch uses yet:
    /// kept when unused vertices are dropped.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub loose: Vec<u32>,
    /// Surface Properties > Edit Vertex Colors, per vertex (empty, or past
    /// its end: white, white, opaque).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paint: Vec<VertexPaint>,
}

/// A patch vertex's colour, illumination colour and alpha (linear 0-1).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct VertexPaint {
    pub color: [f32; 3],
    pub illum: [f32; 3],
    pub alpha: f32,
}

impl Default for VertexPaint {
    fn default() -> Self {
        Self { color: [1.0; 3], illum: [1.0; 3], alpha: 1.0 }
    }
}

impl VertexPaint {
    fn mix(items: &[(VertexPaint, f32)]) -> VertexPaint {
        let mut out = VertexPaint { color: [0.0; 3], illum: [0.0; 3], alpha: 0.0 };
        for (p, w) in items {
            for k in 0..3 {
                out.color[k] += p.color[k] * w;
                out.illum[k] += p.illum[k] * w;
            }
            out.alpha += p.alpha * w;
        }
        out
    }
}

/// Bevel Smoothing: how the side patches of an extrusion meet the patches
/// around them (Start) and the extruded patches (Finish).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum BevelSmoothing {
    /// The sides leave the surface along it (small angles to the neighbours).
    Smooth,
    /// Straight sides.
    #[default]
    Linear,
    /// The sides' handles are left as the extrusion made them.
    None,
}

/// Cubic Bezier point.
fn bez(p: [Vec3; 4], t: f32) -> Vec3 {
    let s = 1.0 - t;
    p[0] * (s * s * s) + p[1] * (3.0 * s * s * t) + p[2] * (3.0 * s * t * t) + p[3] * (t * t * t)
}

/// A cubic cut in half (de Casteljau at 0.5).
fn split_half(c: [Vec3; 4]) -> ([Vec3; 4], [Vec3; 4]) {
    let (q0, q1, q2) = (c[0].lerp(c[1], 0.5), c[1].lerp(c[2], 0.5), c[2].lerp(c[3], 0.5));
    let (r0, r1) = (q0.lerp(q1, 0.5), q1.lerp(q2, 0.5));
    let m = r0.lerp(r1, 0.5);
    ([c[0], q0, r0, m], [m, r1, q2, c[3]])
}

/// The cubic from `p0` to `p3` passing through `q1` at a third and `q2` at two thirds.
fn fit_cubic(p0: Vec3, q1: Vec3, q2: Vec3, p3: Vec3) -> [Vec3; 4] {
    let a = q1 * 27.0 - p0 * 8.0 - p3;
    let b = q2 * 27.0 - p0 - p3 * 8.0;
    [p0, (a * 2.0 - b) / 18.0, (b * 2.0 - a) / 18.0, p3]
}

impl PatchMesh {
    /// The edge joining `a` and `b`: (index, true when stored as b→a).
    pub fn edge_index(&self, a: u32, b: u32) -> Option<(usize, bool)> {
        self.edges.iter().position(|e| e.v == [a, b]).map(|i| (i, false)).or_else(|| self.edges.iter().position(|e| e.v == [b, a]).map(|i| (i, true)))
    }

    /// Vertex `v`'s colours (white and opaque unless painted).
    pub fn paint_of(&self, v: u32) -> VertexPaint {
        self.paint.get(v as usize).copied().unwrap_or_default()
    }

    /// Sets vertex `v`'s colours (the list grows to it).
    pub fn set_paint(&mut self, v: u32, p: VertexPaint) {
        if self.paint.len() <= v as usize {
            self.paint.resize(v as usize + 1, VertexPaint::default());
        }
        self.paint[v as usize] = p;
    }

    /// A new vertex at `p` with the colours of `like` (none: white).
    fn push_vertex(&mut self, p: Vec3, like: Option<u32>) -> u32 {
        let id = self.verts.len() as u32;
        self.verts.push(p);
        if let Some(l) = like.filter(|_| !self.paint.is_empty()) {
            let c = self.paint_of(l);
            self.set_paint(id, c);
        }
        id
    }

    /// The edge a–b, made with straight handles (at a third and two thirds)
    /// when it does not exist yet.
    pub fn ensure_edge(&mut self, a: u32, b: u32) -> usize {
        if let Some((i, _)) = self.edge_index(a, b) {
            return i;
        }
        let (pa, pb) = (self.verts[a as usize], self.verts[b as usize]);
        let h0 = self.vecs.len() as u32;
        self.vecs.push(pa.lerp(pb, 1.0 / 3.0));
        self.vecs.push(pa.lerp(pb, 2.0 / 3.0));
        self.edges.push(PatchEdge { v: [a, b], vec: [h0, h0 + 1] });
        self.edges.len() - 1
    }

    /// Adds a patch on existing vertices (edges made as needed).
    pub fn add_patch(&mut self, v: Vec<u32>) -> usize {
        self.loose.retain(|l| !v.contains(l));
        for k in 0..v.len() {
            self.ensure_edge(v[k], v[(k + 1) % v.len()]);
        }
        self.patches.push(Patch::new(v));
        self.patches.len() - 1
    }

    /// The control points of the directed edge a→b: [a, handle at a, handle at b, b].
    pub fn edge_curve(&self, a: u32, b: u32) -> [Vec3; 4] {
        let (pa, pb) = (self.verts[a as usize], self.verts[b as usize]);
        match self.edge_index(a, b) {
            Some((i, rev)) => {
                let e = &self.edges[i];
                let (h0, h1) = (self.vecs[e.vec[0] as usize], self.vecs[e.vec[1] as usize]);
                if rev { [pa, h1, h0, pb] } else { [pa, h0, h1, pb] }
            }
            None => [pa, pa.lerp(pb, 1.0 / 3.0), pa.lerp(pb, 2.0 / 3.0), pb],
        }
    }

    /// The 4 × 4 control net of a quad patch, `b[i][j]` with i along
    /// corner 0 → 1 and j along corner 0 → 3.
    pub fn quad_net(&self, p: &Patch) -> [[Vec3; 4]; 4] {
        let v = &p.v;
        let e0 = self.edge_curve(v[0], v[1]);
        let e1 = self.edge_curve(v[1], v[2]);
        let e2 = self.edge_curve(v[3], v[2]);
        let e3 = self.edge_curve(v[0], v[3]);
        let mut b = [[Vec3::ZERO; 4]; 4];
        for k in 0..4 {
            b[k][0] = e0[k];
            b[3][k] = e1[k];
            b[k][3] = e2[k];
            b[0][k] = e3[k];
        }
        // Coons interior (the bilinearly blended patch of the four edges).
        let c = |b: &[[Vec3; 4]; 4], i: usize, j: usize| -> Vec3 {
            let (fi, fj) = (|x: usize| if i == 1 { x } else { 3 - x }, |x: usize| if j == 1 { x } else { 3 - x });
            let g = |x: usize, y: usize| b[fi(x)][fj(y)];
            (g(0, 0) * -4.0 + (g(1, 0) + g(0, 1)) * 6.0 - (g(3, 0) + g(0, 3)) * 2.0 + (g(3, 1) + g(1, 3)) * 3.0 - g(3, 3)) / 9.0
        };
        let (b11, b21, b12, b22) = (c(&b, 1, 1), c(&b, 2, 1), c(&b, 1, 2), c(&b, 2, 2));
        b[1][1] = b11;
        b[2][1] = b21;
        b[1][2] = b12;
        b[2][2] = b22;
        b
    }

    /// The ten control points of a tri patch: corners, the six edge
    /// handles and the automatic centre.
    fn tri_net(&self, p: &Patch) -> TriNet {
        let v = &p.v;
        let e0 = self.edge_curve(v[0], v[1]);
        let e1 = self.edge_curve(v[1], v[2]);
        let e2 = self.edge_curve(v[2], v[0]);
        let corners = (e0[0] + e1[0] + e2[0]) / 3.0;
        let edge_avg = (e0[1] + e0[2] + e1[1] + e1[2] + e2[1] + e2[2]) / 6.0;
        TriNet { e0, e1, e2, centre: edge_avg + (edge_avg - corners) * 0.5 }
    }

    /// A point of a quad patch at (u, v).
    pub fn quad_point(&self, p: &Patch, u: f32, v: f32) -> Vec3 {
        let b = self.quad_net(p);
        let rows: [Vec3; 4] = std::array::from_fn(|j| bez([b[0][j], b[1][j], b[2][j], b[3][j]], u));
        bez(rows, v)
    }

    /// A point of patch `p` at (u, v): a quad's tensor-product point, a tri's
    /// point with weights (u, v, 1 − u − v) towards its corners 0, 1, 2.
    pub fn surface_point(&self, p: usize, u: f32, v: f32) -> Option<Vec3> {
        let pa = self.patches.get(p)?;
        if pa.v.iter().any(|i| *i as usize >= self.verts.len()) {
            return None;
        }
        match pa.v.len() {
            4 => Some(self.quad_point(pa, u, v)),
            3 => Some(self.tri_net(pa).point(u, v, (1.0 - u - v).max(0.0))),
            _ => None,
        }
    }

    /// The normal at a patch's first corner direction (flat estimate from the corners).
    pub fn patch_normal(&self, p: usize) -> Vec3 {
        let Some(pa) = self.patches.get(p) else { return Vec3::Z };
        let pts: Vec<Vec3> = pa.v.iter().map(|i| self.verts[*i as usize]).collect();
        let mut n = Vec3::ZERO;
        for i in 0..pts.len() {
            n += pts[i].cross(pts[(i + 1) % pts.len()]);
        }
        n.normalize_or_zero()
    }

    /// Patch Grids > Quad Patch: `width` along X, `length` along Y, centred
    /// on the origin, `lsegs` × `wsegs` quad patches facing +Z.
    pub fn quad_grid(length: f32, width: f32, lsegs: u32, wsegs: u32) -> Self {
        let (ls, ws) = (lsegs.max(1), wsegs.max(1));
        let mut pm = PatchMesh::default();
        for j in 0..=ls {
            for i in 0..=ws {
                pm.verts.push(Vec3::new(-width * 0.5 + width * i as f32 / ws as f32, -length * 0.5 + length * j as f32 / ls as f32, 0.0));
            }
        }
        let id = |i: u32, j: u32| j * (ws + 1) + i;
        for j in 0..ls {
            for i in 0..ws {
                pm.add_patch(vec![id(i, j), id(i + 1, j), id(i + 1, j + 1), id(i, j + 1)]);
            }
        }
        pm
    }

    /// Patch Grids > Tri Patch: the rectangle cut by one diagonal into two
    /// tri patches facing +Z.
    pub fn tri_grid(length: f32, width: f32) -> Self {
        let (w, l) = (width * 0.5, length * 0.5);
        let mut pm = PatchMesh { verts: vec![Vec3::new(-w, -l, 0.0), Vec3::new(w, -l, 0.0), Vec3::new(w, l, 0.0), Vec3::new(-w, l, 0.0)], ..Default::default() };
        pm.add_patch(vec![0, 1, 2]);
        pm.add_patch(vec![0, 2, 3]);
        pm
    }

    /// Convert to Editable Patch from a mesh: triangles become tri patches,
    /// quads quad patches, larger polygons a fan of tri patches; the handles
    /// lie on the straight edges, so the surface keeps its shape.
    pub fn from_mesh(mesh: &Mesh) -> Self {
        let mut pm = PatchMesh { verts: mesh.vertices().iter().map(|v| v.position).collect(), ..Default::default() };
        for f in 0..mesh.face_count() {
            let Some(ids) = mesh.face_vertex_ids(FaceId(f as u32)) else { continue };
            let ids: Vec<u32> = ids.iter().map(|v| v.0).collect();
            let face = &mesh.faces()[f];
            let push = |pm: &mut PatchMesh, v: Vec<u32>| {
                let i = pm.add_patch(v);
                pm.patches[i].smoothing_groups = face.smoothing_groups;
                // Mesh faces store ID − 1 (Set ID 1 is 0); patches the ID itself.
                pm.patches[i].material_id = face.material_id.saturating_add(1);
            };
            match ids.len() {
                3 | 4 => push(&mut pm, ids),
                n if n > 4 => {
                    for k in 1..n - 1 {
                        push(&mut pm, vec![ids[0], ids[k], ids[k + 1]]);
                    }
                }
                _ => {}
            }
        }
        pm
    }

    /// The tessellated surface: each patch edge cut into `steps + 1`
    /// segments. Edges inside a patch are invisible unless `interior`
    /// (Show Interior Edges).
    pub fn tessellate(&self, steps: u32, interior: bool) -> Mesh {
        self.tessellate_normals(steps, interior, false)
    }

    /// As `tessellate`; with `true_normals` (Use True Patch Normals) every
    /// face corner carries the patch surface's own normal there as an
    /// explicit normal, instead of shading by smoothing groups.
    pub fn tessellate_normals(&self, steps: u32, interior: bool, true_normals: bool) -> Mesh {
        self.tessellate_with(steps, interior, true, true_normals).or_else(|_| self.tessellate_with(steps, interior, false, true_normals)).unwrap_or_default()
    }

    fn tessellate_with(&self, steps: u32, interior: bool, shared: bool, true_normals: bool) -> Result<Mesh, String> {
        let n = (steps.min(100) + 1) as usize;
        let mut im = IndexedMesh::default();
        let mut vis: Vec<Vec<bool>> = Vec::new();
        let mut corner_ids: HashMap<(usize, u32), u32> = HashMap::new();
        let mut edge_ids: HashMap<(usize, usize, usize), u32> = HashMap::new();
        let painted = !self.paint.is_empty();
        let attrs = |p: VertexPaint| (p.color, p.illum, p.alpha, false);
        // Central differences (the Bezier polynomials run on past the patch).
        const E: f32 = 1e-3;
        for (pi, p) in self.patches.iter().enumerate() {
            let scope = if shared { usize::MAX } else { pi };
            if p.v.iter().any(|v| *v as usize >= self.verts.len()) || !(p.v.len() == 3 || p.v.len() == 4) {
                continue;
            }
            // The id of point k (0..=n from a) on the edge a→b.
            let mut edge_point = |im: &mut IndexedMesh, a: u32, b: u32, k: usize| -> u32 {
                if k == 0 || k == n {
                    let v = if k == 0 { a } else { b };
                    return *corner_ids.entry((scope, v)).or_insert_with(|| {
                        let id = im.add_vertex(self.verts[v as usize], None);
                        if painted {
                            im.vattrs[id as usize] = attrs(self.paint_of(v));
                        }
                        id
                    });
                }
                let (ei, rev) = self.edge_index(a, b).unwrap_or((usize::MAX, false));
                let kk = if rev { n - k } else { k };
                let key = (scope, ei, kk);
                if let Some(id) = edge_ids.get(&key) {
                    return *id;
                }
                let curve = if ei == usize::MAX { self.edge_curve(a, b) } else { let e = &self.edges[ei]; self.edge_curve(e.v[0], e.v[1]) };
                let t = if ei == usize::MAX { k as f32 / n as f32 } else { kk as f32 / n as f32 };
                let id = im.add_vertex(bez(curve, t), None);
                if painted {
                    let (x, y) = if ei == usize::MAX { (a, b) } else { (self.edges[ei].v[0], self.edges[ei].v[1]) };
                    im.vattrs[id as usize] = attrs(VertexPaint::mix(&[(self.paint_of(x), 1.0 - t), (self.paint_of(y), t)]));
                }
                if ei != usize::MAX {
                    edge_ids.insert(key, id);
                }
                id
            };
            let face = |ids: Vec<u32>, normals: Option<Vec<Vec3>>| {
                let mut f = IndexedFace { ids, smoothing_groups: p.smoothing_groups, material_id: p.material_id.saturating_sub(1), hidden: p.hidden, ..Default::default() };
                if let Some(ns) = normals {
                    f.uv.insert(crate::NORMALS_CHANNEL, ns);
                }
                f
            };
            let corner_paint: Vec<VertexPaint> = p.v.iter().map(|v| self.paint_of(*v)).collect();
            if p.is_quad() {
                let v = &p.v;
                let net = self.quad_net(p);
                let at = |u: f32, w: f32| {
                    let rows: [Vec3; 4] = std::array::from_fn(|jj| bez([net[0][jj], net[1][jj], net[2][jj], net[3][jj]], u));
                    bez(rows, w)
                };
                let normal = |i: usize, j: usize| {
                    let (u, w) = (i as f32 / n as f32, j as f32 / n as f32);
                    (at(u + E, w) - at(u - E, w)).cross(at(u, w + E) - at(u, w - E)).normalize_or_zero()
                };
                let mut g = vec![vec![0u32; n + 1]; n + 1];
                for (i, row) in g.iter_mut().enumerate() {
                    for (j, cell) in row.iter_mut().enumerate() {
                        *cell = if j == 0 {
                            edge_point(&mut im, v[0], v[1], i)
                        } else if j == n {
                            edge_point(&mut im, v[3], v[2], i)
                        } else if i == 0 {
                            edge_point(&mut im, v[0], v[3], j)
                        } else if i == n {
                            edge_point(&mut im, v[1], v[2], j)
                        } else {
                            let (u, w) = (i as f32 / n as f32, j as f32 / n as f32);
                            let id = im.add_vertex(at(u, w), None);
                            if painted {
                                let c = &corner_paint;
                                im.vattrs[id as usize] = attrs(VertexPaint::mix(&[(c[0], (1.0 - u) * (1.0 - w)), (c[1], u * (1.0 - w)), (c[2], u * w), (c[3], (1.0 - u) * w)]));
                            }
                            id
                        };
                    }
                }
                for j in 0..n {
                    for i in 0..n {
                        let ns = true_normals.then(|| vec![normal(i, j), normal(i + 1, j), normal(i + 1, j + 1), normal(i, j + 1)]);
                        im.faces.push(face(vec![g[i][j], g[i + 1][j], g[i + 1][j + 1], g[i][j + 1]], ns));
                        vis.push(vec![interior || j == 0, interior || i + 1 == n, interior || j + 1 == n, interior || i == 0]);
                    }
                }
            } else {
                let v = &p.v;
                let net = self.tri_net(p);
                // The normal at (a, b, c) / n: along corner 0 → 1 across corner 0 → 2.
                let normal = |q: (usize, usize)| {
                    let (b, c) = (q.0 as f32 / n as f32, q.1 as f32 / n as f32);
                    let a = 1.0 - b - c;
                    let db = net.point(a - E, b + E, c) - net.point(a + E, b - E, c);
                    let dc = net.point(a - E, b, c + E) - net.point(a + E, b, c - E);
                    db.cross(dc).normalize_or_zero()
                };
                // Point (a, b, c), a + b + c = n: weights towards corners 0, 1, 2.
                let mut pts: HashMap<(usize, usize), u32> = HashMap::new();
                for b in 0..=n {
                    for c in 0..=(n - b) {
                        let a = n - b - c;
                        let id = if c == 0 {
                            edge_point(&mut im, v[0], v[1], b)
                        } else if a == 0 {
                            edge_point(&mut im, v[1], v[2], c)
                        } else if b == 0 {
                            edge_point(&mut im, v[2], v[0], a)
                        } else {
                            let (wa, wb, wc) = (a as f32 / n as f32, b as f32 / n as f32, c as f32 / n as f32);
                            let id = im.add_vertex(net.point(wa, wb, wc), None);
                            if painted {
                                let k = &corner_paint;
                                im.vattrs[id as usize] = attrs(VertexPaint::mix(&[(k[0], wa), (k[1], wb), (k[2], wc)]));
                            }
                            id
                        };
                        pts.insert((b, c), id);
                    }
                }
                let on_border = |x: (usize, usize), y: (usize, usize)| {
                    let a = |q: (usize, usize)| n - q.0 - q.1;
                    (x.1 == 0 && y.1 == 0) || (a(x) == 0 && a(y) == 0) || (x.0 == 0 && y.0 == 0)
                };
                for b in 0..n {
                    for c in 0..(n - b) {
                        let tri_cells = [[(b, c), (b + 1, c), (b, c + 1)]];
                        let down = if n - b - c >= 2 { Some([(b + 1, c), (b + 1, c + 1), (b, c + 1)]) } else { None };
                        for cell in tri_cells.iter().chain(down.iter()) {
                            let ns = true_normals.then(|| cell.iter().map(|q| normal(*q)).collect());
                            im.faces.push(face(cell.iter().map(|q| pts[q]).collect(), ns));
                            vis.push((0..3).map(|k| interior || on_border(cell[k], cell[(k + 1) % 3])).collect());
                        }
                    }
                }
            }
        }
        crate::tri_mesh::build(&im, &vis)
    }

    /// The lattice the sub-object levels pick on: vertices `0..verts`, then
    /// the handles as loose vertices, and one polygon per patch.
    pub fn cage(&self) -> Mesh {
        let mut im = IndexedMesh::default();
        for p in self.verts.iter().chain(self.vecs.iter()) {
            let id = im.add_vertex(*p, None);
            im.keep.insert(id);
        }
        // Vertices and handles of hidden patches only are hidden too.
        if self.patches.iter().any(|p| p.hidden) {
            let nv = self.verts.len();
            let mut shown = vec![false; nv + self.vecs.len()];
            for p in self.patches.iter().filter(|p| !p.hidden) {
                for k in 0..p.v.len() {
                    shown[p.v[k] as usize] = true;
                    if let Some((e, _)) = self.edge_index(p.v[k], p.v[(k + 1) % p.v.len()]) {
                        for h in self.edges[e].vec {
                            shown[nv + h as usize] = true;
                        }
                    }
                }
            }
            let used: BTreeSet<u32> = self.patches.iter().flat_map(|p| p.v.iter().copied()).collect();
            for (i, a) in im.vattrs.iter_mut().enumerate() {
                a.3 = !shown[i] && (i >= nv || used.contains(&(i as u32)));
            }
        }
        let loose = im.clone();
        // A patch flipped against its neighbours would repeat a directed
        // edge, which the half-edge cage cannot hold: such a patch goes in
        // wound the other way (its polygon keeps its place and corners).
        let mut used: std::collections::HashSet<(u32, u32)> = std::collections::HashSet::new();
        for p in &self.patches {
            let n = p.v.len();
            let directed = |v: &[u32]| (0..n).map(|k| (v[k], v[(k + 1) % n])).collect::<Vec<_>>();
            let mut ids = p.v.clone();
            if directed(&ids).iter().any(|e| used.contains(e)) {
                ids.reverse();
            }
            used.extend(directed(&ids));
            im.faces.push(IndexedFace { ids, smoothing_groups: p.smoothing_groups, material_id: p.material_id.saturating_sub(1), hidden: p.hidden, ..Default::default() });
        }
        im.build().or_else(|_| loose.build()).unwrap_or_default()
    }

    /// The lattice moved as the cage was: a vertex carries its handles
    /// along unless those were moved themselves.
    pub fn with_cage(&self, cage: &Mesh) -> PatchMesh {
        let nv = self.verts.len();
        let mut out = self.clone();
        if cage.vertex_count() != nv + self.vecs.len() {
            return out;
        }
        let pos = |i: usize| cage.vertices()[i].position;
        let moved_vec: Vec<bool> = (0..self.vecs.len()).map(|h| pos(nv + h) != self.vecs[h]).collect();
        for (h, m) in moved_vec.iter().enumerate() {
            if *m {
                out.vecs[h] = pos(nv + h);
            }
        }
        // A handle moved at a vertex that stayed: a Coplanar vertex's other
        // handles turn with it (the same rotation about the vertex, so they
        // stay in one plane); a Corner vertex's move with it under Lock Handles.
        for v in 0..nv {
            if pos(v) != self.verts[v] {
                continue;
            }
            let hs: Vec<usize> = self.edges.iter().flat_map(|e| (0..2).filter(move |s| e.v[*s] as usize == v).map(move |s| e.vec[s] as usize)).collect();
            let Some(&m) = hs.iter().find(|h| moved_vec[**h]) else { continue };
            let o = self.verts[v];
            let (from, to) = ((self.vecs[m] - o).normalize_or_zero(), (pos(nv + m) - o).normalize_or_zero());
            let corner = self.corner.contains(&(v as u32));
            for &h in hs.iter().filter(|h| !moved_vec[**h]) {
                if corner {
                    if self.lock_handles {
                        out.vecs[h] = self.vecs[h] + (pos(nv + m) - self.vecs[m]);
                    }
                } else if from != Vec3::ZERO && to != Vec3::ZERO {
                    out.vecs[h] = o + glam::Quat::from_rotation_arc(from, to) * (self.vecs[h] - o);
                }
            }
        }
        for v in 0..nv {
            let delta = pos(v) - self.verts[v];
            if delta == Vec3::ZERO {
                continue;
            }
            out.verts[v] = pos(v);
            for e in &self.edges {
                for s in 0..2 {
                    if e.v[s] as usize == v && !moved_vec[e.vec[s] as usize] {
                        out.vecs[e.vec[s] as usize] += delta;
                    }
                }
            }
        }
        out.apply_binds();
        out
    }

    /// Patches using each edge.
    fn edge_uses(&self) -> Vec<usize> {
        let mut uses = vec![0usize; self.edges.len()];
        for p in &self.patches {
            for k in 0..p.v.len() {
                if let Some((i, _)) = self.edge_index(p.v[k], p.v[(k + 1) % p.v.len()]) {
                    uses[i] += 1;
                }
            }
        }
        uses
    }

    /// The edge is used by one patch only (Add Tri / Add Quad need that).
    pub fn is_open_edge(&self, e: usize) -> bool {
        self.edge_uses().get(e).is_some_and(|u| *u == 1)
    }

    /// Drops vertices, handles and edges nothing uses, renumbering the rest.
    pub fn compact(&mut self) {
        let used_edges: BTreeSet<usize> = self
            .patches
            .iter()
            .flat_map(|p| (0..p.v.len()).filter_map(|k| self.edge_index(p.v[k], p.v[(k + 1) % p.v.len()]).map(|x| x.0)).collect::<Vec<_>>())
            .collect();
        let edges: Vec<PatchEdge> = used_edges.iter().map(|i| self.edges[*i].clone()).collect();
        let loose: Vec<u32> = self.loose.iter().copied().filter(|v| (*v as usize) < self.verts.len()).collect();
        let used_v: BTreeSet<u32> = self.patches.iter().flat_map(|p| p.v.iter().copied()).chain(edges.iter().flat_map(|e| e.v)).chain(loose.iter().copied()).collect();
        let used_h: BTreeSet<u32> = edges.iter().flat_map(|e| e.vec).collect();
        let vmap: BTreeMap<u32, u32> = used_v.iter().enumerate().map(|(i, v)| (*v, i as u32)).collect();
        let hmap: BTreeMap<u32, u32> = used_h.iter().enumerate().map(|(i, h)| (*h, i as u32)).collect();
        if !self.paint.is_empty() {
            self.paint = used_v.iter().map(|v| self.paint_of(*v)).collect();
        }
        self.loose = loose.iter().map(|v| vmap[v]).collect();
        self.verts = used_v.iter().map(|v| self.verts[*v as usize]).collect();
        self.vecs = used_h.iter().map(|h| self.vecs[*h as usize]).collect();
        self.edges = edges.into_iter().map(|e| PatchEdge { v: [vmap[&e.v[0]], vmap[&e.v[1]]], vec: [hmap[&e.vec[0]], hmap[&e.vec[1]]] }).collect();
        for p in &mut self.patches {
            for v in &mut p.v {
                *v = vmap[v];
            }
        }
        self.corner = self.corner.iter().filter_map(|v| vmap.get(v).copied()).collect();
        self.binds.retain_mut(|b| match (vmap.get(&b.vert), vmap.get(&b.a), vmap.get(&b.b)) {
            (Some(v), Some(a), Some(c)) => {
                (b.vert, b.a, b.b) = (*v, *a, *c);
                true
            }
            _ => false,
        });
    }

    /// Delete (patch level): the patches go, with what only they used.
    pub fn delete_patches(&mut self, ids: &[usize]) {
        let del: BTreeSet<usize> = ids.iter().copied().collect();
        let mut i = 0;
        self.patches.retain(|_| {
            let keep = !del.contains(&i);
            i += 1;
            keep
        });
        self.compact();
    }

    /// The patches a sub-object selection deletes: the selected patches, the
    /// patches along the selected edges and the patches using the selected
    /// vertices (Delete at a patch level, the Delete Patch modifier).
    pub fn patches_of_selection(&self, verts: &[u32], edges: &[usize], patches: &[usize]) -> BTreeSet<usize> {
        let mut del: BTreeSet<usize> = patches.iter().copied().filter(|p| *p < self.patches.len()).collect();
        for e in edges.iter().filter_map(|e| self.edges.get(*e)) {
            let [a, b] = e.v;
            for (i, p) in self.patches.iter().enumerate() {
                let n = p.v.len();
                if (0..n).any(|k| (p.v[k], p.v[(k + 1) % n]) == (a, b) || (p.v[k], p.v[(k + 1) % n]) == (b, a)) {
                    del.insert(i);
                }
            }
        }
        if !verts.is_empty() {
            let vs: BTreeSet<u32> = verts.iter().copied().collect();
            for (i, p) in self.patches.iter().enumerate() {
                if p.v.iter().any(|v| vs.contains(v)) {
                    del.insert(i);
                }
            }
        }
        del
    }

    /// The tessellated points along edge `e` at `steps` (both ends included),
    /// computed as `tessellate` computes them, so they are the surface's own
    /// vertex positions.
    pub fn edge_points(&self, e: usize, steps: u32) -> Vec<Vec3> {
        let Some(edge) = self.edges.get(e) else { return Vec::new() };
        let n = (steps.min(100) + 1) as usize;
        let curve = self.edge_curve(edge.v[0], edge.v[1]);
        let mut pts = vec![self.verts[edge.v[0] as usize]];
        pts.extend((1..n).map(|k| bez(curve, k as f32 / n as f32)));
        pts.push(self.verts[edge.v[1] as usize]);
        pts
    }

    /// The edges used by one patch only (Select Open Edges).
    pub fn open_edges(&self) -> Vec<usize> {
        self.edge_uses().iter().enumerate().filter(|(_, u)| **u == 1).map(|(i, _)| i).collect()
    }

    /// The tessellated faces of each patch at `steps`, in order: a patch of
    /// either kind is cut into (Steps + 1)² faces; a patch `tessellate`
    /// skips has none.
    pub fn patch_face_ranges(&self, steps: u32) -> Vec<std::ops::Range<usize>> {
        let n = (steps.min(100) + 1) as usize;
        let mut at = 0;
        self.patches
            .iter()
            .map(|p| {
                let valid = (p.v.len() == 3 || p.v.len() == 4) && p.v.iter().all(|v| (*v as usize) < self.verts.len());
                let r = at..at + if valid { n * n } else { 0 };
                at = r.end;
                r
            })
            .collect()
    }

    /// A copy holding only the patches `ids` (Detach), with what they use.
    pub fn extract(&self, ids: &[usize]) -> PatchMesh {
        let keep: BTreeSet<usize> = ids.iter().copied().filter(|p| *p < self.patches.len()).collect();
        let mut out = self.clone();
        out.loose.clear();
        let mut i = 0;
        out.patches.retain(|_| {
            let k = keep.contains(&i);
            i += 1;
            k
        });
        out.compact();
        out
    }

    /// Break (vertex level): each patch past the first using vertex `v` gets
    /// its own copy of it, with its own copies of the edges (and their
    /// handles) at it, so the patches come apart there. Returns how many
    /// vertices were added.
    pub fn break_vertex(&mut self, v: u32) -> usize {
        let users: Vec<usize> = (0..self.patches.len()).filter(|p| self.patches[*p].v.contains(&v)).collect();
        let mut added = 0;
        for &p in users.iter().skip(1) {
            let nv = self.push_vertex(self.verts[v as usize], Some(v));
            let corners = self.patches[p].v.clone();
            let n = corners.len();
            let k = corners.iter().position(|c| *c == v).expect("the patch uses the vertex");
            for other in [corners[(k + n - 1) % n], corners[(k + 1) % n]] {
                // The patch's edge to its neighbour corner, rebuilt on the copy with the same handles.
                let Some((e, rev)) = self.edge_index(v, other) else { continue };
                let old = self.edges[e].clone();
                let (h_v, h_o) = if rev { (old.vec[1], old.vec[0]) } else { (old.vec[0], old.vec[1]) };
                let h0 = self.vecs.len() as u32;
                self.vecs.push(self.vecs[h_v as usize]);
                self.vecs.push(self.vecs[h_o as usize]);
                if self.edge_index(nv, other).is_none() {
                    self.edges.push(PatchEdge { v: [nv, other], vec: [h0, h0 + 1] });
                }
            }
            self.patches[p].v[k] = nv;
            if self.corner.contains(&v) {
                self.corner.push(nv);
            }
            added += 1;
        }
        self.compact();
        added
    }

    /// Delete (vertex level): the patches using the vertices go.
    pub fn delete_vertices(&mut self, verts: &[u32]) {
        let del: BTreeSet<u32> = verts.iter().copied().collect();
        self.loose.retain(|v| !del.contains(v));
        let ids: Vec<usize> = self.patches.iter().enumerate().filter(|(_, p)| p.v.iter().any(|v| del.contains(v))).map(|(i, _)| i).collect();
        self.delete_patches(&ids);
    }

    /// Add Tri / Add Quad: a new patch on an open edge, continuing the
    /// surface outward in the plane of the patch it borders. Returns the
    /// new patch.
    pub fn add_on_edge(&mut self, e: usize, quad: bool) -> Result<usize, String> {
        if !self.is_open_edge(e) {
            return Err("Add Tri / Add Quad need an open edge (used by one patch)".into());
        }
        let [x, y] = self.edges[e].v;
        // The direction the bordering patch runs along the edge.
        let (pi, a, b) = self
            .patches
            .iter()
            .enumerate()
            .find_map(|(pi, p)| {
                (0..p.v.len()).find_map(|k| {
                    let (a, b) = (p.v[k], p.v[(k + 1) % p.v.len()]);
                    ((a, b) == (x, y) || (a, b) == (y, x)).then_some((pi, a, b))
                })
            })
            .ok_or("the edge borders no patch")?;
        let (pa, pb) = (self.verts[a as usize], self.verts[b as usize]);
        let n = self.patch_normal(pi);
        let out = (pb - pa).cross(n).normalize_or_zero() * pa.distance(pb);
        let id = if quad {
            let c = self.verts.len() as u32;
            self.verts.push(pa + out);
            self.verts.push(pb + out);
            self.add_patch(vec![b, a, c, c + 1])
        } else {
            let c = self.verts.len() as u32;
            self.verts.push((pa + pb) * 0.5 + out);
            self.add_patch(vec![b, a, c])
        };
        Ok(id)
    }

    /// Weld: selected vertices closer than `threshold` merge at their
    /// average. Returns how many vertices went.
    pub fn weld(&mut self, verts: &[u32], threshold: f32) -> usize {
        let sel: Vec<u32> = verts.iter().copied().filter(|v| (*v as usize) < self.verts.len()).collect();
        let mut target: BTreeMap<u32, u32> = BTreeMap::new();
        for (i, a) in sel.iter().enumerate() {
            if target.contains_key(a) {
                continue;
            }
            let mut cluster = vec![*a];
            for b in &sel[i + 1..] {
                if !target.contains_key(b) && self.verts[*a as usize].distance(self.verts[*b as usize]) <= threshold {
                    cluster.push(*b);
                }
            }
            if cluster.len() > 1 {
                let avg = cluster.iter().map(|v| self.verts[*v as usize]).sum::<Vec3>() / cluster.len() as f32;
                let old = self.verts[*a as usize];
                self.verts[*a as usize] = avg;
                for v in &cluster {
                    target.insert(*v, *a);
                }
                // Handles at the welded vertex follow it.
                let d = avg - old;
                for e in &self.edges {
                    for s in 0..2 {
                        if cluster.contains(&e.v[s]) {
                            self.vecs[e.vec[s] as usize] += if e.v[s] == *a { d } else { avg - self.verts[e.v[s] as usize] };
                        }
                    }
                }
            }
        }
        let gone = target.iter().filter(|(k, v)| k != v).count();
        if gone == 0 {
            return 0;
        }
        let map = |v: u32| target.get(&v).copied().unwrap_or(v);
        for e in &mut self.edges {
            e.v = [map(e.v[0]), map(e.v[1])];
        }
        // Edges collapsed to a point go; doubled edges keep the first.
        let mut seen: BTreeSet<(u32, u32)> = BTreeSet::new();
        self.edges.retain(|e| e.v[0] != e.v[1] && seen.insert((e.v[0].min(e.v[1]), e.v[0].max(e.v[1]))));
        for p in &mut self.patches {
            for v in &mut p.v {
                *v = map(*v);
            }
            p.v.dedup();
            while p.v.len() > 1 && p.v.first() == p.v.last() {
                p.v.pop();
            }
        }
        self.patches.retain(|p| p.v.len() >= 3);
        for b in &mut self.binds {
            (b.vert, b.a, b.b) = (map(b.vert), map(b.a), map(b.b));
        }
        self.loose = self.loose.iter().map(|v| map(*v)).collect::<BTreeSet<u32>>().into_iter().collect();
        self.binds.retain(|b| b.vert != b.a && b.vert != b.b && b.a != b.b);
        // A welded vertex is Corner only when every vertex fused into it was.
        let was: BTreeSet<u32> = self.corner.iter().copied().collect();
        self.corner = was.iter().copied().filter(|v| map(*v) == *v && target.iter().filter(|(_, t)| **t == *v).all(|(k, _)| was.contains(k))).collect();
        self.compact();
        self.apply_binds();
        gone
    }

    /// Weld > Target: vertex `from` fuses to vertex `to` (its handles move
    /// with it). Returns false when they are one vertex or either is missing.
    pub fn weld_to(&mut self, from: u32, to: u32) -> bool {
        let n = self.verts.len() as u32;
        if from == to || from >= n || to >= n {
            return false;
        }
        let d = self.verts[to as usize] - self.verts[from as usize];
        self.verts[from as usize] = self.verts[to as usize];
        for e in &self.edges {
            for s in 0..2 {
                if e.v[s] == from {
                    self.vecs[e.vec[s] as usize] += d;
                }
            }
        }
        self.weld(&[to, from], 0.0) > 0
    }

    /// Sets the handles of edge a–b: `ha` next to `a`, `hb` next to `b`.
    fn set_edge_handles(&mut self, a: u32, b: u32, ha: Vec3, hb: Vec3) {
        if let Some((i, rev)) = self.edge_index(a, b) {
            let [h0, h1] = self.edges[i].vec;
            let (x, y) = if rev { (hb, ha) } else { (ha, hb) };
            self.vecs[h0 as usize] = x;
            self.vecs[h1 as usize] = y;
        }
    }

    /// The patches using vertex `v`.
    pub fn vertex_patches(&self, v: u32) -> usize {
        self.patches.iter().filter(|p| p.v.contains(&v)).count()
    }

    /// Geometry > Bind: an edge-based vertex `v` (on an open edge, used by
    /// two patches, so not a corner) is held on edge `e` of another patch
    /// where the edge passes closest to it. Its edges along the bound edge
    /// follow the edge curve there, so the two sides meet without a gap.
    pub fn bind(&mut self, v: u32, e: usize) -> Result<(), String> {
        let edge = self.edges.get(e).ok_or("Bind: no such edge")?.clone();
        if (v as usize) >= self.verts.len() {
            return Err("Bind: no such vertex".into());
        }
        if edge.v.contains(&v) {
            return Err("Bind: the vertex is on that edge already".into());
        }
        if self.vertex_patches(v) != 2 || !self.edges.iter().enumerate().any(|(i, x)| x.v.contains(&v) && self.is_open_edge(i)) {
            return Err("Bind: drag from an edge-based vertex (on an open edge, not a corner)".into());
        }
        if !self.is_open_edge(e) {
            return Err("Bind: bind to an open edge".into());
        }
        let [a, b] = edge.v;
        let curve = self.edge_curve(a, b);
        let at = self.verts[v as usize];
        let steps = 200;
        let t = (0..=steps).map(|i| i as f32 / steps as f32).min_by(|x, y| bez(curve, *x).distance(at).total_cmp(&bez(curve, *y).distance(at))).unwrap_or(0.5);
        self.binds.retain(|x| x.vert != v);
        self.binds.push(PatchBind { vert: v, a, b, t: t.clamp(0.01, 0.99) });
        self.apply_binds();
        Ok(())
    }

    /// Unbind: the vertices `verts` are let go. Returns how many were bound.
    pub fn unbind(&mut self, verts: &[u32]) -> usize {
        let before = self.binds.len();
        self.binds.retain(|b| !verts.contains(&b.vert));
        before - self.binds.len()
    }

    /// Puts every bound vertex on its edge: the vertex at the edge curve's
    /// point, the edges from it to the bound edge's ends (when it has them)
    /// the two halves of the curve split there.
    pub fn apply_binds(&mut self) {
        for b in self.binds.clone() {
            if self.edge_index(b.a, b.b).is_none() || (b.vert as usize) >= self.verts.len() {
                continue;
            }
            let [p0, p1, p2, p3] = self.edge_curve(b.a, b.b);
            let t = b.t;
            let (q0, q1, q2) = (p0.lerp(p1, t), p1.lerp(p2, t), p2.lerp(p3, t));
            let (r0, r1) = (q0.lerp(q1, t), q1.lerp(q2, t));
            let s = r0.lerp(r1, t);
            self.verts[b.vert as usize] = s;
            self.set_edge_handles(b.a, b.vert, q0, r0);
            self.set_edge_handles(b.vert, b.b, r1, q2);
        }
    }

    /// Extrude (patches): the selected patches move `amount` along their
    /// normals with side patches joining them to the rest; `outline` then
    /// grows (or shrinks) their outline in their plane (Bevel). The
    /// patches keep their ids.
    pub fn extrude(&mut self, ids: &[usize], amount: f32, outline: f32) -> Result<(), String> {
        self.bevel(ids, amount, outline, BevelSmoothing::Linear, BevelSmoothing::Linear)
    }

    /// Extrude with Bevel Smoothing: `start` shapes where the side patches
    /// leave the patches around the selection, `finish` where they meet the
    /// extruded patches. The sides are in smoothing group 1.
    pub fn bevel(&mut self, ids: &[usize], amount: f32, outline: f32, start: BevelSmoothing, finish: BevelSmoothing) -> Result<(), String> {
        let sel: BTreeSet<usize> = ids.iter().copied().filter(|p| *p < self.patches.len()).collect();
        if sel.is_empty() {
            return Err("select patches first".into());
        }
        let mut normals: BTreeMap<u32, Vec3> = BTreeMap::new();
        for p in &sel {
            let n = self.patch_normal(*p);
            for v in &self.patches[*p].v {
                *normals.entry(*v).or_default() += n;
            }
        }
        let mut directed: BTreeSet<(u32, u32)> = BTreeSet::new();
        for p in &sel {
            let v = &self.patches[*p].v;
            for k in 0..v.len() {
                directed.insert((v[k], v[(k + 1) % v.len()]));
            }
        }
        let outline_edges: Vec<(u32, u32)> = directed.iter().copied().filter(|(a, b)| !directed.contains(&(*b, *a))).collect();
        // From each outline vertex into the selection (towards its patches' centres).
        let mut inward: BTreeMap<u32, Vec3> = BTreeMap::new();
        for p in &sel {
            let c = self.patches[*p].v.iter().map(|v| self.verts[*v as usize]).sum::<Vec3>() / self.patches[*p].v.len() as f32;
            for v in &self.patches[*p].v {
                *inward.entry(*v).or_default() += c - self.verts[*v as usize];
            }
        }
        // The normal of the patches around each vertex that stay (Start).
        let mut around: BTreeMap<u32, Vec3> = BTreeMap::new();
        for (i, p) in self.patches.iter().enumerate().filter(|(i, _)| !sel.contains(i)) {
            let n = self.patch_normal(i);
            for v in &p.v {
                *around.entry(*v).or_default() += n;
            }
        }
        // New vertices.
        let mut map: BTreeMap<u32, u32> = BTreeMap::new();
        let mut delta: BTreeMap<u32, Vec3> = BTreeMap::new();
        for (v, n) in &normals {
            let d = n.normalize_or_zero() * amount;
            let id = self.push_vertex(self.verts[*v as usize] + d, Some(*v));
            map.insert(*v, id);
            delta.insert(*v, d);
        }
        // Outline: the outline vertices move in the plane.
        if outline != 0.0 {
            let mut dirs: BTreeMap<u32, Vec<Vec3>> = BTreeMap::new();
            for (a, b) in &outline_edges {
                let n = (normals[a] + normals[b]).normalize_or_zero();
                let d = (self.verts[*b as usize] - self.verts[*a as usize]).cross(n).normalize_or_zero();
                dirs.entry(*a).or_default().push(d);
                dirs.entry(*b).or_default().push(d);
            }
            for (v, ds) in dirs {
                let d = ds.iter().copied().sum::<Vec3>().normalize_or_zero();
                let cos = ds.iter().map(|x| x.dot(d)).fold(1.0f32, f32::min).max(0.2);
                let off = d * (outline / cos);
                self.verts[map[&v] as usize] += off;
                *delta.get_mut(&v).unwrap() += off;
            }
        }
        // The cap's edges: copies of the old ones, handles moved with their vertices.
        let cap_edges: BTreeSet<(u32, u32)> = directed.iter().map(|(a, b)| (*a.min(b), *a.max(b))).collect();
        for (a, b) in cap_edges {
            let Some((i, _)) = self.edge_index(a, b) else { continue };
            let e = self.edges[i].clone();
            let h0 = self.vecs.len() as u32;
            self.vecs.push(self.vecs[e.vec[0] as usize] + delta[&e.v[0]]);
            self.vecs.push(self.vecs[e.vec[1] as usize] + delta[&e.v[1]]);
            self.edges.push(PatchEdge { v: [map[&e.v[0]], map[&e.v[1]]], vec: [h0, h0 + 1] });
        }
        for p in &sel {
            let v: Vec<u32> = self.patches[*p].v.iter().map(|v| map[v]).collect();
            self.patches[*p].v = v;
        }
        for (a, b) in &outline_edges {
            let src = self.patches[*sel.iter().next().unwrap()].clone();
            let i = self.add_patch(vec![*a, *b, map[b], map[a]]);
            self.patches[i].smoothing_groups = 1;
            self.patches[i].material_id = src.material_id;
        }
        // Bevel Smoothing: Smooth turns a side edge's handle into the plane of
        // the surface it leaves (Start: the patches around, into the
        // selection; Finish: the extruded patches, outward); Linear and None
        // keep the straight sides the extrusion made.
        let ends: BTreeSet<u32> = outline_edges.iter().flat_map(|(a, b)| [*a, *b]).collect();
        for v in ends {
            let top = map[&v];
            let [p0, mut h0, mut h1, p3] = self.edge_curve(v, top);
            let third = p0.distance(p3) / 3.0;
            let flat = |d: Vec3, n: Vec3| {
                let n = n.normalize_or_zero();
                (d - n * d.dot(n)).normalize_or_zero()
            };
            let into = inward.get(&v).copied().unwrap_or_default();
            if start == BevelSmoothing::Smooth {
                let d = flat(into, around.get(&v).copied().unwrap_or_default());
                if d != Vec3::ZERO && around.contains_key(&v) {
                    h0 = p0 + d * third;
                }
            }
            if finish == BevelSmoothing::Smooth {
                let d = flat(-into, normals[&v]);
                if d != Vec3::ZERO {
                    h1 = p3 + d * third;
                }
            }
            self.set_edge_handles(v, top, h0, h1);
        }
        self.compact();
        Ok(())
    }

    /// Relax: each vertex moves `amount` of the way to the average of its
    /// edge neighbours, `iterations` times; boundary vertices stay when
    /// `keep_boundary`. Handles follow their vertices.
    pub fn relax(&mut self, verts: &[u32], amount: f32, iterations: u32, keep_boundary: bool) {
        let uses = self.edge_uses();
        let boundary: BTreeSet<u32> = self.edges.iter().zip(uses.iter()).filter(|(_, u)| **u < 2).flat_map(|(e, _)| e.v).collect();
        let sel: BTreeSet<u32> = verts.iter().copied().filter(|v| !(keep_boundary && boundary.contains(v))).collect();
        for _ in 0..iterations {
            let mut moved = Vec::new();
            for v in &sel {
                let nb: Vec<Vec3> = self.edges.iter().filter_map(|e| if e.v[0] == *v { Some(e.v[1]) } else if e.v[1] == *v { Some(e.v[0]) } else { None }).map(|u| self.verts[u as usize]).collect();
                if nb.is_empty() {
                    continue;
                }
                let avg = nb.iter().copied().sum::<Vec3>() / nb.len() as f32;
                let p = self.verts[*v as usize];
                moved.push((*v, (avg - p) * amount));
            }
            for (v, d) in moved {
                self.verts[v as usize] += d;
                for e in &self.edges {
                    for s in 0..2 {
                        if e.v[s] == v {
                            self.vecs[e.vec[s] as usize] += d;
                        }
                    }
                }
            }
        }
    }

    /// Patch Smooth: the handles at `verts` turn into the tangent plane of
    /// their vertex (the mean normal of its patches), each a third of its
    /// edge long, so the surface runs smoothly through the vertex. They are
    /// set from the vertex positions only: doing it again changes nothing.
    pub fn smooth_handles(&mut self, verts: &[u32]) {
        let mut normal: BTreeMap<u32, Vec3> = BTreeMap::new();
        for (i, p) in self.patches.iter().enumerate() {
            let n = self.patch_normal(i);
            for v in &p.v {
                *normal.entry(*v).or_default() += n;
            }
        }
        for e in self.edges.clone() {
            for s in 0..2 {
                let (v, w) = (e.v[s], e.v[1 - s]);
                if !verts.contains(&v) {
                    continue;
                }
                let n = normal.get(&v).copied().unwrap_or_default().normalize_or_zero();
                let d = self.verts[w as usize] - self.verts[v as usize];
                let t = (d - n * d.dot(n)).normalize_or_zero();
                if t != Vec3::ZERO {
                    self.vecs[e.vec[s] as usize] = self.verts[v as usize] + t * (d.length() / 3.0);
                }
            }
        }
    }

    /// Unify: the patches of each element turn the way of its first patch
    /// (patches sharing an edge run along it in opposite directions); a
    /// closed element whose normals then point inward turns over as a
    /// whole. Returns how many patches turned.
    pub fn unify(&mut self) -> usize {
        let n = self.patches.len();
        let mut done = vec![false; n];
        let mut turned = 0;
        let directed = |p: &Patch| (0..p.v.len()).map(|k| (p.v[k], p.v[(k + 1) % p.v.len()])).collect::<Vec<_>>();
        for seed in 0..n {
            if done[seed] {
                continue;
            }
            done[seed] = true;
            let mut element = vec![seed];
            let mut stack = vec![seed];
            while let Some(p) = stack.pop() {
                let pd = directed(&self.patches[p]);
                for q in 0..n {
                    if done[q] {
                        continue;
                    }
                    let qd = directed(&self.patches[q]);
                    let same = qd.iter().any(|e| pd.contains(e));
                    let opposite = qd.iter().any(|(a, b)| pd.contains(&(*b, *a)));
                    if same || opposite {
                        if same {
                            self.patches[q].v.reverse();
                            turned += 1;
                        }
                        done[q] = true;
                        element.push(q);
                        stack.push(q);
                    }
                }
            }
            // A closed element: outward when the volume its corner polygons enclose is positive.
            let edges: Vec<(u32, u32)> = element.iter().flat_map(|p| directed(&self.patches[*p])).collect();
            let closed = edges.iter().all(|(a, b)| edges.contains(&(*b, *a)));
            if closed {
                let vol: f32 = element
                    .iter()
                    .map(|p| {
                        let c: Vec<Vec3> = self.patches[*p].v.iter().map(|v| self.verts[*v as usize]).collect();
                        (1..c.len() - 1).map(|k| c[0].dot(c[k].cross(c[k + 1]))).sum::<f32>()
                    })
                    .sum();
                if vol < 0.0 {
                    for p in &element {
                        self.patches[*p].v.reverse();
                    }
                    turned += element.len();
                }
            }
        }
        turned
    }

    /// Attach: `other`'s patches come in, its points through `m`.
    pub fn append(&mut self, other: &PatchMesh, m: glam::Mat4) {
        let (nv, nh) = (self.verts.len() as u32, self.vecs.len() as u32);
        self.verts.extend(other.verts.iter().map(|v| m.transform_point3(*v)));
        self.vecs.extend(other.vecs.iter().map(|v| m.transform_point3(*v)));
        self.edges.extend(other.edges.iter().map(|e| PatchEdge { v: [e.v[0] + nv, e.v[1] + nv], vec: [e.vec[0] + nh, e.vec[1] + nh] }));
        self.patches.extend(other.patches.iter().map(|p| Patch { v: p.v.iter().map(|v| v + nv).collect(), ..p.clone() }));
        self.binds.extend(other.binds.iter().map(|b| PatchBind { vert: b.vert + nv, a: b.a + nv, b: b.b + nv, t: b.t }));
        self.corner.extend(other.corner.iter().map(|v| v + nv));
        self.loose.extend(other.loose.iter().map(|v| v + nv));
        if !other.paint.is_empty() {
            for v in 0..other.verts.len() as u32 {
                self.set_paint(nv + v, other.paint_of(v));
            }
        }
    }

    /// Flip (normals) of the patches.
    pub fn flip(&mut self, ids: &[usize]) {
        for p in ids {
            if let Some(pa) = self.patches.get_mut(*p) {
                pa.v.reverse();
            }
        }
    }

    /// Geometry > Subdivide: each patch of `patches` splits into four (its
    /// edges at their midpoints); each patch along an edge of `edges` splits
    /// in two across it (a quad's opposite edge splits too, a tri's halves
    /// meet at its opposite corner). A patch left with split edges that do
    /// not pair up splits into four. With `propagate`, the neighbours across
    /// every split edge split as well, so no crack opens; without, they keep
    /// the whole edge. The split follows the Bezier curves exactly; new
    /// vertices take the colours between their ends. Returns how many
    /// patches were split.
    pub fn subdivide(&mut self, patches: &[usize], edges: &[usize], propagate: bool) -> usize {
        let key = |a: u32, b: u32| (a.min(b), a.max(b));
        let sides = |p: &Patch| (0..p.v.len()).map(|k| key(p.v[k], p.v[(k + 1) % p.v.len()])).collect::<Vec<_>>();
        let picked: BTreeSet<(u32, u32)> = edges.iter().filter_map(|e| self.edges.get(*e)).map(|e| key(e.v[0], e.v[1])).collect();
        let mut split = picked.clone();
        // Patch → whole (four) or the corner index k whose side k–k+1 halves it.
        let mut plan: BTreeMap<usize, Option<usize>> = BTreeMap::new();
        let mut whole: BTreeSet<usize> = patches.iter().copied().filter(|p| *p < self.patches.len()).collect();
        for p in &whole {
            split.extend(sides(&self.patches[*p]));
        }
        // The patches split: the picked ones and those along the picked edges (all the
        // patches the split edges reach, with Propagate).
        let mut candidates: BTreeSet<usize> = whole.clone();
        candidates.extend((0..self.patches.len()).filter(|p| sides(&self.patches[*p]).iter().any(|s| picked.contains(s))));
        loop {
            let mut changed = false;
            for p in 0..self.patches.len() {
                if !candidates.contains(&p) {
                    continue;
                }
                let sd = sides(&self.patches[p]);
                let on: Vec<usize> = (0..sd.len()).filter(|k| split.contains(&sd[*k])).collect();
                if on.is_empty() {
                    continue;
                }
                let quad = sd.len() == 4;
                let decision = if whole.contains(&p) {
                    None
                } else if quad && on.iter().all(|k| *k % 2 == on[0] % 2) {
                    Some(on[0] % 2)
                } else if !quad && on.len() == 1 {
                    Some(on[0])
                } else {
                    whole.insert(p);
                    None
                };
                let needs: Vec<(u32, u32)> = match decision {
                    None => sd.clone(),
                    Some(k) if quad => vec![sd[k], sd[k + 2]],
                    Some(k) => vec![sd[k]],
                };
                for s in needs {
                    if split.insert(s) {
                        changed = true;
                    }
                }
                if plan.insert(p, decision) != Some(decision) {
                    changed = true;
                }
            }
            if propagate {
                for p in 0..self.patches.len() {
                    if !plan.contains_key(&p) && sides(&self.patches[p]).iter().any(|s| split.contains(s)) && candidates.insert(p) {
                        changed = true;
                    }
                }
            }
            if !changed {
                break;
            }
        }
        if plan.is_empty() {
            return 0;
        }
        let orig = self.clone();
        // Split edges: the midpoint vertex and the two half curves.
        let mut mid: BTreeMap<(u32, u32), u32> = BTreeMap::new();
        for &(a, b) in &split {
            if orig.edge_index(a, b).is_none() {
                continue;
            }
            let c = orig.edge_curve(a, b);
            let (l, r) = split_half(c);
            let m = self.push_vertex(l[3], None);
            if !orig.paint.is_empty() {
                self.set_paint(m, VertexPaint::mix(&[(orig.paint_of(a), 0.5), (orig.paint_of(b), 0.5)]));
            }
            self.push_edge(a, m, l[1], l[2]);
            self.push_edge(m, b, r[1], r[2]);
            mid.insert((a, b), m);
        }
        let mid_of = |a: u32, b: u32| mid.get(&key(a, b)).copied();
        let mut out: Vec<Patch> = Vec::new();
        for (pi, p) in orig.patches.iter().enumerate() {
            let Some(decision) = plan.get(&pi) else {
                out.push(p.clone());
                continue;
            };
            let like = |v: Vec<u32>| Patch { v, ..p.clone() };
            let v = &p.v;
            let paint = |w: &[(u32, f32)]| VertexPaint::mix(&w.iter().map(|(x, f)| (orig.paint_of(*x), *f)).collect::<Vec<_>>());
            if p.is_quad() {
                let b = orig.quad_net(p);
                // The iso-curve at u = 0.5 (from side 0–1 to side 3–2) and at v = 0.5 (side 0–3 to side 1–2).
                let at_u: [Vec3; 4] = std::array::from_fn(|j| bez([b[0][j], b[1][j], b[2][j], b[3][j]], 0.5));
                let at_v: [Vec3; 4] = std::array::from_fn(|i| bez(b[i], 0.5));
                match decision {
                    None => {
                        let (Some(m01), Some(m12), Some(m32), Some(m03)) = (mid_of(v[0], v[1]), mid_of(v[1], v[2]), mid_of(v[3], v[2]), mid_of(v[0], v[3])) else {
                            out.push(p.clone());
                            continue;
                        };
                        let c = self.push_vertex(bez(at_u, 0.5), None);
                        if !orig.paint.is_empty() {
                            self.set_paint(c, paint(&[(v[0], 0.25), (v[1], 0.25), (v[2], 0.25), (v[3], 0.25)]));
                        }
                        let (lu, ru) = split_half(at_u);
                        let (lv, rv) = split_half(at_v);
                        self.push_edge(m01, c, lu[1], lu[2]);
                        self.push_edge(c, m32, ru[1], ru[2]);
                        self.push_edge(m03, c, lv[1], lv[2]);
                        self.push_edge(c, m12, rv[1], rv[2]);
                        out.extend([like(vec![v[0], m01, c, m03]), like(vec![m01, v[1], m12, c]), like(vec![c, m12, v[2], m32]), like(vec![m03, c, m32, v[3]])]);
                    }
                    Some(0) => {
                        let (Some(m01), Some(m32)) = (mid_of(v[0], v[1]), mid_of(v[3], v[2])) else {
                            out.push(p.clone());
                            continue;
                        };
                        self.push_edge(m01, m32, at_u[1], at_u[2]);
                        out.extend([like(vec![v[0], m01, m32, v[3]]), like(vec![m01, v[1], v[2], m32])]);
                    }
                    Some(_) => {
                        let (Some(m12), Some(m03)) = (mid_of(v[1], v[2]), mid_of(v[0], v[3])) else {
                            out.push(p.clone());
                            continue;
                        };
                        self.push_edge(m03, m12, at_v[1], at_v[2]);
                        out.extend([like(vec![v[0], v[1], m12, m03]), like(vec![m03, m12, v[2], v[3]])]);
                    }
                }
            } else {
                let net = orig.tri_net(p);
                // The curve on the surface between two barycentric points, as a cubic through its thirds.
                let curve = |x: [f32; 3], y: [f32; 3]| {
                    let q = |t: f32| net.point(x[0] + (y[0] - x[0]) * t, x[1] + (y[1] - x[1]) * t, x[2] + (y[2] - x[2]) * t);
                    fit_cubic(q(0.0), q(1.0 / 3.0), q(2.0 / 3.0), q(1.0))
                };
                let bary = |k: usize, f: f32| {
                    let mut w = [0.0; 3];
                    w[k] += 1.0 - f;
                    w[(k + 1) % 3] += f;
                    w
                };
                match decision {
                    None => {
                        let (Some(m0), Some(m1), Some(m2)) = (mid_of(v[0], v[1]), mid_of(v[1], v[2]), mid_of(v[2], v[0])) else {
                            out.push(p.clone());
                            continue;
                        };
                        let (w0, w1, w2) = (bary(0, 0.5), bary(1, 0.5), bary(2, 0.5));
                        for (a, b, wa, wb) in [(m0, m1, w0, w1), (m1, m2, w1, w2), (m2, m0, w2, w0)] {
                            let c = curve(wa, wb);
                            self.push_edge(a, b, c[1], c[2]);
                        }
                        out.extend([like(vec![v[0], m0, m2]), like(vec![m0, v[1], m1]), like(vec![m2, m1, v[2]]), like(vec![m0, m1, m2])]);
                    }
                    Some(k) => {
                        let k = *k;
                        let (a, b, o) = (v[k], v[(k + 1) % 3], v[(k + 2) % 3]);
                        let Some(m) = mid_of(a, b) else {
                            out.push(p.clone());
                            continue;
                        };
                        let mut wo = [0.0; 3];
                        wo[(k + 2) % 3] = 1.0;
                        let c = curve(bary(k, 0.5), wo);
                        self.push_edge(m, o, c[1], c[2]);
                        out.extend([like(vec![a, m, o]), like(vec![m, b, o])]);
                    }
                }
            }
        }
        self.patches = out;
        self.compact();
        self.apply_binds();
        plan.len()
    }

    /// A new edge a–b with handles `ha` next to `a` and `hb` next to `b`
    /// (unless the edge exists).
    fn push_edge(&mut self, a: u32, b: u32, ha: Vec3, hb: Vec3) {
        if self.edge_index(a, b).is_some() {
            return;
        }
        let h0 = self.vecs.len() as u32;
        self.vecs.push(ha);
        self.vecs.push(hb);
        self.edges.push(PatchEdge { v: [a, b], vec: [h0, h0 + 1] });
    }

    /// The patches joined to `seed` through shared edges (Element).
    pub fn element_of(&self, seed: usize) -> Vec<usize> {
        let mut seen = BTreeSet::from([seed]);
        let mut stack = vec![seed];
        while let Some(p) = stack.pop() {
            let vs: BTreeSet<u32> = self.patches[p].v.iter().copied().collect();
            for (q, other) in self.patches.iter().enumerate() {
                if seen.contains(&q) {
                    continue;
                }
                if other.v.iter().filter(|v| vs.contains(v)).count() >= 2 {
                    seen.insert(q);
                    stack.push(q);
                }
            }
        }
        seen.into_iter().collect()
    }
}

/// The control net of a cubic triangle.
struct TriNet {
    e0: [Vec3; 4],
    e1: [Vec3; 4],
    e2: [Vec3; 4],
    centre: Vec3,
}

impl TriNet {
    /// The point with weights (u, v, w) towards corners 0, 1, 2.
    fn point(&self, u: f32, v: f32, w: f32) -> Vec3 {
        let (e0, e1, e2) = (&self.e0, &self.e1, &self.e2);
        // b300 b030 b003, b210 b120 (edge 0), b021 b012 (edge 1), b102 b201 (edge 2).
        e0[0] * (u * u * u)
            + e0[3] * (v * v * v)
            + e1[3] * (w * w * w)
            + e0[1] * (3.0 * u * u * v)
            + e0[2] * (3.0 * u * v * v)
            + e1[1] * (3.0 * v * v * w)
            + e1[2] * (3.0 * v * w * w)
            + e2[1] * (3.0 * w * w * u)
            + e2[2] * (3.0 * w * u * u)
            + self.centre * (6.0 * u * v * w)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flat_quad_grid_tessellates_flat_with_hidden_interior() {
        let pm = PatchMesh::quad_grid(20.0, 30.0, 1, 1);
        assert_eq!(pm.patches.len(), 1);
        assert_eq!(pm.vecs.len(), 8);
        let m = pm.tessellate(5, false);
        assert_eq!(m.face_count(), 36);
        assert_eq!(m.vertex_count(), 49);
        assert!(m.vertices().iter().all(|v| v.position.z.abs() < 1e-5));
        let (lo, hi) = m.aabb();
        assert!((hi.x - lo.x - 30.0).abs() < 1e-4 && (hi.y - lo.y - 20.0).abs() < 1e-4);
        // Only the patch outline shows: 4 sides × 6 segments.
        assert_eq!(m.unique_edges().len(), 24);
        assert_eq!(pm.tessellate(5, true).unique_edges().len(), 84, "Show Interior Edges");
        assert!(m.face_normal(FaceId(0)).z > 0.99);
    }

    #[test]
    fn neighbouring_patches_share_tessellated_edges() {
        let pm = PatchMesh::quad_grid(10.0, 20.0, 1, 2);
        let m = pm.tessellate(3, false);
        assert_eq!(m.face_count(), 2 * 16);
        assert_eq!(m.vertex_count(), 5 * 9, "the shared edge's points are welded");
        assert!(m.check_invariants().is_ok());
    }

    #[test]
    fn tri_patch_tessellates_into_steps_squared_triangles() {
        let pm = PatchMesh::tri_grid(10.0, 10.0);
        let m = pm.tessellate(2, true);
        assert_eq!(m.face_count(), 2 * 9);
        assert!(m.vertices().iter().all(|v| v.position.z.abs() < 1e-5));
        assert!(m.check_invariants().is_ok());
    }

    #[test]
    fn moving_a_handle_bends_the_surface_and_steps_refine_it() {
        let mut pm = PatchMesh::quad_grid(10.0, 10.0, 1, 1);
        pm.vecs[0].z += 3.0;
        let m = pm.tessellate(5, false);
        let top = m.vertices().iter().map(|v| v.position.z).fold(f32::MIN, f32::max);
        assert!(top > 0.5, "the edge bulges: {top}");
        assert!(pm.tessellate(1, false).vertex_count() < m.vertex_count());
    }

    #[test]
    fn cage_moves_carry_handles() {
        let pm = PatchMesh::quad_grid(10.0, 10.0, 1, 1);
        let mut cage = pm.cage();
        assert_eq!(cage.vertex_count(), 4 + 8);
        assert_eq!(cage.face_count(), 1);
        cage.vertices_mut()[0].position += Vec3::Z;
        let moved = pm.with_cage(&cage);
        assert_eq!(moved.verts[0].z, 1.0);
        let e = &moved.edges[0];
        assert_eq!(moved.vecs[e.vec[0] as usize].z, 1.0, "the handle at the vertex follows it");
        assert_eq!(moved.vecs[e.vec[1] as usize].z, 0.0);
    }

    #[test]
    fn add_quad_weld_and_extrude() {
        let mut pm = PatchMesh::quad_grid(10.0, 10.0, 1, 1);
        let e = (0..pm.edges.len()).find(|e| pm.is_open_edge(*e)).unwrap();
        let p = pm.add_on_edge(e, true).unwrap();
        assert_eq!(pm.patches.len(), 2);
        assert_eq!(pm.verts.len(), 6);
        assert!(!pm.is_open_edge(e));
        assert!(pm.patch_normal(p).z > 0.99, "the new patch faces the same way");
        assert!(pm.tessellate(2, false).check_invariants().is_ok());
        pm.add_on_edge((0..pm.edges.len()).find(|e| pm.is_open_edge(*e)).unwrap(), false).unwrap();
        assert_eq!(pm.patches.len(), 3);

        let mut two = PatchMesh::quad_grid(10.0, 10.0, 1, 1);
        let other = PatchMesh::quad_grid(10.0, 10.0, 1, 1);
        let off = two.verts.len() as u32;
        for v in &other.verts {
            two.verts.push(*v + Vec3::X * 10.0);
        }
        two.add_patch(other.patches[0].v.iter().map(|v| v + off).collect());
        assert_eq!(two.verts.len(), 8);
        let all: Vec<u32> = (0..8).collect();
        assert_eq!(two.weld(&all, 0.1), 2);
        assert_eq!(two.verts.len(), 6);
        assert!(two.tessellate(2, false).check_invariants().is_ok());

        let mut ex = PatchMesh::quad_grid(10.0, 10.0, 1, 1);
        ex.extrude(&[0], 5.0, 0.0).unwrap();
        assert_eq!(ex.patches.len(), 5);
        assert!(ex.verts.iter().filter(|v| (v.z - 5.0).abs() < 1e-5).count() == 4);
        let m = ex.tessellate(2, false);
        assert!(m.check_invariants().is_ok());
        let mut bev = PatchMesh::quad_grid(10.0, 10.0, 1, 1);
        bev.extrude(&[0], 5.0, -2.0).unwrap();
        let (lo, hi) = bev.tessellate(1, false).aabb();
        assert!((hi.x - lo.x - 10.0).abs() < 1e-4);
        let top: Vec<f32> = bev.verts.iter().filter(|v| (v.z - 5.0).abs() < 1e-5).map(|v| v.x).collect();
        assert!(top.iter().all(|x| x.abs() < 3.0 + 1e-4), "{top:?}");
    }

    #[test]
    fn mesh_converts_to_patches_with_the_same_shape() {
        let b = crate::box_primitive(Vec3::splat(5.0));
        let pm = PatchMesh::from_mesh(&b);
        assert_eq!(pm.patches.len(), 6);
        assert_eq!(pm.edges.len(), 12);
        let m = pm.tessellate(2, false);
        let (lo, hi) = m.aabb();
        assert!((hi - lo - Vec3::splat(10.0)).length() < 1e-3);
        assert!(m.check_invariants().is_ok());
        assert_eq!(m.unique_edges().len(), 12 * 3);
    }

    #[test]
    fn relax_smooths_and_delete_compacts() {
        let mut pm = PatchMesh::quad_grid(10.0, 10.0, 2, 2);
        pm.verts[4].z = 4.0;
        pm.relax(&[4], 0.5, 1, true);
        assert!((pm.verts[4].z - 2.0).abs() < 1e-4);
        pm.delete_patches(&[0, 1]);
        assert_eq!(pm.patches.len(), 2);
        assert_eq!(pm.verts.len(), 6);
    }

    /// One 20 × 20 quad on the left, two 20 × 10 quads on its right sharing
    /// its corners 1 and 2, with their middle vertex 4 off the left quad's edge.
    fn t_junction() -> PatchMesh {
        let mut pm = PatchMesh::default();
        for p in [[0.0, 0.0], [20.0, 0.0], [20.0, 20.0], [0.0, 20.0], [20.5, 10.5], [40.0, 0.0], [40.0, 10.0], [40.0, 20.0]] {
            pm.verts.push(Vec3::new(p[0], p[1], 0.0));
        }
        pm.add_patch(vec![0, 1, 2, 3]);
        pm.add_patch(vec![1, 5, 6, 4]);
        pm.add_patch(vec![4, 6, 7, 2]);
        pm
    }

    #[test]
    fn bind_holds_an_edge_vertex_on_the_other_patchs_edge() {
        let mut pm = t_junction();
        let e = pm.edge_index(1, 2).unwrap().0;
        assert!(pm.bind(0, e).is_err(), "a corner vertex");
        pm.bind(4, e).unwrap();
        assert!(pm.verts[4].distance(Vec3::new(20.0, 10.5, 0.0)) < 0.1, "{:?}", pm.verts[4]);
        // The bound side follows the edge curve: no gap.
        let t = pm.binds[0].t;
        let (whole, half) = (pm.edge_curve(1, 2), pm.edge_curve(1, 4));
        assert!(bez(half, 0.5).distance(bez(whole, 0.5 * t)) < 1e-4);
        // Moving an end of the bound edge carries the bound vertex along.
        let mut cage = pm.cage();
        cage.vertices_mut()[1].position.z = 6.0;
        let after = pm.with_cage(&cage);
        let curve = after.edge_curve(1, 2);
        assert!(after.verts[4].distance(bez(curve, t)) < 1e-4);
        assert!(after.verts[4].z > 0.5);
        let mut free = after.clone();
        assert_eq!(free.unbind(&[4]), 1);
        assert!(free.binds.is_empty());
    }

    #[test]
    fn weld_to_fuses_a_vertex_onto_another() {
        let mut pm = PatchMesh::quad_grid(10.0, 10.0, 1, 1);
        let mut other = PatchMesh::quad_grid(10.0, 10.0, 1, 1);
        for v in &mut other.verts {
            *v += Vec3::new(12.0, 0.0, 0.0);
        }
        let n = pm.verts.len() as u32;
        pm.verts.extend(other.verts.iter().copied());
        pm.add_patch(other.patches[0].v.iter().map(|v| v + n).collect());
        // Vertex 4 (the second quad's corner at x = 7) fuses onto vertex 1 (x = 5).
        assert!(pm.weld_to(4, 1));
        assert_eq!(pm.verts.len(), 7);
        assert!(pm.patches[1].v.contains(&1));
        assert!(!pm.weld_to(1, 1));
    }

    #[test]
    fn patch_smooth_puts_handles_in_the_tangent_plane_and_is_idempotent() {
        let mut pm = PatchMesh::quad_grid(30.0, 30.0, 2, 2);
        // Lift the middle vertex: its handles stay flat until smoothed.
        pm.verts[4].z = 6.0;
        let all: Vec<u32> = (0..pm.verts.len() as u32).collect();
        pm.smooth_handles(&all);
        let once = pm.clone();
        pm.smooth_handles(&all);
        assert_eq!(pm, once, "a second Patch Smooth changes nothing");
        // A corner's handles run along its edges a third of the way.
        let e = pm.edge_index(0, 1).unwrap().0;
        let h = if pm.edges[e].v[0] == 0 { pm.edges[e].vec[0] } else { pm.edges[e].vec[1] };
        assert!((pm.vecs[h as usize].distance(pm.verts[0]) - pm.verts[1].distance(pm.verts[0]) / 3.0).abs() < 1e-3);
    }

    #[test]
    fn unify_turns_patches_the_way_of_their_neighbours_and_a_closed_one_outward() {
        let mut pm = PatchMesh::quad_grid(10.0, 10.0, 1, 2);
        pm.flip(&[1]);
        assert_eq!(pm.unify(), 1);
        assert!((pm.patch_normal(0) - pm.patch_normal(1)).length() < 1e-4);
        // A cube of six quads, all wound inward.
        let mut cube = PatchMesh::default();
        for z in [0.0, 1.0] {
            for (x, y) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
                cube.verts.push(Vec3::new(x, y, z));
            }
        }
        for f in [[0, 1, 2, 3], [4, 7, 6, 5], [0, 4, 5, 1], [1, 5, 6, 2], [2, 6, 7, 3], [3, 7, 4, 0]] {
            cube.add_patch(f.to_vec());
        }
        cube.unify();
        let centre = Vec3::splat(0.5);
        for i in 0..6 {
            let c = cube.patches[i].v.iter().map(|v| cube.verts[*v as usize]).sum::<Vec3>() / 4.0;
            assert!(cube.patch_normal(i).dot(c - centre) > 0.0, "patch {i} faces out");
        }
    }

    #[test]
    fn a_coplanar_vertex_turns_its_other_handles_and_lock_handles_moves_a_corners() {
        let pm = PatchMesh::quad_grid(30.0, 30.0, 2, 2);
        // The middle vertex 4 has four handles; lift one.
        let hs: Vec<usize> = pm.edges.iter().flat_map(|e| (0..2).filter(move |s| e.v[*s] == 4).map(move |s| e.vec[s] as usize)).collect();
        assert_eq!(hs.len(), 4);
        let nv = pm.verts.len();
        let lift = |pm: &PatchMesh| {
            let mut cage = pm.cage();
            let o = pm.verts[4];
            let d = pm.vecs[hs[0]] - o;
            cage.vertices_mut()[nv + hs[0]].position = o + Vec3::new(d.x, d.y, d.length());
            pm.with_cage(&cage)
        };
        let after = lift(&pm);
        let o = after.verts[4];
        let a = after.vecs[hs[0]] - o;
        let n = hs[1..].iter().map(|h| a.cross(after.vecs[*h] - o)).find(|c| c.length() > 1e-3).unwrap().normalize();
        for h in &hs {
            assert!((after.vecs[*h] - o).dot(n).abs() < 1e-3, "handle {h} stays in the plane");
        }
        for h in &hs[1..] {
            assert!(((after.vecs[*h] - o).length() - (pm.vecs[*h] - o).length()).abs() < 1e-3, "the others keep their lengths");
        }
        assert!(hs[1..].iter().any(|h| after.vecs[*h] != pm.vecs[*h]), "the others turned");
        // Corner: the others stay, unless Lock Handles is on.
        let mut corner = pm.clone();
        corner.corner.push(4);
        let after = lift(&corner);
        assert!(hs[1..].iter().all(|h| after.vecs[*h] == pm.vecs[*h]));
        corner.lock_handles = true;
        let after = lift(&corner);
        let d = after.vecs[hs[0]] - pm.vecs[hs[0]];
        assert!(hs[1..].iter().all(|h| (after.vecs[*h] - pm.vecs[*h] - d).length() < 1e-4), "all moved alike");
    }
}
