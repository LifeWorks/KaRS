//! The app: the editor and its diagnostics (left), the plot, log and
//! outputs tabs (centre), the simulation controls and interventions
//! (bottom), a menu bar (top).
//!
//! The engine runs on its own thread (`kappa_gui_core::EngineHandle`);
//! the UI thread only ever `submit`s requests and polls their answers
//! once per frame, so a running simulation never blocks the UI. While a
//! simulation runs, the app asks for its progress, plot (and log, files
//! when their tab is shown) every [`POLL`].

use crate::editor::{self, severity_color};
use crate::plot;

mod stories;
mod views;
mod workspace;
pub use stories::StoriesView;
pub use views::{chord_matrix, Correction, Views};
pub use workspace::{default_workspace_file, EngineFactory, EngineKind, Preferences, Theme, Workspace};
use egui::{Color32, RichText};
use kappa_gui_api::{
    ApiResult, Diagnostic, EngineSpec, Plot, PlotFormat, Progress, ProjectFile, Request, Response, Severity, SimulationParameter,
};
use kappa_gui_core::{EngineHandle, Pending};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::{mpsc, Arc};
use std::time::Duration;
// std's `Instant` on native targets, the browser's clock on wasm32
use web_time::Instant;

/// The model shown at start (examples/abc.ka)
pub const DEFAULT_MODEL: &str = include_str!("../../core/tests/models/abc.ka");
/// The name of an unsaved model
pub const DEFAULT_FILE: &str = "model.ka";
/// The project is reloaded this long after the last key stroke
pub const RELOAD_DELAY: Duration = Duration::from_millis(300);
/// How often a running simulation is followed
pub const POLL: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sim {
    /// no simulation
    None,
    /// `Start` sent, no answer yet
    Starting,
    Running,
    Paused,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Plot,
    Log,
    Outputs,
    Snapshots,
    Din,
    ContactMap,
    Influences,
    Constraints,
    Polymers,
    Stories,
}

/// What an answer is the answer to
#[derive(Debug, Clone, PartialEq)]
enum Tag {
    /// a `LoadProject` of this generation (older answers are dropped)
    Load(u64),
    Start,
    Continue,
    Pause,
    Stop,
    Progress,
    Plot,
    Log,
    Files,
    FileLines(String),
    Intervention,
    Export(PlotFormat, PathBuf),
    Zip(PathBuf),
    Trace(PathBuf),
    Version,
    ContactMap((u64, kappa_gui_api::Accuracy)),
    InfluenceMap(views::ImKey),
    ImNodes((u64, kappa_gui_api::Accuracy)),
    Constraints(u64),
    Polymers(u64),
    Snapshots,
    Snapshot(String),
    Dins,
    Din(String),
    /// a text answer to save there
    SaveText(PathBuf),
    LaunchStories,
    Stories,
    /// the non weakly reversible transitions of a `LoadProject` of this
    /// generation
    Transitions(u64),
    /// the working set of the project of this generation (17f)
    WorkingSet(u64),
    /// the KaSa warnings after a rule was enabled, disabled or removed, or
    /// the analysis restarted (17f)
    Analysis,
}

/// A file of the project (the project is its files, parsed in order)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelFile {
    pub name: String,
    pub text: String,
    /// where it is saved, if it is
    pub path: Option<PathBuf>,
}

impl ModelFile {
    pub fn new(name: &str, text: &str) -> ModelFile {
        ModelFile { name: name.into(), text: text.into(), path: None }
    }
}

/// The name of a file at `p`
fn name_of(p: &std::path::Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| DEFAULT_FILE.into())
}

/// The file name a URL ends with (`model.ka` if it ends with none)
pub fn name_of_url(url: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let rest = path.split_once("://").map(|(_, r)| r).unwrap_or(path);
    match rest.split_once('/').and_then(|(_, p)| p.rsplit('/').next()) {
        Some(l) if !l.is_empty() => l.to_string(),
        _ => DEFAULT_FILE.into(),
    }
}

/// Fetch a model over HTTP(S) (blocking: run on its own thread)
#[cfg(not(target_arch = "wasm32"))]
pub fn fetch_url(url: &str) -> Result<String, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(30))).build().into();
    let mut r = agent.get(url).call().map_err(|e| format!("{url}: {e}"))?;
    r.body_mut().read_to_string().map_err(|e| format!("{url}: {e}"))
}

/// The part `rect` (points) of a screenshot taken at `ppp` pixels per
/// point, clamped to the image
pub fn crop(img: &egui::ColorImage, rect: egui::Rect, ppp: f32) -> egui::ColorImage {
    let [w, h] = img.resolution();
    let x0 = ((rect.min.x * ppp).max(0.0) as usize).min(w);
    let y0 = ((rect.min.y * ppp).max(0.0) as usize).min(h);
    let x1 = ((rect.max.x * ppp).max(0.0) as usize).clamp(x0, w);
    let y1 = ((rect.max.y * ppp).max(0.0) as usize).clamp(y0, h);
    img.region_by_pixels([x0, y0], [x1 - x0, y1 - y0])
}

/// An image as a PNG file (8-bit RGBA)
pub fn encode_png(img: &egui::ColorImage) -> Result<Vec<u8>, String> {
    let [w, h] = img.resolution();
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, w as u32, h as u32);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().map_err(|e| e.to_string())?;
        let data: Vec<u8> = img.pixels().iter().flat_map(|c| c.to_srgba_unmultiplied()).collect();
        writer.write_image_data(&data).map_err(|e| e.to_string())?;
        writer.finish().map_err(|e| e.to_string())?;
    }
    Ok(out)
}

/// Asks where to save a file (default name in, path out): a native
/// dialog in the app, a fixed path in the tests
pub type SaveDialog = Box<dyn FnMut(&str) -> Option<PathBuf>>;
/// Asks for a model file to open
pub type OpenDialog = Box<dyn FnMut() -> Option<PathBuf>>;

pub struct KappaApp {
    engine: EngineHandle,
    /// where the engine of the project shown runs (step 15f)
    pub engine_spec: EngineSpec,
    pending: Vec<(Tag, Pending)>,

    // the project
    /// its files, in the order they are parsed
    pub files: Vec<ModelFile>,
    /// the file shown in the editor
    pub current: usize,
    edited_at: Option<Instant>,
    load_gen: u64,
    /// the answer to the last `LoadProject`: compiled, diagnostics,
    /// observables (`None` before the first answer)
    pub project_ok: Option<bool>,
    pub diagnostics: Vec<Diagnostic>,
    /// the project's observables, in the order of its files
    pub observables: Vec<String>,
    jump: Option<(usize, usize)>,
    jump_next: Option<(usize, usize)>,
    /// the editor's selection (characters)
    pub selection: Option<(usize, usize)>,

    // the simulation
    pub pause_condition: String,
    pub plot_period: String,
    /// empty: the model's seed, or a random one
    pub seed: String,
    pub store_trace: bool,
    pub sim: Sim,
    pub sim_seed: Option<i64>,
    pub progress: Option<Progress>,
    last_poll: Option<Instant>,
    pub intervention: String,
    pub intervention_output: String,

    // the results
    pub tab: Tab,
    pub plot: Plot,
    pub log_x: bool,
    pub log_y: bool,
    /// the column used as X axis (0: the time)
    pub x_col: usize,
    /// the observables not drawn (by name: kept across runs)
    pub hidden: BTreeSet<String>,
    /// at most this many plot lines are shown (the old UI's "points")
    pub points: i64,
    /// the first line shown once paused (`None`: the last window)
    pub offset: Option<i64>,
    pub log: String,
    /// the `$PRINT` files
    pub outputs: Vec<String>,
    pub file_selected: Option<String>,
    pub file_lines: Vec<String>,

