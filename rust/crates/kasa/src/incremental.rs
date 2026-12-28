//! Incremental KaSa (17e, uncommitted): the working-set operations of
//! core/KaSa_rep/export/export.ml (`toggle_working_set_boolean_parameters_in_compilation`,
//! `enable_or_disable_rule`, `ws_id_from_rule_name`, `enable_rule`,
//! `disable_rule`, `enable_rule_index`, `disable_rule_index`,
//! `get_working_set_elements`, `update_reachability_result`'s export) and
//! the command loop of core/KaSa_rep/main/KaSaIncremental.ml (the
//! `KaSaIncremental` binary).
//!
//! The reachability analysis is parametric in the Boolean guard parameters
//! of the working set: enabling or disabling a rule only changes the
//! valuation of its parameter in the compilations; the domains then
//! project their results on the new valuation (`Analyzer::enable_or_disable_rule`)
//! and the result is printed again.

use crate::export::{self, get_c_compilation, get_compilation, get_handler, get_reachability_analysis, ReachabilityResult};
use crate::Fatal;
use kappa_grammar::ast::ParsingCompil;
use kappa_kasa::frontend::ckappa_sig::CRuleId;
use kappa_kasa::public_data::AccuracyLevel;
use kappa_kasa::remanent_state::{self as rs, State};
use kappa_logging::loggers::{flush_logger, fprintf, print_newline};
use kappa_params::exception::{self, warn};
use kappa_params::exception_without_parameter::{empty_exceptions_caught_and_uncaught, Errors};
use kappa_params::exn::Exn;
use kappa_params::remanent_parameters::{self as rp, get_logger};
use kappa_params::remanent_parameters_sig::{AccuracyLevel as PAccuracy, Parameters};
use kappa_toolset::int_storage::{NearlyInfImperatif, Storage};
use kappa_toolset::map_wrapper::map;
use ocaml_compat::format::Arg;
use std::rc::Rc;

const FILE: &str = "core/KaSa_rep/export/export.ml";
const FILE_MAIN: &str = "core/KaSa_rep/main/KaSaIncremental.ml";

/// `Remanent_state.reset_reachability_memoized_values` (the local
/// influence-map blackboard and the signature are not kept in this state)
pub fn reset_reachability_memoized_values(state: State) -> State {
    let internal_influence_map = state.internal_influence_map.remove(&AccuracyLevel::High).remove(&AccuracyLevel::Full);
    State {
        ctmc_flow: None,
        internal_influence_map,
        influence_map: Default::default(),
        bidirectional_influence_map: Default::default(),
        contact_map: Default::default(),
        internal_contact_map: Default::default(),
        internal_scc_decomposition: Default::default(),
        scc_decomposition: Default::default(),
        constraints_list: None,
        ..state
    }
}

/// `reachability_export global static dynamic error state`: the domains'
/// export (dead rules, constraints, contact map, ...), the error log of the
/// export becomes the state's
pub fn reachability_export(analyzer: &ReachabilityResult, error: Errors, state: State) -> State {
    let mut a = analyzer.borrow_mut();
    let bdu_handler = kappa_reachability::analyzer_headers::get_mvbdu_handler(&a.global).clone();
    let state = rs::set_bdu_handler(bdu_handler, state);
    let (error, state) = a.export(error, state);
    let bdu_handler = kappa_reachability::analyzer_headers::get_mvbdu_handler(&a.global).clone();
    let state = rs::set_bdu_handler(bdu_handler, state);
    let any: Rc<dyn std::any::Any> = analyzer.clone();
    State { errors: error, reachability_state: Some(any), ..state }
}

/// `output_reachability_result state`
pub fn output_reachability_result(state: State) -> Result<State, Fatal> {
    let error = state.errors.clone();
    let parameters = state.parameters.clone();
    let log = get_logger(&parameters).clone();
    let (state, analyzer) = get_reachability_analysis(state)?;
    let error = analyzer.borrow_mut().print(error, &log);
    let bdu_handler = kappa_reachability::analyzer_headers::get_mvbdu_handler(&analyzer.borrow().global).clone();
    let state = rs::set_bdu_handler(bdu_handler, state);
    Ok(State { errors: error, ..state })
}

