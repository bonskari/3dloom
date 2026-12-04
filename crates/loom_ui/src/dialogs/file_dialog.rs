//! File dialogs (Open / Save As / Save Copy As / Import / Export / Merge…).
//! A person at the desktop gets the system dialog (xdg-desktop-portal, the
//! KDE one under Plasma). A remote-controlled app (agents and tests run with
//! LOOM_CONTROL_PORT on the virtual display) keeps the in-app dialog: a
//! directory listing, a file-name field and OK, which they can drive, and a
//! portal dialog would open on the person's screen instead.

use crate::LoomApp;
use eframe::egui;
use loom_commands::{Command, Dialog};
use std::path::{Path, PathBuf};

#[derive(Clone)]
struct St {
    dir: PathBuf,
    /// The "Look in" field while it is being typed (Enter applies it).
    dir_text: String,
    name: String,
    /// Select Bitmap Image File > Gamma: 0 Use image's own gamma, 1 Use
    /// system default gamma, 2 Override, and the override's value.
    gamma: (u8, f32),
    /// Select Bitmap Image File > Sequence (default off) and Preview (default on).
    sequence: bool,
    preview: bool,
}

/// A system dialog running on its own thread; the inner Option fills in when it returns
/// (None inside = cancelled).
#[derive(Clone, Default)]
struct Native(std::sync::Arc<std::sync::Mutex<Option<Option<PathBuf>>>>);

/// Whether this run uses the system file dialogs: yes unless the app is
/// remote-controlled (`LOOM_CONTROL_PORT` set to a port, as in `loom_app`).
pub fn use_native(control_port: Option<&str>) -> bool {
    control_port.and_then(|p| p.trim().parse::<u16>().ok()).is_none_or(|p| p == 0)
}

/// Forgets the dialog's listing state (called when any dialog closes).
pub fn clear_state(d: &mut egui::util::IdTypeMap) {
    d.remove::<St>(egui::Id::new("file_dialog"));
    d.remove::<Native>(egui::Id::new("file_dialog_native"));
}

/// Where the dialog starts and the file name it offers.
pub(crate) fn defaults(app: &LoomApp, dialog: Dialog, ext: &str) -> (PathBuf, String) {
    let name = match dialog {
        Dialog::SaveFileAs => app.state.file.as_ref().and_then(|f| f.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "Untitled.loom".into()),
        // Save Copy As proposes the file's name with the next free number.
        Dialog::SaveFileAsCopy => app.state.file.as_ref().map(|f| loom_commands::execute::incremental_path(f)).and_then(|f| f.file_name().map(|n| n.to_string_lossy().into_owned())).unwrap_or_else(|| "Untitled.loom".into()),
        Dialog::ExportFile | Dialog::ExportSelected | Dialog::ArchiveFile => app.state.file.as_ref().and_then(|f| f.file_stem()).map(|n| format!("{}.{ext}", n.to_string_lossy())).unwrap_or_else(|| format!("Untitled.{ext}")),
        _ => String::new(),
    };
    // Configure User Paths > File I/O: the folder of this kind of file.
    let entry = match dialog {
        Dialog::OpenFile | Dialog::SaveFileAs | Dialog::SaveFileAsCopy | Dialog::MergeFile | Dialog::MergeEffectsFile | Dialog::MergeAtmospheresFile | Dialog::MergeRenderElementsFile | Dialog::SaveSelected => Some("Scenes"),
        Dialog::ImportFile => Some("Import"),
        Dialog::ExportFile | Dialog::ExportSelected => Some("Export"),
        Dialog::ArchiveFile => Some("Archives"),
        Dialog::SaveAnimation | Dialog::LoadAnimation => Some("Animations"),
        Dialog::RenderFile | Dialog::SaveRenderedImage | Dialog::ViewImageFile | Dialog::FileOutputFile { .. } | Dialog::RenderElementFile { .. } => Some("Render Output"),
        Dialog::ExpressionFile { .. } => Some("Expressions"),
        Dialog::PickTexture | Dialog::BackgroundFile | Dialog::MaterialEditorBackgroundFile | Dialog::MaterialMap { .. } | Dialog::MaterialBitmap | Dialog::PickUvTexture | Dialog::BitmapFit | Dialog::LightBitmapFit { .. } => Some("Images"),
        Dialog::OpenMaterialLibrary | Dialog::MergeMaterialLibrary | Dialog::SaveMaterialLibrary => Some("Materials"),
        Dialog::PhotometricWeb { .. } => Some("Photometric"),
        Dialog::SaveRenderPreset | Dialog::LoadRenderPreset => Some("Render Presets"),
        Dialog::AudioSoundFile => Some("Sounds"),
        _ => None,
    };
    if let Some(d) = entry.and_then(|e| app.state.paths.dir(e)) {
        let keep_scene_folder = matches!(dialog, Dialog::SaveFileAs | Dialog::SaveFileAsCopy) && app.state.file.is_some();
        if !keep_scene_folder {
            return (d.to_path_buf(), name);
        }
    }
    // Otherwise Set Project Folder: each kind of file starts in its project folder.
    let kind = match dialog {
        Dialog::OpenFile | Dialog::SaveFileAs | Dialog::SaveFileAsCopy | Dialog::SaveSelected | Dialog::MergeFile | Dialog::MergeEffectsFile | Dialog::MergeAtmospheresFile | Dialog::MergeRenderElementsFile | Dialog::ReplaceFile => "scenes",
        Dialog::ImportFile => "import",
        Dialog::ExportFile | Dialog::ExportSelected => "export",
        Dialog::RenderFile | Dialog::SaveRenderedImage | Dialog::FileOutputFile { .. } | Dialog::RenderElementFile { .. } => "renderoutput",
        Dialog::PickTexture | Dialog::BackgroundFile | Dialog::MaterialEditorBackgroundFile | Dialog::MaterialMap { .. } | Dialog::MaterialBitmap | Dialog::PickUvTexture | Dialog::BitmapFit | Dialog::LightBitmapFit { .. } => "sceneassets/images",
        Dialog::ArchiveFile => "archives",
        Dialog::PhotometricWeb { .. } => "sceneassets/photometric",
        _ => "",
    };
    let project = (!kind.is_empty()).then(|| loom_commands::assets::project_dir(&app.state, kind)).flatten();
    let dir = app.state.file.as_ref().and_then(|f| f.parent()).filter(|d| d.is_dir()).map(|d| d.to_path_buf()).or(project).unwrap_or_else(|| app.file_dir.clone());
    (dir, name)
}