    /// errors of the last actions, and what was saved where
    pub messages: Vec<(Severity, String)>,
    pub version: String,
    show_about: bool,
    pub save_dialog: SaveDialog,
    pub open_dialog: OpenDialog,
    /// the "Open URL" window: shown, its field
    pub show_url: bool,
    pub url: String,
    /// a model being fetched: its URL and the answer
    fetching: Option<(String, mpsc::Receiver<Result<String, String>>)>,
    /// a file being picked in the browser (wasm32): added to the project
    /// (or opened as the project), its name and text
    #[cfg(target_arch = "wasm32")]
    picked: Option<(bool, mpsc::Receiver<crate::web::Picked>)>,
    /// where the plot is drawn (points), for the PNG export
    plot_rect: Option<egui::Rect>,
    /// the plot's bounds in the last frame (min x, y, max x, y; as bits)
    plot_bounds: Option<[u64; 4]>,
    /// a PNG export waiting for its screenshot: the file, the plot's
    /// rectangle, pixels per point, the screenshot
    png: Option<(PathBuf, egui::Rect, f32, mpsc::Receiver<Arc<egui::ColorImage>>)>,
    /// the tabs of steps 15c and 15d
    pub views: Views,

    // the workspace (step 15d)
    /// the names of the projects
    pub projects: Vec<String>,
    /// the project shown
    pub active: usize,
    /// the other projects (`None` at `active`)
    parked: Vec<Option<Box<workspace::Parked>>>,
    pub prefs: Preferences,
    /// where the workspace is kept (`None`: not kept)
    pub workspace_file: Option<PathBuf>,
    engine_factory: EngineFactory,
    /// the workspace file's text as last written
    persisted: String,
    last_persist: Option<Instant>,
    /// the zoom and theme applied
    applied_look: Option<(f32, Theme)>,
    pub show_prefs: bool,
    pub show_rename: bool,
    pub rename_to: String,
    /// the "Project engine" window (step 15f): shown, its fields
    pub show_engine: bool,
    pub engine_kind: EngineKind,
    pub engine_url: String,
    pub engine_command: String,
}

#[cfg(not(target_arch = "wasm32"))]
fn native_save_dialog() -> SaveDialog {
    Box::new(|name: &str| rfd::FileDialog::new().set_file_name(name).save_file())
}

#[cfg(not(target_arch = "wasm32"))]
fn native_open_dialog() -> OpenDialog {
    Box::new(|| rfd::FileDialog::new().add_filter("Kappa", &["ka"]).add_filter("All files", &["*"]).pick_file())
}

/// In a browser a file saved is a download: the "path" is its name
#[cfg(target_arch = "wasm32")]
fn native_save_dialog() -> SaveDialog {
    Box::new(|name: &str| Some(PathBuf::from(name)))
}

/// In a browser files are picked asynchronously (`KappaApp::pick`)
#[cfg(target_arch = "wasm32")]
fn native_open_dialog() -> OpenDialog {
    Box::new(|| None)
}

/// Write `data` to the file `p`; in a browser (wasm32), a download named
/// as `p`'s file name
fn write_bytes(p: &std::path::Path, data: &[u8]) -> std::io::Result<()> {
    #[cfg(target_arch = "wasm32")]
    return crate::web::download(&name_of(p), data).map_err(std::io::Error::other);
    #[cfg(not(target_arch = "wasm32"))]
    std::fs::write(p, data)
}

/// `[file:line:column] text` (the column from 1)
pub fn describe(d: &Diagnostic) -> String {
    match &d.range {
        Some(r) => format!("[{}:{}:{}] {}", r.file, r.from_line, r.from_chr + 1, d.text),
        None => d.text.clone(),
    }
}

