//! Several projects (the old UI's projects panel: create, switch, close,
//! rename) and the preferences (the old preferences window), kept across
//! restarts in a workspace file.
//!
//! The project shown lives in the fields of [`KappaApp`]; each other
//! project is [`Parked`]: the same fields, swapped in when it is shown.
//! Every project has its own engine (thread, model, simulation), so a
//! simulation goes on while another project is shown; the answers to its
//! requests wait until it is shown again.
//!
//! The workspace file (JSON; [`default_workspace_file`]: the platform's
//! configuration directory) holds the projects (names, files, simulation
//! parameters), the project shown and the preferences. The app writes it
//! when it changed, at most once a second, and when it closes.

use super::*;
use kappa_gui_api::{Accuracy, StoryOptions};
use serde::{Deserialize, Serialize};

/// Makes the engine of a new project
pub type EngineFactory = Arc<dyn Fn() -> std::io::Result<EngineHandle> + Send + Sync>;

/// The name of the first project
pub const FIRST_PROJECT: &str = "default";
/// The version of the workspace file
pub const WORKSPACE_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Theme {
    /// the system's (eframe's choice)
    #[default]
    System,
    Light,
    Dark,
}

/// The preferences (the old UI's preferences window and settings): the
/// simulation parameters of new projects, the editor's warnings, the
/// accuracy of the static analyses, the compression levels of the
/// stories, the size of the text (zoom) and the theme
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub plot_period: String,
    pub pause_condition: String,
    /// empty: the model's seed, or a random one
    pub seed: String,
    pub store_trace: bool,
    pub show_dead_rules: bool,
    pub show_dead_agents: bool,
    pub cm_accuracy: Accuracy,
    pub im_accuracy: Accuracy,
    pub stories: StoryOptions,
    pub zoom: f32,
    pub theme: Theme,
}

impl Default for Preferences {
    fn default() -> Self {
        Preferences {
            plot_period: "1".into(),
            pause_condition: "[T] > 100".into(),
            seed: String::new(),
            store_trace: false,
            show_dead_rules: true,
            show_dead_agents: true,
            cm_accuracy: Accuracy::Low,
            im_accuracy: Accuracy::Low,
            stories: StoryOptions::default(),
            zoom: 1.0,
            theme: Theme::System,
        }
    }
}

