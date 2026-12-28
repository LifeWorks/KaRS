//! The messages between the GUI and the Kappa engine.
//!
//! One request type, one response type. The egui app (kappa-gui-app)
//! sends them in process to the engine thread (`EngineHandle::submit`);
//! the HTTP backend (`POST /api`, kappa-gui-server) takes and answers
//! them as JSON (`EngineHandle::call_json`), the engine in a Web Worker
//! takes them as JSON (step 15e), and so do the app's remote engines
//! (step 15f, [`EngineSpec`]).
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

/// KaSa's accuracy levels (`Public_data.accuracy_level`): the contact
/// map has Low and High (High is the reachability analysis' map, the
/// CLI's `--contact-map-accuracy-level high`); the influence map Low,
/// Medium and High
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Accuracy {
    #[default]
    Low,
    Medium,
    High,
    Full,
}

impl Accuracy {
    pub fn name(self) -> &'static str {
        match self {
            Accuracy::Low => "low",
            Accuracy::Medium => "medium",
            Accuracy::High => "high",
            Accuracy::Full => "full",
        }
    }
}

/// The kind of a site of the contact map (KaSa's `site_type`): a site
/// with internal states and bonds is two sites of the map, as in KaSa's
/// `contact.dot`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SiteKind {
    Internal,
    Binding,
    Counter,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CmSite {
    pub name: String,
    pub kind: SiteKind,
    /// the internal states (an internal site)
    pub states: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CmAgent {
    pub name: String,
    pub sites: Vec<CmSite>,
}

/// A site of a graph: (agent index, site index)
pub type SiteRef = (usize, usize);

/// The contact map (KaSa): its agents and sites in KaSa's order, its
/// possible bonds (each once), and KaSa's own `contact.dot` for it
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContactMap {
    pub accuracy: Accuracy,
    pub agents: Vec<CmAgent>,
    pub bonds: Vec<(SiteRef, SiteRef)>,
    /// what `KaSa --output-contact-map` writes (the same printer)
    pub dot: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ImNodeKind {
    Rule,
    Var,
}

/// A node of the influence map: a rule (its id, KaSa's numbering) or an
/// algebraic variable / observable
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImNode {
    pub kind: ImNodeKind,
    pub id: i64,
    /// KaSa's flattened id: rules first, then variables (the order of
    /// the nodes of the whole map)
    pub flat: i64,
    /// the label of KaSa's `influence.dot` (the rule's label, `_op` for
    /// a reverse rule; `id:rule` without label; the variable's name)
    pub label: String,
    pub range: Option<Range>,
}

/// An influence: `from` activates (`positive`) or inhibits `to`; `label`
/// is KaSa's `[i->j];...` (positions of agents, `j*` a side effect)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImEdge {
    pub from: usize,
    pub to: usize,
    pub positive: bool,
    pub label: String,
}

/// The influence map (KaSa), with KaSa's own `influence.dot` for it
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InfluenceMap {
    pub accuracy: Accuracy,
    /// the local map's origin (an index of `nodes`)
    pub origin: Option<usize>,
    pub nodes: Vec<ImNode>,
    pub edges: Vec<ImEdge>,
    pub dot: String,
}

/// The part of the influence map around a node (the old UI's
/// navigation: the KaSa agent's local influence map)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalInfluence {
    /// the node, as [`ImNode::flat`]
    pub origin: i64,
    /// at most this many influences after / before it (`None`: no limit)
    pub fwd: Option<i64>,
    pub bwd: Option<i64>,
    /// the radius ("Size Radius" of the old UI)
    pub total: i64,
}

/// A text panel: a title and its lines (constraints, polymers)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextPanel {
    pub title: String,
    pub lines: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SgSite {
    pub name: String,
    /// the internal state, if any
    pub state: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SgAgent {
    pub name: String,
    pub sites: Vec<SgSite>,
}

/// A species of a snapshot: how many, its agents and bonds, and its
/// Kappa text
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Species {
    pub count: i64,
    pub agents: Vec<SgAgent>,
    pub bonds: Vec<(SiteRef, SiteRef)>,
    pub kappa: String,
}

/// A snapshot of the simulation (`$SNAPSHOT`, the old UI's snapshot tab)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SnapshotView {
    pub name: String,
    pub event: i64,
    pub time: f64,
    pub species: Vec<Species>,
    pub tokens: Vec<(String, String)>,
    /// the whole snapshot as KaSim writes it (`.ka`)
    pub kappa: String,
}

/// The snapshot files KaSim writes, chosen by the name's suffix there
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SnapshotFormat {
    Kappa,
    Dot,
    Json,
}

/// A flux map (`$DIN`, the old UI's DIN tab)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DinView {
    pub name: String,
    /// "absolute", "relative" or "probability"
    pub kind: String,
    pub start: f64,
    pub end: f64,
    /// the rules (rows and columns of the matrix)
    pub rules: Vec<String>,
    pub hits: Vec<i64>,
    /// `fluxs[i][j]`: the flux of rule i on rule j
    pub fluxs: Vec<Vec<f64>>,
}