/// `toggle_working_set_boolean_parameters_in_compilation error bool state
/// working_set_indexes permanently_disable`: the new valuation of the
/// working-set indexes in the AST, the ckappa and the cckappa
/// compilations; `true` when one of them changed. As in OCaml, the list is
/// handled from its end, and an index out of bounds (unless permanently
/// disabling) warns and makes the result "unchanged" whatever the indexes
/// after it in the list did.
pub fn toggle_working_set_boolean_parameters_in_compilation(
    error: Errors,
    bool: bool,
    state: State,
    working_set_indexes: &[i64],
    permanently_disable: bool,
) -> Result<(Errors, State, bool), Fatal> {
    let bool = if permanently_disable { Some(false) } else { Some(bool) };
    let parameters = state.parameters.clone();
    let (state, compilation) = get_compilation(state)?;
    let (state, c_compil) = get_c_compilation(state)?;
    /// the new working-set values (AST, preprocessed), and whether they changed
    type Toggled = (
        Errors,
        std::collections::BTreeMap<i64, Option<bool>>,
        kappa_ds::map::Map<i64, (kappa_kasa::frontend::ckappa_sig::CGuardParameter, Option<bool>)>,
        bool,
    );
    fn toggle(
        parameters: &Parameters,
        error: Errors,
        bool: Option<bool>,
        permanently_disable: bool,
        compilation: &ParsingCompil,
        c_compil: &kappa_kasa::frontend::cckappa_sig::Compil,
        indexes: &[i64],
    ) -> Toggled {
        match indexes.split_first() {
            None => (error, compilation.working_set_values.clone(), c_compil.working_set_valuations.clone(), false),
            Some((&working_set_index, indexes)) => {
                let (error, mut working_set_values, working_set_valuations, changed) =
                    toggle(parameters, error, bool, permanently_disable, compilation, c_compil, indexes);
                match working_set_values.get(&working_set_index).cloned() {
                    None => {
                        if permanently_disable {
                            (error, working_set_values, working_set_valuations, changed)
                        } else {
                            let (error, ()) = warn(
                                parameters,
                                error,
                                (FILE, 2349),
                                &format!(
                                    "Index out of bounds: there is no rule with index {working_set_index} in the working set. Or it may already have been permanently disabled."
                                ),
                                Exn::Exit,
                                (),
                            );
                            (error, working_set_values, working_set_valuations, false)
                        }
                    }
                    Some(old_bool) => {
                        if old_bool == bool && !permanently_disable {
                            (error, working_set_values, working_set_valuations, changed)
                        } else {
                            working_set_values.insert(working_set_index, if permanently_disable { None } else { bool });
                            let (error, (guard_id, _)) = map::find_default(
                                parameters,
                                error,
                                (-1, Some(false)),
                                &working_set_index,
                                &working_set_valuations,
                            );
                            let (error, working_set_valuations) = map::add_or_overwrite(
                                parameters,
                                error,
                                working_set_index,
                                (guard_id, bool),
                                &working_set_valuations,
                            );
                            (error, working_set_values, working_set_valuations, true)
                        }
                    }
                }
            }
        }
    }
    let (error, working_set_values, working_set_valuations, changed) =
        toggle(&parameters, error, bool, permanently_disable, &compilation, &c_compil, working_set_indexes);
    if changed {
        let mut compilation = (*compilation).clone();
        compilation.working_set_values = working_set_values.clone();
        let mut c_compil = (*c_compil).clone();
        c_compil.working_set_valuations = working_set_valuations;
        let state = State { compilation: Some(Rc::new(compilation)), c_compil: Some(Rc::new(c_compil)), ..state };
        let (state, c) = export::get_refined_compil(state)?;
        let mut c = (*c).clone();
        c.working_set_values = working_set_values;
        Ok((error, State { refined_compilation: Some(Rc::new(c)), ..state }, true))
    } else {
        Ok((error, state, false))
    }
}