/// Standard base64 (the outputs zip's transport)
pub fn base64_decode(s: &str) -> Result<Vec<u8>, String> {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = Vec::with_capacity(s.len() / 4 * 3);
    let (mut acc, mut bits) = (0u32, 0);
    for c in s.bytes().filter(|c| *c != b'=' && !c.is_ascii_whitespace()) {
        let v = A.iter().position(|x| *x == c).ok_or("bad base64")? as u32;
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Ok(out)
}

impl KappaApp {
    /// The app on `engine`, with the model of `path` (or abc.ka); new
    /// projects get engines of their own (`EngineHandle::spawn`)
    pub fn new(engine: EngineHandle, path: Option<PathBuf>) -> KappaApp {
        Self::with_factory(engine, Arc::new(|s: &EngineSpec| EngineHandle::spawn_spec(s, None)), path)
    }

    /// [`KappaApp::new`] with the maker of the engines of new projects
    pub fn with_factory(engine: EngineHandle, engine_factory: EngineFactory, path: Option<PathBuf>) -> KappaApp {
        let prefs = Preferences::default();
        let mut p = workspace::Parked::fresh(engine, &prefs);
        p.files = vec![ModelFile::new(DEFAULT_FILE, DEFAULT_MODEL)];
        let workspace::Parked {
            engine,
            engine_spec,
            pending,
            files,
            current,
            edited_at,
            load_gen,
            project_ok,
            diagnostics,
            observables,
            jump,
            jump_next,
            selection,
            pause_condition,
            plot_period,
            seed,
            store_trace,
            sim,
            sim_seed,
            progress,
            last_poll,
            intervention,
            intervention_output,
            tab,
            plot,
            log_x,
            log_y,
            x_col,
            hidden,
            points,
            offset,
            log,
            outputs,
            file_selected,
            file_lines,
            messages,
            fetching,
            plot_rect,
            png,
            views,
        } = p;
        let mut app = KappaApp {
            engine,
            engine_spec,
            pending,
            files,
            current,
            edited_at,
            load_gen,
            project_ok,
            diagnostics,
            observables,
            jump,
            jump_next,
            selection,
            pause_condition,
            plot_period,
            seed,
            store_trace,
            sim,
            sim_seed,
            progress,
            last_poll,
            intervention,
            intervention_output,
            tab,
            plot,
            log_x,
            log_y,
            x_col,
            hidden,
            points,
            offset,
            log,
            outputs,
            file_selected,
            file_lines,
            messages,
            version: String::new(),
            show_about: false,
            save_dialog: native_save_dialog(),
            open_dialog: native_open_dialog(),
            show_url: false,
            url: String::new(),
            fetching,
            #[cfg(target_arch = "wasm32")]
            picked: None,
            plot_rect,
            plot_bounds: None,
            png,
            views,
            projects: vec![workspace::FIRST_PROJECT.to_string()],
            active: 0,
            parked: vec![None],
            prefs,
            workspace_file: None,
            engine_factory,
            persisted: String::new(),
            last_persist: None,
            applied_look: None,
            show_prefs: false,
            show_rename: false,
            rename_to: String::new(),
            show_engine: false,
            engine_kind: EngineKind::InProcess,
            engine_url: String::new(),
            engine_command: String::new(),
        };
        if let Some(p) = path {
            app.open_path(p);
        }
        app.send(Tag::Version, Request::Version);
        app
    }

    /// Open a model file or an http(s) URL as the project
    pub fn open_path(&mut self, p: PathBuf) {
        match p.to_str() {
            Some(u) if u.starts_with("http://") || u.starts_with("https://") => self.open_url(u.to_string()),
            _ => self.open(p),
        }
    }

    fn send(&mut self, tag: Tag, r: Request) {
        let p = self.engine.submit(r);
        self.pending.push((tag, p));
    }

    fn waiting(&self, f: impl Fn(&Tag) -> bool) -> bool {
        self.pending.iter().any(|(t, _)| f(t))
    }

    /// Whether requests wait for their answers (or a download, a
    /// screenshot)
    pub fn is_busy(&self) -> bool {
        !self.pending.is_empty() || self.edited_at.is_some() || self.fetching.is_some() || self.png.is_some()
    }

    fn error(&mut self, text: impl Into<String>) {
        self.messages.push((Severity::Error, text.into()));
    }

    fn errors(&mut self, e: kappa_gui_api::ApiError) {
        for m in e.messages {
            let t = describe(&m);
            self.error(t);
        }
    }

    /// The text of the file shown
    pub fn text(&self) -> &str {
        self.files.get(self.current).map(|f| f.text.as_str()).unwrap_or("")
    }

    /// The name of the file shown
    pub fn file_name(&self) -> &str {
        self.files.get(self.current).map(|f| f.name.as_str()).unwrap_or(DEFAULT_FILE)
    }

    /// Where the file shown is saved
    pub fn path(&self) -> Option<&PathBuf> {
        self.files.get(self.current).and_then(|f| f.path.as_ref())
    }

    /// Replace the project with these files (the simulation, if any, goes
    /// on)
    pub fn set_project(&mut self, files: Vec<ModelFile>) {
        self.files = if files.is_empty() { vec![ModelFile::new(DEFAULT_FILE, "")] } else { files };
        self.current = 0;
        self.diagnostics.clear();
        self.edited();
    }

    /// Add a file at the end of the project and show it; refused when the
    /// project has a file of that name
    pub fn add_file(&mut self, f: ModelFile) -> bool {
        if self.files.iter().any(|g| g.name == f.name) {
            self.error(format!("the project already has a file named {}", f.name));
            return false;
        }
        self.files.push(f);
        self.current = self.files.len() - 1;
        self.edited();
        true
    }

    /// Add an empty file (`untitled-N.ka`)
    pub fn new_file(&mut self) {
        let name = (1..).map(|i| format!("untitled-{i}.ka")).find(|n| !self.files.iter().any(|f| &f.name == n));
        if let Some(name) = name {
            self.add_file(ModelFile::new(&name, ""));
        }
    }

    /// Remove the file shown from the project (not the last one)
    pub fn close_file(&mut self) {
        if self.files.len() > 1 && self.current < self.files.len() {
            self.files.remove(self.current);
            self.current = self.current.min(self.files.len() - 1);
            self.edited();
        }
    }

    /// Move the file shown one place earlier (`-1`) or later (`1`) in the
    /// project (the order of parsing)
    pub fn move_file(&mut self, by: isize) {
        let i = self.current;
        let j = i as isize + by;
        if j >= 0 && (j as usize) < self.files.len() {
            self.files.swap(i, j as usize);
            self.current = j as usize;
            self.edited();
        }
    }

    fn read_file(&mut self, p: PathBuf) -> Option<ModelFile> {
        match std::fs::read_to_string(&p) {
            Ok(text) => Some(ModelFile { name: name_of(&p), text, path: Some(p) }),
            Err(e) => {
                self.error(format!("{}: {e}", p.display()));
                None
            }
        }
    }

    /// Open a model file as the project (the simulation, if any, goes on)
    pub fn open(&mut self, p: PathBuf) {
        if let Some(f) = self.read_file(p) {
            self.set_project(vec![f]);
        }
    }

    /// Add a model file to the project
    pub fn add(&mut self, p: PathBuf) {
        if let Some(f) = self.read_file(p) {
            self.add_file(f);
        }
    }

    /// Fetch a model from a URL as the project (the old UI's `?model=URL`),
    /// in the background
    pub fn open_url(&mut self, url: String) {
        let url = url.trim().to_string();
        if url.is_empty() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let u = url.clone();
        #[cfg(target_arch = "wasm32")]
        {
            crate::web::fetch_text(u, tx);
            self.fetching = Some((url, rx));
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let spawned = std::thread::Builder::new().name("kappa-fetch".into()).spawn(move || {
                let _ = tx.send(fetch_url(&u));
            });
            match spawned {
                Ok(_) => self.fetching = Some((url, rx)),
                Err(e) => self.error(format!("{url}: {e}")),
            }
        }
    }

    /// Pick a model file with the browser's file chooser: opened as the
    /// project, or added to it (`add`) once read
    #[cfg(target_arch = "wasm32")]
    pub fn pick(&mut self, add: bool) {
        let (tx, rx) = mpsc::channel();
        crate::web::pick_file(tx);
        self.picked = Some((add, rx));
    }

    fn save_to(&mut self, p: PathBuf) {
        let i = self.current;
        let Some(f) = self.files.get(i) else { return };
        let name = name_of(&p);
        if self.files.iter().enumerate().any(|(j, g)| j != i && g.name == name) {
            return self.error(format!("the project already has a file named {name}"));
        }
        match write_bytes(&p, f.text.as_bytes()) {
            Ok(()) => {
                self.messages.push((Severity::Warning, format!("saved {}", p.display())));
                self.files[i].name = name;
                self.files[i].path = Some(p);
                self.edited();
            }
            Err(e) => self.error(format!("{}: {e}", p.display())),
        }
    }

    pub fn save(&mut self) {
        match self.path().cloned() {
            Some(p) => self.save_to(p),
            None => self.save_as(),
        }
    }

    pub fn save_as(&mut self) {
        let name = self.file_name().to_string();
        if let Some(p) = (self.save_dialog)(&name) {
            self.save_to(p);
        }
    }

    /// The text changed: reload the project after [`RELOAD_DELAY`]
    pub fn edited(&mut self) {
        self.edited_at = Some(Instant::now());
    }

    pub fn start(&mut self) {
        self.messages.clear();
        let plot_period = match self.plot_period.trim().parse::<f64>() {
            Ok(p) if p > 0.0 => p,
            _ => return self.error(format!("plot period: not a positive number: {:?}", self.plot_period)),
        };
        let seed = match self.seed.trim() {
            "" => None,
            s => match s.parse::<i64>() {
                Ok(n) => Some(n),
                Err(_) => return self.error(format!("seed: not an integer: {s:?}")),
            },
        };
        let p = SimulationParameter {
            plot_period,
            pause_condition: self.pause_condition.clone(),
            seed,
            store_trace: self.store_trace,
        };
        self.sim = Sim::Starting;
        self.plot = Plot::default();
        self.progress = None;
        self.log.clear();
        self.outputs.clear();
        self.file_selected = None;
        self.file_lines.clear();
        self.intervention_output.clear();
        self.clear_sim_views();
        self.offset = None;
        self.send(Tag::Start, Request::Start(p));
    }

    /// Forget the snapshots and flux maps of the simulation
    fn clear_sim_views(&mut self) {
        let v = &mut self.views;
        v.snapshots.clear();
        v.snapshot_selected = None;
        v.snapshot = None;
        v.dins.clear();
        v.din_selected = None;
        v.din = None;
        v.stories.clear();
    }

    pub fn pause(&mut self) {
        self.send(Tag::Pause, Request::Pause);
    }

    pub fn continue_(&mut self) {
        self.messages.clear();
        self.send(Tag::Continue, Request::Continue { pause_condition: self.pause_condition.clone() });
    }

    pub fn stop(&mut self) {
        self.send(Tag::Stop, Request::Stop);
    }

    pub fn apply_intervention(&mut self) {
        self.messages.clear();
        self.send(Tag::Intervention, Request::Intervention { text: self.intervention.clone() });
    }

    /// Save the whole plot as csv, tsv or json (the engine's export), or
    /// the plot as shown as svg
    pub fn export_plot(&mut self, ext: &str) {
        let Some(path) = (self.save_dialog)(&format!("plot.{ext}")) else { return };
        let format = match ext {
            "csv" => PlotFormat::Csv,
            "tsv" => PlotFormat::Tsv,
            "json" => PlotFormat::Json,
            _ => {
                let svg = plot::to_svg(&self.plot, self.x_col, self.log_x, self.log_y, &self.visible());
                return self.write_file(&path, svg.as_bytes());
            }
        };
        self.send(Tag::Export(format, path.clone()), Request::ExportPlot { format });
    }

    pub fn save_outputs(&mut self) {
        if let Some(p) = (self.save_dialog)("simulation_outputs.zip") {
            self.send(Tag::Zip(p), Request::OutputsZip);
        }
    }

    pub fn save_trace(&mut self) {
        if let Some(p) = (self.save_dialog)("trace.json") {
            self.send(Tag::Trace(p), Request::Trace);
        }
    }

    fn write_file(&mut self, p: &std::path::Path, data: &[u8]) {
        match write_bytes(p, data) {
            Ok(()) => self.messages.push((Severity::Warning, format!("saved {}", p.display()))),
            Err(e) => self.error(format!("{}: {e}", p.display())),
        }
    }

    /// `visible[c]`: column `c` of the plot is drawn
    pub fn visible(&self) -> Vec<bool> {
        self.plot.legend.iter().map(|n| !self.hidden.contains(n)).collect()
    }

    /// The lines the plot draws: (column, points), in the scales shown
    /// (log10 of the values on a log axis; points that cannot be drawn
    /// are left out)
    pub fn plot_lines(&self) -> Vec<(usize, Vec<[f64; 2]>)> {
        let n = self.plot.legend.len();
        let x_col = if self.x_col < n { self.x_col } else { 0 };
        let scale = |v: f64, log: bool| {
            if log {
                (v > 0.0).then(|| v.log10())
            } else {
                v.is_finite().then_some(v)
            }
        };
        (1..n)
            .chain(std::iter::once(0))
            .filter(|c| *c < n && *c != x_col && !self.hidden.contains(&self.plot.legend[*c]))
            .map(|c| {
                let pts = self
                    .plot
                    .series
                    .iter()
                    .filter_map(|l| {
                        let x = scale((*l.get(x_col)?)?, self.log_x)?;
                        let y = scale((*l.get(c)?)?, self.log_y)?;
                        Some([x, y])
                    })
                    .collect();
                (c, pts)
            })
            .collect()
    }

    /// The plot lines to ask for
    fn plot_request(&self) -> Request {
        let size = self.progress.as_ref().map(|p| p.outputs.plot).unwrap_or(0);
        let (limit, _) = plot::window(self.sim == Sim::Running, size, self.points, self.offset);
        Request::Plot(limit)
    }

    /// Ask for what the shown tabs need
    fn refresh(&mut self) {
        if !self.waiting(|t| *t == Tag::Plot) {
            let r = self.plot_request();
            self.send(Tag::Plot, r);
        }
        if self.tab == Tab::Log && !self.waiting(|t| *t == Tag::Log) {
            self.send(Tag::Log, Request::Log);
        }
        if self.tab == Tab::Outputs && !self.waiting(|t| *t == Tag::Files) {
            self.send(Tag::Files, Request::FileCatalog);
            if let Some(f) = self.file_selected.clone() {
                self.send(Tag::FileLines(f.clone()), Request::FileLines { name: f });
            }
        }
        if self.tab == Tab::Snapshots && !self.waiting(|t| *t == Tag::Snapshots) {
            self.send(Tag::Snapshots, Request::Snapshots);
        }
        if self.tab == Tab::Din && !self.waiting(|t| *t == Tag::Dins) {
            self.send(Tag::Dins, Request::Dins);
        }
    }

    fn on_answer(&mut self, tag: Tag, a: ApiResult) {
        if self.on_view_answer(&tag, &a) {
            return;
        }
        match (tag, a) {
            (Tag::Load(g), a) => {
                if g != self.load_gen {
                    return;
                }
                match a {
                    Ok(Response::Project(p)) => {
                        self.project_ok = Some(p.ok);
                        let prefs = &self.prefs;
                        self.diagnostics = p.diagnostics.into_iter().filter(|d| prefs.shows(d)).collect();
                        self.observables = p.observables;
                        if p.ok && self.prefs.show_non_weakly_reversible {
                            self.send(Tag::Transitions(g), Request::NonWeaklyReversible);
                        }
                        if p.ok && self.prefs.incremental {
                            self.send(Tag::WorkingSet(g), Request::WorkingSet);
                        } else {
                            self.views.working_set.clear();
                        }
                    }
                    Ok(r) => self.error(format!("unexpected answer {r:?}")),
                    Err(e) => {
                        self.project_ok = Some(false);
                        self.diagnostics = e.messages;
                    }
                }
            }
            (Tag::Start, Ok(Response::Started { seed })) => {
                self.sim = Sim::Running;
                self.sim_seed = Some(seed);
                self.last_poll = None;
            }
            (Tag::Start, Err(e)) => {
                self.sim = Sim::None;
                self.errors(e);
            }
            (Tag::Continue, Ok(_)) => {
                self.sim = Sim::Running;
                self.offset = None;
                self.last_poll = None;
            }
            (Tag::Pause, Ok(_)) => self.send(Tag::Progress, Request::Progress),
            (Tag::Stop, Ok(_)) => {
                self.sim = Sim::None;
                self.sim_seed = None;
                self.progress = None;
                self.plot = Plot::default();
                self.log.clear();
                self.outputs.clear();
                self.clear_sim_views();
                self.file_selected = None;
                self.file_lines.clear();
            }
            (Tag::Progress, Ok(Response::Progress(p))) => {
                let was_running = self.sim == Sim::Running;
                self.sim = if p.is_running { Sim::Running } else { Sim::Paused };
                self.progress = Some(p);
                // the plot (log, files) as the simulation paused
                if was_running && self.sim == Sim::Paused {
                    self.refresh();
                }
            }
            (Tag::Progress, Err(_)) => {
                if self.sim != Sim::Starting {
                    self.sim = Sim::None;
                }
            }
            (Tag::Plot, Ok(Response::Plot(p))) => {
                if self.sim != Sim::None {
                    self.plot = p;
                }
            }
            (Tag::Log, Ok(Response::Log(s))) => self.log = s,
            (Tag::Files, Ok(Response::Files(l))) => self.outputs = l,
            (Tag::FileLines(f), Ok(Response::Lines(l))) => {
                if self.file_selected.as_ref() == Some(&f) {
                    self.file_lines = l;
                }
            }
            (Tag::Intervention, Ok(Response::Intervention(s))) => {
                self.intervention_output = s;
                self.send(Tag::Progress, Request::Progress);
                self.refresh();
            }
            (Tag::Export(_, p), Ok(Response::Text(s)))
            | (Tag::Trace(p), Ok(Response::Text(s)))
            | (Tag::SaveText(p), Ok(Response::Text(s))) => {
                self.write_file(&p, s.as_bytes())
            }
            (Tag::Zip(p), Ok(Response::Zip { base64 })) => match base64_decode(&base64) {
                Ok(z) => self.write_file(&p, &z),
                Err(e) => self.error(e),
            },
            (Tag::Version, Ok(Response::Version(v))) => self.version = v,
            (Tag::LaunchStories, Ok(_)) => self.on_launched(true),
            (Tag::LaunchStories, Err(e)) => {
                self.on_launched(false);
                self.errors(e);
            }
            (Tag::Stories, Ok(Response::Stories(st))) => self.on_stories(st),
            (Tag::Transitions(g), a) => {
                if g != self.load_gen || !self.prefs.show_non_weakly_reversible {
                    return;
                }
                match a {
                    Ok(Response::Diagnostics(d)) => self.diagnostics.extend(d),
                    Ok(r) => self.error(format!("unexpected answer {r:?}")),
                    Err(e) => self.errors(e),
                }
            }
            (Tag::WorkingSet(g), Ok(Response::WorkingSet(l))) => {
                if g == self.load_gen {
                    self.views.working_set = l;
                }
            }
            (Tag::Analysis, Ok(Response::Diagnostics(d))) => {
                // a new analysis: its warnings, and the views and the
                // working set asked for again
                let prefs = &self.prefs;
                self.diagnostics = d.into_iter().filter(|d| prefs.shows(d)).collect();
                self.load_gen += 1;
                let g = self.load_gen;
                if self.prefs.show_non_weakly_reversible {
                    self.send(Tag::Transitions(g), Request::NonWeaklyReversible);
                }
                self.send(Tag::WorkingSet(g), Request::WorkingSet);
            }
            (Tag::Stories, Err(_)) => {}
            // the answers to the polling of a simulation that is gone
            (Tag::Plot | Tag::Log | Tag::Files | Tag::FileLines(_), Err(_)) => {}
            (_, Err(e)) => self.errors(e),
            (t, Ok(r)) => self.error(format!("unexpected answer to {t:?}: {r:?}")),
        }
    }

    /// The work of a frame that is not drawing: answers, the reload of
    /// an edited project, the polling of a running simulation
    pub fn tick(&mut self, ctx: &egui::Context) {
        // another file shown: the new current chapter (17f)
        if self.prefs.incremental
            && self.edited_at.is_none()
            && self.project_ok.is_some()
            && self.views.chapter.as_deref() != self.files.get(self.current).map(|f| f.name.as_str())
        {
            self.edited_at = Instant::now().checked_sub(RELOAD_DELAY).or_else(|| Some(Instant::now()));
        }
        let mut i = 0;
        while i < self.pending.len() {
            if let Some(a) = self.pending[i].1.poll() {
                let (tag, _) = self.pending.remove(i);
                self.on_answer(tag, a);
            } else {
                i += 1;
            }
        }
        if self.edited_at.is_some_and(|t| t.elapsed() >= RELOAD_DELAY) {
            self.edited_at = None;
            self.load_gen += 1;
            let files = self.files.iter().map(|f| ProjectFile { name: f.name.clone(), content: f.text.clone() }).collect();
            if self.prefs.incremental {
                // the file shown is the current chapter (upstream's
                // `State_file.update_ws_if_incremental`)
                let chapter = self.files.get(self.current).map(|f| f.name.clone());
                self.views.chapter = chapter.clone();
                self.send(Tag::Load(self.load_gen), Request::UpdateProject { files, chapter, force: false });
            } else {
                self.views.chapter = None;
                self.views.working_set.clear();
                self.send(Tag::Load(self.load_gen), Request::LoadProject { files });
            }
        }
        if let Some((url, rx)) = &self.fetching {
            match rx.try_recv() {
                Ok(r) => {
                    let url = url.clone();
                    self.fetching = None;
                    match r {
                        Ok(text) => {
                            self.set_project(vec![ModelFile::new(&name_of_url(&url), &text)]);
                            self.show_url = false;
                        }
                        Err(e) => self.error(e),
                    }
                }
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => {
                    let url = url.clone();
                    self.fetching = None;
                    self.error(format!("{url}: the download stopped"));
                }
            }
        }
        #[cfg(target_arch = "wasm32")]
        if let Some((add, rx)) = &self.picked {
            let add = *add;
            match rx.try_recv() {
                Ok(r) => {
                    self.picked = None;
                    match r {
                        Ok((name, text)) => {
                            let f = ModelFile::new(&name, &text);
                            if add {
                                self.add_file(f);
                            } else {
                                self.set_project(vec![f]);
                            }
                        }
                        Err(e) => self.error(e),
                    }
                }
                Err(mpsc::TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(100)),
                // the chooser was cancelled
                Err(mpsc::TryRecvError::Disconnected) => self.picked = None,
            }
        }
        if let Some((path, rect, ppp, rx)) = &self.png {
            match rx.try_recv() {
                Ok(img) => {
                    let (path, rect, ppp) = (path.clone(), *rect, *ppp);
                    self.png = None;
                    match encode_png(&crop(&img, rect, ppp)) {
                        Ok(data) => self.write_file(&path, &data),
                        Err(e) => self.error(format!("png: {e}")),
                    }
                }
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.png = None;
                    self.error("png: no screenshot (no renderer)");
                }
            }
        }
        self.request_views();
        self.request_stories();
        if self.workspace_file.is_some() && self.last_persist.is_none_or(|t| t.elapsed() >= Duration::from_secs(1)) {
            self.last_persist = Some(Instant::now());
            self.persist();
        }
        if self.sim == Sim::Running && self.last_poll.is_none_or(|t| t.elapsed() >= POLL) {
            self.last_poll = Some(Instant::now());
            if !self.waiting(|t| *t == Tag::Progress) {
                self.send(Tag::Progress, Request::Progress);
            }
            self.refresh();
        }
        let stories = self.views.stories.state.running || self.views.stories.launched;
        if self.is_busy() || self.sim == Sim::Running || self.sim == Sim::Starting || (stories && self.tab == Tab::Stories) {
            ctx.request_repaint_after(Duration::from_millis(50));
        }
    }

    /// The whole UI (eframe's `App::ui`, and the tests' harness)
    pub fn show(&mut self, ui: &mut egui::Ui) {
        self.tick(ui.ctx());
        self.apply_look(ui.ctx());
        if let Some(j) = self.jump_next.take() {
            self.jump = Some(j);
        }
        egui::Panel::top("menu").show(ui, |ui| self.menu(ui));
        egui::Panel::top("projects").show(ui, |ui| self.projects_bar(ui));
        egui::Panel::bottom("controls").show(ui, |ui| self.controls(ui));
        egui::Panel::left("editor").resizable(true).default_size(560.0).min_size(240.0).show(ui, |ui| {
            egui::Panel::bottom("diagnostics").resizable(true).default_size(130.0).show(ui, |ui| self.diagnostics_ui(ui));
            egui::CentralPanel::default().show(ui, |ui| self.editor_ui(ui));
        });
        egui::CentralPanel::default().show(ui, |ui| self.results(ui));
        if self.show_url {
            let mut open = true;
            let mut go = false;
            egui::Window::new("Open URL").open(&mut open).collapsible(false).show(ui.ctx(), |ui| {
                ui.horizontal(|ui| {
                    let l = ui.label("URL");
                    let r = ui
                        .add(egui::TextEdit::singleline(&mut self.url).desired_width(420.0).hint_text("https://…/model.ka"))
                        .labelled_by(l.id);
                    go = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                });
                let can = self.fetching.is_none() && !self.url.trim().is_empty();
                go |= ui.add_enabled(can, egui::Button::new("Open")).clicked();
                go &= can;
                if self.fetching.is_some() {
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new());
                        ui.label("downloading…");
                    });
                }
            });
            if go {
                let u = self.url.clone();
                self.open_url(u);
            }
            self.show_url = open && self.show_url;
        }
        self.workspace_windows(ui.ctx());
        if self.show_about {
            let mut open = true;
            egui::Window::new("About").open(&mut open).collapsible(false).show(ui.ctx(), |ui| {
                ui.label("KaRS GUI (egui)");
                ui.label(&self.version);
            });
            self.show_about = open;
        }
    }

    fn menu(&mut self, ui: &mut egui::Ui) {
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button("File", |ui| {
                if ui.button("New").clicked() {
                    self.set_project(vec![ModelFile::new(DEFAULT_FILE, "")]);
                    ui.close();
                }
                if ui.button("Open…").clicked() {
                    ui.close();
                    #[cfg(target_arch = "wasm32")]
                    self.pick(false);
                    if let Some(p) = (self.open_dialog)() {
                        self.open(p);
                    }
                }
                if ui.button("Open URL…").clicked() {
                    self.show_url = true;
                    ui.close();
                }
                ui.separator();
                if ui.button("New file").clicked() {
                    self.new_file();
                    ui.close();
                }
                if ui.button("Add file…").clicked() {
                    ui.close();
                    #[cfg(target_arch = "wasm32")]
                    self.pick(true);
                    if let Some(p) = (self.open_dialog)() {
                        self.add(p);
                    }
                }
                let many = self.files.len() > 1;
                if ui.add_enabled(many, egui::Button::new("Close file")).clicked() {
                    self.close_file();
                    ui.close();
                }
                if ui.add_enabled(many && self.current > 0, egui::Button::new("Move file left")).clicked() {
                    self.move_file(-1);
                    ui.close();
                }
                if ui.add_enabled(many && self.current + 1 < self.files.len(), egui::Button::new("Move file right")).clicked() {
                    self.move_file(1);
                    ui.close();
                }
                ui.separator();
                if ui.button("Save").clicked() {
                    ui.close();
                    self.save();
                }
                if ui.button("Save as…").clicked() {
                    ui.close();
                    self.save_as();
                }
                // a browser tab is closed by the browser
                #[cfg(not(target_arch = "wasm32"))]
                {
                    ui.separator();
                    if ui.button("Quit").clicked() {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
            });
            ui.menu_button("Project", |ui| {
                if ui.button("New project").clicked() {
                    self.new_project();
                    ui.close();
                }
                if ui.button("Rename project…").clicked() {
                    self.rename_to = self.projects.get(self.active).cloned().unwrap_or_default();
                    self.show_rename = true;
                    ui.close();
                }
                if ui.add_enabled(self.projects.len() > 1, egui::Button::new("Close project")).clicked() {
                    self.close_project(self.active);
                    ui.close();
                }
                if ui.button("Engine…").clicked() {
                    self.open_engine_window();
                    ui.close();
                }
                ui.separator();
                if ui.button("Preferences…").clicked() {
                    self.show_prefs = true;
                    ui.close();
                }
            });
            ui.menu_button("Help", |ui| {
                if ui.button("About").clicked() {
                    self.show_about = true;
                    ui.close();
                }
            });
            ui.separator();
            let name = match self.path() {
                Some(p) => p.display().to_string(),
                None => format!("{} (not saved)", self.file_name()),
            };
            ui.weak(name);
        });
    }

    fn editor_ui(&mut self, ui: &mut egui::Ui) {
        let mut label = None;
        let mut select = None;
        let mut add = false;
        ui.horizontal_wrapped(|ui| {
            label = Some(ui.strong("Model"));
            ui.separator();
            for (i, f) in self.files.iter().enumerate() {
                let errors = self.diagnostics.iter().any(|d| {
                    d.severity == Severity::Error && d.range.as_ref().is_some_and(|r| r.file == f.name)
                });
                let text = if errors { RichText::new(&f.name).color(editor::ERROR_COLOR) } else { RichText::new(&f.name) };
                if ui.selectable_label(i == self.current, text).clicked() {
                    select = Some(i);
                }
            }
            add = ui.small_button("+").on_hover_text("New file").clicked();
        });
        if let Some(i) = select {
            self.current = i;
        }
        if add {
            self.new_file();
        }
        if self.prefs.incremental {
            self.working_set_ui(ui);
        }
        let Some(label) = label else { return };
        let i = self.current.min(self.files.len().saturating_sub(1));
        let Some(f) = self.files.get_mut(i) else { return };
        let out = editor::editor_ui(ui, &mut f.text, &f.name, &self.diagnostics, &mut self.jump, label.id);
        if out.changed {
            self.edited();
        }
        if out.selection.is_some() {
            self.selection = out.selection;
        }
    }

    /// The working set of the current chapter (17f; upstream's editor:
    /// a checkbox in the gutter of each rule, and "restart KaSa"): enable
    /// or disable a rule, remove it from the analysis, start the analysis
    /// again
    fn working_set_ui(&mut self, ui: &mut egui::Ui) {
        let ready = self.project_ok == Some(true) && self.edited_at.is_none() && !self.waiting(|t| matches!(t, Tag::Load(_) | Tag::Analysis));
        let name = self.files.get(self.current).map(|f| f.name.clone()).unwrap_or_default();
        let text = self.files.get(self.current).map(|f| f.text.clone()).unwrap_or_default();
        let mut rules: Vec<kappa_gui_api::WorkingSetRule> =
            self.views.working_set.iter().filter(|r| r.range.as_ref().is_some_and(|r| r.file == name)).cloned().collect();
        rules.sort_by_key(|r| r.range.as_ref().map(|r| (r.from_line, r.from_chr)));
        let mut request = None;
        egui::CollapsingHeader::new(format!("Working set ({} rules)", rules.len())).id_salt("working-set").default_open(true).show(
            ui,
            |ui| {
                if ui.add_enabled(ready, egui::Button::new("Restart analysis")).on_hover_text("Start KaSa's analysis again, every rule enabled").clicked() {
                    request = Some(Request::RestartAnalysis);
                }
                egui::ScrollArea::vertical().id_salt("working-set-scroll").max_height(260.0).show(ui, |ui| {
                    for r in &rules {
                        let line = r.range.as_ref().map(|r| r.from_line).unwrap_or(0);
                        let src: String = text.lines().nth((line - 1).max(0) as usize).unwrap_or("").chars().take(60).collect();
                        ui.horizontal(|ui| match r.enabled {
                            Some(enabled) => {
                                let mut on = enabled;
                                let c = ui.add_enabled(ready, egui::Checkbox::new(&mut on, format!("line {line}: {src}")));
                                if c.changed() {
                                    request = Some(Request::SetRuleEnabled { id: r.id, enabled: on });
                                }
                                if ui.add_enabled(ready, egui::Button::new("remove").small()).on_hover_text("Remove the rule from the analysis for good").clicked() {
                                    request = Some(Request::RemoveRule { id: r.id });
                                }
                            }
                            None => {
                                ui.weak(format!("line {line}: {src} (removed)"));
                            }
                        });
                    }
                });
            },
        );
        if let Some(r) = request {
            self.send(Tag::Analysis, r);
        }
    }

    fn diagnostics_ui(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().id_salt("diagnostics-scroll").auto_shrink([false, false]).show(ui, |ui| {
            if self.diagnostics.is_empty() {
                match self.project_ok {
                    Some(true) => {
                        ui.colored_label(Color32::from_rgb(0x2c, 0xa0, 0x2c), "no error");
                    }
                    Some(false) => {
                        ui.colored_label(editor::ERROR_COLOR, "the project has errors");
                    }
                    None => {
                        ui.weak("loading…");
                    }
                }
            }
            let mut jump = None;
            for d in &self.diagnostics {
                let b = egui::Button::new(RichText::new(describe(d)).color(severity_color(d.severity))).frame(false);
                let r = ui.add(b);
                if r.clicked() {
                    if let Some(range) = &d.range {
                        // the diagnostic's file, shown
                        if let Some(i) = self.files.iter().position(|f| f.name == range.file) {
                            self.current = i;
                            let text = &self.files[i].text;
                            let (a, b) = editor::byte_range(text, range);
                            jump = Some((editor::char_offset(text, a), editor::char_offset(text, b)));
                        }
                    }
                }
            }
            if jump.is_some() {
                // at the next frame: this frame's click would take the
                // focus away from the editor again
                self.jump_next = jump;
                ui.ctx().request_repaint();
            }
        });
    }

    fn controls(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            let l = ui.label("Pause condition");
            ui.add(egui::TextEdit::singleline(&mut self.pause_condition).desired_width(160.0).code_editor())
                .labelled_by(l.id);
            let l = ui.label("Plot period");
            ui.add(egui::TextEdit::singleline(&mut self.plot_period).desired_width(60.0)).labelled_by(l.id);
            let l = ui.label("Seed");
            ui.add(egui::TextEdit::singleline(&mut self.seed).desired_width(90.0).hint_text("model's"))
                .labelled_by(l.id);
            ui.add_enabled(self.sim == Sim::None, egui::Checkbox::new(&mut self.store_trace, "Store trace"));
        });
        ui.horizontal_wrapped(|ui| {
            let can_start = self.project_ok == Some(true) && self.sim == Sim::None;
            if ui.add_enabled(can_start, egui::Button::new("Start")).clicked() {
                self.start();
            }
            if ui.add_enabled(self.sim == Sim::Running, egui::Button::new("Pause")).clicked() {
                self.pause();
            }
            if ui.add_enabled(self.sim == Sim::Paused, egui::Button::new("Continue")).clicked() {
                self.continue_();
            }
            let can_stop = matches!(self.sim, Sim::Running | Sim::Paused);
            if ui.add_enabled(can_stop, egui::Button::new("Stop")).clicked() {
                self.stop();
            }
            ui.separator();
            let (fraction, text) = match &self.progress {
                Some(p) => {
                    let pct = p.time_percentage.or(p.event_percentage);
                    let state = if p.is_running { "running" } else { "paused" };
                    let seed = self.sim_seed.map(|s| format!(", seed {s}")).unwrap_or_default();
                    (
                        pct.map(|x| x as f32 / 100.0),
                        format!("{state}: time {} events {}{}{seed}", p.time, p.event, pct.map(|x| format!(" ({x}%)")).unwrap_or_default()),
                    )
                }
                None => (
                    None,
                    match self.sim {
                        Sim::Starting => "starting…".to_string(),
                        _ => "no simulation".to_string(),
                    },
                ),
            };
            let running = self.sim == Sim::Running;
            // a bar when there is a limit (`-l`, `-u event`) to measure
            // against, else a spinner while it runs
            match fraction {
                Some(f) => {
                    ui.add(egui::ProgressBar::new(f).desired_width(160.0).show_percentage());
                }
                None if running => {
                    ui.add(egui::Spinner::new());
                }
                None => {}
            }
            ui.label(text);
        });
        ui.horizontal(|ui| {
            let l = ui.label("Intervention");
            let r = ui
                .add(
                    egui::TextEdit::singleline(&mut self.intervention)
                        .desired_width(320.0)
                        .code_editor()
                        .hint_text("$ADD 10 A()  (while paused)"),
                )
                .labelled_by(l.id);
            let enter = r.lost_focus() && ui.ctx().input(|i| i.key_pressed(egui::Key::Enter));
            let can = self.sim == Sim::Paused && !self.intervention.trim().is_empty();
            if (ui.add_enabled(can, egui::Button::new("Apply")).clicked() || (enter && can)) && can {
                self.apply_intervention();
            }
            if !self.intervention_output.is_empty() {
                ui.monospace(self.intervention_output.trim_end());
            }
        });
        for (s, m) in &self.messages {
            let color = match s {
                Severity::Error => editor::ERROR_COLOR,
                Severity::Warning => ui.visuals().weak_text_color(),
            };
            ui.colored_label(color, m);
        }
        ui.add_space(2.0);
    }

    fn results(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let before = self.tab;
            ui.selectable_value(&mut self.tab, Tab::Plot, "Plot");
            ui.selectable_value(&mut self.tab, Tab::Log, "Log");
            ui.selectable_value(&mut self.tab, Tab::Outputs, "Outputs");
            ui.selectable_value(&mut self.tab, Tab::Snapshots, "Snapshots");
            ui.selectable_value(&mut self.tab, Tab::Din, "DIN");
            ui.selectable_value(&mut self.tab, Tab::Stories, "Stories");
            ui.separator();
            ui.selectable_value(&mut self.tab, Tab::ContactMap, "Contact map");
            ui.selectable_value(&mut self.tab, Tab::Influences, "Influences");
            ui.selectable_value(&mut self.tab, Tab::Constraints, "Constraints");
            ui.selectable_value(&mut self.tab, Tab::Polymers, "Polymers");
            if before != self.tab && self.sim != Sim::None {
                self.refresh();
            }
        });
        ui.separator();
        match self.tab {
            Tab::Plot => self.plot_ui(ui),
            Tab::Log => {
                egui::ScrollArea::both().id_salt("log-scroll").auto_shrink([false, false]).stick_to_bottom(true).show(ui, |ui| {
                    if self.log.is_empty() {
                        ui.weak("no log");
                    } else {
                        ui.add(egui::Label::new(RichText::new(&self.log).monospace()).selectable(true).extend());
                    }
                });
            }
            Tab::Outputs => self.outputs_ui(ui),
            Tab::Snapshots => self.snapshots_ui(ui),
            Tab::Din => self.din_ui(ui),
            Tab::ContactMap => self.contact_map_ui(ui),
            Tab::Influences => self.influences_ui(ui),
            Tab::Constraints => self.constraints_ui(ui),
            Tab::Polymers => self.polymers_ui(ui),
            Tab::Stories => self.stories_ui(ui),
        }
    }

    fn plot_ui(&mut self, ui: &mut egui::Ui) {
        let n = self.plot.legend.len();
        let mut changed_window = false;
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut self.log_x, "Log X");
            ui.checkbox(&mut self.log_y, "Log Y");
            let current = self.plot.legend.get(self.x_col).cloned().unwrap_or_else(|| "[T]".into());
            egui::ComboBox::new("x-axis", "X axis").selected_text(current).show_ui(ui, |ui| {
                for (_, c) in plot::axis_options(n) {
                    ui.selectable_value(&mut self.x_col, c, &self.plot.legend[c]);
                }
            });
            let l = ui.label("Points");
            let r = ui.add(egui::DragValue::new(&mut self.points).range(2..=1_000_000)).labelled_by(l.id);
            changed_window |= r.changed();
            let size = self.progress.as_ref().map(|p| p.outputs.plot).unwrap_or(0);
            if let (_, Some((cur, max))) = plot::window(self.sim == Sim::Running, size, self.points, self.offset) {
                let mut v = cur;
                let l = ui.label("Offset");
                let r = ui.add(egui::Slider::new(&mut v, 0..=max)).labelled_by(l.id);
                if r.changed() {
                    self.offset = Some(v);
                    changed_window = true;
                }
            }
        });
        if changed_window && self.sim != Sim::None && !self.waiting(|t| *t == Tag::Plot) {
            let r = self.plot_request();
            self.send(Tag::Plot, r);
        }
        ui.horizontal_wrapped(|ui| {
            for c in (1..n).chain(std::iter::once(0)) {
                if c == self.x_col || c >= n {
                    continue;
                }
                let name = self.plot.legend[c].clone();
                let mut shown = !self.hidden.contains(&name);
                let color = plot::egui_color(c, n);
                let (rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                ui.painter().rect_filled(rect, 2.0, color);
                if ui.checkbox(&mut shown, &name).changed() {
                    if shown {
                        self.hidden.remove(&name);
                    } else {
                        self.hidden.insert(name);
                    }
                }
            }
        });
        ui.horizontal(|ui| {
            let has = !self.plot.series.is_empty();
            for (ext, label) in [("csv", "Export CSV…"), ("tsv", "Export TSV…"), ("json", "Export JSON…"), ("svg", "Export SVG…")] {
                if ui.add_enabled(has, egui::Button::new(label)).clicked() {
                    self.export_plot(ext);
                }
            }
            if ui.add_enabled(has && self.png.is_none(), egui::Button::new("Export PNG…")).clicked() {
                self.export_png(ui.ctx());
            }
            let lines = self.plot.series.len();
            let shown = self.plot_lines().len();
            ui.weak(format!("{lines} lines, {shown} series shown"));
        });
        let lines = self.plot_lines();
        let (log_x, log_y) = (self.log_x, self.log_y);
        let x_name = self.plot.legend.get(self.x_col).cloned().unwrap_or_default();
        let mut p = egui_plot::Plot::new("plot").x_axis_label(x_name).auto_bounds([true, true]);
        if log_x {
            p = p.x_axis_formatter(|m, _| plot::tick_label(10f64.powf(m.value)));
        }
        if log_y {
            p = p.y_axis_formatter(|m, _| plot::tick_label(10f64.powf(m.value)));
        }
        let names: Vec<(String, Color32)> = lines.iter().map(|(c, _)| (self.plot.legend[*c].clone(), plot::egui_color(*c, n))).collect();
        let r = p.show(ui, move |pui| {
            for ((_, pts), (name, color)) in lines.into_iter().zip(names) {
                pui.line(egui_plot::Line::new(name, egui_plot::PlotPoints::from(pts)).color(color));
            }
        });
        // egui_plot gives the axes the room their labels needed in the
        // previous frame, without asking for a frame when that changes:
        // new data would stay drawn with clipped tick labels until the
        // next event. Draw again until the plot no longer moves.
        let ([x0, y0], [x1, y1]) = (r.transform.bounds().min(), r.transform.bounds().max());
        let bounds = Some([x0, y0, x1, y1].map(f64::to_bits));
        let rect = Some(r.response.rect);
        if (rect, bounds) != (self.plot_rect, self.plot_bounds) {
            ui.ctx().request_repaint();
        }
        (self.plot_rect, self.plot_bounds) = (rect, bounds);
    }

    /// Where the plot (without its axes) was drawn in the last frame
    pub fn plot_rect(&self) -> Option<egui::Rect> {
        self.plot_rect
    }

    /// Save the plot as shown as a PNG image: a screenshot of the next
    /// frame (`ViewportCommand::Screenshot`), cut to the plot
    pub fn export_png(&mut self, ctx: &egui::Context) {
        let Some(rect) = self.plot_rect else { return self.error("png: no plot shown") };
        let Some(path) = (self.save_dialog)("plot.png") else { return };
        let (tx, rx) = mpsc::channel();
        let c = ctx.clone();
        ctx.request_screenshot(move |img| {
            let _ = tx.send(img);
            c.request_repaint();
        });
        self.png = Some((path, rect, ctx.pixels_per_point(), rx));
    }

    fn outputs_ui(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let has = self.sim != Sim::None;
            if ui.add_enabled(has, egui::Button::new("Save outputs zip…")).clicked() {
                self.save_outputs();
            }
            if ui.add_enabled(has, egui::Button::new("Save trace…")).clicked() {
                self.save_trace();
            }
        });
        ui.separator();
        if self.outputs.is_empty() {
            ui.weak("no output file ($PRINT ... > \"file\")");
            return;
        }
        let mut select = None;
        ui.horizontal_wrapped(|ui| {
            for f in &self.outputs {
                let on = self.file_selected.as_ref() == Some(f);
                if ui.selectable_label(on, f).clicked() {
                    select = Some(f.clone());
                }
            }
        });
        if let Some(f) = select {
            self.file_selected = Some(f.clone());
            self.file_lines.clear();
            self.send(Tag::FileLines(f.clone()), Request::FileLines { name: f });
        }
        ui.separator();
        egui::ScrollArea::both().id_salt("file-scroll").auto_shrink([false, false]).show(ui, |ui| {
            if self.file_selected.is_some() {
                ui.add(egui::Label::new(RichText::new(self.file_lines.join("\n")).monospace()).selectable(true).extend());
            }
        });
    }
}

