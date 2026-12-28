//! The views of step 15c (GUI.md §5): KaSa's static analyses of the
//! loaded project (contact map, influence map, constraints, polymers) and
//! the simulation's snapshots and flux maps.
//!
//! The analyses run on one KaSa session per project ([`Kasa`]: the KaSa
//! agent's `gState`, `Export_to_json.init` with the parsed project), as
//! the old UI's KaSa agent did; each answer is made of the session's
//! results by the code KaSa itself prints them with:
//! - the contact map is KaSa's internal contact map, read as KaSa's
//!   `dot_of_contact_map` reads it (one site per KaSa site, internal and
//!   binding sites apart, bonds once), plus the DOT text that printer
//!   writes (the CLI's `contact.dot`);
//! - the influence map is the KaSa agent's (`get_influence_map`, or the
//!   local map around a node: `get_local_internal_influence_map`), with
//!   the DOT text of KaSa's `dot_of_influence_map` (the CLI's
//!   `influence.dot`);
//! - constraints and polymers are the KaSa agent's answers, written as
//!   the old UI's subtabs write them (`subtab_constraints.ml`,
//!   `subtab_polymers.ml`, `Html_utility`).

use crate::range_of_loc;
use kappa_ds::logical_formulae::Formula;
use kappa_gui_api::{
    Accuracy, ApiError, CmAgent, CmSite, ContactMap, DinView, ImEdge, ImNode, ImNodeKind, InfluenceMap, LocalInfluence,
    SgAgent, SgSite, SiteKind, SiteRef, Species, SnapshotView, TextPanel,
};
use kappa_kasa::frontend::ckappa_sig::SiteType;
use kappa_kasa::frontend::handler;
use kappa_kasa::public_data::{AccuracyLevel, InfluenceNode, Location};
use kappa_kasa::remanent_state::State;
use kappa_kasa::site_graphs::site_graphs::BindingState;
use kappa_logging::channel::Fmt;
use kappa_logging::loggers;
use kasa::Fatal;
use std::collections::BTreeMap;

pub fn level(a: Accuracy) -> AccuracyLevel {
    match a {
        Accuracy::Low => AccuracyLevel::Low,
        Accuracy::Medium => AccuracyLevel::Medium,
        Accuracy::High => AccuracyLevel::High,
        Accuracy::Full => AccuracyLevel::Full,
    }
}

pub fn fatal_text(f: Fatal) -> String {
    match f {
        Fatal::Exn(e) => e.to_printexc(),
        Fatal::Text(t) => t,
        Fatal::Exit(n) => format!("Stdlib.Exit({n})"),
        Fatal::Diverges => "Diverges".into(),
    }
}

/// A KaSa session on the loaded project (the KaSa agent after `INIT`)
pub struct Kasa {
    compil: kappa_grammar::ast::ParsingCompil,
    /// `None` before the first analysis, and after an analysis that raised
    /// (the next one starts a fresh session)
    state: Option<State>,
    /// what KaSa's patches know of the analysed files (the KaSa agent's
    /// `gSummary`, 17f)
    summary: kappa_kasa::frontend::diff::Summary,
}

impl Kasa {
    pub fn new(compil: kappa_grammar::ast::ParsingCompil) -> Kasa {
        Kasa { compil, state: None, summary: Default::default() }
    }