/// `enable_or_disable_rule bool permanently_disable working_set_indexes state`
pub fn enable_or_disable_rule(bool: bool, permanently_disable: bool, working_set_indexes: &[i64], state: State) -> Result<State, Fatal> {
    let parameters = state.parameters.clone();
    let error = state.errors.clone();
    let (error, state, changed) =
        toggle_working_set_boolean_parameters_in_compilation(error, bool, state, working_set_indexes, permanently_disable)?;
    if changed {
        let state = State { errors: error, ..state };
        let (state, analyzer) = get_reachability_analysis(state)?;
        let (state, c_compil) = get_c_compilation(state)?;
        let error = state.errors.clone();
        let error = analyzer.borrow_mut().enable_or_disable_rule(error, c_compil);
        let error = analyzer.borrow_mut().print(error, get_logger(&parameters));
        let state = reset_reachability_memoized_values(state);
        Ok(reachability_export(&analyzer, error, state))
    } else {
        Ok(State { errors: error, ..state })
    }
}

/// `ws_id_from_rule_name rule_name state`
pub fn ws_id_from_rule_name(rule_name: &str, state: State) -> Result<(State, Option<i64>), Fatal> {
    let error = state.errors.clone();
    let parameters = state.parameters.clone();
    let (state, kappa_handler) = get_handler(state)?;
    let (state, compil) = get_c_compilation(state)?;
    let (error, ws_id) =
        match map::find_option(&parameters, error, &rule_name.to_string(), &kappa_handler.rules_label_map) {
            (error, None) => warn(
                &parameters,
                error,
                (FILE, 2447),
                &format!("There is no rule with label '{rule_name}'"),
                Exn::Exit,
                None,
            ),
            (error, Some(rule_id)) => {
                let rule_id: CRuleId = rule_id;
                match kappa_kasa::ok(NearlyInfImperatif::get(&parameters, error, rule_id, &compil.rules)) {
                    (error, None) => warn(&parameters, error, (FILE, 2455), "", Exn::Exit, None),
                    (error, Some(enriched_rule)) => match enriched_rule.e_rule_working_set_id {
                        None => warn(
                            &parameters,
                            error,
                            (FILE, 2459),
                            &format!("The rule with label '{rule_name}' is not in the current working set"),
                            Exn::Exit,
                            None,
                        ),
                        Some(ws_id) => (error, Some(ws_id)),
                    },
                }
            }
        };
    Ok((State { errors: error, ..state }, ws_id))
}

/// `enable_rule name state`
pub fn enable_rule(name: &str, state: State) -> Result<State, Fatal> {
    match ws_id_from_rule_name(name, state)? {
        (state, None) => Ok(state),
        (state, Some(ws_id)) => enable_or_disable_rule(true, false, &[ws_id], state),
    }
}

/// `disable_rule name state`
pub fn disable_rule(name: &str, state: State) -> Result<State, Fatal> {
    match ws_id_from_rule_name(name, state)? {
        (state, None) => Ok(state),
        (state, Some(ws_id)) => enable_or_disable_rule(false, false, &[ws_id], state),
    }
}

/// `get_working_set_elements state`: the rules, then the initial states
/// (tokens excepted) of the working set that are not permanently removed
pub fn get_working_set_elements(state: State) -> Result<(State, Vec<WsElement>), Fatal> {
    let (state, compilation) = get_compilation(state)?;
    let mut out = Vec::new();
    for (ws_id, _, _, (_, loc)) in compilation.rules.iter() {
        if let Some(ws_id) = ws_id {
            if let Some(Some(b)) = compilation.working_set_values.get(ws_id) {
                out.push(WsElement { rule_ws_id: *ws_id, rule_ws_position: loc.clone(), rule_ws_enabled: Some(*b) });
            }
        }
    }
    for (ws_id, (_, _, init)) in compilation.init.iter() {
        if let (Some(ws_id), kappa_grammar::ast::InitT::InitMix((_, loc))) = (ws_id, init) {
            if let Some(Some(b)) = compilation.working_set_values.get(ws_id) {
                out.push(WsElement { rule_ws_id: *ws_id, rule_ws_position: loc.clone(), rule_ws_enabled: Some(*b) });
            }
        }
    }
    Ok((state, out))
}

