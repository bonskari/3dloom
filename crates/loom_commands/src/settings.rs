//! The user's settings file, `settings.json` in the config dir: what the
//! reference keeps in its ini, .kbd and startup UI files. Preferences, Units
//! Setup, the Show UI toggles, keyboard shortcut edits, recent files and the
//! last file-dialog folder. The UI loads it at startup and writes it when
//! something in it changes. Viewport layout is not here: as in the
//! reference it is saved with the scene.

use crate::keymap::GroupRows;
use crate::state::{AppState, Prefs, UnitsSetup};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// 3dLoom's per-user config folder: `$LOOM_CONFIG_DIR` (tests and agents
/// point it elsewhere), else `%APPDATA%\3dloom`, `$XDG_CONFIG_HOME/3dloom`
/// or `~/.config/3dloom`.
pub fn config_dir() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os("LOOM_CONFIG_DIR").filter(|d| !d.is_empty()) {
        return Some(PathBuf::from(d));
    }
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("3dloom"))
}

/// For tests: points the config folder at a fresh folder under the temp
/// dir, once per test process, so exports (the FBX log) and saved settings
/// never touch the user's own. Returns that folder.
#[doc(hidden)]
pub fn use_test_config_dir() -> PathBuf {
    static DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        let d = std::env::temp_dir().join(format!("loom-test-config-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&d);
        std::env::set_var("LOOM_CONFIG_DIR", &d);
        d
    })
    .clone()
}

pub fn settings_path() -> Option<PathBuf> {
    config_dir().map(|d| d.join("settings.json"))
}

/// Customize > Show UI toggles (what a UI scheme and Revert to Startup Layout carry).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UiLayout {
    pub show_main_toolbar: bool,
    pub show_ribbon: bool,
    pub show_command_panel: bool,
    pub show_track_bar: bool,
    pub show_layers_toolbar: bool,
}

impl UiLayout {
    /// A fresh `AppState`'s toggles.
    pub const DEFAULT: UiLayout = UiLayout { show_main_toolbar: true, show_ribbon: true, show_command_panel: true, show_track_bar: true, show_layers_toolbar: false };

    pub fn of(state: &AppState) -> Self {
        UiLayout { show_main_toolbar: state.show_main_toolbar, show_ribbon: state.show_ribbon, show_command_panel: state.show_command_panel, show_track_bar: state.show_track_bar, show_layers_toolbar: state.show_layers_toolbar }
    }

    pub fn apply(&self, state: &mut AppState) {
        state.show_main_toolbar = self.show_main_toolbar;
        state.show_ribbon = self.show_ribbon;
        state.show_command_panel = self.show_command_panel;
        state.show_track_bar = self.show_track_bar;
        state.show_layers_toolbar = self.show_layers_toolbar;
    }
}

impl Default for UiLayout {
    fn default() -> Self {
        Self::DEFAULT
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub prefs: Prefs,
    pub units: UnitsSetup,
    pub ui: UiLayout,
    /// Edited shortcut groups (whole groups; unedited ones stay default).
    pub shortcuts: BTreeMap<String, GroupRows>,
    pub recent_files: Vec<PathBuf>,
    /// Render presets loaded or saved (the Preset lists).
    pub render_presets: Vec<PathBuf>,
    /// The folder the file dialogs opened last (the UI fills it in).
    pub last_folder: Option<PathBuf>,
    /// File > Set Project Folder.
    pub project_folder: Option<PathBuf>,
    /// FBX / OBJ import and export options and saved presets.
    pub exchange: crate::exchange::ExchangeOptions,
    /// Toolbars, quad menus, menus, colours and the rollout order.
    pub custom: crate::ui_custom::UiCustom,
    /// Configure User Paths.
    pub paths: crate::paths::UserPaths,
    /// Where the floating OS windows were left (the UI fills it in): by
    /// window, the outer position and the inner size, `[x, y, w, h]`.
    pub windows: BTreeMap<String, [f32; 4]>,
    /// Grid and Snap Settings: Snaps, Options, Home Grid and User Grids
    /// (the reference keeps them in its ini between sessions).
    pub snaps: crate::snap::SnapSettings,
    pub home_grid: crate::snap::HomeGrid,
    pub user_grids: crate::snap::UserGrids,
    /// Configure Modifier Sets: the sets saved by name.
    pub modifier_sets: Vec<(String, Vec<String>)>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings::capture(&AppState::new())
    }
}

