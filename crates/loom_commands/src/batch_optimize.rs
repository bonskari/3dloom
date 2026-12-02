//! Utilities > Batch ProOptimizer: optimizes the geometry of many scene
//! files (.loom, .max, .obj) at once, writing one file per optimization
//! level (Vertex %). The settings are the Batch ProOptimizer rollout's and
//! the Batch Optimization dialog's Source Files, Optimization and Optimized
//! Files panels; each geometry object is reduced as the ProOptimizer
//! modifier does (loom_mesh::optimize::decimate to its Vertex % of the
//! vertices). The run writes files only: the open scene is not changed.

use crate::{AppState, Command};
use loom_scene::{NodeId, ObjectKind, PolyObject};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// The Batch ProOptimizer settings, saved with the session's state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BatchOptimizeSettings {
    /// Options: Apply Modifier (on: the stack is applied first and
    /// collapsed; off: the base object is optimized and the stack kept).
    pub apply_modifier: bool,
    /// Source Files: "File Selection", "Current Directory" (the open
    /// scene's folder) or "Selected Directory".
    pub source: String,
    /// The files File Selection optimizes.
    pub files: Vec<String>,
    /// Selected Directory's folder.
    pub directory: String,
    pub include_subdirectories: bool,
    /// Optimization Level: Automatic Vertex % (else Predefined Vertex %).
    pub automatic: bool,
    /// Predefined Vertex %: up to five levels.
    pub predefined: Vec<f32>,
    /// Automatic Vertex %: that many levels evenly between 0 and 100.
    pub automatic_count: u32,
    pub optimize_hidden: bool,
    /// Merge Vertices before optimizing, within Threshold (scene units).
    pub merge_vertices: bool,
    pub merge_threshold: f32,
    /// File Names: Number by optimization level (else by order of creation).
    pub number_by_level: bool,
    pub auto_rename: bool,
    pub prefix: String,
    pub suffix: String,
    /// Optimized Files Directory: "Same Directory", "Subdirectory" or "Selected Directory".
    pub output: String,
    /// The subdirectory's name or the selected directory.
    pub output_directory: String,
    pub recreate_tree: bool,
    /// Optimized Files Format: Convert to the selected format (else keep
    /// the source format when it can be written).
    pub convert: bool,
    /// The selected format: "loom" or "obj".
    pub format: String,
    /// Other Settings: the log file (beside the open scene when relative).
    pub log_file: String,
}

impl Default for BatchOptimizeSettings {
    /// The reference's defaults; the merge threshold, the log file's name
    /// and the conversion format (.loom in place of .max) are this build's.
    fn default() -> Self {
        Self {
            apply_modifier: true,
            source: "Current Directory".into(),
            files: Vec::new(),
            directory: String::new(),
            include_subdirectories: true,
            automatic: false,
            predefined: vec![25.0, 50.0, 65.0, 75.0, 90.0],
            automatic_count: 9,
            optimize_hidden: true,
            merge_vertices: false,
            merge_threshold: 0.1,
            number_by_level: false,
            auto_rename: true,
            prefix: String::new(),
            suffix: String::new(),
            output: "Subdirectory".into(),
            output_directory: "Results".into(),
            recreate_tree: true,
            convert: false,
            format: "loom".into(),
            log_file: "BatchProOptimizer.txt".into(),
        }
    }
}

impl BatchOptimizeSettings {
    /// The Vertex % of each file a source makes.
    pub fn levels(&self) -> Vec<f32> {
        if self.automatic {
            let n = self.automatic_count.max(1);
            (1..=n).map(|k| 100.0 * k as f32 / (n + 1) as f32).collect()
        } else {
            self.predefined.iter().copied().filter(|v| *v > 0.0 && *v < 100.0).take(5).collect()
        }
    }
}

pub fn handles(c: &Command) -> bool {
    matches!(c, Command::SetBatchOptimizeOption { .. } | Command::RunBatchOptimization)
}

pub fn execute(state: &mut AppState, c: Command) -> Result<Value, String> {
    match c {
        Command::SetBatchOptimizeOption { name, value } => {
            let mut v = serde_json::to_value(&state.batch_optimize).map_err(|e| e.to_string())?;
            let obj = v.as_object_mut().ok_or("settings")?;
            if !obj.contains_key(&name) {
                return Err(format!("unknown Batch ProOptimizer option {name:?} ({})", obj.keys().cloned().collect::<Vec<_>>().join(", ")));
            }
            obj.insert(name.clone(), value);
            let s: BatchOptimizeSettings = serde_json::from_value(v).map_err(|e| format!("{name}: {e}"))?;
            check(&s)?;
            state.batch_optimize = s;
            let now = serde_json::to_value(&state.batch_optimize).unwrap_or_default()[&name].clone();
            Ok(json!({ name: now }))
        }
        Command::RunBatchOptimization => run(state),
        _ => unreachable!(),
    }
}