/// `Public_data.element_in_working_set`
#[derive(Clone, Debug)]
pub struct WsElement {
    pub rule_ws_id: i64,
    pub rule_ws_position: kappa_ds::loc::Loc,
    pub rule_ws_enabled: Option<bool>,
}

/// `Public_data.working_set_elements_to_json`
pub fn working_set_elements_to_json(l: &[WsElement]) -> kappa_ds::json::Json {
    use kappa_ds::json::Json;
    let elt = |e: &WsElement| {
        Json::assoc(vec![
            ("id", Json::Int(e.rule_ws_id)),
            ("location", kappa_kasa::public_data_json::loc_to_json(&e.rule_ws_position)),
            ("enabled", kappa_ds::json::of_option(&e.rule_ws_enabled, |b| kappa_ds::json::of_bool(*b))),
        ])
    };
    Json::assoc(vec![("working set elements", Json::List(l.iter().map(elt).collect()))])
}

// ---------------------------------------------------------------------------
// KaSaIncremental.ml

const HELP_MESSAGE: &str = "Available commands:\n    quit/q\n        Quits the program.\n    help/h\n        Prints this help message.\n    print rules/print working set/print ws\n        Prints all rules (or just the working set) with the indexes of each rule and an indication of which rules are enabled.\n    print result\n        Prints the KaSa reachability analysis result.\n    enable/disable <index>\n        Enables (or disables) the rule at index <index> in the working set.\n    enable/disable <label>\n        Enables (or disables) the rule with label <label> in the working set.\n    update file foo.ka\n        Replace the content of the current version of foo.ka with the new one.\n    update file foo.ka as foo'.ka\n        Replace the content of the current version of the file foo'.ka with the content of the file foo.ka\n    output contact map\n        Outputs the contact map in output/contact.dot.\n    output influence map\n        Outputs the influence graph in output/influence.dot.\n";

/// `parsed_instruction`
#[derive(Debug, PartialEq)]
enum ParsedInstruction {
    /// the indexes in reverse order of the input
    EnableIndex(bool, Vec<i64>),
    Enable(bool, String),
    ParsingError(String),
}

/// OCaml's `String.trim`
fn trim(s: &str) -> &str {
    s.trim_matches(|c| matches!(c, ' ' | '\x0c' | '\n' | '\r' | '\t'))
}

/// OCaml's `int_of_string_opt`
fn int_of_string_opt(s: &str) -> Option<i64> {
    ocaml_compat::parse::int_of_string(s).ok()
}

/// `parse_input s`
fn parse_input(s: &str) -> ParsedInstruction {
    fn parse_enable_label(s: &str, bool: bool) -> ParsedInstruction {
        if s.is_empty() {
            return ParsedInstruction::ParsingError("Empty rule name".into());
        }
        let b = s.as_bytes();
        if b[0] == b'\'' {
            // `String.sub s (String.length s - 1) 1`, then `String.sub s 1
            // (length - 2)` (a lone quote: Invalid_argument in OCaml)
            if b[b.len() - 1] == b'\'' {
                if b.len() < 2 {
                    kappa_params::exception::raise(Exn::InvalidArgument("String.sub / Bytes.sub".into()));
                }
                ParsedInstruction::Enable(bool, ocaml_compat::ostr::of_bytes(&b[1..b.len() - 1]))
            } else {
                ParsedInstruction::ParsingError("Label quotation marks were not closed".into())
            }
        } else {
            let parts: Vec<&str> = if s.contains(',') { s.split(',').collect() } else { s.split(' ').collect() };
            let mut e = ParsedInstruction::EnableIndex(bool, Vec::new());
            for i in parts {
                e = match e {
                    ParsedInstruction::EnableIndex(bool, mut l) => match int_of_string_opt(trim(i)) {
                        None => ParsedInstruction::ParsingError(format!(
                            "Invalid index list: {s}. Please put a label inside of quotation marks, e.g. 'label'."
                        )),
                        Some(i) => {
                            l.insert(0, i);
                            ParsedInstruction::EnableIndex(bool, l)
                        }
                    },
                    e => e,
                };
            }
            e
        }
    }
    if let Some(rest) = s.strip_prefix("enable") {
        parse_enable_label(trim(rest), true)
    } else if let Some(rest) = s.strip_prefix("disable") {
        parse_enable_label(trim(rest), false)
    } else {
        ParsedInstruction::ParsingError(format!("Unknown command: {s}"))
    }
}