/// The system dialog: started on the first frame, its answer applied when it arrives.
fn show_native(ctx: &egui::Context, app: &mut LoomApp, dialog: Dialog, open: &mut bool) {
    let (title, exts, ok_label) = purpose(dialog);
    let id = egui::Id::new("file_dialog_native");
    let Some(slot) = ctx.data(|d| d.get_temp::<Native>(id)) else {
        let ext_list: Vec<&str> = exts.split(',').collect();
        let (dir, name) = defaults(app, dialog, ext_list[0]);
        let filter = ext_list.iter().map(|x| format!("*.{x}")).collect::<Vec<_>>().join(", ");
        let mut d = rfd::FileDialog::new().set_title(title).add_filter(filter, &ext_list).set_directory(dir);
        let save = ok_label == "Save";
        if save && !name.is_empty() {
            d = d.set_file_name(name);
        }
        let slot = Native::default();
        let out = slot.0.clone();
        let repaint = ctx.clone();
        std::thread::spawn(move || {
            let picked = if save { d.save_file() } else { d.pick_file() };
            *out.lock().unwrap() = Some(picked);
            repaint.request_repaint();
        });
        ctx.data_mut(|d| d.insert_temp(id, slot));
        return;
    };
    let Some(answer) = slot.0.lock().unwrap().take() else { return };
    ctx.data_mut(|d| d.remove::<Native>(id));
    match answer {
        Some(path) => {
            if apply(ctx, app, dialog, path) {
                *open = false;
            }
        }
        None => *open = false,
    }
}

/// Bitmap formats that load (`loom_commands::render::IMAGE_READ_FORMATS`) and that save (`IMAGE_FORMATS`).
const IMAGES_READ: &str = "png,jpg,jpeg,bmp,tga,tif,tiff,exr,hdr,gif";
const IMAGES_WRITE: &str = "png,jpg,jpeg,bmp,tga,tif,tiff,exr,hdr";