fn check(s: &BatchOptimizeSettings) -> Result<(), String> {
    let one_of = |name: &str, v: &str, ok: &[&str]| if ok.contains(&v) { Ok(()) } else { Err(format!("{name} {v:?}: one of {}", ok.join(", "))) };
    one_of("source", &s.source, &["File Selection", "Current Directory", "Selected Directory"])?;
    one_of("output", &s.output, &["Same Directory", "Subdirectory", "Selected Directory"])?;
    one_of("format", &s.format, &["loom", "obj"])?;
    if s.predefined.len() > 5 || s.predefined.iter().any(|v| !(0.0..=100.0).contains(v)) {
        return Err("predefined: up to five Vertex % values, 0-100".into());
    }
    if s.automatic_count == 0 || s.automatic_count > 99 {
        return Err("automatic_count: 1-99".into());
    }
    if !(s.merge_threshold >= 0.0) {
        return Err("merge_threshold: 0 or more".into());
    }
    Ok(())
}

fn eligible(p: &Path) -> bool {
    matches!(p.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref(), Some("loom" | "max" | "obj"))
}

/// The files a directory offers (its subdirectories' too when asked), sorted.
fn scan(dir: &Path, deep: bool, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?.filter_map(|e| e.ok().map(|e| e.path())).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            if deep {
                scan(&p, deep, out)?;
            }
        } else if eligible(&p) {
            out.push(p);
        }
    }
    Ok(())
}

/// The source files and the folder they are counted from (for Re-create
/// directory tree and the Results subdirectory).
fn sources(state: &AppState, s: &BatchOptimizeSettings) -> Result<(Vec<PathBuf>, Option<PathBuf>), String> {
    let root = match s.source.as_str() {
        "File Selection" => return Ok((s.files.iter().map(PathBuf::from).collect(), None)),
        "Selected Directory" if s.directory.trim().is_empty() => return Err("Selected Directory: choose a folder (Browse)".into()),
        "Selected Directory" => PathBuf::from(&s.directory),
        _ => state.file.as_ref().and_then(|f| f.parent().map(Path::to_path_buf)).ok_or("Current Directory: save the scene first (its folder is the current directory)")?,
    };
    let mut files = Vec::new();
    scan(&root, s.include_subdirectories, &mut files)?;
    // Earlier runs' results are not sources again.
    if s.output == "Subdirectory" {
        files.retain(|f| !f.components().any(|c| c.as_os_str() == std::ffi::OsStr::new(&s.output_directory)));
    }
    Ok((files, Some(root)))
}

/// Reads a source into a scene of its own.
fn load(path: &Path) -> Result<AppState, String> {
    let mut st = AppState::new();
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("obj")) {
        crate::obj_io::import(&mut st, path)?;
    } else {
        let (doc, _) = crate::file::read_any(path)?;
        crate::execute::load_document(&mut st, doc, None);
    }
    Ok(st)
}

/// Objects ProOptimizer reduces: not shapes, helpers, cameras, lights or groups.
fn is_geometry(o: &ObjectKind) -> bool {
    !o.is_shape() && !o.is_helper() && !matches!(o, ObjectKind::Camera { .. } | ObjectKind::Light(_) | ObjectKind::Group { .. })
}

/// Optimizes every geometry object of `st` to `percent` of its vertices.
fn optimize(st: &mut AppState, s: &BatchOptimizeSettings, percent: f32) -> Result<usize, String> {
    let ids: Vec<NodeId> = st.scene.nodes().filter(|n| s.optimize_hidden || !n.hidden).filter(|n| is_geometry(&n.object)).map(|n| n.id).collect();
    for id in &ids {
        let node = st.scene.node(*id).ok_or("missing node")?;
        let mut mesh = if s.apply_modifier { st.scene.evaluated(*id, None).value.mesh.clone() } else { node.object.mesh().into_owned() };
        if s.merge_vertices {
            let all: Vec<loom_mesh::VertexId> = (0..mesh.vertex_count() as u32).map(loom_mesh::VertexId).collect();
            loom_mesh::topo_ops::weld_vertices(&mut mesh, &all, s.merge_threshold)?;
        }
        let count = loom_mesh::optimize::triangle_vertex_count(&mesh);
        let target = ((count as f32 * percent / 100.0).round() as usize).max(3);
        let mesh = loom_mesh::optimize::decimate(&mesh, target)?;
        let node = st.scene.node_mut(*id).ok_or("missing node")?;
        node.object = ObjectKind::EditablePoly(PolyObject::from_mesh(mesh));
        if s.apply_modifier {
            node.modifiers.clear();
        }
    }
    Ok(ids.len())
}