/// `KaSaUtil.print_only_timing parameters start_time`
fn print_only_timing(parameters: &Parameters, start_time: f64) {
    if rp::get_print_efficiency(parameters) {
        let cpu_time = kappa_logging::channel::sys_time() - start_time;
        let fmt = if cpu_time <= 0.000000001 {
            "%0.12f s."
        } else if cpu_time <= 0.000001 {
            "%0.9f s."
        } else if cpu_time <= 1. {
            "%0.6f s."
        } else if cpu_time <= 10. {
            "%.3f s."
        } else if cpu_time <= 1000. {
            "%3.3f s."
        } else {
            "%3.3g s."
        };
        fprintf(get_logger(parameters), fmt, &mut [Arg::F(cpu_time)]);
    }
}

/// `read_line ()` (stdout flushed first); `None`: `End_of_file`
fn read_line() -> Option<String> {
    use std::io::BufRead;
    ocaml_compat::stdio::flush_out();
    let mut buf = Vec::new();
    match std::io::stdin().lock().read_until(b'\n', &mut buf) {
        Ok(0) | Err(_) => None,
        Ok(_) => {
            if buf.last() == Some(&b'\n') {
                buf.pop();
            }
            Some(ocaml_compat::ostr::of_bytes(&buf))
        }
    }
}

/// `print_and_reset_errors state`
fn print_and_reset_errors(state: State) -> State {
    exception::print(&state.parameters, &state.errors);
    State { errors: empty_exceptions_caught_and_uncaught(), ..state }
}

/// `print_result state`
fn print_result(state: State) -> Result<State, Fatal> {
    let (state, _) = get_reachability_analysis(state)?;
    output_reachability_result(state)
}