impl Settings {
    pub fn capture(state: &AppState) -> Self {
        Settings {
            prefs: state.prefs.clone(),
            units: state.default_units.clone(),
            // Save UI Configuration on Exit off: the layout as 3dLoom started.
            ui: if state.prefs.save_ui_on_exit { UiLayout::of(state) } else { state.startup_ui },
            shortcuts: state.custom_keys.edited_rows(),
            recent_files: state.recent_files.clone(),
            render_presets: state.render_presets.clone(),
            last_folder: None,
            exchange: state.exchange.clone(),
            custom: if state.prefs.save_ui_on_exit { state.ui_custom.clone() } else { state.startup_custom.clone() },
            paths: state.paths.clone(),
            project_folder: state.project_folder.clone(),
            windows: BTreeMap::new(),
            // The one-shot Snap Override and the candidate cycling are not settings.
            snaps: crate::snap::SnapSettings { override_target: None, last_override: None, hit_index: 0, ..state.snaps.clone() },
            home_grid: state.home_grid,
            user_grids: state.user_grids,
            modifier_sets: state.saved_modifier_sets.clone(),
        }
    }

    /// Puts the settings into `state`. A shortcut group the file gets wrong
    /// (unknown action or chord) keeps its defaults.
    pub fn apply(&self, state: &mut AppState) {
        state.prefs = self.prefs.clone();
        state.undo.set_limit(state.prefs.undo_levels);
        // Controller Defaults > Bezier: new keys' tangents in every new scene.
        state.default_tangent = state.prefs.bezier_default_tangents;
        // Always Show the Pinned Wheel on Start.
        state.wheel.open |= state.prefs.wheels.pinned_on_start;
        state.units = self.units.clone();
        state.default_units = self.units.clone();
        self.ui.apply(state);
        state.startup_ui = self.ui;
        state.custom_keys.reset();
        for (group, rows) in &self.shortcuts {
            let one = BTreeMap::from([(group.clone(), rows.clone())]);
            let _ = state.custom_keys.set_rows(&one);
        }
        state.recent_files = self.recent_files.clone();
        state.recent_files.truncate(state.prefs.recent_files_count);
        state.render_presets = self.render_presets.clone();
        state.exchange = self.exchange.clone();
        state.ui_custom = self.custom.clone();
        state.paths = self.paths.clone();
        state.startup_custom = self.custom.clone();
        state.project_folder = self.project_folder.clone();
        state.snaps = self.snaps.clone();
        state.home_grid = self.home_grid;
        state.user_grids = self.user_grids;
        state.saved_modifier_sets = self.modifier_sets.clone();
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("plain data")
    }

    /// Missing fields take their defaults, so older files still load.
    pub fn from_json(text: &str) -> Result<Self, String> {
        serde_json::from_str(text).map_err(|e| format!("settings: {e}"))
    }
}

/// Customize > Save / Load Custom UI Scheme: a `.ui` file with the parts
/// the Custom Scheme dialog ticked: Interface Layout (Show UI toggles,
/// toolbars, docking, rollout order), Keyboard, Menus (menus and quad
/// menus), Quad Options and Colors. A part left out is not changed on load.
#[derive(Serialize, Deserialize)]
struct UiScheme {
    format: String,
    #[serde(default)]
    ui: Option<UiLayout>,
    #[serde(default)]
    shortcuts: Option<BTreeMap<String, GroupRows>>,
    #[serde(default)]
    toolbars: Option<crate::ui_custom::UiCustom>,
    #[serde(default)]
    menus: Option<crate::ui_custom::UiCustom>,
    #[serde(default)]
    quad_options: Option<crate::ui_custom::QuadOptions>,
    #[serde(default)]
    colors: Option<crate::ui_custom::UiColors>,
}