    /// The KaSa agent's `PATCH` (17f): `compil`, the new parse of the
    /// current chapter `file`, patched into the analysis (a session that
    /// was not started yet starts on the project first, as the agent's
    /// `run`); the whole patched project's AST, which KaMoHa then keeps
    /// (`ProjectOverwriteAst`). An exception keeps the session as it was.
    pub fn patch(
        &mut self,
        file: &str,
        compil: kappa_grammar::ast::ParsingCompil,
    ) -> Result<std::rc::Rc<kappa_grammar::ast::ParsingCompil>, ApiError> {
        let state0 = self.state.take();
        let summary0 = self.summary.clone();
        let base = self.compil.clone();
        let summary = std::mem::take(&mut self.summary);
        let state1 = state0.clone();
        let r = kappa_params::exception::catch(move || {
            let state = match state1 {
                Some(s) => s,
                None => kasa::export_to::init_server(base)?,
            };
            let (summary, state) = kasa::incremental::patch(None, false, file, summary, state, move || {
                kasa::export_to::init_server_patch(compil)
            })?;
            let (state, ast) = kasa::export::get_compilation(state)?;
            Ok((summary, state, ast))
        });
        match r {
            Ok(Ok((summary, state, ast))) => {
                self.state = Some(state);
                self.summary = summary;
                self.compil = (*ast).clone();
                Ok(ast)
            }
            Ok(Err(f)) => {
                (self.state, self.summary) = (state0, summary0);
                Err(ApiError::msg(format!("KaSa: static analysis failed: {}", fatal_text(f))))
            }
            Err(e) => {
                (self.state, self.summary) = (state0, summary0);
                Err(ApiError::msg(format!("KaSa: static analysis failed: {}", e.to_printexc())))
            }
        }
    }

    /// The analysed project (17f)
    pub fn compil(&self) -> &kappa_grammar::ast::ParsingCompil {
        &self.compil
    }

    /// The non weakly reversible transitions on a new session of the
    /// project (17f): upstream 9eab3046a no longer reruns the reachability
    /// analysis for them, so a session whose analysis already ran (the
    /// editor's dead rules) answers an error (UB-169)
    pub fn separating_transitions(&self) -> Result<kappa_kasa::public_data::SeparatingTransitions, ApiError> {
        Kasa::new(self.compil.clone()).run(kasa::export_api::get_separating_transitions)
    }

    /// A new analysis of the same project (the old editor's "restart KaSa")
    pub fn restart(&mut self) {
        self.state = None;
        self.summary = Default::default();
    }

    /// Run `f` on the session (the agent's `run`): its answer, or KaSa's
    /// error log when the session has logged errors (the agent's `ERROR`
    /// answer), or the exception that escaped (the session is dropped)
    pub fn run<T>(&mut self, f: impl FnOnce(State) -> Result<(State, T), Fatal>) -> Result<T, ApiError> {
        let state = self.state.take();
        let compil = &self.compil;
        let r = kappa_params::exception::catch(move || {
            let state = match state {
                Some(s) => s,
                None => kasa::export_to::init_server(compil.clone())?,
            };
            f(state)
        });
        match r {
            // errors KaSa logs without stopping (as the High influence map's
            // `join_mixture` ones on abc.ka) do not stop the view: the CLI
            // writes its outputs with them too (the old UI's agent answered
            // ERROR to every request once one was logged)
            Ok(Ok((state, t))) => {
                self.state = Some(state);
                Ok(t)
            }
            Ok(Err(f)) => Err(ApiError::msg(format!("KaSa: static analysis failed: {}", fatal_text(f)))),
            Err(e) => Err(ApiError::msg(format!("KaSa: static analysis failed: {}", e.to_printexc()))),
        }
    }
}

/// The text of bytes written by an OCaml-style printer, as the file
/// KaSim or KaSa writes them would read: UTF-8 (the old UI's HTML pages
/// hold UTF-8 text), else one char per byte
pub fn text_of(b: &[u8]) -> String {
    match std::str::from_utf8(b) {
        Ok(s) => s.to_string(),
        Err(_) => ocaml_compat::ostr::of_bytes(b),
    }
}

/// A KaSa printer's output: `print` writes on a logger (of this
/// encoding) whose text is returned (`Fmt.buffer`, as KaSa's
/// `string_of_rule_var`)
fn printed(mode: Option<loggers::Encoding>, print: impl FnOnce(&loggers::Logger)) -> String {
    let fmt = Fmt::buffer();
    let logger = loggers::open_logger_from_formatter(mode, &fmt);
    print(&logger);
    fmt.print_flush();
    text_of(&fmt.contents())
}

// ---------------------------------------------------------------------
// contact map
// ---------------------------------------------------------------------