/// `KaSaIncremental.main ()` after the first `get_option` (`parameters`)
pub fn main_body(args: &[String], input: &mut Vec<String>, parameters: &Parameters) -> Result<(), Fatal> {
    let log = get_logger(parameters).clone();
    let mut state: Option<State> = None;
    let mut start_time: Option<f64> = None;
    let mut command: Option<String> = Some("restart".into());
    loop {
        if rp::get_print_efficiency(parameters) {
            if let Some(t) = start_time {
                fprintf(&log, "execution took ", &mut []);
                print_only_timing(parameters, t);
                print_newline(&log);
            }
        }
        if start_time.is_some() {
            state = state.map(print_and_reset_errors);
        }
        let s = match command.take() {
            Some(s) => s,
            None => {
                fprintf(&log, "> ", &mut []);
                flush_logger(&log);
                match read_line() {
                    Some(l) => trim(&l).to_string(),
                    None => {
                        // `with End_of_file -> print_newline ()`
                        ocaml_compat::stdio::print_out("\n");
                        ocaml_compat::stdio::flush_out();
                        return Ok(());
                    }
                }
            }
        };
        let now = Some(kappa_logging::channel::sys_time());
        match (s.as_str(), state.take()) {
            ("", st) => {
                state = st;
                start_time = None;
            }
            ("quit" | "q", _) => return Ok(()),
            ("help" | "h", st) => {
                fprintf(&log, "%s", &mut [Arg::s(HELP_MESSAGE)]);
                state = st;
                start_time = None;
            }
            ("restart", _) | (_, None) => {
                let st = export::init(args, input)?;
                let st = if rp::get_compute_symmetries(parameters) { crate::export_sym::get_env(st)?.0 } else { st };
                let (st, _) = get_reachability_analysis(st)?;
                let st = summarize_from_ast(st)?;
                state = Some(st);
                start_time = now;
            }
            ("print rules" | "p rules", Some(st)) => {
                let (st, compilation) = get_compilation(st)?;
                fprintf(
                    &log,
                    "%a",
                    &mut [Arg::A(&mut |f| kappa_grammar::ast::print_parsing_compil_kappa(f, &compilation))],
                );
                state = Some(st);
                start_time = None;
            }
            ("print working set" | "print ws" | "p ws", Some(st)) => {
                let (st, compilation) = get_compilation(st)?;
                fprintf(&log, "%a", &mut [Arg::A(&mut |f| kappa_grammar::ast::print_working_set(f, &compilation))]);
                state = Some(st);
                start_time = None;
            }
            ("print result" | "p result" | "p", Some(st)) => {
                state = Some(print_result(st)?);
                start_time = now;
            }
            ("output influence map" | "o im", Some(st)) => {
                let level = match rp::get_influence_map_accuracy_level(parameters) {
                    PAccuracy::None | PAccuracy::Low => AccuracyLevel::Low,
                    PAccuracy::Medium => AccuracyLevel::Medium,
                    PAccuracy::High | PAccuracy::Full => AccuracyLevel::High,
                };
                state = Some(export::output_internal_influence_map(level, st)?);
                start_time = now;
            }
            ("output contact map" | "o cm", Some(st)) => {
                let level = match rp::get_contact_map_accuracy_level(parameters) {
                    PAccuracy::Medium | PAccuracy::High | PAccuracy::Full => AccuracyLevel::Medium,
                    PAccuracy::None | PAccuracy::Low => AccuracyLevel::Low,
                };
                state = Some(export::output_internal_contact_map(level, st)?);
                start_time = now;
            }
            (input_line, Some(st)) if input_line.len() > 12 && input_line.as_bytes().starts_with(b"update file ") => {
                let st = update_file(parameters, input_line, st)?;
                state = Some(print_result(st)?);
                start_time = now;
            }
            (input_line, Some(st)) => {
                let st = match parse_input(input_line) {
                    ParsedInstruction::Enable(false, i) => {
                        fprintf(&log, "Disabling rule with label '%s'...\n", &mut [Arg::s(i.as_str())]);
                        disable_rule(&i, st)?
                    }
                    ParsedInstruction::Enable(true, i) => {
                        fprintf(&log, "Enabling rule with label '%s'...\n", &mut [Arg::s(i.as_str())]);
                        enable_rule(&i, st)?
                    }
                    ParsedInstruction::EnableIndex(b, i) => {
                        let shown: Vec<String> = i.iter().rev().map(|x| x.to_string()).collect();
                        let msg = if b {
                            "Enabling initial states or rules at index %s...\n"
                        } else {
                            "Disabling initial states or rules at index %s...\n"
                        };
                        fprintf(&log, msg, &mut [Arg::s(shown.join(",").as_str())]);
                        enable_or_disable_rule(b, false, &i, st)?
                    }
                    ParsedInstruction::ParsingError(s) => {
                        let (error, ()) = warn(
                            parameters,
                            st.errors.clone(),
                            (FILE_MAIN, 248),
                            &format!("Parsing error: {s}"),
                            Exn::Exit,
                            (),
                        );
                        State { errors: error, ..st }
                    }
                };
                state = Some(st);
                start_time = now;
            }
        }
    }
}

/// `summarize_from_ast state` (the summary of the model for the later
/// patches, `Diff.summarize_from_ast`: not kept yet, the patches are not
/// ported)
fn summarize_from_ast(state: State) -> Result<State, Fatal> {
    let (state, _compil) = get_compilation(state)?;
    Ok(state)
}

/// `update file F [as G]`: `Export_to_KaSa.patch` (not ported yet: refused)
fn update_file(_parameters: &Parameters, _input: &str, _state: State) -> Result<State, Fatal> {
    Err(Fatal::Text("KaSaIncremental (Rust): \"update file\" is not ported yet".into()))
}