/// Title, extension, "Open"/"Save" button text and the command to run.
fn purpose(dialog: Dialog) -> (&'static str, &'static str, &'static str) {
    match dialog {
        Dialog::OpenFile => ("Open File", "loom,max", "Open"),
        Dialog::SaveFileAs => ("Save File As", "loom", "Save"),
        Dialog::SaveFileAsCopy => ("Save Copy As", "loom", "Save"),
        Dialog::ImportFile => ("Import File", "fbx,obj,max,3ds,stl,dxf,ai,ase,wrl,wrz", "Open"),
        Dialog::ExportFile => ("Export File", "fbx,obj,3ds,stl,dxf,ase,dae", "Save"),
        Dialog::ExportSelected => ("Export Selected", "fbx,obj,3ds,stl,dxf,ase,dae", "Save"),
        Dialog::SaveSelected => ("Save Selected", "loom", "Save"),
        Dialog::ArchiveFile => ("Archive", "zip,txt", "Save"),
        Dialog::MergeFile => ("Merge File", "loom,max", "Open"),
        Dialog::MergeEffectsFile => ("Merge Effects", "loom,max", "Open"),
        Dialog::MergeAtmospheresFile => ("Merge Atmospheres", "loom,max", "Open"),
        Dialog::MergeRenderElementsFile => ("Merge Render Elements", "loom,max", "Open"),
        Dialog::ReplaceFile => ("Replace", "loom", "Open"),
        Dialog::XrefObjectsFile => ("Open File (XRef Objects)", "loom,max", "Open"),
        Dialog::XrefSceneFile => ("Open File (XRef Scene)", "loom,max", "Open"),
        Dialog::XrefBrowseFile { .. } => ("Open File (XRef)", "loom,max", "Open"),
        Dialog::XrefConvertFile => ("Convert Selected (XRef Scene)", "loom", "Save"),
        Dialog::InheritContainerFile => ("Inherit Container", "loomc", "Open"),
        Dialog::PickTexture => ("Select Bitmap Image File", IMAGES_READ, "Open"),
        Dialog::BackgroundFile => ("Select Background Image", IMAGES_READ, "Open"),
        Dialog::MaterialEditorBackgroundFile => ("Select Bitmap Image File", IMAGES_READ, "Open"),
        Dialog::EnvironmentMap => ("Select Environment Map", IMAGES_READ, "Open"),
        Dialog::MaterialMap { .. } | Dialog::MaterialBitmap => ("Select Bitmap Image File", IMAGES_READ, "Open"),
        Dialog::PickUvTexture => ("Pick Texture", IMAGES_READ, "Open"),
        Dialog::SaveUvw => ("Save UVW", "uvw", "Save"),
        Dialog::RenderFile => ("Render Output File", IMAGES_WRITE, "Save"),
        Dialog::FileOutputFile { .. } => ("File Output", IMAGES_WRITE, "Save"),
        Dialog::RenderElementFile { .. } => ("Render Element Output File", IMAGES_WRITE, "Save"),
        Dialog::SaveRenderPreset => ("Render Preset Save", "rps", "Save"),
        Dialog::RenderLogFile => ("Specify File", "log", "Save"),
        Dialog::IflSelect => ("Select", IMAGES_READ, "Open"),
        Dialog::IflCreate => ("Create", "ifl", "Save"),
        Dialog::ColorClipboardFile { save: false, .. } => ("Open Color Clipboard File", "ccb", "Open"),
        Dialog::ColorClipboardFile { save: true, .. } => ("Save Color Clipboard File", "ccb", "Save"),
        Dialog::LoadRenderPreset => ("Render Preset Load", "rps", "Open"),
        Dialog::RamPlayerFile { save: false, .. } => ("Open File, Channel", IMAGES_READ, "Open"),
        Dialog::RamPlayerFile { save: true, .. } => ("Save File, Channel", IMAGES_WRITE, "Save"),
        Dialog::SaveRenderedImage => ("Save Image", IMAGES_WRITE, "Save"),
        Dialog::ViewImageFile => ("View File", "png,jpg,jpeg,bmp,tga,tif,tiff,exr,hdr,gif,ifl", "Open"),
        Dialog::LoadUvw => ("Load UVW", "uvw", "Open"),
        Dialog::BipedSaveFig => ("Save File", "fig", "Save"),
        Dialog::BipedLoadFig => ("Open", "fig", "Open"),
        Dialog::BitmapFit | Dialog::LightBitmapFit { .. } => ("Bitmap Fit", IMAGES_READ, "Open"),
        Dialog::SaveShortcuts => ("Save Shortcut File As", "kbd", "Save"),
        Dialog::LoadShortcuts => ("Load Shortcut File", "kbd", "Open"),
        Dialog::SaveCustomUiScheme => ("Save Custom UI Scheme", "ui", "Save"),
        Dialog::UiFile { kind, save } => {
            use loom_commands::UiFileKind as K;
            match (kind, save) {
                (K::Toolbars, true) => ("Save UI File As", "cui", "Save"),
                (K::Toolbars, false) => ("Load UI File", "cui", "Open"),
                (K::Menus, true) => ("Save Menu File As", "mnu", "Save"),
                (K::Menus, false) => ("Load Menu File", "mnu", "Open"),
                (K::Colors, true) => ("Save Color File As", "clr", "Save"),
                (K::Colors, false) => ("Load Color File", "clr", "Open"),
                (K::QuadOptions, true) => ("Save Quad Options File As", "qop", "Save"),
                (K::QuadOptions, false) => ("Load Quad Options File", "qop", "Open"),
            }
        }
        Dialog::LoadCustomUiScheme => ("Load Custom UI Scheme", "ui", "Open"),
        Dialog::SaveAnimation => ("Save Animation", "lxaf", "Save"),
        Dialog::LoadAnimation => ("Load Animation", "lxaf", "Open"),
        Dialog::ExpressionFile { save: true } => ("Save Expression", "xpr", "Save"),
        Dialog::ExpressionFile { save: false } => ("Load Expression", "xpr", "Open"),
        Dialog::AudioSoundFile => ("Choose Sound", "wav", "Open"),
        Dialog::SkinSaveEnvelopes => ("Save Envelopes", "env", "Save"),
        Dialog::SkinLoadEnvelopes => ("Load Envelopes", "env", "Open"),
        Dialog::PointCacheRecord { .. } => ("Save Points", "pc2", "Save"),
        Dialog::PointCacheLoad { .. } => ("Load Points", "pc2", "Open"),
        Dialog::PhotometricWeb { .. } => ("Open a Photometric Web File", "ies", "Open"),
        Dialog::OpenMaterialLibrary => ("Open Material Library", "lmat", "Open"),
        Dialog::MergeMaterialLibrary => ("Merge Material Library", "lmat", "Open"),
        Dialog::SaveMaterialLibrary => ("Save Material Library", "lmat", "Save"),
        _ => ("File", "loom", "OK"),
    }
}