/// The contact map at `accuracy` (Low: the syntactic one; High: the
/// reachability analysis', KaSa's `--contact-map-accuracy-level high`)
pub fn contact_map(accuracy: Accuracy, state: State) -> Result<(State, ContactMap), Fatal> {
    let lvl = match accuracy {
        Accuracy::Low => AccuracyLevel::Low,
        _ => AccuracyLevel::Medium,
    };
    let (state, cm) = kasa::export::get_internal_contact_map(lvl, state)?;
    // the internal states of the sites: the KaSa agent's contact map's
    let (state, public) = kasa::export_api::get_contact_map(lvl, state)?;
    let mut public_states: BTreeMap<(String, String), Vec<String>> = BTreeMap::new();
    for node in public.iter().flatten().flatten() {
        for site in &node.node_sites {
            if let kappa_sitegraph::user_graph::Site::Port(p) = &site.site_type {
                if let Some(states) = &p.port_states {
                    public_states.insert((node.node_type.clone(), site.site_name.clone()), states.clone());
                }
            }
        }
    }
    let (state, h) = kasa::export::get_handler(state)?;
    let p = state.parameters.clone();
    let mut error = state.errors.clone();
    let mut agents = Vec::new();
    let mut index: BTreeMap<(i64, i64), SiteRef> = BTreeMap::new();
    // `dot_of_contact_map`'s walk: the agents, their sites, in KaSa's order
    for (ag, sites) in cm.bindings() {
        let (e, name) = handler::translate_agent(&p, error, &h, ag);
        error = e;
        let mut out = Vec::new();
        for (st, (states, _)) in sites.bindings() {
            let (e, site) = handler::translate_site(&p, error, &h, ag, st);
            error = e;
            let (kind, sname) = match site {
                SiteType::Internal(s) => (SiteKind::Internal, s),
                SiteType::Binding(s) => (SiteKind::Binding, s),
                SiteType::Counter(s) => (SiteKind::Counter, s),
            };
            let mut values = Vec::new();
            if kind == SiteKind::Internal {
                // in the order of the agent's contact map (the old UI's)
                values = public_states.get(&(name.clone(), sname.clone())).cloned().unwrap_or_default();
            }
            if kind == SiteKind::Internal && values.is_empty() {
                for &c in &states {
                    let (e, v) = handler::translate_state(&p, error, &h, ag, st, c);
                    error = e;
                    if let SiteType::Internal(v) = v {
                        values.push(v);
                    }
                }
            }
            index.insert((ag, st), (agents.len(), out.len()));
            out.push(CmSite { name: sname, kind, states: values });
        }
        agents.push(CmAgent { name, sites: out });
    }
    // the bonds of the binding sites, each once (`i < i2 || i = i2 && j <= j2`)
    let mut bonds = Vec::new();
    for (ag, sites) in cm.bindings() {
        for (st, (_, links)) in sites.bindings() {
            let Some(&a) = index.get(&(ag, st)) else { continue };
            if agents[a.0].sites[a.1].kind != SiteKind::Binding {
                continue;
            }
            for (ag2, st2) in links {
                if (ag, st) <= (ag2, st2) {
                    if let Some(&b) = index.get(&(ag2, st2)) {
                        bonds.push((a, b));
                    }
                }
            }
        }
    }
    // KaSa's DOT (the CLI's, without polymers: no `--compute-potential-cycles`)
    let scc: kappa_kasa::frontend::preprocess::SccMap<AccuracyLevel> = kappa_ds::map::Map::empty();
    let mut e2 = error.clone();
    let dot = printed(None, |l| {
        e2 = kappa_kasa::frontend::preprocess::dot_of_contact_map(Some(l), &p, e2.clone(), &h, &scc, &cm);
    });
    Ok((kappa_kasa::remanent_state::State { errors: e2, ..state }, ContactMap { accuracy, agents, bonds, dot }))
}

// ---------------------------------------------------------------------
// influence map
// ---------------------------------------------------------------------

/// `[i->j]` of KaSa's labels: a side effect `j` is printed `j*`
fn location(l: &Location) -> (i64, String) {
    match *l {
        Location::Direct(i) => (i, i.to_string()),
        Location::SideEffect(i) => (-i - 1, format!("{i}*")),
    }
}

