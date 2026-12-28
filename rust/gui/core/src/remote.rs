//! Remote engines (step 15f, docs/rust-rewrite/GUI.md §13): the
//! [`Backend`]s of an [`crate::EngineHandle`] whose engine is not in the
//! app's process, as the old UI's runtimes (`gui/state/state_runtime.ml`):
//!
//! - [`Http`]: a `kappa-gui-server` (`POST <url>/api`): every request is
//!   sent as its JSON and answered by the server's own engine, so
//!   everything works as in process (the server's simulation runs on the
//!   server between requests);
//! - [`Agent`]: a `KappaSwitchman` started by the app and spoken to over
//!   its stdin/stdout in the agents' protocol (`[id, ["Request", ...]]`
//!   and `[id, ["Ok", value, 200]]` or `[id, ["Error", messages, 400]]`,
//!   each message ended by `\x1e`; `core/api/switchman_client.ml`), as the
//!   old Electron app ran its simulations (`runtime_processes.ml`). The
//!   project (KaMoHa), its compilation and simulation (KaSim agent) and
//!   the editor's KaSa warnings (KaSa agent) are the switchman's. What the
//!   agents' protocol does not carry is computed in the app's process on
//!   the same model: the observables before a simulation starts, the
//!   static-analysis views (they need KaSa's DOT files), the stories (the
//!   old app's separate KaStor process: here KaStor in process on the
//!   switchman's trace) and the plot exports (from its plot). The
//!   snapshot and flux map views are not available (the protocol carries
//!   them as JSON that the port has no reader for; their JSON export is).

use crate::{stories, views, Backend};
use kamoha::kfiles::{Catalog, Parsed, ParserEnv};
use kappa_gui_api::{
    ApiError, ApiResult, DinFormat, Diagnostic, OutputCounts, Plot, PlotFormat, PlotLimit, Progress, ProjectFile,
    ProjectStatus, Range, Request, Response, Severity, SimulationParameter, SnapshotFormat,
};
use std::io::{Read, Write};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

// ---------------------------------------------------------------- HTTP

/// A `kappa-gui-server` at `url` (`.../api` is added when missing)
pub struct Http {
    agent: ureq::Agent,
    url: String,
}

impl Http {
    pub fn new(url: &str) -> std::io::Result<Http> {
        let url = url.trim().trim_end_matches('/');
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            return Err(std::io::Error::other(format!("not an http(s) URL: {url:?}")));
        }
        let url = if url.ends_with("/api") { url.to_string() } else { format!("{url}/api") };
        let agent: ureq::Agent =
            ureq::Agent::config_builder().timeout_connect(Some(Duration::from_secs(10))).build().into();
        Ok(Http { agent, url })
    }

    /// One request as JSON, its answer as JSON
    pub fn call(&self, r: &Request) -> ApiResult {
        let body = serde_json::to_string(r).map_err(|e| ApiError::msg(format!("bad request: {e}")))?;
        let fail = |e: String| ApiError::msg(format!("{}: {e}", self.url));
        let mut resp = self
            .agent
            .post(&self.url)
            .header("Content-Type", "application/json")
            .send(body.as_str())
            .map_err(|e| fail(e.to_string()))?;
        let text = resp.body_mut().with_config().limit(u64::MAX).read_to_string().map_err(|e| fail(e.to_string()))?;
        serde_json::from_str::<ApiResult>(&text).map_err(|e| fail(format!("bad answer: {e}")))?
    }
}

impl Backend for Http {
    fn handle(&mut self, r: Request) -> ApiResult {
        match r {
            Request::Version => match self.call(&Request::Version)? {
                Response::Version(v) => Ok(Response::Version(format!("{v} (remote server {})", self.url))),
                r => Ok(r),
            },
            r => self.call(&r),
        }
    }
}

// ---------------------------------------------------------------- the agent