/// The flux map files KaSim writes, chosen by the name's suffix there
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DinFormat {
    Json,
    Dot,
    Html,
}

/// Which stories to compute (the old stories tab's "Compression level"
/// boxes: Causal = no compression, Weakly, Strongly; the old UI starts
/// with Weakly only)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoryOptions {
    pub causal: bool,
    pub weak: bool,
    pub strong: bool,
}

impl Default for StoryOptions {
    fn default() -> Self {
        StoryOptions { causal: false, weak: true, strong: false }
    }
}

/// The compression a story was computed with (`Story_json`'s
/// `current_compression_mode`)
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum StoryMode {
    Causal,
    Weak,
    Strong,
}

impl StoryMode {
    /// The old UI's name (`Kastor_client.print_compression_modes`)
    pub fn name(self) -> &'static str {
        match self {
            StoryMode::Causal => "CAUSAL",
            StoryMode::Weak => "WEAK",
            StoryMode::Strong => "STRONG",
        }
    }

    /// The part of KaStor's file names (`cflow_<tag>_<n>.dot`)
    pub fn file_tag(self) -> &'static str {
        match self {
            StoryMode::Causal => "none",
            StoryMode::Weak => "Weakly",
            StoryMode::Strong => "Strongly",
        }
    }
}

/// The kind of an event of a story (KaStor's node kinds)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StoryNodeKind {
    Init,
    Rule,
    Obs,
    Pert,
    /// a fictitious node (KaStor draws it invisible)
    Hidden,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoryNode {
    pub label: String,
    pub kind: StoryNodeKind,
}

/// `from` precedes `to` (causality), or, `conflict`, `from` must happen
/// after `to` (KaStor's dotted edges with a tee)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoryEdge {
    pub from: usize,
    pub to: usize,
    pub conflict: bool,
}

/// An observable hit a story explains (`Trace.Simulation_info`)
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StoryHit {
    pub id: i64,
    pub time: f64,
    pub event: i64,
}

/// A story: its graph (as KaStor's agent mode sends it) and the
/// observable hits it explains (one list per time KaStor found it)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Story {
    pub mode: StoryMode,
    /// KaStor's id (per compression mode)
    pub id: i64,
    pub hits: Vec<Vec<StoryHit>>,
    pub nodes: Vec<StoryNode>,
    pub edges: Vec<StoryEdge>,
    /// the name of KaStor's files for it without extension
    /// (`cflow_Weakly_0`): what [`Request::ExportStory`] exports
    pub file: Option<String>,
}

impl Story {
    /// How many observable hits it explains
    pub fn count(&self) -> usize {
        self.hits.iter().map(Vec::len).sum()
    }
}

/// The story computation of a project (the old stories tab)
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Stories {
    /// computing
    pub running: bool,
    /// KaStor's progress bar: done, of
    pub progress: Option<(i64, i64)>,
    /// the computation's log (its phases, then what KaStor printed)
    pub log: Vec<String>,
    /// the stories found, by mode, then in KaStor's order
    pub stories: Vec<Story>,
    pub options: Option<StoryOptions>,
}