impl Drop for KappaApp {
    /// The workspace as the app closes
    fn drop(&mut self) {
        self.persist();
    }
}

impl eframe::App for KappaApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.show(ui);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64() {
        assert_eq!(base64_decode("aGVsbG8gd29ybGQ="), Ok(b"hello world".to_vec()));
        assert_eq!(base64_decode(""), Ok(vec![]));
        assert!(base64_decode("a$").is_err());
    }

    #[test]
    fn url_names() {
        assert_eq!(name_of_url("https://example.org/models/abc.ka"), "abc.ka");
        assert_eq!(name_of_url("http://127.0.0.1:8080/m/x.ka?raw=1"), "x.ka");
        assert_eq!(name_of_url("https://example.org"), "model.ka");
        assert_eq!(name_of_url("https://example.org/"), "model.ka");
    }

    #[test]
    fn crop_and_png() -> Result<(), String> {
        // 4x3 pixels, at 2 pixels per point: points (0.5,0.5)-(1.5,1.5) are
        // pixels (1,1)-(3,3)
        let mut px = vec![Color32::BLACK; 12];
        px[4 + 1] = Color32::RED;
        let img = egui::ColorImage::new([4, 3], px);
        let c = crop(&img, egui::Rect::from_min_max(egui::pos2(0.5, 0.5), egui::pos2(1.5, 1.5)), 2.0);
        assert_eq!(c.resolution(), [2, 2]);
        assert_eq!(c.pixels()[0], Color32::RED);
        // out of the image: clamped
        let c = crop(&img, egui::Rect::from_min_max(egui::pos2(1.0, 1.0), egui::pos2(99.0, 99.0)), 1.0);
        assert_eq!(c.resolution(), [3, 2]);
        let png = encode_png(&c)?;
        let d = png::Decoder::new(std::io::Cursor::new(png));
        let mut r = d.read_info().map_err(|e| e.to_string())?;
        let mut buf = vec![0; r.output_buffer_size().ok_or("size")?];
        let info = r.next_frame(&mut buf).map_err(|e| e.to_string())?;
        assert_eq!((info.width, info.height, info.color_type), (3, 2, png::ColorType::Rgba));
        assert_eq!(&buf[0..4], &[255, 0, 0, 255]);
        Ok(())
    }

    #[test]
    fn describe_located() {
        let d = Diagnostic {
            severity: Severity::Error,
            text: "missing '}'".into(),
            range: Some(kappa_gui_api::Range { file: "m.ka".into(), from_line: 1, from_chr: 15, to_line: 1, to_chr: 16 }),
        };
        assert_eq!(describe(&d), "[m.ka:1:16] missing '}'");
    }
}