const SCHEME_FORMAT: &str = "3dloom-ui-scheme-1";

/// The Custom Scheme dialog's parts.
pub const SCHEME_PARTS: [&str; 5] = ["Interface Layout", "Keyboard", "Menus", "Quad Options", "Colors"];

pub fn scheme_to_text(state: &AppState) -> String {
    scheme_parts_to_text(state, &SCHEME_PARTS)
}

/// A scheme with only `parts` (names from `SCHEME_PARTS`).
pub fn scheme_parts_to_text(state: &AppState, parts: &[&str]) -> String {
    let has = |p: &str| parts.contains(&p);
    let c = &state.ui_custom;
    let layout = crate::ui_custom::UiCustom { toolbars: c.toolbars.clone(), docks: c.docks.clone(), float_pos: c.float_pos.clone(), shown: c.shown.clone(), looks: c.looks.clone(), rollout_order: c.rollout_order.clone(), quick_access: c.quick_access.clone(), quick_access_hidden: c.quick_access_hidden.clone(), quick_access_below: c.quick_access_below, menu_bar_hidden: c.menu_bar_hidden, ..Default::default() };
    let menus = crate::ui_custom::UiCustom { menus: c.menus.clone(), quads: c.quads.clone(), ..Default::default() };
    let s = UiScheme {
        format: SCHEME_FORMAT.into(),
        ui: has("Interface Layout").then(|| UiLayout::of(state)),
        shortcuts: has("Keyboard").then(|| state.custom_keys.all_rows()),
        toolbars: has("Interface Layout").then_some(layout),
        menus: has("Menus").then_some(menus),
        quad_options: has("Quad Options").then(|| c.quad_options.clone()),
        colors: has("Colors").then(|| c.colors.clone()),
    };
    serde_json::to_string_pretty(&s).expect("plain data")
}

pub fn apply_scheme_text(state: &mut AppState, text: &str) -> Result<(), String> {
    let s: UiScheme = serde_json::from_str(text).map_err(|e| format!("not a 3dLoom UI scheme: {e}"))?;
    if s.format != SCHEME_FORMAT {
        return Err(format!("unknown UI scheme format {:?}", s.format));
    }
    if let Some(rows) = &s.shortcuts {
        let mut keys = state.custom_keys.clone();
        keys.set_rows(rows)?;
        state.custom_keys = keys;
    }
    if let Some(ui) = s.ui {
        ui.apply(state);
    }
    let c = &mut state.ui_custom;
    if let Some(t) = s.toolbars {
        (c.toolbars, c.docks, c.float_pos, c.shown, c.looks, c.rollout_order) = (t.toolbars, t.docks, t.float_pos, t.shown, t.looks, t.rollout_order);
        (c.quick_access, c.quick_access_hidden, c.quick_access_below, c.menu_bar_hidden) = (t.quick_access, t.quick_access_hidden, t.quick_access_below, t.menu_bar_hidden);
    }
    if let Some(m) = s.menus {
        (c.menus, c.quads) = (m.menus, m.quads);
    }
    if let Some(q) = s.quad_options {
        c.quad_options = q;
    }
    if let Some(col) = s.colors {
        c.colors = col;
    }
    state.grid_dirty = true;
    state.mesh_dirty = true;
    Ok(())
}

/// Puts `path` first in File > Recent (once), keeping the preference's count.
pub fn note_recent(state: &mut AppState, path: &std::path::Path) {
    let path = path.to_path_buf();
    state.recent_files.retain(|p| *p != path);
    state.recent_files.insert(0, path);
    state.recent_files.truncate(state.prefs.recent_files_count);
}
