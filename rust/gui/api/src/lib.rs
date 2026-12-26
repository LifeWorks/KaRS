//! The messages between the GUI front end and the Kappa engine.
//!
//! One request type, one response type, serialised as JSON. The same
//! messages go through every transport: Tauri's `invoke` (the `kappa`
//! command of kappa-gui-tauri), the HTTP backend (`POST /api`,
//! kappa-gui-server), and, later, an in-browser engine compiled to wasm.
//! The engine side is kappa-gui-core (`Engine::handle`).
//!
//! This crate only depends on serde, so the Leptos front end (wasm32)
//! uses the same types as the engine.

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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "request", content = "args")]
pub enum Request {
    /// Replace the project with these files and parse + compile it. The
    /// simulation of the previous project, if any, is deleted.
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
    /// the syntax errors (all of them), or the compilation error;
    /// then the compiler's warnings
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
        Ok(())
    }
}