fn command(dialog: Dialog, path: &Path) -> Option<Command> {
    let p = path.to_string_lossy().into_owned();
    Some(match dialog {
        Dialog::OpenFile => Command::OpenFile { path: Some(p) },
        Dialog::SaveFileAs => Command::SaveFileAs { path: Some(p) },
        Dialog::SaveFileAsCopy => Command::SaveFileAsCopy { path: Some(p) },
        Dialog::ImportFile => Command::ImportFile { path: Some(p) },
        Dialog::ExportFile => Command::ExportFile { path: Some(p) },
        Dialog::ExportSelected => Command::ExportSelected { path: Some(p) },
        Dialog::SaveSelected => Command::SaveSelected { path: Some(p) },
        Dialog::ArchiveFile => Command::ArchiveFile { path: Some(p) },
        Dialog::ReplaceFile => Command::ReplaceFile { path: Some(p), names: None, materials: None },
        Dialog::XrefSceneFile => Command::XrefScene { path: Some(p), automatic: None },
        Dialog::XrefBrowseFile { scene } => Command::SetXrefPath { path: None, scene, new_path: p },
        Dialog::XrefConvertFile => Command::ConvertSelectedToXref { path: Some(p) },
        Dialog::InheritContainerFile => Command::InheritContainer { path: Some(p) },
        Dialog::BitmapFit => Command::UvwMapBitmapFit { path: p },
        Dialog::LightBitmapFit { light } => Command::LightBitmapFit { id: light, path: p },
        Dialog::EnvironmentMap => Command::EnvironmentSettings { background: None, map: Some(p), use_map: None, mapping: None, tint: None, level: None, ambient: None },
        Dialog::PickUvTexture => Command::PickTexture { path: p },
        Dialog::MaterialMap { channel } => Command::SetMaterialMap {
            slot: None,
            map: loom_scene::material::MAP_CHANNELS.get(channel as usize).map(|(n, _)| (*n).to_owned()).unwrap_or_default(),
            path: Some(p),
            amount: None,
        },
        Dialog::MaterialBitmap => Command::SetMapBitmap { path: p, sequence: None },
        Dialog::SaveUvw => Command::SaveUvw { path: Some(p) },
        Dialog::RenderFile => Command::RenderSetup { width: None, height: None, image_aspect: None, pixel_aspect: None, lock_image_aspect: None, lock_pixel_aspect: None, render_hidden: None, force_two_sided: None, atmospherics: None, effects: None, save_file: None, output: Some(p) },
        Dialog::SaveRenderedImage => Command::SaveRenderedImage { path: Some(p) },
        Dialog::FileOutputFile { index } => Command::FileOutputParameters { index, path: Some(p), channel: None, affect_source: None },
        Dialog::MergeRenderElementsFile => Command::MergeRenderElements { path: p },
        Dialog::RenderElementFile { index } => Command::RenderElementParameters { index, name: None, enabled: None, filtering: None, path: Some(p), z_min: None, z_max: None },
        // The numbered files beside it come along for the frame arrows.
        Dialog::ViewImageFile => Command::ViewImageFile { path: Some(p), sequence: Some(true) },
        Dialog::SaveRenderPreset => Command::SaveRenderPreset { path: p },
        Dialog::RenderLogFile => Command::RenderMessageLog { write: None, path: Some(p), append: None },
        Dialog::IflSelect => Command::IflManagerSelect { path: p },
        Dialog::IflCreate => Command::IflManagerCreate { path: p },
        Dialog::ColorClipboardFile { board, save: false } => Command::ColorClipboardOpen { board, path: p },
        Dialog::ColorClipboardFile { board, save: true } => Command::ColorClipboardSave { board, path: p },
        Dialog::LoadRenderPreset => Command::SelectPresetCategories { path: p },
        Dialog::RamPlayerFile { channel, save: false } => Command::RamPlayerOpen { channel: channel as u32, path: Some(p) },
        Dialog::RamPlayerFile { channel, save: true } => Command::RamPlayerSave { channel: channel as u32, path: p },
        Dialog::LoadUvw => Command::LoadUvw { path: Some(p) },
        Dialog::BipedSaveFig => Command::BipedSaveFile { path: Some(p) },
        Dialog::BipedLoadFig => Command::BipedLoadFile { path: Some(p) },
        Dialog::SaveShortcuts => Command::SaveShortcuts { path: Some(p) },
        Dialog::LoadShortcuts => Command::LoadShortcuts { path: Some(p) },
        Dialog::SaveCustomUiScheme => Command::SaveCustomUiScheme { path: Some(p), parts: None },
        Dialog::LoadCustomUiScheme => Command::LoadCustomUiScheme { path: Some(p) },
        Dialog::UiFile { kind, save } => {
            use loom_commands::UiFileKind as K;
            let path = Some(p);
            match (kind, save) {
                (K::Toolbars, true) => Command::SaveToolbars { path },
                (K::Toolbars, false) => Command::LoadToolbars { path },
                (K::Menus, true) => Command::SaveMenus { path },
                (K::Menus, false) => Command::LoadMenus { path },
                (K::Colors, true) => Command::SaveUiColors { path },
                (K::Colors, false) => Command::LoadUiColors { path },
                (K::QuadOptions, true) => Command::SaveQuadOptions { path },
                (K::QuadOptions, false) => Command::LoadQuadOptions { path },
            }
        }
        Dialog::SaveAnimation => Command::SaveAnimation { path: Some(p) },
        Dialog::LoadAnimation => Command::LoadAnimation { path: Some(p), offset: None },
        Dialog::SkinSaveEnvelopes => Command::SkinSaveEnvelopes { path: Some(p) },
        Dialog::SkinLoadEnvelopes => Command::SkinLoadEnvelopes { path: Some(p) },
        Dialog::PointCacheRecord { index, start, end } => Command::PointCacheRecord { index, path: p, start, end },
        Dialog::PointCacheLoad { index } => Command::PointCacheLoad { index, path: p },
        Dialog::PhotometricWeb { light } => Command::PhotometricWebFile { id: light, path: p },
        Dialog::OpenMaterialLibrary => Command::OpenMaterialLibrary { path: p },
        Dialog::MergeMaterialLibrary => Command::MergeMaterialLibrary { path: p, names: None },
        Dialog::SaveMaterialLibrary => Command::SaveMaterialLibrary { path: Some(p) },
        _ => return None,
    })
}

