//! Welder (welds vertices, or matches the normals of nearby vertices, for
//! smoothing across a tear) and Quadify Mesh (quadrilaterals of a size
//! relative to the object).

use crate::modifier::StackValue;
use glam::Vec3;
use loom_mesh::half_edge::MapChannel;
use loom_mesh::select_ops::SubLevel;
use loom_mesh::{Mesh, VertexId, NORMALS_CHANNEL};
use std::collections::{BTreeSet, HashMap};

/// Groups of vertices within `threshold` of each other (transitively),
/// among `candidates`; only groups of two or more are returned.
fn clusters(mesh: &Mesh, candidates: &[u32], threshold: f32) -> Vec<Vec<u32>> {
    let t = threshold.max(1e-6);
    let pos = |v: u32| mesh.vertex_position(VertexId(v)).unwrap_or_default();
    let cell = |p: Vec3| ((p.x / t).floor() as i64, (p.y / t).floor() as i64, (p.z / t).floor() as i64);
    let mut grid: HashMap<(i64, i64, i64), Vec<usize>> = HashMap::new();
    for (i, v) in candidates.iter().enumerate() {
        grid.entry(cell(pos(*v))).or_default().push(i);
    }
    let mut parent: Vec<usize> = (0..candidates.len()).collect();
    fn find(parent: &mut [usize], i: usize) -> usize {
        let mut r = i;
        while parent[r] != r {
            r = parent[r];
        }
        let mut c = i;
        while parent[c] != r {
            let n = parent[c];
            parent[c] = r;
            c = n;
        }
        r
    }
    for (i, v) in candidates.iter().enumerate() {
        let p = pos(*v);
        let (cx, cy, cz) = cell(p);
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    for &j in grid.get(&(cx + dx, cy + dy, cz + dz)).map(|v| v.as_slice()).unwrap_or(&[]) {
                        if j > i && pos(candidates[j]).distance(p) <= threshold {
                            let (a, b) = (find(&mut parent, i), find(&mut parent, j));
                            parent[a] = b;
                        }
                    }
                }
            }
        }
    }
    let mut groups: HashMap<usize, Vec<u32>> = HashMap::new();
    for (i, v) in candidates.iter().enumerate() {
        let r = find(&mut parent, i);
        groups.entry(r).or_default().push(*v);
    }
    groups.into_values().filter(|g| g.len() > 1).collect()
}

/// Welder: Verts welds the vertices within Threshold; Normals gives the
/// vertices within Threshold one shared normal. Don't Weld Sel Edges leaves
/// the vertices of the edges selected below out.
pub fn welder(threshold: f32, verts: bool, dont_weld_sel_edges: bool, mut v: StackValue) -> Result<StackValue, String> {
    let skip: BTreeSet<u32> = match &v.selection {
        Some((SubLevel::Edge, ids)) if dont_weld_sel_edges => loom_mesh::select_ops::vertices_of(&v.mesh, SubLevel::Edge, ids).into_iter().map(|x| x.0).collect(),
        _ => BTreeSet::new(),
    };
    let candidates: Vec<u32> = (0..v.mesh.vertex_count() as u32).filter(|i| !skip.contains(i)).collect();
    if verts {
        let ids: Vec<VertexId> = candidates.iter().map(|i| VertexId(*i)).collect();
        loom_mesh::topo_ops::weld_vertices(&mut v.mesh, &ids, threshold)?;
        v.selection = None;
        return Ok(v);
    }
    let groups = clusters(&v.mesh, &candidates, threshold);
    if groups.is_empty() {
        return Ok(v);
    }
    let vn = loom_mesh::mesh_mods::vertex_normals(&v.mesh);
    let mut shared: HashMap<u32, Vec3> = HashMap::new();
    for g in &groups {
        let n = g.iter().map(|i| vn[*i as usize]).sum::<Vec3>().normalize_or_zero();
        for i in g {
            shared.insert(*i, n);
        }
    }
    // Every corner keeps its own normal, except at the welded vertices.
    let mut normals = loom_mesh::mesh_mods::corner_normals(&v.mesh);
    for (i, he) in v.mesh.half_edges().iter().enumerate() {
        if he.face.is_some() {
            if let Some(n) = shared.get(&he.origin.0) {
                normals[i] = *n;
            }
        }
    }
    let corners: Vec<u32> = (0..normals.len() as u32).collect();
    v.mesh.set_map(NORMALS_CHANNEL, MapChannel { verts: normals, corners });
    Ok(v)
}

/// Quadify Mesh: every polygon is cut into quadrilaterals (one per corner,
/// through the polygon's centre and its edge midpoints), again until the
/// edges are about Quad Size % of the object's largest dimension.
pub fn quadify(quad_size: f32, mut v: StackValue) -> Result<StackValue, String> {
    let (lo, hi) = v.mesh.aabb();
    let size = (hi - lo).max_element();
    if v.mesh.face_count() == 0 || size <= 0.0 {
        return Ok(v);
    }
    let target = size * quad_size.max(0.1) / 100.0;
    let mean_edge = |m: &Mesh| {
        let e = m.unique_edges();
        let total: f32 = e.iter().map(|(a, b)| a.distance(*b)).sum();
        total / e.len().max(1) as f32
    };
    // At least once, so triangles and n-gons become quads; at most until a
    // million faces would be made.
    loop {
        v.mesh = loom_mesh::geom_ops::msmooth_faces(&v.mesh, None, 0.0, false, false)?;
        if mean_edge(&v.mesh) <= target || v.mesh.face_count() * 4 > 1_000_000 {
            break;
        }
    }
    v.selection = None;
    Ok(v)
}