impl Preferences {
    /// Whether the editor shows this diagnostic
    pub fn shows(&self, d: &Diagnostic) -> bool {
        if d.severity != Severity::Warning {
            return true;
        }
        if d.text.starts_with("Dead rule") {
            return self.show_dead_rules;
        }
        if d.text.starts_with("Dead agent") {
            return self.show_dead_agents;
        }
        true
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedFile {
    pub name: String,
    pub text: String,
    pub path: Option<PathBuf>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedProject {
    pub name: String,
    pub files: Vec<SavedFile>,
    pub current: usize,
    pub pause_condition: String,
    pub plot_period: String,
    pub seed: String,
    pub store_trace: bool,
}

/// The workspace file
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Workspace {
    pub version: u32,
    pub active: usize,
    pub projects: Vec<SavedProject>,
    pub preferences: Preferences,
}

/// `kappa-gui/workspace.json` in the platform's configuration directory
/// (`$XDG_CONFIG_HOME` or `~/.config` on Linux, `~/Library/Application
/// Support` on macOS, `%APPDATA%` on Windows); `KAPPA_GUI_CONFIG_DIR`
/// replaces the directory
#[cfg(not(target_arch = "wasm32"))]
pub fn default_workspace_file() -> Option<PathBuf> {
    let env = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    let dir = if let Some(d) = env("KAPPA_GUI_CONFIG_DIR") {
        d
    } else if cfg!(target_os = "windows") {
        env("APPDATA")?.join("kappa-gui")
    } else if cfg!(target_os = "macos") {
        env("HOME")?.join("Library/Application Support/kappa-gui")
    } else {
        env("XDG_CONFIG_HOME").or_else(|| env("HOME").map(|h| h.join(".config")))?.join("kappa-gui")
    };
    Some(dir.join("workspace.json"))
}

/// In a browser (wasm32) the workspace is the value of this key in the
/// page's `localStorage` (per origin)
#[cfg(target_arch = "wasm32")]
pub fn default_workspace_file() -> Option<PathBuf> {
    Some(PathBuf::from("kappa-gui/workspace.json"))
}

/// The text of the workspace file (`None`: there is none); in a browser,
/// of the `localStorage` key
fn read_workspace(file: &std::path::Path) -> std::io::Result<Option<String>> {
    #[cfg(target_arch = "wasm32")]
    return crate::web::storage_get(&file.display().to_string()).map_err(std::io::Error::other);
    #[cfg(not(target_arch = "wasm32"))]
    match std::fs::read_to_string(file) {
        Ok(s) => Ok(Some(s)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Write the workspace file (through a temporary file, renamed); in a
/// browser, the `localStorage` key
fn write_workspace(file: &std::path::Path, s: &str) -> std::io::Result<()> {
    #[cfg(target_arch = "wasm32")]
    return crate::web::storage_set(&file.display().to_string(), s).map_err(std::io::Error::other);
    #[cfg(not(target_arch = "wasm32"))]
    {
        let tmp = file.with_extension("json.tmp");
        file.parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&tmp, s))
            .and_then(|()| std::fs::rename(&tmp, file))
    }
}

/// The state of a project that is not shown (the fields of [`KappaApp`]
/// of the project shown)
pub(super) struct Parked {
    pub(super) engine: EngineHandle,
    pub(super) pending: Vec<(Tag, Pending)>,
    pub(super) files: Vec<ModelFile>,
    pub(super) current: usize,
    pub(super) edited_at: Option<Instant>,
    pub(super) load_gen: u64,
    pub(super) project_ok: Option<bool>,
    pub(super) diagnostics: Vec<Diagnostic>,
    pub(super) observables: Vec<String>,
    pub(super) jump: Option<(usize, usize)>,
    pub(super) jump_next: Option<(usize, usize)>,
    pub(super) selection: Option<(usize, usize)>,
    pub(super) pause_condition: String,
    pub(super) plot_period: String,
    pub(super) seed: String,
    pub(super) store_trace: bool,
    pub(super) sim: Sim,
    pub(super) sim_seed: Option<i64>,
    pub(super) progress: Option<Progress>,
    pub(super) last_poll: Option<Instant>,
    pub(super) intervention: String,
    pub(super) intervention_output: String,
    pub(super) tab: Tab,
    pub(super) plot: Plot,
    pub(super) log_x: bool,
    pub(super) log_y: bool,
    pub(super) x_col: usize,
    pub(super) hidden: BTreeSet<String>,
    pub(super) points: i64,
    pub(super) offset: Option<i64>,
    pub(super) log: String,
    pub(super) outputs: Vec<String>,
    pub(super) file_selected: Option<String>,
    pub(super) file_lines: Vec<String>,
    pub(super) messages: Vec<(Severity, String)>,
    pub(super) fetching: Option<(String, mpsc::Receiver<Result<String, String>>)>,
    pub(super) plot_rect: Option<egui::Rect>,
    pub(super) png: Option<(PathBuf, egui::Rect, f32, mpsc::Receiver<Arc<egui::ColorImage>>)>,
    pub(super) views: Views,
}

impl Parked {
    /// A new project on `engine` (one empty file, the preferences'
    /// parameters), loaded at its first frame
    pub(super) fn fresh(engine: EngineHandle, prefs: &Preferences) -> Parked {
        Parked {
            engine,
            pending: Vec::new(),
            files: vec![ModelFile::new(DEFAULT_FILE, "")],
            current: 0,
            // loaded at once; or after the delay where the clock started
            // less than that ago (a browser's clock starts with the page)
            edited_at: Instant::now().checked_sub(RELOAD_DELAY).or_else(|| Some(Instant::now())),
            load_gen: 0,
            project_ok: None,
            diagnostics: Vec::new(),
            observables: Vec::new(),
            jump: None,
            jump_next: None,
            selection: None,
            pause_condition: prefs.pause_condition.clone(),
            plot_period: prefs.plot_period.clone(),
            seed: prefs.seed.clone(),
            store_trace: prefs.store_trace,
            sim: Sim::None,
            sim_seed: None,
            progress: None,
            last_poll: None,
            intervention: String::new(),
            intervention_output: String::new(),
            tab: Tab::Plot,
            plot: Plot::default(),
            log_x: false,
            log_y: false,
            x_col: 0,
            hidden: BTreeSet::new(),
            points: 1000,
            offset: None,
            log: String::new(),
            outputs: Vec::new(),
            file_selected: None,
            file_lines: Vec::new(),
            messages: Vec::new(),
            fetching: None,
            plot_rect: None,
            png: None,
            views: Views::with(prefs),
        }
    }
}

macro_rules! swap_fields {
    ($app:expr, $p:expr; $($f:ident),* $(,)?) => {
        $(std::mem::swap(&mut $app.$f, &mut $p.$f);)*
    };
}

/// Exchange the project shown with `p`
fn swap_project(app: &mut KappaApp, p: &mut Parked) {
    swap_fields!(app, p; engine, pending, files, current, edited_at, load_gen, project_ok, diagnostics, observables,
        jump, jump_next, selection, pause_condition, plot_period, seed, store_trace, sim, sim_seed, progress,
        last_poll, intervention, intervention_output, tab, plot, log_x, log_y, x_col, hidden, points, offset, log,
        outputs, file_selected, file_lines, messages, fetching, plot_rect, png, views);
}

impl KappaApp {
    /// Show project `i`
    pub fn switch_project(&mut self, i: usize) {
        if i == self.active || i >= self.projects.len() {
            return;
        }
        let Some(mut p) = self.parked.get_mut(i).and_then(Option::take) else { return };
        swap_project(self, &mut p);
        self.parked[self.active] = Some(p);
        self.active = i;
    }

    /// A new project (one empty file, the preferences' parameters), shown;
    /// its name is `project-N`
    pub fn new_project(&mut self) -> bool {
        let engine = match (self.engine_factory)() {
            Ok(e) => e,
            Err(e) => {
                self.error(format!("new project: {e}"));
                return false;
            }
        };
        let name = (2..).map(|i| format!("project-{i}")).find(|n| !self.projects.contains(n)).unwrap_or_default();
        let mut p = Box::new(Parked::fresh(engine, &self.prefs));
        swap_project(self, &mut p);
        self.parked[self.active] = Some(p);
        self.projects.push(name);
        self.parked.push(None);
        self.active = self.projects.len() - 1;
        true
    }

    /// Close project `i` (not the last one): its simulation is dropped
    pub fn close_project(&mut self, i: usize) {
        if self.projects.len() <= 1 || i >= self.projects.len() {
            return;
        }
        if i == self.active {
            self.switch_project(if i == 0 { 1 } else { i - 1 });
        }
        self.projects.remove(i);
        self.parked.remove(i);
        if self.active > i {
            self.active -= 1;
        }
    }

    /// Rename project `i`; refused for an empty name or one taken
    pub fn rename_project(&mut self, i: usize, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() || i >= self.projects.len() {
            return false;
        }
        if self.projects.iter().enumerate().any(|(j, n)| j != i && n == name) {
            self.error(format!("there is already a project named {name}"));
            return false;
        }
        self.projects[i] = name.to_string();
        true
    }

    fn saved_project(name: &str, files: &[ModelFile], current: usize, pause: &str, period: &str, seed: &str, trace: bool) -> SavedProject {
        SavedProject {
            name: name.to_string(),
            files: files.iter().map(|f| SavedFile { name: f.name.clone(), text: f.text.clone(), path: f.path.clone() }).collect(),
            current,
            pause_condition: pause.to_string(),
            plot_period: period.to_string(),
            seed: seed.to_string(),
            store_trace: trace,
        }
    }

    /// The workspace as it is now
    pub fn workspace(&self) -> Workspace {
        let projects = (0..self.projects.len())
            .map(|i| {
                let name = &self.projects[i];
                match self.parked.get(i).and_then(Option::as_ref) {
                    Some(p) => Self::saved_project(name, &p.files, p.current, &p.pause_condition, &p.plot_period, &p.seed, p.store_trace),
                    None => Self::saved_project(name, &self.files, self.current, &self.pause_condition, &self.plot_period, &self.seed, self.store_trace),
                }
            })
            .collect();
        Workspace { version: WORKSPACE_VERSION, active: self.active, projects, preferences: self.prefs.clone() }
    }

    /// Replace the projects with those of `w` (each with a new engine),
    /// and the preferences with its
    pub fn restore(&mut self, w: Workspace) {
        self.prefs = w.preferences;
        let mut first = true;
        let mut names = Vec::new();
        for sp in w.projects {
            if !first && !self.new_project() {
                break;
            }
            if first {
                // the project shown becomes the first one of the workspace
                self.views = Views::with(&self.prefs);
            }
            first = false;
            let files: Vec<ModelFile> =
                sp.files.into_iter().map(|f| ModelFile { name: f.name, text: f.text, path: f.path }).collect();
            self.set_project(files);
            self.current = sp.current.min(self.files.len().saturating_sub(1));
            self.pause_condition = sp.pause_condition;
            self.plot_period = sp.plot_period;
            self.seed = sp.seed;
            self.store_trace = sp.store_trace;
            names.push(sp.name);
        }
        // the names as saved (unique, not empty)
        for (i, n) in names.into_iter().enumerate() {
            if !n.trim().is_empty() && !self.projects[..i].contains(&n) && i < self.projects.len() {
                self.projects[i] = n;
            }
        }
        self.switch_project(w.active.min(self.projects.len().saturating_sub(1)));
        self.persisted = serde_json::to_string_pretty(&self.workspace()).unwrap_or_default();
    }

    /// Read the workspace file `file` (if there is one) and restore it;
    /// it is the file written from now on
    pub fn open_workspace(&mut self, file: PathBuf) {
        match read_workspace(&file) {
            Ok(Some(s)) => match serde_json::from_str::<Workspace>(&s) {
                Ok(w) if !w.projects.is_empty() => self.restore(w),
                Ok(w) => self.prefs = w.preferences,
                Err(e) => {
                    // kept aside: the file written from now on replaces it
                    let bad = file.with_extension("json.bad");
                    let _ = write_workspace(&bad, &s);
                    self.error(format!("{}: {e} (kept as {})", file.display(), bad.display()));
                }
            },
            Ok(None) => {}
            Err(e) => self.error(format!("{}: {e}", file.display())),
        }
        self.workspace_file = Some(file);
    }

    /// Write the workspace file if the workspace changed since it was
    /// last written
    pub fn persist(&mut self) {
        let Some(file) = self.workspace_file.clone() else { return };
        let s = match serde_json::to_string_pretty(&self.workspace()) {
            Ok(s) => s,
            Err(e) => return self.error(format!("workspace: {e}")),
        };
        if s == self.persisted {
            return;
        }
        match write_workspace(&file, &s) {
            Ok(()) => self.persisted = s,
            Err(e) => {
                // once: do not retry every second
                self.persisted = s;
                self.error(format!("{}: {e}", file.display()));
            }
        }
    }

    /// The zoom and theme of the preferences, when they changed
    pub(super) fn apply_look(&mut self, ctx: &egui::Context) {
        let want = (self.prefs.zoom, self.prefs.theme);
        if self.applied_look == Some(want) {
            return;
        }
        let first = self.applied_look.is_none();
        self.applied_look = Some(want);
        if !(first && want.0 == 1.0) {
            ctx.set_zoom_factor(want.0.clamp(0.5, 3.0));
        }
        match want.1 {
            Theme::Light => ctx.set_theme(egui::ThemePreference::Light),
            Theme::Dark => ctx.set_theme(egui::ThemePreference::Dark),
            Theme::System if !first => ctx.set_theme(egui::ThemePreference::System),
            Theme::System => {}
        }
    }

    /// The projects: one tab each, "New project"
    pub(super) fn projects_bar(&mut self, ui: &mut egui::Ui) {
        let mut select = None;
        let mut new = false;
        ui.horizontal_wrapped(|ui| {
            ui.strong("Projects");
            ui.separator();
            for (i, n) in self.projects.iter().enumerate() {
                if ui.selectable_label(i == self.active, n).clicked() {
                    select = Some(i);
                }
            }
            new = ui.small_button("New project").clicked();
        });
        if let Some(i) = select {
            self.switch_project(i);
        }
        if new {
            self.new_project();
        }
    }

    /// The "Rename project" and "Preferences" windows
    pub(super) fn workspace_windows(&mut self, ctx: &egui::Context) {
        if self.show_rename {
            let mut open = true;
            let mut go = false;
            egui::Window::new("Rename project").open(&mut open).collapsible(false).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let l = ui.label("Project name");
                    let r = ui.add(egui::TextEdit::singleline(&mut self.rename_to).desired_width(240.0)).labelled_by(l.id);
                    go = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                });
                go |= ui.button("Rename").clicked();
            });
            if go {
                let name = self.rename_to.clone();
                if self.rename_project(self.active, &name) {
                    open = false;
                }
            }
            self.show_rename = open;
        }
        if self.show_prefs {
            let mut open = true;
            let before = self.prefs.clone();
            egui::Window::new("Preferences").open(&mut open).collapsible(false).show(ctx, |ui| self.preferences_ui(ui));
            if before.show_dead_rules != self.prefs.show_dead_rules || before.show_dead_agents != self.prefs.show_dead_agents {
                self.edited();
            }
            self.show_prefs = open;
        }
    }

