//! The messages between the GUI and the Kappa engine.
//!
//! One request type, one response type. The egui app (kappa-gui-app)
//! sends them in process to the engine thread (`EngineHandle::submit`);
//! the HTTP backend (`POST /api`, kappa-gui-server) takes and answers
//! them as JSON (`EngineHandle::call_json`), and, later, an in-browser
//! engine compiled to wasm.
//! The engine side is kappa-gui-core (`Engine::handle`).
//!
//! This crate only depends on serde (it also builds for wasm32).

use serde::{Deserialize, Serialize};

/// A file of the project (the old UI's KaMoHa catalog): the files are
/// parsed in order, as `KaSim -i f1 -i f2 ...`
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectFile {
    pub name: String,
    pub content: String,
}

/// A range of a file, as `Loc.t`: lines from 1, characters from 0 (the
/// column of the first character of the line is 0); `to` is exclusive
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Range {
    pub file: String,
    pub from_line: i64,
    pub from_chr: i64,
    pub to_line: i64,
    pub to_chr: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Severity {
    Error,
    Warning,
}

/// An error or warning, with its location when it has one
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diagnostic {
    pub severity: Severity,
    pub text: String,
    pub range: Option<Range>,
}

/// `Api_types_t.simulation_parameter`: what `start` takes
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SimulationParameter {
    /// a plot line every `plot_period` time units
    pub plot_period: f64,
    /// a Kappa boolean expression, e.g. `[T] > 100` or `[E] > 10000`;
    /// the simulation pauses after the first event that makes it true
    pub pause_condition: String,
    /// `None`: the model's `%def: "seed"`, else a random seed
    pub seed: Option<i64>,
    pub store_trace: bool,
}

impl Default for SimulationParameter {
    fn default() -> Self {
        SimulationParameter { plot_period: 1.0, pause_condition: "[false]".into(), seed: None, store_trace: false }
    }
}

/// Which plot lines to return (`Api_types_t.plot_limit`): `offset` lines
/// from the start, at most `points` lines (both clamped to the plot)
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlotLimit {
    pub offset: Option<i64>,
    pub points: Option<i64>,
}

/// The plot exports done by the engine (svg is drawn by the app from
/// the plot it shows)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlotFormat {
    /// `Data.export_plot ~is_tsv:false`: the old UI's csv export, the
    /// outputs zip's `data.csv`
    Csv,
    /// `Data.export_plot ~is_tsv:true`
    Tsv,
    /// `Data.string_of_plot` (`write_plot`: the series newest first), the
    /// old UI's json export
    Json,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "request", content = "args")]
pub enum Request {
    /// Replace the project with these files, parse and compile it, and run
    /// KaSa's dead rule / dead agent analysis on it. A simulation, if any,
    /// is kept and goes on with the model it was started with (the KaSim
    /// agent's `SimulationLoad` replaces the parse state only); the new
    /// model is simulated from the next `Start`.
    LoadProject { files: Vec<ProjectFile> },
    /// Start a simulation of the loaded project (it runs in the
    /// background until the pause condition holds, or the model ends)
    Start(SimulationParameter),
    /// Run [`Request::Start`] to its pause, then answer (no background)
    RunToPause(SimulationParameter),
    /// Continue a paused simulation with a new pause condition
    Continue { pause_condition: String },
    Pause,
    /// Delete the simulation (the project stays loaded)
    Stop,
    Progress,
    Plot(PlotLimit),
    /// The simulation log (`Simulation_detail_log_message`)
    Log,
    /// Apply these effects to the paused simulation (the old UI's
    /// "Simulation Perturbation" box, the agent's `SimulationIntervention`,
    /// `Kappa_facade.perturbation`), e.g. `$ADD 10 A()` or
    /// `$PRINT 'AB' > "ab.txt"`; answers what the effects printed
    Intervention { text: String },
    /// The whole plot as a file (`Simulation_detail_plot` then the old
    /// UI's export)
    ExportPlot { format: PlotFormat },
    /// The names of the `$PRINT` files (`SimulationCatalogFileLine`)
    FileCatalog,
    /// The lines of one (`SimulationDetailFileLine`)
    FileLines { name: String },
    /// The outputs zip (`SimulationOutputsZip`, the old UI's "All outputs")
    OutputsZip,
    /// The stored trace (`SimulationTrace`, the old UI's "get trace"):
    /// needs a simulation started with `store_trace`
    Trace,
    Version,
}