fn influence_label(pairs: &[(Location, Location)]) -> String {
    let mut l: Vec<((i64, String), (i64, String))> = pairs.iter().map(|(a, b)| (location(a), location(b))).collect();
    l.sort_by_key(|(a, b)| (a.0, b.0));
    l.dedup();
    l.iter().map(|(a, b)| format!("[{}->{}]", a.1, b.1)).collect::<Vec<_>>().join(";")
}

/// The influence map at `accuracy` (Low, Medium, High), or its part
/// around a node (the KaSa agent's local influence map)
pub fn influence_map(accuracy: Accuracy, local: Option<LocalInfluence>, state: State) -> Result<(State, InfluenceMap), Fatal> {
    let lvl = level(accuracy);
    let (state, internal) = match local {
        None => {
            let (s, im) = kasa::export::get_internal_influence_map(lvl, state)?;
            (s, (*im).clone())
        }
        Some(l) => kasa::export_api::get_local_internal_influence_map(lvl, l.fwd, l.bwd, l.total, l.origin, state)?,
    };
    let (state, public) = kasa::export_api::convert_influence_map(state, &internal)?;
    let (state, nrules) = kasa::export_api::nrules(state)?;
    let mut nodes = Vec::new();
    let mut index = BTreeMap::new();
    for n in &public.nodes {
        let node = match n {
            InfluenceNode::Rule(r) => ImNode {
                kind: ImNodeKind::Rule,
                id: r.rule_id,
                flat: r.rule_id,
                label: if r.rule_label.is_empty() { format!("{}:{}", r.rule_id, r.rule_ast) } else { r.rule_label.clone() },
                range: range_of_loc(&r.rule_position),
            },
            InfluenceNode::Var(v) => ImNode {
                kind: ImNodeKind::Var,
                id: v.var_id,
                flat: nrules + v.var_id,
                label: v.var_label.clone(),
                range: range_of_loc(&v.var_position),
            },
        };
        let key = match n {
            InfluenceNode::Rule(r) => InfluenceNode::Rule(r.rule_id),
            InfluenceNode::Var(v) => InfluenceNode::Var(v.var_id),
        };
        index.insert(key, nodes.len());
        nodes.push(node);
    }
    let mut edges = Vec::new();
    for (positive, half) in [(true, &public.positive), (false, &public.negative)] {
        for (src, targets) in half.bindings() {
            for (tgt, pairs) in targets.bindings() {
                if let (Some(&from), Some(&to)) = (index.get(&src), index.get(&tgt)) {
                    edges.push(ImEdge { from, to, positive, label: influence_label(&pairs) });
                }
            }
        }
    }
    let origin = local.and_then(|l| nodes.iter().position(|n| n.flat == l.origin));
    let (state, c_compil) = kasa::export::get_c_compilation(state)?;
    let (state, h) = kasa::export::get_handler(state)?;
    let p = state.parameters.clone();
    let mut error = state.errors.clone();
    // the CLI's `influence.dot` logger: `open_influence_map_file` with the
    // DOT format
    let dot = printed(Some(loggers::Encoding::Dot), |l| {
        error = kappa_kasa::influence_map::print_quarks::dot_of_influence_map(Some(l), &p, error.clone(), &h, &c_compil, &internal);
    });
    Ok((State { errors: error, ..state }, InfluenceMap { accuracy, origin, nodes, edges, dot }))
}

// ---------------------------------------------------------------------
// constraints and polymers, as the old UI writes them (Html_utility)
// ---------------------------------------------------------------------

fn formula_text(f: &Formula<String>) -> String {
    kappa_ds::logical_formulae::print_formula(
        String::new(),
        &mut |s: &str, mut acc: String| {
            acc.push_str(s);
            acc
        },
        &mut |a: &String, mut acc: String| {
            acc.push_str(a);
            acc
        },
        f,
    )
}

fn formula_option(f: &Option<Formula<String>>) -> String {
    match f {
        None => String::new(),
        Some(f) => format!(" [ only if {} ]", formula_text(f)),
    }
}

type SiteDescr = kappa_kasa::site_graphs::site_graphs::SiteDescr;