/// `KappaSwitchman` next to the running executable, else the command
/// `KappaSwitchman` (found on `PATH`)
pub fn default_switchman() -> std::path::PathBuf {
    let name = if cfg!(windows) { "KappaSwitchman.exe" } else { "KappaSwitchman" };
    std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|d| d.join(name)))
        .filter(|p| p.is_file())
        .unwrap_or_else(|| std::path::PathBuf::from(name))
}

/// The message delimiter of the agents (`Tools.default_message_delimter`)
const DELIMITER: u8 = 0x1e;

/// A `KappaSwitchman` process and what the app computes itself
pub struct Agent {
    command: String,
    child: std::process::Child,
    stdin: Option<std::process::ChildStdin>,
    /// the messages read from its stdout
    rx: mpsc::Receiver<String>,
    /// what it wrote to its stderr (for the error when it ends)
    stderr: Arc<Mutex<Vec<u8>>>,
    next: i64,
    /// the files of the switchman's project (KaMoHa's catalog)
    files: Vec<ProjectFile>,
    /// a current chapter was set (`FileUpdateWS`, 17f)
    chapter_set: bool,
    /// the parsed project (for the views; `None`: it does not parse)
    ast: Option<kappa_grammar::ast::ParsingCompil>,
    /// the KaSa session of the views (made at the first view)
    kasa: Option<views::Kasa>,
    /// the simulation stores its trace (`None`: no simulation)
    store_trace: Option<bool>,
    stories: Option<stories::StoryJob>,
}