pub fn show(ctx: &egui::Context, app: &mut LoomApp, dialog: Dialog, open: &mut bool) {
    if app.native_file_dialogs {
        return show_native(ctx, app, dialog, open);
    }
    let (title, exts, ok_label) = purpose(dialog);
    // "fbx,obj": every listed extension shows; the first is the default for a bare name.
    let ext_list: Vec<&str> = exts.split(',').collect();
    let ext = ext_list[0];
    let id = egui::Id::new("file_dialog");
    let mut st: St = ctx.data(|d| d.get_temp(id)).unwrap_or_else(|| {
        let (dir, name) = defaults(app, dialog, ext);
        St { dir_text: dir.to_string_lossy().into_owned(), dir, name, gamma: (1, loom_scene::render::DISPLAY_GAMMA), sequence: false, preview: true }
    });
    let bitmap = matches!(dialog, Dialog::MaterialMap { .. } | Dialog::MaterialBitmap | Dialog::EnvironmentMap);
    let mut done = false;
    let mut chosen: Option<PathBuf> = None;
    egui::Window::new(title).open(open).resizable(true).default_width(520.0).show(ctx, |ui| {
        ui.horizontal(|ui| {
            ui.label("Look in:");
            let r = ui.add(egui::TextEdit::singleline(&mut st.dir_text).desired_width(380.0));
            if r.lost_focus() {
                let p = PathBuf::from(st.dir_text.trim());
                if p.is_dir() {
                    st.dir = p;
                }
                st.dir_text = st.dir.to_string_lossy().into_owned();
            }
            if ui.button("Up").clicked() {
                if let Some(parent) = st.dir.parent() {
                    st.dir = parent.to_path_buf();
                    st.dir_text = st.dir.to_string_lossy().into_owned();
                }
            }
        });
        let mut dirs: Vec<PathBuf> = Vec::new();
        let mut files: Vec<PathBuf> = Vec::new();
        if let Ok(rd) = std::fs::read_dir(&st.dir) {
            for e in rd.flatten() {
                let p = e.path();
                let hidden = p.file_name().map(|n| n.to_string_lossy().starts_with('.')).unwrap_or(true);
                if hidden {
                    continue;
                }
                if p.is_dir() {
                    dirs.push(p);
                } else if p.extension().map(|e| ext_list.iter().any(|x| e.eq_ignore_ascii_case(x))).unwrap_or(false) {
                    files.push(p);
                }
            }
        }
        dirs.sort();
        files.sort();
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                egui::ScrollArea::vertical().max_height(260.0).max_width(if bitmap { 280.0 } else { f32::INFINITY }).show(ui, |ui| {
                    for d in &dirs {
                        let label = format!("[{}]", d.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
                        let r = ui.selectable_label(false, label);
                        if r.double_clicked() {
                            st.dir = d.clone();
                            st.dir_text = st.dir.to_string_lossy().into_owned();
                        }
                    }
                    for f in &files {
                        let name = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        let r = ui.selectable_label(st.name == name, &name);
                        if r.clicked() {
                            st.name = name.clone();
                        }
                        if r.double_clicked() {
                            chosen = Some(f.clone());
                        }
                    }
                });
            });
            if bitmap {
                // Beside the list: Sequence and Preview, the image window
                // (a thumbnail), Statistics and Location.
                ui.vertical(|ui| {
                    ui.set_max_width(240.0);
                    let file = st.dir.join(st.name.trim());
                    let picked = !st.name.trim().is_empty() && file.is_file();
                    ui.horizontal(|ui| {
                        // Sequence: available when the file starts a numbered sequence (a map's Bitmap).
                        let sequence = dialog == Dialog::MaterialBitmap && picked && loom_commands::render_output::sequence_files(&file.to_string_lossy(), true).is_ok_and(|(f, _)| f.len() > 1);
                        if !sequence {
                            st.sequence = false;
                        }
                        ui.add_enabled(sequence, egui::Checkbox::new(&mut st.sequence, "Sequence"));
                        ui.checkbox(&mut st.preview, "Preview");
                    });
                    let info = picked.then(|| bitmap_info(ctx, app, &file)).flatten();
                    if let (true, Some((tex, _))) = (st.preview, &info) {
                        let s = tex.size_vec2();
                        let k = (THUMBNAIL / s.x.max(s.y)).min(1.0);
                        ui.image((tex.id(), s * k));
                    }
                    ui.label(format!("Statistics: {}", info.as_ref().map(|i| i.1.clone()).unwrap_or_default()));
                    ui.label(format!("Location: {}", if picked { file.to_string_lossy().into_owned() } else { String::new() }));
                });
            }
        });
        ui.horizontal(|ui| {
            ui.label("File name:");
            let r = ui.add(egui::TextEdit::singleline(&mut st.name).desired_width(300.0));
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && !st.name.trim().is_empty() {
                chosen = Some(st.dir.join(st.name.trim()));
            }
            ui.label(ext_list.iter().map(|x| format!("*.{x}")).collect::<Vec<_>>().join(", "));
            // The "+" button of the reference's Save As dialogs: the name takes
            // the next free number in the folder shown.
            if matches!(dialog, Dialog::SaveFileAs | Dialog::SaveFileAsCopy) {
                let r = ui.add_enabled(!st.name.trim().is_empty(), egui::Button::new("+"));
                if r.on_hover_text("Increment the file name").clicked() {
                    if let Some(n) = loom_commands::execute::incremental_path(&st.dir.join(st.name.trim())).file_name() {
                        st.name = n.to_string_lossy().into_owned();
                    }
                }
            }
        });
        if bitmap {
            // Gamma group: available while Gamma/LUT Correction is on.
            ui.add_enabled_ui(app.state.scene.render.gamma.enabled, |ui| {
                ui.group(|ui| {
                    ui.label("Gamma");
                    ui.radio_value(&mut st.gamma.0, 0, "Use image's own gamma");
                    ui.radio_value(&mut st.gamma.0, 1, "Use system default gamma");
                    ui.horizontal(|ui| {
                        ui.radio_value(&mut st.gamma.0, 2, "Override");
                        ui.add_enabled(st.gamma.0 == 2, crate::spinner::spin(&mut st.gamma.1, 0.1..=5.0f32).speed(0.01).fixed_decimals(2));
                    });
                });
            });
        }
        ui.horizontal(|ui| {
            if ui.add_enabled(!st.name.trim().is_empty(), egui::Button::new(ok_label)).clicked() {
                chosen = Some(st.dir.join(st.name.trim()));
            }
            if ui.button("Cancel").clicked() {
                done = true;
            }
        });
    });
    if let Some(path) = chosen {
        // The file and its Gamma choice are one undo step.
        let gamma = (bitmap && app.state.scene.render.gamma.enabled).then_some(st.gamma);
        if gamma.is_some() {
            app.state.undo.begin("Select Bitmap Image File");
        }
        let applied = if dialog == Dialog::MaterialBitmap && st.sequence {
            // Sequence: the numbered files from this one on are the Bitmap's frames.
            if let Some(parent) = path.parent() {
                app.file_dir = parent.to_path_buf();
            }
            match app.dispatch(Command::SetMapBitmap { path: path.to_string_lossy().into_owned(), sequence: Some(true) }) {
                Ok(_) => true,
                Err(e) => {
                    app.state.status_prompt = e;
                    false
                }
            }
        } else {
            apply(ctx, app, dialog, path)
        };
        if let (true, Some((choice, value))) = (applied, gamma) {
            let map = match dialog {
                Dialog::MaterialMap { channel } => loom_scene::material::MAP_CHANNELS.get(channel as usize).map(|(n, _)| (*n).to_owned()),
                _ => None,
            };
            let gamma = ["own", "system", "override"][choice.min(2) as usize].to_owned();
            let value = (choice == 2).then_some(value);
            let cmd = if dialog == Dialog::EnvironmentMap { Command::SetEnvironmentMapGamma { gamma, value } } else { Command::SetBitmapGamma { map, gamma, value } };
            if let Err(e) = app.dispatch(cmd) {
                app.state.status_prompt = e;
            }
        }
        if gamma.is_some() {
            app.state.undo.end();
        }
        if applied {
            done = true;
        } else if app.state.dialog != Some(dialog) {
            // Another dialog took over (Merge's object list, the FBX / OBJ options).
            ctx.data_mut(|d| d.remove::<St>(id));
            return;
        }
    }
    if done {
        *open = false;
        ctx.data_mut(|d| d.remove::<St>(id));
    } else {
        ctx.data_mut(|d| d.insert_temp(id, st));
    }
}