/// The story files KaStor writes (`-format json` writes both)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StoryFormat {
    Dot,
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
    /// KaSa's contact map of the loaded project (the KaSa agent's
    /// `CONTACT_MAP`)
    ContactMap { accuracy: Accuracy },
    /// KaSa's influence map (`INFLUENCE_MAP`), the whole map or the part
    /// around a node
    InfluenceMap { accuracy: Accuracy, local: Option<LocalInfluence> },
    /// KaSa's refinement lemmas by domain, then the conditions of
    /// deadness of rules and agents (`CONSTRAINTS`,
    /// `CONDITIONALLY_DEAD_RULES`, `CONDITIONALLY_DEAD_AGENTS`; the old
    /// UI's "constraints" subtab)
    Constraints,
    /// The bonds that may form unbounded chains (`POLYMERS`; the old UI
    /// asks with High, High)
    Polymers { accuracy_cm: Accuracy, accuracy_scc: Accuracy },
    /// The names of the simulation's snapshots
    Snapshots,
    Snapshot { name: String },
    ExportSnapshot { name: String, format: SnapshotFormat },
    /// The names of the simulation's flux maps
    Dins,
    Din { name: String },
    ExportDin { name: String, format: DinFormat },
    /// Compute the stories of the simulation's trace (needs a simulation
    /// started with `store_trace`) in the background, as the old UI's
    /// KaStor worker (`Kastor_mpi` `CONFIG` then `RUN`); a computation
    /// running is replaced
    LaunchStories(StoryOptions),
    /// The state of the story computation
    Stories,
    /// One of KaStor's story files ([`Story::file`])
    ExportStory { file: String, format: StoryFormat },
    /// The editor's warnings "Rule ... may induce non weakly reversible
    /// events ..." of the loaded project (the KaSa agent's
    /// `NON_WEAKLY_REVERSIBLE_TRANSITIONS`; the old UI's preference "Show
    /// non weakly reversible transitions", off by default) (15f-egui)
    NonWeaklyReversible,
    /// Incremental analysis (17f, upstream's KaMoHa working sets and
    /// KaSa patches): replace the project's files, keeping the KaMoHa
    /// catalog (deleted, created, updated and moved files, as the old UI's
    /// `State_file`), make `chapter` the current chapter (the working set:
    /// its rules get the enable/disable checkboxes; `None`: no working
    /// set, `FileUpdateWS`), then `ProjectParse` with `force`. When only
    /// the current chapter changed since the last analysis and `force` is
    /// false, KaSa patches its analysis (`PATCH`) instead of starting a
    /// new one. Answers as [`Request::LoadProject`].
    UpdateProject { files: Vec<ProjectFile>, chapter: Option<String>, force: bool },
    /// The rules of the working set (`WORKING_SET_ELEMENTS`)
    WorkingSet,
    /// Enable or disable a rule of the working set (`RULE_ENABLE_OR_DISABLE`,
    /// the old editor's gutter checkboxes); answers the editor's KaSa
    /// warnings (dead rules and agents) of the new analysis
    SetRuleEnabled { id: i64, enabled: bool },
    /// Remove a rule of the working set from the analysis for good
    /// (KaSaIncremental's permanent removal; not offered by the agents);
    /// answers as [`Request::SetRuleEnabled`]
    RemoveRule { id: i64 },
    /// Start the static analysis again from the parsed project (the old
    /// editor's "restart KaSa", `ProjectParse` with `force`); answers as
    /// [`Request::SetRuleEnabled`]
    RestartAnalysis,
}

/// A rule of the working set (`Public_data.working_set_element`, 17f)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkingSetRule {
    /// the rule's working-set id (what `SetRuleEnabled` takes)
    pub id: i64,
    /// where the rule is (`None`: a rule without a location)
    pub range: Option<Range>,
    /// enabled, disabled, or `None`: removed from the analysis
    pub enabled: Option<bool>,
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
    ContactMap(ContactMap),
    InfluenceMap(InfluenceMap),
    /// `Constraints`, `Polymers`
    Panels(Vec<TextPanel>),
    /// `Snapshots`, `Dins`
    Names(Vec<String>),
    Snapshot(SnapshotView),
    Din(DinView),
    Stories(Stories),
    /// `NonWeaklyReversible`: warnings located in the model
    Diagnostics(Vec<Diagnostic>),
    /// `WorkingSet` (17f)
    WorkingSet(Vec<WorkingSetRule>),
}

/// Where a project's engine runs (15f-egui; the old UI's runtimes: its
/// web worker, a spawned `KappaSwitchman` over stdio, a REST server)
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum EngineSpec {
    /// In the app's process (a thread; in a browser, a Web Worker)
    #[default]
    InProcess,
    /// A `kappa-gui-server` (`POST <url>/api`, these requests as JSON):
    /// `url` is the server's address, e.g. `http://127.0.0.1:8080`
    Http { url: String },
    /// A `KappaSwitchman` process started by the app, spoken to over its
    /// stdin/stdout in the agents' protocol (the old Electron app's
    /// runtime); `command` is its path (empty: `KappaSwitchman` next to
    /// the app's executable, else on `PATH`)
    Agent { command: String },
}

impl EngineSpec {
    /// A short description, e.g. `remote server http://host:8080`
    pub fn label(&self) -> String {
        match self {
            EngineSpec::InProcess => "in process".into(),
            EngineSpec::Http { url } => format!("remote server {url}"),
            EngineSpec::Agent { command } if command.is_empty() => "KappaSwitchman agent".into(),
            EngineSpec::Agent { command } => format!("KappaSwitchman agent {command}"),
        }
    }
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
        let r = Request::Polymers { accuracy_cm: Accuracy::High, accuracy_scc: Accuracy::High };
        assert_eq!(serde_json::to_string(&r)?, r#"{"request":"Polymers","args":{"accuracy_cm":"High","accuracy_scc":"High"}}"#);
        let r = Request::LaunchStories(StoryOptions::default());
        assert_eq!(serde_json::to_string(&r)?, r#"{"request":"LaunchStories","args":{"causal":false,"weak":true,"strong":false}}"#);
        assert_eq!(serde_json::from_str::<Request>(&serde_json::to_string(&r)?)?, r);
        assert_eq!(serde_json::to_string(&Request::NonWeaklyReversible)?, r#"{"request":"NonWeaklyReversible"}"#);
        let e = EngineSpec::Http { url: "http://h:1".into() };
        assert_eq!(serde_json::to_string(&e)?, r#"{"Http":{"url":"http://h:1"}}"#);
        assert_eq!(serde_json::to_string(&EngineSpec::InProcess)?, r#""InProcess""#);
        Ok(())
    }
}