    fn preferences_ui(&mut self, ui: &mut egui::Ui) {
        let p = &mut self.prefs;
        ui.strong("Application");
        ui.horizontal(|ui| {
            let l = ui.label("Zoom");
            ui.add(egui::DragValue::new(&mut p.zoom).range(0.5..=3.0).speed(0.05)).labelled_by(l.id);
            if ui.button("-").clicked() {
                p.zoom = (p.zoom - 0.1).max(0.5);
            }
            if ui.button("+").clicked() {
                p.zoom = (p.zoom + 0.1).min(3.0);
            }
        });
        egui::ComboBox::new("pref-theme", "Theme").selected_text(format!("{:?}", p.theme)).show_ui(ui, |ui| {
            for t in [Theme::System, Theme::Light, Theme::Dark] {
                ui.selectable_value(&mut p.theme, t, format!("{t:?}"));
            }
        });
        ui.separator();
        ui.strong("New projects");
        egui::Grid::new("pref-grid").show(ui, |ui| {
            let l = ui.label("Default pause condition");
            ui.add(egui::TextEdit::singleline(&mut p.pause_condition).desired_width(160.0).code_editor()).labelled_by(l.id);
            ui.end_row();
            let l = ui.label("Default plot period");
            ui.add(egui::TextEdit::singleline(&mut p.plot_period).desired_width(60.0)).labelled_by(l.id);
            ui.end_row();
            let l = ui.label("Default seed");
            ui.add(egui::TextEdit::singleline(&mut p.seed).desired_width(90.0).hint_text("model's")).labelled_by(l.id);
            ui.end_row();
        });
        ui.checkbox(&mut p.store_trace, "Store trace by default");
        ui.separator();
        ui.strong("Static analyses");
        ui.checkbox(&mut p.show_dead_rules, "Show dead rules");
        ui.checkbox(&mut p.show_dead_agents, "Show dead agents");
        Self::accuracy_choice(ui, "pref-cm-accuracy", "Contact map accuracy", &mut p.cm_accuracy, &[Accuracy::Low, Accuracy::High]);
        Self::accuracy_choice(
            ui,
            "pref-im-accuracy",
            "Influence map accuracy",
            &mut p.im_accuracy,
            &[Accuracy::Low, Accuracy::Medium, Accuracy::High],
        );
        ui.separator();
        ui.strong("Stories");
        ui.horizontal(|ui| {
            ui.checkbox(&mut p.stories.causal, "Causal by default");
            ui.checkbox(&mut p.stories.weak, "Weakly by default");
            ui.checkbox(&mut p.stories.strong, "Strongly by default");
        });
        ui.separator();
        if ui.button("Apply to this project").clicked() {
            let p = self.prefs.clone();
            self.pause_condition = p.pause_condition;
            self.plot_period = p.plot_period;
            self.seed = p.seed;
            if self.sim == Sim::None {
                self.store_trace = p.store_trace;
            }
            self.views.cm_accuracy = p.cm_accuracy;
            self.views.im_accuracy = p.im_accuracy;
            self.views.stories.options = p.stories;
        }
    }
}