/// The longest side of the Select Bitmap Image File thumbnail, in points.
const THUMBNAIL: f32 = 128.0;

/// Select Bitmap Image File: the picked image's thumbnail (shown through
/// the Display Gamma while Gamma/LUT Correction is on) and its Statistics
/// (resolution, colour depth, image type); None when it cannot be read.
fn bitmap_info(ctx: &egui::Context, app: &LoomApp, file: &Path) -> Option<(egui::TextureHandle, String)> {
    let date = std::fs::metadata(file).and_then(|m| m.modified()).ok();
    let power = app.state.scene.render.gamma.display_power();
    let key = format!("{}|{date:?}|{power:?}", file.display());
    let id = egui::Id::new("select_bitmap_info");
    if let Some((k, info)) = ctx.data(|d| d.get_temp::<(String, Option<(egui::TextureHandle, String)>)>(id)) {
        if k == key {
            return info;
        }
    }
    let info = image::open(file).ok().map(|img| {
        use image::ColorType as T;
        let depth = match img.color() {
            T::L8 => "Grayscale 8 Bits/Pixel",
            T::La8 => "Grayscale + Alpha 8 Bits/Channel",
            T::L16 => "Grayscale 16 Bits/Pixel",
            T::La16 => "Grayscale + Alpha 16 Bits/Channel",
            T::Rgb8 => "RGB Color 8 Bits/Channel",
            T::Rgba8 => "RGBA Color 8 Bits/Channel",
            T::Rgb16 => "RGB Color 16 Bits/Channel",
            T::Rgba16 => "RGBA Color 16 Bits/Channel",
            T::Rgb32F => "RGB Color 32 Bits/Channel (Float)",
            T::Rgba32F => "RGBA Color 32 Bits/Channel (Float)",
            _ => "Color",
        };
        let stats = format!("{}x{}, {depth}, Single Image", img.width(), img.height());
        let thumb = img.thumbnail(THUMBNAIL as u32, THUMBNAIL as u32).to_rgba8();
        let mut rgba = thumb.as_raw().clone();
        if let Some(p) = power {
            let lut = crate::rendered_frame::gamma_lut(p);
            for px in rgba.chunks_exact_mut(4) {
                for c in &mut px[..3] {
                    *c = lut[*c as usize];
                }
            }
        }
        let ci = egui::ColorImage::from_rgba_unmultiplied([thumb.width() as usize, thumb.height() as usize], &rgba);
        (ctx.load_texture("select_bitmap_thumbnail", ci, egui::TextureOptions::LINEAR), stats)
    });
    ctx.data_mut(|d| d.insert_temp(id, (key, info.clone())));
    info
}

