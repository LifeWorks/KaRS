//! The engine of the GUI (Phase 15, docs/rust-rewrite/GUI.md).
//!
//! [`Engine`] answers the [`kappa_gui_api::Request`]s on top of the ported
//! agents' code, as the old UI's agents did:
//! - the project is a KaMoHa catalog (`kamoha::kfiles::Catalog`): its
//!   parse gives every syntax error of every file, with its location;
//! - the model and its simulation are the KaSim agent's `Kappa_facade`
//!   (`kasim::agent::facade::Facade`): compile, start with a seed and a
//!   pause condition, run by CPU-time slices, pause, continue,
//!   interventions, plot, outputs; the project and the simulation are
//!   held as the agent holds them (`parse_state` and `simulation`, two
//!   references to facades), so an edit does not touch a running
//!   simulation;
//! - the editor's warnings are the KaSa agent's dead rules and dead agents
//!   (`kasa::export_api`), worded as the old UI's editor words them.
//!
//! The engine is single-threaded (the port keeps OCaml's `Rc` sharing and
//! thread-local state): [`EngineHandle`] runs one on its own thread and
//! is what the egui app (in process, without waiting: `EngineHandle::submit`)
//! and the HTTP backend share between requests.
//! While a simulation runs, that thread runs it slice by slice between
//! requests, as the agent's event loop does. In a browser (`wasm32`,
//! step 15e) the thread is a Web Worker (`web.rs`), behind the same
//! `EngineHandle`.

use kamoha::kfiles::{Catalog, Parsed, ParserEnv};
use kappa_gui_api::{
    ApiError, ApiResult, DinFormat, Diagnostic, OutputCounts, Plot, PlotFormat, PlotLimit, Progress, ProjectFile,
    ProjectStatus, Range, Request, Response, Severity, SimulationParameter, SnapshotFormat,
};
use kasim::agent::facade::{Facade, RunTask};
use kasim::agent::proto::{Message, SimParam};
use kasim::outputs::Colors;
use kappa_terms::pattern::SharingLevel;
use std::cell::RefCell;
use std::rc::Rc;

#[cfg(not(target_arch = "wasm32"))]
mod handle;
#[cfg(not(target_arch = "wasm32"))]
pub mod remote;
pub mod outputs;
pub mod stories;
pub mod views;
#[cfg(target_arch = "wasm32")]
pub mod web;
#[cfg(not(target_arch = "wasm32"))]
pub use handle::{Backend, EngineHandle, Pending, Waker};
#[cfg(target_arch = "wasm32")]
pub use web::{EngineHandle, Pending, Waker};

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

/// A rule of the working set, for the app (17f)
fn working_set_rule(e: &kasa::incremental::WsElement) -> kappa_gui_api::WorkingSetRule {
    kappa_gui_api::WorkingSetRule { id: e.rule_ws_id, range: range_of_loc(&e.rule_ws_position), enabled: e.rule_ws_enabled }
}

fn error(text: String, range: Option<Range>) -> Diagnostic {
    Diagnostic { severity: Severity::Error, text, range }
}

fn warning(text: String, range: Option<Range>) -> Diagnostic {
    Diagnostic { severity: Severity::Warning, text, range }
}

fn of_messages(l: Vec<Message>) -> Vec<Diagnostic> {
    l.into_iter().map(|m| error(m.text, m.range.as_ref().and_then(range_of_loc))).collect()
}

fn api_error(l: Vec<Message>) -> ApiError {
    ApiError { messages: of_messages(l) }
}

/// The old UI's `Html_utility.string_of_rule`
fn string_of_rule(r: &kappa_kasa::public_data::Rule) -> String {
    if !r.rule_label.is_empty() {
        format!(" '{}'", r.rule_label)
    } else if !r.rule_ast.is_empty() {
        r.rule_ast.clone()
    } else {
        r.rule_id.to_string()
    }
}

/// The old UI's `Html_utility.string_of_agent`
fn string_of_agent(a: &kappa_kasa::public_data::AgentKind) -> String {
    if !a.agent_ast.is_empty() {
        a.agent_ast.clone()
    } else {
        a.agent_id.to_string()
    }
}

