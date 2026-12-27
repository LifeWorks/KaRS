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
use egui::{Color32, RichText};
use kappa_gui_api::{
    ApiResult, Diagnostic, Plot, PlotFormat, Progress, ProjectFile, Request, Response, Severity, SimulationParameter,
};
use kappa_gui_core::{EngineHandle, Pending};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::time::{Duration, Instant};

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
}

/// Asks where to save a file (default name in, path out): a native
/// dialog in the app, a fixed path in the tests
pub type SaveDialog = Box<dyn FnMut(&str) -> Option<PathBuf>>;
/// Asks for a model file to open
pub type OpenDialog = Box<dyn FnMut() -> Option<PathBuf>>;

pub struct KappaApp {
    engine: EngineHandle,
    pending: Vec<(Tag, Pending)>,

    // the project
    /// the editor's text (one file: `file_name`)
    pub text: String,
    /// where the model is saved, if it is
    pub path: Option<PathBuf>,
    pub file_name: String,
    edited_at: Option<Instant>,
    load_gen: u64,
    /// the answer to the last `LoadProject`: compiled, diagnostics,
    /// observables (`None` before the first answer)
    pub project_ok: Option<bool>,
    pub diagnostics: Vec<Diagnostic>,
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
    pub files: Vec<String>,
    pub file_selected: Option<String>,
    pub file_lines: Vec<String>,

    /// errors of the last actions, and what was saved where
    pub messages: Vec<(Severity, String)>,
    pub version: String,
    show_about: bool,
    pub save_dialog: SaveDialog,
    pub open_dialog: OpenDialog,
}

fn native_save_dialog() -> SaveDialog {
    Box::new(|name: &str| rfd::FileDialog::new().set_file_name(name).save_file())
}