/// The state of a simulation (`Api_types_t.simulation_progress`)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Progress {
    pub time: f64,
    pub time_percentage: Option<i64>,
    pub event: i64,
    pub event_percentage: Option<i64>,
    pub tracked_events: Option<i64>,
    pub is_running: bool,
    /// what the simulation produced so far (`simulation_info_output`)
    #[serde(default)]
    pub outputs: OutputCounts,
}

/// `Api_types_t.simulation_output`: how many plot lines, flux maps,
/// `$PRINT` files, snapshots, bytes of log
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutputCounts {
    pub plot: i64,
    pub dins: i64,
    pub files: i64,
    pub snapshots: i64,
    pub log: i64,
}

/// The plot: `legend[0]` is the time (`[T]`); each line of `series` has
/// one value per legend entry (`None`: not a finite number); oldest
/// line first
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Plot {
    pub legend: Vec<String>,
    pub series: Vec<Vec<Option<f64>>>,
}

/// The result of loading a project
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectStatus {
    /// parsed and compiled: a simulation can start
    pub ok: bool,
    /// the syntax errors (all of them), or the compilation error; for a
    /// model that compiles, KaSa's warnings (`Dead rule ...`, `Dead agent
    /// ...`, as the old UI's editor shows them)
    pub diagnostics: Vec<Diagnostic>,
    /// the observables (the plot legend without `[T]`)
    pub observables: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "response", content = "value")]
pub enum Response {
    Project(ProjectStatus),
    /// the seed of the started simulation
    Started { seed: i64 },
    /// `RunToPause`: the seed, then the state at the pause
    Ran { seed: i64, progress: Progress },
    Done,
    Progress(Progress),
    Plot(Plot),
    Log(String),
    /// `Intervention`: what the effects printed
    Intervention(String),
    /// a text file: `ExportPlot`, `Trace`
    Text(String),
    /// `FileCatalog`
    Files(Vec<String>),
    /// `FileLines`
    Lines(Vec<String>),
    /// `OutputsZip`: the zip file (`simulation_outputs.zip`), base64
    Zip { base64: String },
    Version(String),
}

/// A request that failed: the messages (with locations when the failure
/// is in the model text, e.g. a bad pause condition)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ApiError {
    pub messages: Vec<Diagnostic>,
}

impl ApiError {
    pub fn msg(text: impl Into<String>) -> ApiError {
        ApiError { messages: vec![Diagnostic { severity: Severity::Error, text: text.into(), range: None }] }
    }
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let texts: Vec<&str> = self.messages.iter().map(|m| m.text.as_str()).collect();
        write!(f, "{}", texts.join("; "))
    }
}

impl std::error::Error for ApiError {}

/// What every transport returns: `{"Ok": Response}` or `{"Err": ApiError}`
pub type ApiResult = Result<Response, ApiError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_json_shape() -> Result<(), serde_json::Error> {
        let r = Request::Start(SimulationParameter { seed: Some(1), ..SimulationParameter::default() });
        let s = serde_json::to_string(&r)?;
        assert_eq!(
            s,
            r#"{"request":"Start","args":{"plot_period":1.0,"pause_condition":"[false]","seed":1,"store_trace":false}}"#
        );
        assert_eq!(serde_json::from_str::<Request>(&s)?, r);
        assert_eq!(serde_json::to_string(&Request::Pause)?, r#"{"request":"Pause"}"#);
        let ok: ApiResult = Ok(Response::Started { seed: 3 });
        assert_eq!(serde_json::to_string(&ok)?, r#"{"Ok":{"response":"Started","value":{"seed":3}}}"#);
        let r = Request::ExportPlot { format: PlotFormat::Tsv };
        assert_eq!(serde_json::to_string(&r)?, r#"{"request":"ExportPlot","args":{"format":"Tsv"}}"#);
        let r = Request::Intervention { text: "$ADD 1 A()".into() };
        assert_eq!(serde_json::from_str::<Request>(&serde_json::to_string(&r)?)?, r);
        // a progress without outputs (15a) still decodes
        let p: Progress = serde_json::from_str(
            r#"{"time":1.0,"time_percentage":null,"event":3,"event_percentage":null,"tracked_events":null,"is_running":false}"#,
        )?;
        assert_eq!(p.outputs, OutputCounts::default());
        Ok(())
    }
}