/// The KaSa warnings of the old UI's editor (`tab_editor.ml`,
/// `init_dead_rules` and `init_dead_agents`, both on by default): the KaSa
/// agent's `INIT` with the parsed project, then `DEAD_RULES` (a warning
/// "Dead rule ..." per rule that is not hidden, at the rule) and
/// `DEAD_AGENTS` (a warning "Dead agent ..." per position of the agent).
/// An analysis that fails is one warning with its message.
pub fn kasa_warnings(compil: kappa_grammar::ast::ParsingCompil) -> Vec<Diagnostic> {
    warnings_of(&mut views::Kasa::new(compil))
}

/// [`kasa_warnings`] on a KaSa session (which keeps its results for the
/// views of the project)
fn warnings_of(k: &mut views::Kasa) -> Vec<Diagnostic> {
    let r = k.run(|state| {
        let (state, rules) = kasa::export_api::get_dead_rules(state)?;
        let (state, agents) = kasa::export_api::get_dead_agents(state)?;
        Ok((state, (rules, agents)))
    });
    match r {
        Ok((rules, agents)) => dead_warnings(&rules, &agents),
        Err(e) => e.messages.into_iter().map(|m| warning(m.text, None)).collect(),
    }
}

/// The editor's warnings of KaSa's dead rules ("Dead rule ...", at each
/// rule that is not hidden) and dead agents ("Dead agent ...", at each
/// position of the agent)
pub fn dead_warnings(
    rules: &kappa_kasa::public_data::DeadRules,
    agents: &kappa_kasa::public_data::DeadAgents,
) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    for r in rules.iter().filter(|r| !r.rule_hidden) {
        out.push(warning(format!("Dead rule {}", string_of_rule(r)), range_of_loc(&r.rule_position)));
    }
    for a in agents {
        for (p, _) in &a.agent_position {
            out.push(warning(format!("Dead agent {}", string_of_agent(a)), range_of_loc(p)));
        }
    }
    out
}

/// The old UI's warnings of the non weakly reversible transitions
/// (`tab_editor.ml`, `init_non_weakly_reversible_transitions`): one per
/// rule that is not hidden, at the rule, "Rule ... may induce non weakly
/// reversible events in the following context(s): a -> b ..."
pub fn non_weakly_reversible_warnings(l: &kappa_kasa::public_data::SeparatingTransitions) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    for (rule, contexts) in l.iter().filter(|(r, _)| !r.rule_hidden) {
        let (plural, skip, tab) = if contexts.len() <= 1 { ("", "", " ") } else { ("s", "\n", "\t") };
        let name = if !rule.rule_label.is_empty() {
            format!(" '{}'", rule.rule_label)
        } else if !rule.rule_ast.is_empty() {
            rule.rule_ast.clone()
        } else {
            rule.rule_id.to_string()
        };
        let list: Vec<String> = contexts.iter().map(|(a, b)| format!("{tab}{a} -> {b} ")).collect();
        let text = format!(
            "Rule {name} may induce non weakly reversible events in the following context{plural}:{skip}{}",
            list.join(skip)
        );
        out.push(warning(text, range_of_loc(&rule.rule_position)));
    }
    out
}

type Shared = Rc<RefCell<Facade>>;