fn native_open_dialog() -> OpenDialog {
    Box::new(|| rfd::FileDialog::new().add_filter("Kappa", &["ka"]).add_filter("All files", &["*"]).pick_file())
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
    /// The app on `engine`, with the model of `path` (or abc.ka)
    pub fn new(engine: EngineHandle, path: Option<PathBuf>) -> KappaApp {
        let mut app = KappaApp {
            engine,
            pending: Vec::new(),
            text: DEFAULT_MODEL.to_string(),
            path: None,
            file_name: DEFAULT_FILE.into(),
            // load at the first frame
            edited_at: Instant::now().checked_sub(RELOAD_DELAY),
            load_gen: 0,
            project_ok: None,
            diagnostics: Vec::new(),
            jump: None,
            jump_next: None,
            selection: None,
            pause_condition: "[T] > 100".into(),
            plot_period: "1".into(),
            seed: String::new(),
            store_trace: false,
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
            files: Vec::new(),
            file_selected: None,
            file_lines: Vec::new(),
            messages: Vec::new(),
            version: String::new(),
            show_about: false,
            save_dialog: native_save_dialog(),
            open_dialog: native_open_dialog(),
        };
        if let Some(p) = path {
            app.open(p);
        }
        app.send(Tag::Version, Request::Version);
        app
    }

    fn send(&mut self, tag: Tag, r: Request) {
        let p = self.engine.submit(r);
        self.pending.push((tag, p));
    }

    fn waiting(&self, f: impl Fn(&Tag) -> bool) -> bool {
        self.pending.iter().any(|(t, _)| f(t))
    }

    /// Whether requests wait for their answers
    pub fn is_busy(&self) -> bool {
        !self.pending.is_empty() || self.edited_at.is_some()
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

    /// Open a model file (the simulation, if any, goes on)
    pub fn open(&mut self, p: PathBuf) {
        match std::fs::read_to_string(&p) {
            Ok(t) => {
                self.text = t;
                self.file_name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| DEFAULT_FILE.into());
                self.path = Some(p);
                self.edited();
            }
            Err(e) => self.error(format!("{}: {e}", p.display())),
        }
    }

    fn save_to(&mut self, p: PathBuf) {
        match std::fs::write(&p, &self.text) {
            Ok(()) => {
                self.file_name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| DEFAULT_FILE.into());
                self.messages.push((Severity::Warning, format!("saved {}", p.display())));
                self.path = Some(p);
                self.edited();
            }
            Err(e) => self.error(format!("{}: {e}", p.display())),
        }
    }

    pub fn save(&mut self) {
        match self.path.clone() {
            Some(p) => self.save_to(p),
            None => self.save_as(),
        }
    }

    pub fn save_as(&mut self) {
        let name = self.file_name.clone();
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
        self.files.clear();
        self.file_selected = None;
        self.file_lines.clear();
        self.intervention_output.clear();
        self.offset = None;
        self.send(Tag::Start, Request::Start(p));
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
        match std::fs::write(p, data) {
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
    }

    fn on_answer(&mut self, tag: Tag, a: ApiResult) {
        match (tag, a) {
            (Tag::Load(g), a) => {
                if g != self.load_gen {
                    return;
                }
                match a {
                    Ok(Response::Project(p)) => {
                        self.project_ok = Some(p.ok);
                        self.diagnostics = p.diagnostics;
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
                self.files.clear();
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
            (Tag::Files, Ok(Response::Files(l))) => self.files = l,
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
            (Tag::Export(_, p), Ok(Response::Text(s))) | (Tag::Trace(p), Ok(Response::Text(s))) => {
                self.write_file(&p, s.as_bytes())
            }
            (Tag::Zip(p), Ok(Response::Zip { base64 })) => match base64_decode(&base64) {
                Ok(z) => self.write_file(&p, &z),
                Err(e) => self.error(e),
            },
            (Tag::Version, Ok(Response::Version(v))) => self.version = v,
            // the answers to the polling of a simulation that is gone
            (Tag::Plot | Tag::Log | Tag::Files | Tag::FileLines(_), Err(_)) => {}
            (_, Err(e)) => self.errors(e),
            (t, Ok(r)) => self.error(format!("unexpected answer to {t:?}: {r:?}")),
        }
    }

    /// The work of a frame that is not drawing: answers, the reload of
    /// an edited project, the polling of a running simulation
    pub fn tick(&mut self, ctx: &egui::Context) {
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
            let files = vec![ProjectFile { name: self.file_name.clone(), content: self.text.clone() }];
            self.send(Tag::Load(self.load_gen), Request::LoadProject { files });
        }
        if self.sim == Sim::Running && self.last_poll.is_none_or(|t| t.elapsed() >= POLL) {
            self.last_poll = Some(Instant::now());
            if !self.waiting(|t| *t == Tag::Progress) {
                self.send(Tag::Progress, Request::Progress);
            }
            self.refresh();
        }
        if self.is_busy() || self.sim == Sim::Running || self.sim == Sim::Starting {
            ctx.request_repaint_after(Duration::from_millis(50));
        }
    }

    /// The whole UI (eframe's `App::ui`, and the tests' harness)
    pub fn show(&mut self, ui: &mut egui::Ui) {
        self.tick(ui.ctx());
        if let Some(j) = self.jump_next.take() {
            self.jump = Some(j);
        }
        egui::Panel::top("menu").show(ui, |ui| self.menu(ui));
        egui::Panel::bottom("controls").show(ui, |ui| self.controls(ui));
        egui::Panel::left("editor").resizable(true).default_size(560.0).min_size(240.0).show(ui, |ui| {
            egui::Panel::bottom("diagnostics").resizable(true).default_size(130.0).show(ui, |ui| self.diagnostics_ui(ui));
            egui::CentralPanel::default().show(ui, |ui| self.editor_ui(ui));
        });
        egui::CentralPanel::default().show(ui, |ui| self.results(ui));
        if self.show_about {
            let mut open = true;
            egui::Window::new("About").open(&mut open).collapsible(false).show(ui.ctx(), |ui| {
                ui.label("Kappa GUI (egui)");
                ui.label(&self.version);
            });
            self.show_about = open;
        }
    }

    fn menu(&mut self, ui: &mut egui::Ui) {
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button("File", |ui| {
                if ui.button("New").clicked() {
                    self.text.clear();
                    self.path = None;
                    self.file_name = DEFAULT_FILE.into();
                    self.edited();
                    ui.close();
                }
                if ui.button("Open…").clicked() {
                    ui.close();
                    if let Some(p) = (self.open_dialog)() {
                        self.open(p);
                    }
                }
                if ui.button("Save").clicked() {
                    ui.close();
                    self.save();
                }
                if ui.button("Save as…").clicked() {
                    ui.close();
                    self.save_as();
                }
                ui.separator();
                if ui.button("Quit").clicked() {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
            ui.menu_button("Help", |ui| {
                if ui.button("About").clicked() {
                    self.show_about = true;
                    ui.close();
                }
            });
            ui.separator();
            let name = match &self.path {
                Some(p) => p.display().to_string(),
                None => format!("{} (not saved)", self.file_name),
            };
            ui.weak(name);
        });
    }

    fn editor_ui(&mut self, ui: &mut egui::Ui) {
        let label = ui.strong("Model");
        let out = editor::editor_ui(ui, &mut self.text, &self.file_name, &self.diagnostics, &mut self.jump, label.id);
        if out.changed {
            self.edited();
        }
        if out.selection.is_some() {
            self.selection = out.selection;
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
                        let (a, b) = editor::byte_range(&self.text, range);
                        jump = Some((editor::char_offset(&self.text, a), editor::char_offset(&self.text, b)));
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
        p.show(ui, move |pui| {
            for ((_, pts), (name, color)) in lines.into_iter().zip(names) {
                pui.line(egui_plot::Line::new(name, egui_plot::PlotPoints::from(pts)).color(color));
            }
        });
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
        if self.files.is_empty() {
            ui.weak("no output file ($PRINT ... > \"file\")");
            return;
        }
        let mut select = None;
        ui.horizontal_wrapped(|ui| {
            for f in &self.files {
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
    fn describe_located() {
        let d = Diagnostic {
            severity: Severity::Error,
            text: "missing '}'".into(),
            range: Some(kappa_gui_api::Range { file: "m.ka".into(), from_line: 1, from_chr: 15, to_line: 1, to_chr: 16 }),
        };
        assert_eq!(describe(&d), "[m.ka:1:16] missing '}'");
    }
}
