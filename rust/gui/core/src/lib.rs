//! The engine of the GUI (Phase 15, docs/rust-rewrite/GUI.md).
//!
//! [`Engine`] answers the [`kappa_gui_api::Request`]s on top of the ported
//! agents' code, as the old UI's agents did:
//! - the project is a KaMoHa catalog (`kamoha::kfiles::Catalog`): its
//!   parse gives every syntax error of every file, with its location;
//! - the simulation is the KaSim agent's `Kappa_facade`
//!   (`kasim::agent::facade::Facade`): compile, start with a seed and a
//!   pause condition, run by CPU-time slices, pause, continue, plot.
//!
//! The engine is single-threaded (the port keeps OCaml's `Rc` sharing and
//! thread-local state): [`EngineHandle`] runs one on its own thread and
//! is what the Tauri shell and the HTTP backend share between requests.
//! While a simulation runs, that thread runs it slice by slice between
//! requests, as the agent's event loop does.

use kamoha::kfiles::{Catalog, Parsed, ParserEnv};
use kappa_gui_api::{
    ApiError, ApiResult, Diagnostic, Plot, PlotLimit, Progress, ProjectFile, ProjectStatus, Range, Request, Response,
    Severity, SimulationParameter,
};
use kasim::agent::facade::{Facade, RunTask};
use kasim::agent::proto::{Message, SimParam};
use kasim::outputs::Colors;
use kappa_terms::pattern::SharingLevel;

mod handle;
pub use handle::EngineHandle;

/// The stack of the engine thread: the CLI's (`KaSim` runs on a 1 GiB
/// stack: OCaml recursion on big mixtures is deep)
pub const ENGINE_STACK: usize = 1 << 30;

/// `Loc.t` as a [`Range`] (`None` for a dummy location)
pub fn range_of_loc(l: &kappa_ds::loc::Loc) -> Option<Range> {
    if l.is_dummy() {
        return None;
    }
    let (from, to) = (l.from(), l.to());
    Some(Range { file: l.file().to_string(), from_line: from.line, from_chr: from.chr, to_line: to.line, to_chr: to.chr })
}

fn error(text: String, range: Option<Range>) -> Diagnostic {
    Diagnostic { severity: Severity::Error, text, range }
}

fn of_messages(l: Vec<Message>) -> Vec<Diagnostic> {
    l.into_iter().map(|m| error(m.text, m.range.as_ref().and_then(range_of_loc))).collect()
}

fn api_error(l: Vec<Message>) -> ApiError {
    ApiError { messages: of_messages(l) }
}