/// Where the file for `source` at level `k` (`percent`) goes.
fn target(s: &BatchOptimizeSettings, source: &Path, root: Option<&Path>, k: usize, percent: f32, ext: &str) -> PathBuf {
    let dir = source.parent().unwrap_or(Path::new("."));
    let out_dir = match s.output.as_str() {
        "Same Directory" => dir.to_path_buf(),
        "Selected Directory" => {
            let base = PathBuf::from(&s.output_directory);
            match (s.recreate_tree && s.include_subdirectories, root.and_then(|r| dir.strip_prefix(r).ok())) {
                (true, Some(rel)) => base.join(rel),
                _ => base,
            }
        }
        // A subdirectory of the source files' folder: the tree is always re-created.
        _ => match root.and_then(|r| dir.strip_prefix(r).ok()) {
            Some(rel) => root.unwrap_or(dir).join(&s.output_directory).join(rel),
            None => dir.join(&s.output_directory),
        },
    };
    let stem = source.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let number = if s.number_by_level { format!("{}", percent.round() as i32) } else { format!("{}", k + 1) };
    let name = format!("{}{stem}_{number}{}", s.prefix, s.suffix);
    let mut path = out_dir.join(format!("{name}.{ext}"));
    if s.auto_rename {
        let mut n = 1;
        while path.exists() {
            path = out_dir.join(format!("{name}_{n}.{ext}"));
            n += 1;
        }
    }
    path
}

fn run(state: &mut AppState) -> Result<Value, String> {
    let s = state.batch_optimize.clone();
    let levels = s.levels();
    if levels.is_empty() {
        return Err("Predefined Vertex %: enter at least one value between 0 and 100".into());
    }
    let (files, root) = sources(state, &s)?;
    if files.is_empty() {
        return Err("no .loom, .max or .obj files to optimize".into());
    }
    let mut log = vec![format!("{} Batch ProOptimizer: {} file(s), Vertex % {:?}", crate::live::timestamp(std::time::SystemTime::now()), files.len(), levels)];
    let mut written = Vec::new();
    let mut failed = Vec::new();
    for src in &files {
        let src_ext = src.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        // .max cannot be written: it converts to the selected format.
        let ext = if s.convert || src_ext == "max" { s.format.clone() } else { src_ext };
        for (k, pct) in levels.iter().enumerate() {
            let r = (|| -> Result<PathBuf, String> {
                let mut st = load(src)?;
                let n = optimize(&mut st, &s, *pct)?;
                let out = target(&s, src, root.as_deref(), k, *pct, &ext);
                if let Some(d) = out.parent() {
                    std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
                }
                if ext == "obj" {
                    let ids: Vec<NodeId> = st.scene.nodes().filter(|n| is_geometry(&n.object)).map(|n| n.id).collect();
                    crate::obj_io::export(&st, &ids, &out)?;
                } else {
                    crate::execute::save_to(&st, &out)?;
                }
                log.push(format!("{} -> {} ({pct}%, {n} object(s))", src.display(), out.display()));
                Ok(out)
            })();
            match r {
                Ok(p) => written.push(p),
                Err(e) => {
                    log.push(format!("{}: {e}", src.display()));
                    failed.push(json!({ "file": src, "error": e }));
                    break;
                }
            }
        }
    }
    let log_path = (!s.log_file.trim().is_empty()).then(|| {
        let p = PathBuf::from(&s.log_file);
        if p.is_relative() {
            state.file.as_ref().and_then(|f| f.parent()).map(|d| d.join(&p)).or_else(|| root.as_ref().map(|r| r.join(&p))).unwrap_or(p)
        } else {
            p
        }
    });
    if let Some(p) = &log_path {
        std::fs::write(p, log.join("\n") + "\n").map_err(|e| format!("{}: {e}", p.display()))?;
    }
    Ok(json!({ "written": written, "failed": failed, "log": log_path }))
}