/// `Html_utility.print_site`: name, internal state, counter, binding state
fn site_text(name: &str, (prop, binding, counter): &SiteDescr) -> String {
    let mut s = name.to_string();
    if let Some(p) = prop {
        s.push_str(&format!("{{{p}}}"));
    }
    if let Some((a, b)) = counter {
        let (open, inf) = match a {
            None => ("]", "-oo".to_string()),
            Some(a) => ("[", a.to_string()),
        };
        let (close, sup) = match b {
            None => ("[", "+oo".to_string()),
            Some(b) => ("]", b.to_string()),
        };
        s.push_str(&format!("{{{open}{inf} .. {sup}{close}}}"));
    }
    match binding {
        None => {}
        Some(BindingState::Free) => s.push_str("[.]"),
        Some(BindingState::Wildcard) => s.push_str("[#]"),
        Some(BindingState::BoundToUnknown) => s.push_str("[_]"),
        Some(BindingState::BindingType(agent, site)) => s.push_str(&format!("[{site}.{agent}]")),
        Some(BindingState::BoundTo(i)) => s.push_str(&format!("[{i}]")),
    }
    s
}

/// `Html_utility.print_site_graph`
fn site_graph_text(sg: &[kappa_kasa::remanent_state::ConstraintAgent]) -> String {
    sg.iter()
        .map(|(name, sites)| {
            let sites: Vec<String> = sites.bindings().iter().map(|(n, d)| site_text(n, d)).collect();
            format!("{name}({})", sites.join(","))
        })
        .collect::<Vec<_>>()
        .join(",")
}

/// `print_refinement_constraint` of the old UI (one line, or several
/// when the conclusion has conditions)
fn lemma_text(l: &kappa_kasa::public_data::Lemma<Vec<kappa_kasa::remanent_state::ConstraintAgent>>) -> String {
    let hyp = site_graph_text(&l.hyp);
    let conclusion = match l.refinement.as_slice() {
        [(sg, f)] => format!("{}{}", site_graph_text(sg), formula_option(f)),
        list => {
            let prefix = if list.iter().any(|(_, f)| f.is_some()) { "\n\t\t" } else { "" };
            let parts: Vec<String> = list.iter().map(|(sg, f)| format!("{}{}", site_graph_text(sg), formula_option(f))).collect();
            format!("[ {}{prefix} ]", parts.join(&format!("{prefix} v ")))
        }
    };
    format!("{hyp}  =>  {conclusion}")
}

/// The old UI's "constraints" subtab: a panel per abstract domain (in
/// the subtab's order: the last domain first; the last lemma first), then
/// the conditions of deadness of rules and agents, when there are some
pub fn constraints(state: State) -> Result<(State, Vec<TextPanel>), Fatal> {
    let (state, list) = kasa::export_api::get_constraint_list(state)?;
    let (state, rules) = kasa::export_api::get_conditionally_dead_rules(state)?;
    let (state, agents) = kasa::export_api::get_conditionally_dead_agents(state)?;
    let mut panels: Vec<TextPanel> = list
        .iter()
        .rev()
        .map(|(domain, lemmas)| TextPanel { title: domain.clone(), lines: lemmas.iter().rev().map(lemma_text).collect() })
        .collect();
    if !rules.is_empty() {
        panels.push(TextPanel {
            title: "Conditions for rule deadness".into(),
            lines: rules
                .iter()
                .rev()
                .map(|(r, f)| format!("{} could be applied if {}", crate::string_of_rule(r), formula_text(f)))
                .collect(),
        });
    }
    if !agents.is_empty() {
        panels.push(TextPanel {
            title: "Conditions for agent deadness".into(),
            lines: agents
                .iter()
                .rev()
                .map(|(a, f)| format!("{} can occur in the model if {}", crate::string_of_agent(a), formula_text(f)))
                .collect(),
        });
    }
    Ok((state, panels))
}