impl Drop for Agent {
    fn drop(&mut self) {
        // its stdin closed, the switchman ends and kills its agents
        self.stdin = None;
        for _ in 0..50 {
            if let Ok(Some(_)) = self.child.try_wait() {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn not_available(what: &str) -> ApiError {
    ApiError::msg(format!(
        "{what} is not available with a KappaSwitchman engine (the agents' protocol does not carry it): use the \
         in-process engine or a kappa-gui-server"
    ))
}

fn bad_answer(what: &str, e: impl std::fmt::Display) -> ApiError {
    ApiError::msg(format!("KappaSwitchman: bad answer to {what}: {e}"))
}

/// `[id,["Ok",value,200]]` or `[id,["Error",messages,400]]` (the
/// switchman's writer: no spaces): the id, whether it is `Ok`, the text
/// of the value or messages
pub fn split_answer(m: &str) -> Option<(i64, bool, &str)> {
    let rest = m.trim().strip_prefix('[')?;
    let comma = rest.find(',')?;
    let id: i64 = rest[..comma].trim().parse().ok()?;
    let rest = rest[comma + 1..].trim_start();
    let (ok, rest) = match rest.strip_prefix("[\"Ok\",") {
        Some(r) => (true, r),
        None => (false, rest.strip_prefix("[\"Error\",")?),
    };
    let rest = rest.trim_end().strip_suffix("]]")?;
    let comma = rest.rfind(',')?;
    rest[comma + 1..].trim().parse::<i64>().ok()?;
    Some((id, ok, &rest[..comma]))
}

/// `Result_util.message list` as diagnostics (`range`: `Loc.to_compact_yojson`)
pub fn messages_of_json(text: &str) -> ApiError {
    let v: serde_json::Value = match serde_json::from_str(text) {
        Ok(v) => v,
        Err(_) => return ApiError::msg(text.to_string()),
    };
    let l = v.as_array().cloned().unwrap_or_default();
    let messages = l
        .iter()
        .map(|m| {
            let severity = match m.get("severity").and_then(|s| s.as_str()) {
                Some("warning") => Severity::Warning,
                _ => Severity::Error,
            };
            let text = m.get("text").and_then(|t| t.as_str()).unwrap_or_default().to_string();
            let range = m.get("range").filter(|r| r.is_object()).map(|r| {
                let int = |k: &str| r.get(k).and_then(serde_json::Value::as_i64);
                let file = match r.get("file") {
                    Some(serde_json::Value::String(s)) => s.clone(),
                    Some(x) => x.to_string(),
                    None => String::new(),
                };
                let from_line = int("bline").unwrap_or(0);
                Range {
                    file,
                    from_line,
                    from_chr: int("bchr").unwrap_or(0),
                    to_line: int("eline").unwrap_or(from_line),
                    to_chr: int("echr").unwrap_or(0),
                }
            });
            Diagnostic { severity, text, range }
        })
        .collect();
    ApiError { messages }
}

/// A JSON text as the port's `Json` (for `kappa_kasa::public_data_json`)
fn ocaml_json(text: &str) -> Result<kappa_ds::json::Json, String> {
    let mut lb = kasim::agent::yojson::Lb::new(text.as_bytes());
    lb.read_json().map_err(|e| format!("{e:?}"))
}

/// The JSON of a string (as the agents write it)
fn jstr(s: &str) -> String {
    serde_json::Value::String(s.to_string()).to_string()
}

impl Agent {
    /// Start `command` (empty: [`default_switchman`])
    pub fn spawn(command: &str) -> std::io::Result<Agent> {
        let path = if command.trim().is_empty() { default_switchman() } else { std::path::PathBuf::from(command.trim()) };
        let mut child = std::process::Command::new(&path)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .map_err(|e| std::io::Error::new(e.kind(), format!("{}: {e}", path.display())))?;
        let stdin = child.stdin.take();
        let (tx, rx) = mpsc::channel();
        if let Some(mut out) = child.stdout.take() {
            std::thread::Builder::new().name("kappa-switchman-out".into()).spawn(move || {
                let mut buf = [0u8; 65536];
                let mut msg = Vec::new();
                loop {
                    match out.read(&mut buf) {
                        Ok(0) | Err(_) => return,
                        Ok(n) => {
                            for &c in &buf[..n] {
                                if c == DELIMITER {
                                    let m = String::from_utf8_lossy(&std::mem::take(&mut msg)).into_owned();
                                    if tx.send(m).is_err() {
                                        return;
                                    }
                                } else {
                                    msg.push(c);
                                }
                            }
                        }
                    }
                }
            })?;
        }
        let stderr = Arc::new(Mutex::new(Vec::new()));
        if let Some(mut err) = child.stderr.take() {
            let keep = stderr.clone();
            std::thread::Builder::new().name("kappa-switchman-err".into()).spawn(move || {
                let mut buf = [0u8; 4096];
                while let Ok(n) = err.read(&mut buf) {
                    if n == 0 {
                        return;
                    }
                    if let Ok(mut k) = keep.lock() {
                        k.extend_from_slice(&buf[..n]);
                        let len = k.len();
                        if len > 8192 {
                            k.drain(..len - 8192);
                        }
                    }
                }
            })?;
        }
        Ok(Agent {
            command: path.display().to_string(),
            child,
            stdin,
            rx,
            stderr,
            next: 0,
            files: Vec::new(),
            chapter_set: false,
            ast: None,
            kasa: None,
            store_trace: None,
            stories: None,
        })
    }

    /// Why the switchman is gone (its status and the end of its stderr)
    fn gone(&mut self) -> ApiError {
        let status = match self.child.try_wait() {
            Ok(Some(s)) => format!(" ({s})"),
            _ => String::new(),
        };
        let err = self.stderr.lock().map(|e| String::from_utf8_lossy(&e).trim().to_string()).unwrap_or_default();
        let err = if err.is_empty() { String::new() } else { format!(": {err}") };
        ApiError::msg(format!("KappaSwitchman ended{status}{err}"))
    }

    /// One request (`["Name",args...]`): the text of its `Ok` value
    fn call(&mut self, request: &str) -> Result<String, ApiError> {
        let id = self.next;
        self.next += 1;
        let mut msg = format!("[{id},{request}]").into_bytes();
        msg.push(DELIMITER);
        let written = match &mut self.stdin {
            Some(i) => i.write_all(&msg).and_then(|()| i.flush()).is_ok(),
            None => false,
        };
        if !written {
            return Err(self.gone());
        }
        loop {
            let Ok(m) = self.rx.recv() else { return Err(self.gone()) };
            match split_answer(&m) {
                Some((i, true, v)) if i == id => return Ok(v.to_string()),
                Some((i, false, e)) if i == id => return Err(messages_of_json(e)),
                // an answer to an older request (none is left waiting)
                Some(_) => {}
                None => return Err(ApiError::msg(format!("KappaSwitchman: bad message {m}"))),
            }
        }
    }

    /// [`Agent::call`] with the value decoded
    fn call_json<T: serde::de::DeserializeOwned>(&mut self, request: &str, what: &str) -> Result<T, ApiError> {
        let v = self.call(request)?;
        serde_json::from_str(&v).map_err(|e| bad_answer(what, e))
    }

    fn kasa(&mut self) -> Result<&mut views::Kasa, ApiError> {
        if self.kasa.is_none() {
            let Some(ast) = self.ast.clone() else { return Err(ApiError::msg("The project has errors")) };
            self.kasa = Some(views::Kasa::new(ast));
        }
        self.kasa.as_mut().ok_or_else(|| ApiError::msg("Parse not done"))
    }

    /// KaMoHa's files replaced, `ProjectParse` (which loads the model in
    /// the KaSim agent and KaSa), the KaSa agent's dead rules and agents;
    /// the observables from the model compiled here
    fn load(&mut self, files: Vec<ProjectFile>) -> Result<ProjectStatus, ApiError> {
        self.ast = None;
        self.kasa = None;
        let failed = |diagnostics| ProjectStatus { ok: false, diagnostics, observables: Vec::new() };
        for f in std::mem::take(&mut self.files) {
            // a file the catalog no longer has is no error here
            let _ = self.call(&format!("[\"FileDelete\",{}]", jstr(&f.name)));
        }
        if std::mem::take(&mut self.chapter_set) {
            let _ = self.call("[\"FileUpdateWS\",null]");
        }
        let mut diagnostics = Vec::new();
        for (i, f) in files.iter().enumerate() {
            match self.call(&format!("[\"FileCreate\",{i},{},{}]", jstr(&f.name), jstr(&f.content))) {
                Ok(_) => self.files.push(f.clone()),
                Err(e) => diagnostics.extend(e.messages),
            }
        }
        if !diagnostics.is_empty() {
            return Ok(failed(diagnostics));
        }
        self.parse_and_warn(files, false)
    }

    /// `UpdateProject` (17f): the old UI's `State_file` through the
    /// switchman (`FileDelete`, `FileMove`, `FileCreate`, `FileUpdate`,
    /// `FileUpdateWS`), then `ProjectParse` with `force` (the switchman
    /// patches KaSa's analysis when only the current chapter changed)
    fn update(&mut self, files: Vec<ProjectFile>, chapter: Option<String>, force: bool) -> Result<ProjectStatus, ApiError> {
        self.ast = None;
        self.kasa = None;
        let failed = |diagnostics| ProjectStatus { ok: false, diagnostics, observables: Vec::new() };
        let mut diagnostics = Vec::new();
        for f in std::mem::take(&mut self.files) {
            if !files.iter().any(|g| g.name == f.name) {
                if let Err(e) = self.call(&format!("[\"FileDelete\",{}]", jstr(&f.name))) {
                    diagnostics.extend(e.messages);
                }
            } else {
                self.files.push(f);
            }
        }
        for (i, f) in files.iter().enumerate() {
            let r = match self.files.iter().position(|g| g.name == f.name) {
                None => self.call(&format!("[\"FileCreate\",{i},{},{}]", jstr(&f.name), jstr(&f.content))).map(|_| ()),
                Some(k) => {
                    let mut r = self.call(&format!("[\"FileMove\",{i},{}]", jstr(&f.name))).map(|_| ());
                    if r.is_ok() && self.files[k].content != f.content {
                        r = self.call(&format!("[\"FileUpdate\",{},{}]", jstr(&f.name), jstr(&f.content))).map(|_| ());
                    }
                    self.files.remove(k);
                    r
                }
            };
            match r {
                Ok(()) => self.files.push(f.clone()),
                Err(e) => diagnostics.extend(e.messages),
            }
        }
        let ws = match &chapter {
            Some(c) => jstr(c),
            None => "null".into(),
        };
        match self.call(&format!("[\"FileUpdateWS\",{ws}]")) {
            Ok(_) => self.chapter_set = chapter.is_some(),
            Err(e) => diagnostics.extend(e.messages),
        }
        if !diagnostics.is_empty() {
            return Ok(failed(diagnostics));
        }
        self.parse_and_warn(files, force)
    }

    /// The `ProjectParse` of [`Agent::load`] and [`Agent::update`], then
    /// the KaSa agent's dead rules and agents
    fn parse_and_warn(&mut self, files: Vec<ProjectFile>, force: bool) -> Result<ProjectStatus, ApiError> {
        let failed = |diagnostics| ProjectStatus { ok: false, diagnostics, observables: Vec::new() };
        let sharing = kappa_terms::pattern::SharingLevel::CompatiblePatterns.to_json().to_compact_string();
        if let Err(e) = self.call(&format!("[\"ProjectParse\",{sharing},[],{force}]")) {
            return Ok(failed(e.messages));
        }
        let mut diagnostics = self.dead_warnings()?;
        // the observables: the model parsed and compiled here as well
        let mut catalog = Catalog::create();
        for (i, f) in files.into_iter().enumerate() {
            let _ = catalog.file_create(i as i64, &f.name, f.content);
        }
        let mut observables = Vec::new();
        if let Parsed::Ok(ast, _) = catalog.parse(&mut ParserEnv::new(), false) {
            let ast = (*ast).clone();
            if let Ok(f) = kasim::agent::facade::Facade::parse(
                kappa_terms::pattern::SharingLevel::CompatiblePatterns,
                ast.clone(),
                &[],
            ) {
                observables = f.sink.legend.iter().skip(1).cloned().collect();
            }
            self.ast = Some(ast);
        } else {
            diagnostics.push(Diagnostic {
                severity: Severity::Warning,
                text: "the app could not parse the project itself (no observables, no static analysis views)".into(),
                range: None,
            });
        }
        Ok(ProjectStatus { ok: true, diagnostics, observables })
    }

    /// The editor's warnings of the KaSa agent's `DEAD_RULES` and
    /// `DEAD_AGENTS`
    fn dead_warnings(&mut self) -> Result<Vec<Diagnostic>, ApiError> {
        Ok(match (self.call("[\"DEAD_RULES\"]"), self.call("[\"DEAD_AGENTS\"]")) {
            (Ok(r), Ok(a)) => {
                let rules = ocaml_json(&r).and_then(|j| kappa_kasa::public_data_json::dead_rules_of_json(&j).map_err(|e| format!("{e:?}")));
                let agents = ocaml_json(&a).and_then(|j| kappa_kasa::public_data_json::json_to_dead_agents(&j).map_err(|e| format!("{e:?}")));
                match (rules, agents) {
                    (Ok(r), Ok(a)) => crate::dead_warnings(&r, &a),
                    (Err(e), _) | (_, Err(e)) => return Err(bad_answer("DEAD_RULES/DEAD_AGENTS", e)),
                }
            }
            (Err(e), _) | (_, Err(e)) => e.messages.into_iter().map(|m| Diagnostic { severity: Severity::Warning, ..m }).collect(),
        })
    }

    fn start(&mut self, p: &SimulationParameter) -> Result<i64, ApiError> {
        let sp = kasim::agent::proto::SimParam {
            plot_period: p.plot_period,
            pause_condition: p.pause_condition.clone(),
            seed: p.seed,
            store_trace: p.store_trace,
        };
        let w = kasim::agent::proto::simulation_parameter(&sp).map_err(ApiError::msg)?;
        let v: serde_json::Value = self.call_json(&format!("[\"SimulationStart\",{w}]"), "SimulationStart")?;
        let seed = v
            .get("simulation_artifact_simulation_seed")
            .and_then(serde_json::Value::as_i64)
            .ok_or_else(|| bad_answer("SimulationStart", &v))?;
        self.store_trace = Some(p.store_trace);
        self.stories = None;
        Ok(seed)
    }

    fn progress(&mut self) -> Result<Progress, ApiError> {
        let v: serde_json::Value = self.call_json("[\"SimulationInfo\"]", "SimulationInfo")?;
        let p = &v["simulation_info_progress"];
        let o = &v["simulation_info_output"];
        let int = |j: &serde_json::Value, k: &str| j.get(k).and_then(serde_json::Value::as_i64);
        Ok(Progress {
            time: p.get("simulation_progress_time").and_then(serde_json::Value::as_f64).unwrap_or(f64::NAN),
            time_percentage: int(p, "simulation_progress_time_percentage"),
            event: int(p, "simulation_progress_event").unwrap_or(0),
            event_percentage: int(p, "simulation_progress_event_percentage"),
            tracked_events: int(p, "simulation_progress_tracked_events"),
            is_running: p.get("simulation_progress_is_running").and_then(serde_json::Value::as_bool).unwrap_or(false),
            outputs: OutputCounts {
                plot: int(o, "simulation_output_plot").unwrap_or(0),
                dins: int(o, "simulation_output_dins").unwrap_or(0),
                files: int(o, "simulation_output_file_lines").unwrap_or(0),
                snapshots: int(o, "simulation_output_snapshots").unwrap_or(0),
                log: int(o, "simulation_output_log_messages").unwrap_or(0),
            },
        })
    }

    /// `SimulationDetailPlot` (its series newest first, as `Data.write_plot`)
    fn plot(&mut self, l: PlotLimit) -> Result<Plot, ApiError> {
        let int = |x: Option<i64>| x.map_or_else(|| "null".to_string(), |i| i.to_string());
        let r = format!("[\"SimulationDetailPlot\",{{\"offset\":{},\"nb_points\":{}}}]", int(l.offset), int(l.points));
        let mut p: Plot = self.call_json(&r, "SimulationDetailPlot")?;
        p.series.reverse();
        Ok(p)
    }

    fn strings(&mut self, request: &str) -> Result<Vec<String>, ApiError> {
        self.call_json(request, request)
    }
}

impl Backend for Agent {
    fn handle(&mut self, r: Request) -> ApiResult {
        match r {
            Request::LoadProject { files } => self.load(files).map(Response::Project),
            Request::Start(p) => self.start(&p).map(|seed| Response::Started { seed }),
            Request::RunToPause(p) => {
                let seed = self.start(&p)?;
                loop {
                    let progress = self.progress()?;
                    if !progress.is_running {
                        return Ok(Response::Ran { seed, progress });
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
            Request::Continue { pause_condition } => {
                self.call(&format!("[\"SimulationContinue\",{}]", jstr(&pause_condition)))?;
                Ok(Response::Done)
            }
            Request::Pause => {
                self.call("[\"SimulationPause\"]")?;
                Ok(Response::Done)
            }
            Request::Stop => {
                self.call("[\"SimulationDelete\"]")?;
                self.store_trace = None;
                Ok(Response::Done)
            }
            Request::Progress => self.progress().map(Response::Progress),
            Request::Plot(l) => self.plot(l).map(Response::Plot),
            Request::Log => self.call_json("[\"SimulationDetailLogMessage\"]", "SimulationDetailLogMessage").map(Response::Log),
            Request::Intervention { text } => self
                .call_json(&format!("[\"SimulationIntervention\",{}]", jstr(&text)), "SimulationIntervention")
                .map(Response::Intervention),
            Request::ExportPlot { format } => {
                let p = self.plot(PlotLimit::default())?;
                Ok(Response::Text(match format {
                    PlotFormat::Csv => views::text_of(&crate::outputs::export_plot(&p.legend, &p.series, false)),
                    PlotFormat::Tsv => views::text_of(&crate::outputs::export_plot(&p.legend, &p.series, true)),
                    PlotFormat::Json => crate::outputs::write_plot(&p.legend, &p.series),
                }))
            }
            Request::FileCatalog => self.strings("[\"SimulationCatalogFileLine\"]").map(Response::Files),
            Request::FileLines { name } => self
                .call_json(&format!("[\"SimulationDetailFileLine\",{}]", jstr(&name)), "SimulationDetailFileLine")
                .map(Response::Lines),
            Request::OutputsZip => self
                .call_json("[\"SimulationOutputsZip\"]", "SimulationOutputsZip")
                .map(|base64| Response::Zip { base64 }),
            Request::Trace => self.call_json("[\"SimulationTrace\"]", "SimulationTrace").map(Response::Text),
            Request::Snapshots => {
                // newest first from the agent
                let mut l = self.strings("[\"SimulationCatalogSnapshot\"]")?;
                l.reverse();
                Ok(Response::Names(l))
            }
            Request::Dins => {
                let l = self.strings("[\"SimulationCatalogDIN\"]")?;
                let mut names: Vec<String> = Vec::new();
                for n in l.into_iter().rev() {
                    if !names.contains(&n) {
                        names.push(n);
                    }
                }
                Ok(Response::Names(names))
            }
            Request::ExportSnapshot { name, format: SnapshotFormat::Json } => {
                self.call(&format!("[\"SimulationDetailSnapshot\",{}]", jstr(&name))).map(Response::Text)
            }
            Request::ExportDin { name, format: DinFormat::Json } => {
                self.call(&format!("[\"SimulationDetailDIN\",{}]", jstr(&name))).map(Response::Text)
            }
            Request::Snapshot { .. } | Request::ExportSnapshot { .. } => Err(not_available("This snapshot view")),
            Request::Din { .. } | Request::ExportDin { .. } => Err(not_available("This flux map view")),
            Request::ContactMap { accuracy } => {
                self.kasa()?.run(|s| views::contact_map(accuracy, s)).map(Response::ContactMap)
            }
            Request::InfluenceMap { accuracy, local } => {
                self.kasa()?.run(|s| views::influence_map(accuracy, local, s)).map(Response::InfluenceMap)
            }
            Request::Constraints => self.kasa()?.run(views::constraints).map(Response::Panels),
            Request::Polymers { accuracy_cm, accuracy_scc } => {
                self.kasa()?.run(|s| views::polymers(accuracy_cm, accuracy_scc, s)).map(Response::Panels)
            }
            Request::UpdateProject { files, chapter, force } => self.update(files, chapter, force).map(Response::Project),
            Request::WorkingSet => {
                let v = self.call("[\"WORKING_SET_ELEMENTS\"]")?;
                let l = ocaml_json(&v)
                    .and_then(|j| kappa_kasa::public_data_json::working_set_elements_of_json(&j).map_err(|e| format!("{e:?}")))
                    .map_err(|e| bad_answer("WORKING_SET_ELEMENTS", e))?;
                Ok(Response::WorkingSet(
                    l.iter()
                        .map(|(id, loc, enabled)| kappa_gui_api::WorkingSetRule {
                            id: *id,
                            range: crate::range_of_loc(loc),
                            enabled: *enabled,
                        })
                        .collect(),
                ))
            }
            Request::SetRuleEnabled { id, enabled } => {
                self.call(&format!("[\"RULE_ENABLE_OR_DISABLE\",{id},{enabled}]"))?;
                // the views' KaSa session (made here) starts again
                self.kasa = None;
                Ok(Response::Diagnostics(self.dead_warnings()?))
            }
            Request::RemoveRule { .. } => Err(not_available("Removing a rule from the analysis")),
            Request::RestartAnalysis => {
                let sharing = kappa_terms::pattern::SharingLevel::CompatiblePatterns.to_json().to_compact_string();
                self.call(&format!("[\"ProjectParse\",{sharing},[],true]"))?;
                self.kasa = None;
                Ok(Response::Diagnostics(self.dead_warnings()?))
            }
            // computed here, on a new KaSa session of the parsed project:
            // the KaSa agent's `NON_WEAKLY_REVERSIBLE_TRANSITIONS` answers an
            // error once the dead rules were asked for (UB-169)
            Request::NonWeaklyReversible => {
                let l = self.kasa()?.separating_transitions()?;
                Ok(Response::Diagnostics(crate::non_weakly_reversible_warnings(&l)))
            }
            Request::LaunchStories(options) => {
                if self.stories.as_ref().is_some_and(stories::StoryJob::is_running) {
                    return Err(ApiError::msg("The stories are being computed"));
                }
                match self.store_trace {
                    None => return Err(ApiError::msg("No simulation available")),
                    Some(false) => {
                        return Err(ApiError::msg("The simulation does not store its trace (\"Store trace\" at start)"))
                    }
                    Some(true) => {}
                }
                let trace: String = self.call_json("[\"SimulationTrace\"]", "SimulationTrace")?;
                self.stories = Some(stories::StoryJob::launch(trace, options)?);
                Ok(Response::Done)
            }
            Request::Stories => Ok(Response::Stories(self.stories.as_ref().map(stories::StoryJob::state).unwrap_or_default())),
            Request::ExportStory { file, format } => match self.stories.as_ref().and_then(|j| j.file(&file, format)) {
                Some(t) => Ok(Response::Text(t)),
                None => Err(ApiError::msg(format!("story {file} not found"))),
            },
            Request::Version => Ok(Response::Version(format!(
                "kappa-gui-core {} (KappaSwitchman agent: {})",
                env!("CARGO_PKG_VERSION"),
                self.command
            ))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_of_the_switchman() -> Result<(), String> {
        assert_eq!(split_answer("[3,[\"Ok\",null,200]]"), Some((3, true, "null")));
        assert_eq!(split_answer("[12,[\"Ok\",{\"a\":[1,2]},200]]"), Some((12, true, "{\"a\":[1,2]}")));
        let e = "[0,[\"Error\",[{\"severity\":\"error\",\"text\":\"syntax error\",\"range\":{\"file\":\"m.ka\",\"bline\":2,\"bchr\":3,\"echr\":5}}],400]]";
        let Some((0, false, m)) = split_answer(e) else { return Err(e.to_string()) };
        let d = messages_of_json(m);
        assert_eq!(d.messages.len(), 1);
        assert_eq!(d.messages[0].text, "syntax error");
        assert_eq!(
            d.messages[0].range,
            Some(Range { file: "m.ka".into(), from_line: 2, from_chr: 3, to_line: 2, to_chr: 5 })
        );
        assert_eq!(split_answer("nonsense"), None);
        Ok(())
    }

    #[test]
    fn http_urls() {
        assert!(Http::new("ftp://x").is_err());
        assert_eq!(Http::new("http://h:8080/").map(|h| h.url).ok().as_deref(), Some("http://h:8080/api"));
        assert_eq!(Http::new("http://h/api").map(|h| h.url).ok().as_deref(), Some("http://h/api"));
    }
}