/// Runs what the chosen file is for. True when the dialog can close; false
/// when it stays (an error went to the prompt) or another dialog took over
/// (Merge shows the file's objects first).
fn apply(ctx: &egui::Context, app: &mut LoomApp, dialog: Dialog, mut path: PathBuf) -> bool {
    let _ = ctx;
    let (_, exts, _) = purpose(dialog);
    let ext = exts.split(',').next().unwrap_or("loom");
    if path.extension().is_none() {
        path.set_extension(ext);
    }
    if let Some(parent) = path.parent() {
        app.file_dir = parent.to_path_buf();
    }
    if dialog == Dialog::BackgroundFile {
        // Back to the Viewport Background dialog with the file in its field.
        app.background_pick = Some(path.to_string_lossy().into_owned());
        app.state.dialog = Some(Dialog::ViewportBackground);
        return true;
    }
    if dialog == Dialog::MaterialEditorBackgroundFile {
        // Back to Material Editor Options with the file for Custom Background.
        app.mtl_background_pick = Some(path.to_string_lossy().into_owned());
        app.state.dialog = Some(Dialog::MaterialEditorOptions);
        return true;
    }
    if dialog == Dialog::PickTexture {
        // Show Map in Viewport > Bitmap on the selected object.
        let Some(id) = app.state.selection.iter().next().copied() else { return true };
        return match app.dispatch(Command::SetTextureDisplay { id: id.0, kind: "bitmap".into(), path: Some(path.to_string_lossy().into_owned()) }) {
            Ok(_) => true,
            Err(e) => {
                app.state.status_prompt = e;
                false
            }
        };
    }
    // FBX and OBJ: the format's options dialog first; its OK imports or exports.
    if matches!(dialog, Dialog::ImportFile | Dialog::ExportFile | Dialog::ExportSelected) {
        let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        let options = match (dialog, ext.as_str()) {
            (Dialog::ImportFile, "fbx") => Some(Dialog::FbxImportOptions),
            (Dialog::ImportFile, "obj") => Some(Dialog::ObjImportOptions),
            (Dialog::ExportFile | Dialog::ExportSelected, "fbx") => Some(Dialog::FbxExportOptions),
            (Dialog::ExportFile | Dialog::ExportSelected, "obj") => Some(Dialog::ObjExportOptions),
            (Dialog::ImportFile, "stl") => Some(Dialog::StlImportOptions),
            (Dialog::ExportFile | Dialog::ExportSelected, "stl") => Some(Dialog::StlExportOptions),
            (Dialog::ImportFile, "3ds") => Some(Dialog::TdsImportOptions),
            _ => None,
        };
        if let Some(d) = options {
            app.state.exchange_pending = Some((path, dialog == Dialog::ExportSelected));
            app.state.dialog = Some(d);
            return false;
        }
    }
    if dialog == Dialog::MergeEffectsFile {
        // The file's Effects list to choose from.
        return match loom_commands::file::read_any(&path) {
            Ok((doc, _)) => {
                let names = doc.scene.environment.effects.iter().map(|e| (e.name.clone(), true)).collect();
                app.merge_effects = Some((path, names));
                app.state.dialog = Some(Dialog::MergeEffects);
                false
            }
            Err(e) => {
                app.state.status_prompt = e;
                false
            }
        };
    }
    if dialog == Dialog::MergeAtmospheresFile {
        // The file's Atmosphere list to choose from.
        return match loom_commands::file::read_any(&path) {
            Ok((doc, _)) => {
                let names = doc.scene.environment.atmospheres.iter().map(|a| (a.name.clone(), true)).collect();
                app.merge_atmospheres = Some((path, names));
                app.state.dialog = Some(Dialog::MergeAtmospheres);
                false
            }
            Err(e) => {
                app.state.status_prompt = e;
                false
            }
        };
    }
    if dialog == Dialog::MergeFile || dialog == Dialog::XrefObjectsFile {
        app.state.merge_as_xref = dialog == Dialog::XrefObjectsFile;
        return match loom_commands::file::read_any(&path) {
            Ok((doc, _)) => {
                let names: Vec<String> = doc.scene.nodes().map(|n| n.name.clone()).collect();
                app.state.merge_pending = Some((path, names));
                app.state.dialog = Some(Dialog::MergeObjects);
                false
            }
            Err(e) => {
                app.state.status_prompt = e;
                false
            }
        };
    }
    // Expression / Audio controller files: back to the controller's dialog.
    if let (Dialog::ExpressionFile { .. } | Dialog::AudioSoundFile, Some((id, track))) = (dialog, app.state.ctl_track.clone()) {
        let p = path.to_string_lossy().into_owned();
        let cmd = match dialog {
            Dialog::ExpressionFile { save: true } => Command::ExpressionSave { id, track, path: p },
            Dialog::ExpressionFile { save: false } => Command::ExpressionLoad { id, track, path: p },
            _ => Command::AudioChooseSound { id, track, path: Some(p) },
        };
        if let Err(e) = app.dispatch(cmd) {
            app.state.status_prompt = e;
        }
        // The command reopened the controller dialog; a failure goes back to it too.
        app.state.dialog = Some(if dialog == Dialog::AudioSoundFile { Dialog::AudioController } else { Dialog::ExpressionController });
        return false;
    }
    match command(dialog, &path).map(|cmd| app.dispatch(cmd)) {
        // Added from the XRef Scenes dialog: back to its list.
        Some(Ok(_)) if matches!(dialog, Dialog::XrefSceneFile | Dialog::XrefConvertFile) => {
            app.state.dialog = Some(Dialog::XrefRecords { scene: true });
            false
        }
        // Browse from an XRef dialog: back to it.
        Some(Ok(_)) if matches!(dialog, Dialog::XrefBrowseFile { .. }) => {
            if let Dialog::XrefBrowseFile { scene } = dialog {
                app.state.dialog = Some(Dialog::XrefRecords { scene });
            }
            false
        }
        Some(Ok(_)) | None => true,
        Some(Err(e)) => {
            app.state.status_prompt = e;
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::use_native;

    #[test]
    fn system_dialogs_unless_remote_controlled() {
        assert!(use_native(None));
        assert!(use_native(Some("")));
        assert!(use_native(Some("0")));
        assert!(!use_native(Some("7841")));
    }
}