/// The old UI's "polymers" subtab (asked with High, High there)
pub fn polymers(cm: Accuracy, scc: Accuracy, state: State) -> Result<(State, Vec<TextPanel>), Fatal> {
    let (state, l) = kasa::export_api::get_scc_decomposition(level(cm), level(scc), state)?;
    let lines = if l.iter().all(|c| c.is_empty()) {
        vec!["The size of biomolecular compounds is uniformly bounded.".to_string()]
    } else {
        let mut lines = vec!["The following bonds may form arbitrary long chains of agents:".to_string()];
        for c in &l {
            for ((a, b), (c2, d)) in c {
                lines.push(format!("{a}({b}[1]),{c2}({d}[1])"));
            }
            lines.push(String::new());
        }
        lines
    };
    Ok((state, vec![TextPanel { title: "Polymers".into(), lines }]))
}

// ---------------------------------------------------------------------
// snapshots and flux maps
// ---------------------------------------------------------------------

/// A species (a connected component of a snapshot) as a graph: its
/// agents in order, its bonds once
fn species(count: i64, cc: &kappa_sitegraph::user_graph::ConnectedComponent) -> Species {
    use kappa_sitegraph::user_graph::{Links, Site};
    let mut agents = Vec::new();
    let mut at: BTreeMap<(i64, i64), usize> = BTreeMap::new();
    for (i, line) in cc.iter().enumerate() {
        for (j, node) in line.iter().enumerate() {
            if let Some(n) = node {
                at.insert((i as i64, j as i64), agents.len());
                let sites = n
                    .node_sites
                    .iter()
                    .map(|s| SgSite {
                        name: s.site_name.clone(),
                        state: match &s.site_type {
                            Site::Port(p) => match &p.port_states {
                                Some(v) if v.len() == 1 => Some(v[0].clone()),
                                _ => None,
                            },
                            Site::Counter(c) => Some(c.to_string()),
                        },
                    })
                    .collect();
                agents.push(SgAgent { name: n.node_type.clone(), sites });
            }
        }
    }
    let mut bonds = Vec::new();
    for (i, line) in cc.iter().enumerate() {
        for (j, node) in line.iter().enumerate() {
            let Some(n) = node else { continue };
            let Some(&a) = at.get(&(i as i64, j as i64)) else { continue };
            for (k, s) in n.node_sites.iter().enumerate() {
                if let Site::Port(p) = &s.site_type {
                    if let Links::Links(l) = &p.port_links {
                        for &((x, y), site) in l {
                            if let Some(&b) = at.get(&(x, y)) {
                                if (a, k) < (b, site as usize) {
                                    bonds.push(((a, k), (b, site as usize)));
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    let mut f = ocaml_compat::format::Formatter::new();
    f.open_hbox();
    kappa_sim::data::print_cc(&mut f, cc);
    f.close_box();
    f.print_flush();
    let kappa = text_of(&f.take_buffer());
    Species { count, agents, bonds, kappa }
}

/// A snapshot as the snapshot tab shows it
pub fn snapshot(name: &str, s: &kappa_sim::data::Snapshot) -> SnapshotView {
    SnapshotView {
        name: name.to_string(),
        event: s.event,
        time: s.time,
        species: s.agents.iter().map(|(n, cc)| species(*n, cc)).collect(),
        tokens: s.tokens.iter().map(|(n, v)| (n.clone(), v.to_ocaml_string())).collect(),
        kappa: snapshot_kappa(s),
    }
}

/// The snapshot as KaSim writes a `.ka` snapshot file
pub fn snapshot_kappa(s: &kappa_sim::data::Snapshot) -> String {
    let mut f = ocaml_compat::format::Formatter::new();
    kappa_sim::data::print_snapshot(&mut f, None, s);
    text_of(&f.take_buffer())
}

/// A flux map as the DIN tab shows it
pub fn din(name: &str, d: &kasim::agent::facade::Din) -> DinView {
    use kappa_terms::primitives::DinKind;
    DinView {
        name: name.to_string(),
        kind: match d.data.kind {
            DinKind::Absolute => "absolute",
            DinKind::Relative => "relative",
            DinKind::Probability => "probability",
        }
        .into(),
        start: d.data.start,
        end: d.end,
        rules: d.rules.clone(),
        hits: d.data.hits.clone(),
        fluxs: d.data.fluxs.clone(),
    }
}