/// One project and its simulation
pub struct Engine {
    catalog: Catalog,
    /// the parser's `Parsing.env`, kept from one parse to the next as in
    /// the KaMoHa process
    parser_env: ParserEnv,
    /// the compiled model, or why there is none (`None`: no project)
    model: Option<Result<Facade, Vec<Message>>>,
    /// the parameters of the simulation, if one was started (with the seed
    /// used)
    simulation: Option<SimulationParameter>,
    /// the running simulation's thread, paused between two slices
    task: Option<RunTask>,
    /// the global `Random` state and colour store of the KaSim agent
    colors: Colors,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine {
    pub fn new() -> Engine {
        let mut colors = Colors::new(0);
        // `Random.get_state ()` of a fresh OCaml process: the KaSim agent's
        // global state before any `Random.self_init`
        colors.random = ocaml_compat::random::State::ocaml_default();
        Engine {
            catalog: Catalog::create(),
            parser_env: ParserEnv::new(),
            model: None,
            simulation: None,
            task: None,
            colors,
        }
    }

    /// Whether a simulation runs (and [`Engine::step`] has work to do)
    pub fn is_running(&self) -> bool {
        self.task.is_some()
    }

    /// Run the running simulation for one slice (0.1 s of CPU time, the
    /// agent's `min_run_duration`); `false` once it paused or ended
    pub fn step(&mut self) -> bool {
        let (Some(task), Some(Ok(f))) = (&mut self.task, &mut self.model) else {
            self.task = None;
            return false;
        };
        if f.resume(task) {
            true
        } else {
            self.task = None;
            false
        }
    }

    /// Run the simulation until it pauses or ends
    pub fn run_until_paused(&mut self) {
        while self.step() {}
    }

    pub fn handle(&mut self, r: Request) -> ApiResult {
        match r {
            Request::LoadProject { files } => Ok(Response::Project(self.load(files))),
            Request::Start(p) => self.start(p).map(|seed| Response::Started { seed }),
            Request::RunToPause(p) => {
                let seed = self.start(p)?;
                self.run_until_paused();
                Ok(Response::Ran { seed, progress: self.progress()? })
            }
            Request::Continue { pause_condition } => {
                self.continue_(&pause_condition)?;
                Ok(Response::Done)
            }
            Request::Pause => {
                self.facade()?.pause();
                self.task = None;
                Ok(Response::Done)
            }
            Request::Stop => {
                self.stop();
                Ok(Response::Done)
            }
            Request::Progress => self.progress().map(Response::Progress),
            Request::Plot(l) => self.plot(l).map(Response::Plot),
            Request::Log => {
                let f = self.simulated()?;
                Ok(Response::Log(String::from_utf8_lossy(&f.sink.log.bytes).into_owned()))
            }
            Request::Version => Ok(Response::Version(format!(
                "kappa-gui-core {} (Kappa Simulator: {})",
                env!("CARGO_PKG_VERSION"),
                kasim::args::VERSION
            ))),
        }
    }

    /// `LoadProject`: KaMoHa's `project_parse`, then the agent's
    /// `simulation_load` (`Kappa_facade.parse`, with the old UI's
    /// `Compatible_patterns` sharing and no variable overwrite)
    pub fn load(&mut self, files: Vec<ProjectFile>) -> ProjectStatus {
        self.stop();
        self.model = None;
        self.catalog = Catalog::create();
        let mut diagnostics = Vec::new();
        for (i, f) in files.into_iter().enumerate() {
            if let Err(e) = self.catalog.file_create(i as i64, &f.name, f.content) {
                diagnostics.push(error(e, None));
            }
        }
        if !diagnostics.is_empty() {
            self.model = Some(Err(Vec::new()));
            return ProjectStatus { ok: false, diagnostics, observables: Vec::new() };
        }
        let ast = match self.catalog.parse(&mut self.parser_env) {
            Parsed::Ok(ast) => ast,
            Parsed::Errors(l) => {
                let diagnostics: Vec<Diagnostic> =
                    l.into_iter().map(|(text, loc)| error(text, loc.as_ref().and_then(range_of_loc))).collect();
                self.model = Some(Err(Vec::new()));
                return ProjectStatus { ok: false, diagnostics, observables: Vec::new() };
            }
            Parsed::Exn(e) => {
                self.model = Some(Err(Vec::new()));
                return ProjectStatus { ok: false, diagnostics: vec![error(e, None)], observables: Vec::new() };
            }
        };
        match Facade::parse(SharingLevel::CompatiblePatterns, (*ast).clone(), &[]) {
            Ok(f) => {
                let observables = f.sink.legend.iter().skip(1).cloned().collect();
                self.model = Some(Ok(f));
                ProjectStatus { ok: true, diagnostics: Vec::new(), observables }
            }
            Err(l) => {
                let diagnostics = of_messages(l.clone());
                self.model = Some(Err(l));
                ProjectStatus { ok: false, diagnostics, observables: Vec::new() }
            }
        }
    }

    fn facade(&mut self) -> Result<&mut Facade, ApiError> {
        match &mut self.model {
            None => Err(ApiError::msg("No project loaded")),
            Some(Err(l)) if l.is_empty() => Err(ApiError::msg("The project has errors")),
            Some(Err(l)) => Err(api_error(l.clone())),
            Some(Ok(f)) => Ok(f),
        }
    }

    /// The facade of the started simulation (`bind` of the agent)
    fn simulated(&mut self) -> Result<&mut Facade, ApiError> {
        if self.simulation.is_none() {
            return Err(ApiError::msg("No simulation available"));
        }
        self.facade()
    }

    /// `simulation_start`: the seed
    fn start(&mut self, p: SimulationParameter) -> Result<i64, ApiError> {
        if self.simulation.is_some() {
            return Err(ApiError::msg("A simulation already exists"));
        }
        let sp = SimParam {
            plot_period: p.plot_period,
            pause_condition: p.pause_condition.clone(),
            seed: p.seed,
            store_trace: p.store_trace,
        };
        let colors = &mut self.colors;
        let f = match &mut self.model {
            None => return Err(ApiError::msg("No project loaded")),
            Some(Err(l)) if l.is_empty() => return Err(ApiError::msg("The project has errors")),
            Some(Err(l)) => return Err(api_error(l.clone())),
            Some(Ok(f)) => f,
        };
        let (r, task) = f.start(&sp, colors);
        let seed = r.map_err(api_error)?;
        self.task = task;
        self.simulation = Some(SimulationParameter { seed: Some(seed), ..p });
        Ok(seed)
    }

    fn continue_(&mut self, pause_condition: &str) -> Result<(), ApiError> {
        if self.task.is_some() {
            return Ok(());
        }
        let f = self.simulated()?;
        let (r, task) = f.continue_(pause_condition);
        r.map_err(api_error)?;
        self.task = task;
        Ok(())
    }

    /// `simulation_delete`: the simulation is finalised and dropped
    fn stop(&mut self) {
        self.task = None;
        if self.simulation.take().is_some() {
            if let Some(Ok(f)) = &mut self.model {
                f.pause();
                let _ = f.stop();
            }
        }
    }

    fn progress(&mut self) -> Result<Progress, ApiError> {
        let running = self.task.is_some();
        let f = self.simulated()?;
        let json = f.progress().map_err(api_error)?;
        let v: serde_json::Value =
            serde_json::from_str(&json).map_err(|e| ApiError::msg(format!("bad progress {json}: {e}")))?;
        let int = |k: &str| v.get(k).and_then(serde_json::Value::as_i64);
        Ok(Progress {
            time: v.get("simulation_progress_time").and_then(serde_json::Value::as_f64).unwrap_or(f64::NAN),
            time_percentage: int("simulation_progress_time_percentage"),
            event: int("simulation_progress_event").unwrap_or(0),
            event_percentage: int("simulation_progress_event_percentage"),
            tracked_events: int("simulation_progress_tracked_events"),
            is_running: running,
        })
    }

    /// `Simulation_detail_plot` with the agent's clamping of the limit
    fn plot(&mut self, l: PlotLimit) -> Result<Plot, ApiError> {
        let f = self.simulated()?;
        f.outputs().map_err(api_error)?;
        let s = &f.sink.series;
        let size = s.len() as i64;
        let (start, len) = match (l.offset, l.points) {
            (None, None) => (0, size),
            (Some(o), None) => {
                let o = o.clamp(0, size);
                (o, size - o)
            }
            (None, Some(nb)) => {
                let nb = nb.clamp(0, size);
                (size - nb, nb)
            }
            (Some(o), Some(nb)) => {
                let o = o.clamp(0, size);
                (o, nb.clamp(0, size - o))
            }
        };
        Ok(Plot { legend: f.sink.legend.clone(), series: s[start as usize..(start + len) as usize].to_vec() })
    }
}