/// One project and its simulation
pub struct Engine {
    catalog: Catalog,
    /// the parser's `Parsing.env`, kept from one parse to the next as in
    /// the KaMoHa process
    parser_env: ParserEnv,
    /// the compiled project, or why there is none (`None`: no project):
    /// the agent's `parse_state`
    model: Option<Result<Shared, Vec<Message>>>,
    /// the simulation, if one was started (its parameters with the seed
    /// used, and its facade: the project's when it was started, which an
    /// edit does not change): the agent's `simulation`
    simulation: Option<(SimulationParameter, Shared)>,
    /// the running simulation's thread, paused between two slices
    task: Option<RunTask>,
    /// the global `Random` state and colour store of the KaSim agent
    colors: Colors,
    /// the KaSa session of the compiled project (the KaSa agent's)
    kasa: Option<views::Kasa>,
    /// the story computation of the simulation (the KaStor agent's)
    stories: Option<stories::StoryJob>,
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
            kasa: None,
            stories: None,
        }
    }

    /// Whether a simulation runs (and [`Engine::step`] has work to do)
    pub fn is_running(&self) -> bool {
        self.task.is_some()
    }

    /// Run the running simulation for one slice (0.1 s of CPU time, the
    /// agent's `min_run_duration`); `false` once it paused or ended
    pub fn step(&mut self) -> bool {
        let (Some(task), Some((_, f))) = (&mut self.task, &self.simulation) else {
            self.task = None;
            return false;
        };
        if f.borrow_mut().resume(task) {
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
                self.simulated()?.borrow_mut().pause();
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
                let f = self.detail()?;
                let f = f.borrow();
                Ok(Response::Log(views::text_of(&f.sink.log.bytes)))
            }
            Request::Intervention { text } => self.intervention(&text).map(Response::Intervention),
            Request::ExportPlot { format } => {
                let f = self.detail()?;
                let f = f.borrow();
                let (legend, series) = (&f.sink.legend, &f.sink.series);
                Ok(Response::Text(match format {
                    PlotFormat::Csv => views::text_of(&outputs::export_plot(legend, series, false)),
                    PlotFormat::Tsv => views::text_of(&outputs::export_plot(legend, series, true)),
                    PlotFormat::Json => outputs::write_plot(legend, series),
                }))
            }
            Request::FileCatalog => {
                let f = self.detail()?;
                let f = f.borrow();
                Ok(Response::Files(f.sink.files.keys().cloned().collect()))
            }
            Request::FileLines { name } => {
                let f = self.detail()?;
                let f = f.borrow();
                match f.sink.files.get(&name) {
                    Some(l) => Ok(Response::Lines(l.clone())),
                    None => Err(ApiError::msg(format!("id {name} not found"))),
                }
            }
            Request::OutputsZip => {
                let f = self.detail()?;
                let f = f.borrow();
                let z = outputs::outputs_zip(&f, &mut self.colors).map_err(ApiError::msg)?;
                Ok(Response::Zip { base64: kasim::agent::zip::base64(&z) })
            }
            Request::Trace => {
                let f = self.simulated()?;
                let f = f.borrow();
                match f.raw_trace() {
                    Ok(s) => Ok(Response::Text(s)),
                    Err(e) => Err(api_error(vec![kasim::agent::facade::catch_error(&e)])),
                }
            }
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
            Request::Snapshots => {
                let f = self.detail()?;
                let f = f.borrow();
                Ok(Response::Names(f.sink.snapshots.keys().cloned().collect()))
            }
            Request::Snapshot { name } => {
                let f = self.detail()?;
                let f = f.borrow();
                match f.sink.snapshots.get(&name) {
                    Some(s) => Ok(Response::Snapshot(views::snapshot(&name, s))),
                    None => Err(ApiError::msg(format!("snapshot {name} not found"))),
                }
            }
            Request::ExportSnapshot { name, format } => {
                let f = self.detail()?;
                let f = f.borrow();
                let Some(s) = f.sink.snapshots.get(&name) else {
                    return Err(ApiError::msg(format!("snapshot {name} not found")));
                };
                Ok(Response::Text(match format {
                    SnapshotFormat::Kappa => views::snapshot_kappa(s),
                    SnapshotFormat::Json => kasim::outputs::write_snapshot(s),
                    SnapshotFormat::Dot => {
                        let mut fm = ocaml_compat::format::Formatter::new();
                        kasim::outputs::print_dot_snapshot(&mut fm, &mut self.colors, None, s);
                        views::text_of(&fm.take_buffer())
                    }
                }))
            }
            Request::Dins => {
                let f = self.detail()?;
                let f = f.borrow();
                // a name once (KaSim's file of that name holds the last one)
                let mut names: Vec<String> = Vec::new();
                for (n, _) in &f.sink.dins {
                    if !names.contains(n) {
                        names.push(n.clone());
                    }
                }
                Ok(Response::Names(names))
            }
            Request::Din { name } => {
                let f = self.detail()?;
                let f = f.borrow();
                match f.sink.dins.iter().rev().find(|(n, _)| *n == name) {
                    Some((n, d)) => Ok(Response::Din(views::din(n, d))),
                    None => Err(ApiError::msg(format!("flux map {name} not found"))),
                }
            }
            Request::ExportDin { name, format } => {
                let f = self.detail()?;
                let f = f.borrow();
                let Some((_, d)) = f.sink.dins.iter().rev().find(|(n, _)| *n == name) else {
                    return Err(ApiError::msg(format!("flux map {name} not found")));
                };
                Ok(Response::Text(match format {
                    DinFormat::Json => kasim::outputs::write_din(&d.rules, &d.data, d.end),
                    DinFormat::Dot | DinFormat::Html => {
                        let mut fm = ocaml_compat::format::Formatter::new();
                        if format == DinFormat::Dot {
                            kasim::outputs::print_dot_din(&mut fm, None, &d.rules, &d.data);
                        } else {
                            kasim::outputs::print_html_din(&mut fm, &d.rules, &d.data, d.end);
                        }
                        fm.print_flush();
                        views::text_of(&fm.take_buffer())
                    }
                }))
            }
            Request::LaunchStories(options) => {
                if self.stories.as_ref().is_some_and(stories::StoryJob::is_running) {
                    return Err(ApiError::msg("The stories are being computed"));
                }
                let (p, f) = match &self.simulation {
                    Some((p, f)) => (p.clone(), f.clone()),
                    None => return Err(ApiError::msg("No simulation available")),
                };
                if !p.store_trace {
                    return Err(ApiError::msg("The simulation does not store its trace (\"Store trace\" at start)"));
                }
                let trace = f.borrow().raw_trace().map_err(|e| api_error(vec![kasim::agent::facade::catch_error(&e)]))?;
                self.stories = Some(stories::StoryJob::launch(trace, options)?);
                Ok(Response::Done)
            }
            Request::Stories => Ok(Response::Stories(self.stories.as_ref().map(stories::StoryJob::state).unwrap_or_default())),
            Request::ExportStory { file, format } => match self.stories.as_ref().and_then(|j| j.file(&file, format)) {
                Some(t) => Ok(Response::Text(t)),
                None => Err(ApiError::msg(format!("story {file} not found"))),
            },
            Request::UpdateProject { files, chapter, force } => Ok(Response::Project(self.update(files, chapter, force))),
            Request::WorkingSet => self
                .kasa()?
                .run(kasa::incremental::get_working_set_elements)
                .map(|l| Response::WorkingSet(l.iter().map(working_set_rule).collect())),
            Request::SetRuleEnabled { id, enabled } => self.toggle_rule(enabled, false, id),
            Request::RemoveRule { id } => self.toggle_rule(false, true, id),
            Request::RestartAnalysis => {
                let k = self.kasa()?;
                k.restart();
                Ok(Response::Diagnostics(warnings_of(k)))
            }
            // on a new KaSa session of the project (UB-169)
            Request::NonWeaklyReversible => {
                self.kasa()?.separating_transitions().map(|l| Response::Diagnostics(non_weakly_reversible_warnings(&l)))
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
    /// `Compatible_patterns` sharing and no variable overwrite) and KaSa's
    /// dead rules and agents. The simulation, if any, is kept.
    pub fn load(&mut self, files: Vec<ProjectFile>) -> ProjectStatus {
        self.model = None;
        self.kasa = None;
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
        let ast = match self.catalog.parse(&mut self.parser_env, false) {
            Parsed::Ok(ast, _) => ast,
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
                self.model = Some(Ok(Rc::new(RefCell::new(f))));
                let mut k = views::Kasa::new((*ast).clone());
                let diagnostics = warnings_of(&mut k);
                self.kasa = Some(k);
                ProjectStatus { ok: true, diagnostics, observables }
            }
            Err(l) => {
                let diagnostics = of_messages(l.clone());
                self.model = Some(Err(l));
                ProjectStatus { ok: false, diagnostics, observables: Vec::new() }
            }
        }
    }

    /// `UpdateProject` (17f): the old UI's `State_file` on the KaMoHa
    /// catalog (files deleted, moved, created, updated; the current
    /// chapter, `FileUpdateWS`), then the switchman's `project_parse`
    /// with `force`: a parse of the current chapter only (the catalog's
    /// patched AST) is patched into the KaSa session (`PATCH`) and the
    /// patched project's AST replaces KaMoHa's (`ProjectOverwriteAst`);
    /// any other parse starts a new KaSa session (`INIT`). The model
    /// simulated from the next `Start` is the whole project (KaSa's
    /// patched AST; the switchman loads the KaSim agent with the parse of
    /// the chapter alone, UB-168).
    pub fn update(&mut self, files: Vec<ProjectFile>, chapter: Option<String>, force: bool) -> ProjectStatus {
        let failed = |engine: &mut Engine, diagnostics: Vec<Diagnostic>| {
            engine.model = Some(Err(Vec::new()));
            engine.kasa = None;
            ProjectStatus { ok: false, diagnostics, observables: Vec::new() }
        };
        let mut diagnostics = Vec::new();
        let old: Vec<String> = self.catalog.catalog().into_iter().map(|i| i.id).collect();
        for id in old.iter().filter(|id| !files.iter().any(|f| &f.name == *id)) {
            if let Err(e) = self.catalog.file_delete(id) {
                diagnostics.push(error(e, None));
            }
        }
        for (i, f) in files.iter().enumerate() {
            let r = match self.catalog.file_get(&f.name) {
                Err(_) => self.catalog.file_create(i as i64, &f.name, f.content.clone()),
                Ok((c, p)) => {
                    let moved = if p != i as i64 { self.catalog.file_move(i as i64, &f.name) } else { Ok(()) };
                    if moved.is_ok() && c != f.content {
                        self.catalog.file_patch(&f.name, f.content.clone())
                    } else {
                        moved
                    }
                }
            };
            if let Err(e) = r {
                diagnostics.push(error(e, None));
            }
        }
        if let Err(e) = self.catalog.file_set_working_set(chapter.as_deref()) {
            diagnostics.push(error(e, None));
        }
        if !diagnostics.is_empty() {
            return failed(self, diagnostics);
        }
        let (ast, patch_file) = match self.catalog.parse(&mut self.parser_env, force) {
            Parsed::Ok(ast, f) => (ast, f),
            Parsed::Errors(l) => {
                let diagnostics = l.into_iter().map(|(text, loc)| error(text, loc.as_ref().and_then(range_of_loc))).collect();
                return failed(self, diagnostics);
            }
            Parsed::Exn(e) => return failed(self, vec![error(e, None)]),
        };
        let ast = match (patch_file, self.kasa.as_mut()) {
            (Some(file), Some(k)) => match k.patch(&file, (*ast).clone()) {
                Ok(patched) => {
                    self.catalog.update_ast(patched.clone());
                    patched
                }
                Err(e) => return failed(self, e.messages),
            },
            (Some(_), None) => {
                // nothing analysed yet (the last parse failed): the whole
                // project, as KaMoHa parses it after an error
                match self.catalog.parse(&mut self.parser_env, true) {
                    Parsed::Ok(ast, _) => ast,
                    Parsed::Errors(l) => {
                        let diagnostics =
                            l.into_iter().map(|(text, loc)| error(text, loc.as_ref().and_then(range_of_loc))).collect();
                        return failed(self, diagnostics);
                    }
                    Parsed::Exn(e) => return failed(self, vec![error(e, None)]),
                }
            }
            (None, _) => {
                self.kasa = None;
                ast
            }
        };
        match Facade::parse(SharingLevel::CompatiblePatterns, (*ast).clone(), &[]) {
            Ok(f) => {
                let observables = f.sink.legend.iter().skip(1).cloned().collect();
                self.model = Some(Ok(Rc::new(RefCell::new(f))));
                let k = self.kasa.get_or_insert_with(|| views::Kasa::new((*ast).clone()));
                let diagnostics = warnings_of(k);
                ProjectStatus { ok: true, diagnostics, observables }
            }
            Err(l) => {
                let diagnostics = of_messages(l.clone());
                self.model = Some(Err(l));
                self.kasa = None;
                ProjectStatus { ok: false, diagnostics, observables: Vec::new() }
            }
        }
    }

    /// `SetRuleEnabled`, `RemoveRule` (17f): the KaSa agent's
    /// `RULE_ENABLE_OR_DISABLE` (KaSaIncremental's permanent removal for
    /// `permanently`), then the editor's warnings of the new analysis
    fn toggle_rule(&mut self, enabled: bool, permanently: bool, id: i64) -> ApiResult {
        let k = self.kasa()?;
        k.run(|s| Ok((kasa::incremental::enable_or_disable_rule(enabled, permanently, &[id], s)?, ())))?;
        Ok(Response::Diagnostics(warnings_of(k)))
    }

    /// The KaSa session of the project, if it compiled
    fn kasa(&mut self) -> Result<&mut views::Kasa, ApiError> {
        match (&mut self.kasa, &self.model) {
            (Some(k), _) => Ok(k),
            (None, None) => Err(ApiError::msg("Parse not done")),
            (None, Some(_)) => Err(ApiError::msg("The project has errors")),
        }
    }

    /// The facade of the started simulation (`bind` of the agent)
    fn simulated(&self) -> Result<Shared, ApiError> {
        match &self.simulation {
            Some((_, f)) => Ok(f.clone()),
            None => Err(ApiError::msg("No simulation available")),
        }
    }

    /// The agent's `detail_projection`: the simulation, if it has no error
    fn detail(&self) -> Result<Shared, ApiError> {
        let f = self.simulated()?;
        f.borrow().outputs().map_err(api_error)?;
        Ok(f)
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
        let f = match &self.model {
            None => return Err(ApiError::msg("Cannot start simulation: Parse not done")),
            Some(Err(l)) if l.is_empty() => return Err(ApiError::msg("The project has errors")),
            Some(Err(l)) => return Err(api_error(l.clone())),
            Some(Ok(f)) => f.clone(),
        };
        self.stories = None;
        let (r, task) = f.borrow_mut().start(&sp, &mut self.colors);
        self.task = task;
        let seed = r.map_err(api_error)?;
        self.simulation = Some((SimulationParameter { seed: Some(seed), ..p }, f));
        Ok(seed)
    }

    fn continue_(&mut self, pause_condition: &str) -> Result<(), ApiError> {
        if self.task.is_some() {
            return Ok(());
        }
        let f = self.simulated()?;
        let (r, task) = f.borrow_mut().continue_(pause_condition);
        r.map_err(api_error)?;
        self.task = task;
        Ok(())
    }

    /// `simulation_intervention` (refused while the simulation runs, as
    /// `Kappa_facade.perturbation` refuses it: "process not paused")
    fn intervention(&mut self, text: &str) -> Result<String, ApiError> {
        let f = self.simulated()?;
        let r = f.borrow_mut().perturbation(text);
        r.map_err(api_error)
    }

    /// `simulation_delete`: the simulation is finalised and dropped
    fn stop(&mut self) {
        self.task = None;
        if let Some((_, f)) = self.simulation.take() {
            let mut f = f.borrow_mut();
            f.pause();
            let _ = f.stop();
        }
    }

    fn progress(&self) -> Result<Progress, ApiError> {
        let running = self.task.is_some();
        let f = self.simulated()?;
        let f = f.borrow();
        let json = f.progress().map_err(api_error)?;
        let v: serde_json::Value =
            serde_json::from_str(&json).map_err(|e| ApiError::msg(format!("bad progress {json}: {e}")))?;
        let int = |k: &str| v.get(k).and_then(serde_json::Value::as_i64);
        let s = &f.sink;
        Ok(Progress {
            time: v.get("simulation_progress_time").and_then(serde_json::Value::as_f64).unwrap_or(f64::NAN),
            time_percentage: int("simulation_progress_time_percentage"),
            event: int("simulation_progress_event").unwrap_or(0),
            event_percentage: int("simulation_progress_event_percentage"),
            tracked_events: int("simulation_progress_tracked_events"),
            is_running: running,
            outputs: OutputCounts {
                plot: s.series.len() as i64,
                dins: s.dins.len() as i64,
                files: s.files.len() as i64,
                snapshots: s.snapshots.len() as i64,
                log: s.log.bytes.len() as i64,
            },
        })
    }

    /// `Simulation_detail_plot` with the agent's clamping of the limit
    fn plot(&self, l: PlotLimit) -> Result<Plot, ApiError> {
        let f = self.detail()?;
        let f = f.borrow();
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
