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
use kappa_kasa::frontend::diff::{self, Diff, NewIndexs, Summary};
use kappa_kasa::frontend::pos;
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
        // as `export.ml`: the analysis runs on the state as the toggle left
        // it, and the rest goes on with the toggle's `error`, so what the
        // analysis logs here (when it was not computed yet) is dropped by
        // `reachability_export` (17f: the switchman compare found Rust
        // answering ERROR where OCaml answers SUCCESS)
        let (state, analyzer) = get_reachability_analysis(state)?;
        let (state, c_compil) = get_c_compilation(state)?;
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
    let mut summary: Summary = Summary::new();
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
                let (st, sum) = summarize_from_ast(st)?;
                summary = sum;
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
                let (sum, st) = update_file(parameters, args, input_line, std::mem::take(&mut summary), st)?;
                summary = sum;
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

/// `summarize_from_ast state`: the summary of the model, for the later
/// patches (17e2, uncommitted)
pub fn summarize_from_ast(state: State) -> Result<(State, Summary), Fatal> {
    let parameters = state.parameters.clone();
    let (state, compil) = get_compilation(state)?;
    let (errors, sum) = diff::summarize_from_ast(&parameters, state.errors.clone(), &compil);
    Ok((State { errors, ..state }, sum))
}

/// `update file F [as G]` (KaSaIncremental.ml): `Export_to_KaSa.patch`;
/// another form is a parsing error (17e2, uncommitted)
fn update_file(parameters: &Parameters, args: &[String], input: &str, summary: Summary, state: State) -> Result<(Summary, State), Fatal> {
    let l: Vec<&str> = input.split(' ').collect();
    let do_not_restart_fixpoint_computation = !kappa_params::config::get().do_restart_fixpoint_iterations;
    match l.as_slice() {
        ["update", "file", patch_file_name] | ["update", "file", patch_file_name, "as", _] => {
            let old_file_name = if l.len() == 5 { l[4] } else { patch_file_name };
            let files = vec![patch_file_name.to_string()];
            let state2 = move || init_patch_files(args, files);
            patch(None, do_not_restart_fixpoint_computation, old_file_name, summary, state, state2)
        }
        _ => {
            let (error, ()) =
                warn(parameters, state.errors.clone(), (FILE_MAIN, 210), &format!("Parsing error: {input}"), Exn::Exit, ());
            Ok((summary, State { errors: error, ..state }))
        }
    }
}

/// `init ~called_from:KaSa ~files ~is_a_patch:true ()`: the options are
/// parsed again (the files of the command line are replaced by the patch)
fn init_patch_files(args: &[String], files: Vec<String>) -> Result<State, Fatal> {
    let mut input = Vec::new();
    let st = export::init(args, &mut input)?;
    let parameters = Parameters { is_a_patch: true, ..st.parameters.clone() };
    Ok(rs::create_state(Some(st.errors.clone()), parameters, rs::Init::Files(files)))
}

/// `working_set_id_of_rule_id i state`
fn working_set_id_of_rule_id(i: CRuleId, state: State) -> Result<(State, Option<i64>), Fatal> {
    let parameters = state.parameters.clone();
    let (state, c_compil) = get_c_compilation(state)?;
    let (errors, rule) = kappa_kasa::ok(NearlyInfImperatif::get(&parameters, state.errors.clone(), i, &c_compil.rules));
    let id_opt = rule.and_then(|r| r.e_rule_working_set_id);
    if rp::get_trace(&parameters) {
        let log = get_logger(&parameters);
        fprintf(log, "WS OF RULE -> rid:%i Wid:%i", &mut [Arg::I(i), Arg::I(id_opt.unwrap_or(-1))]);
        print_newline(log);
    }
    Ok((State { errors, ..state }, id_opt))
}

/// `working_set_id_of_init_id i state` (no line break after the trace)
fn working_set_id_of_init_id(i: i64, state: State) -> Result<(State, Option<i64>), Fatal> {
    let parameters = state.parameters.clone();
    let (state, c_compil) = get_c_compilation(state)?;
    let (errors, init) = kappa_kasa::ok(NearlyInfImperatif::get(&parameters, state.errors.clone(), i, &c_compil.init));
    let id_opt = init.and_then(|r| r.e_init_working_set_id);
    if rp::get_trace(&parameters) {
        fprintf(get_logger(&parameters), "WS OF INIT -> rid:%i Wid:%i", &mut [Arg::I(i), Arg::I(id_opt.unwrap_or(-1))]);
    }
    Ok((State { errors, ..state }, id_opt))
}

/// `permanently_disable_rule_c_id_list` / `permanently_disable_init_c_id_list
/// list state acc`: the working-set ids are consed onto `acc`, and those of
/// `list` are permanently disabled
fn permanently_disable_c_id_list(
    rules: bool,
    list: &[i64],
    state: State,
    acc: Vec<i64>,
) -> Result<(State, Vec<i64>), Fatal> {
    let mut state = state;
    let mut l = acc;
    let mut l2: Vec<i64> = Vec::new();
    // `List.fold_left ... (List.rev list)`
    for index in list.iter().rev() {
        let (st, id_opt) = if rules { working_set_id_of_rule_id(*index, state)? } else { working_set_id_of_init_id(*index, state)? };
        state = st;
        if let Some(i) = id_opt {
            l.insert(0, i);
            l2.insert(0, i);
        }
    }
    let error = state.errors.clone();
    let (error, state, _) = toggle_working_set_boolean_parameters_in_compilation(error, false, state, &l2, true)?;
    Ok((State { errors: error, ..state }, l))
}

/// `permanently_remove l lrules state`: the guard parameters of the
/// working-set ids `l` are removed from the mvbdus of the analysis, the
/// rules `lrules` from its wake-up relation (their guards become false)
fn permanently_remove(l: &[i64], lrules: &[i64], state: State) -> Result<State, Fatal> {
    let (state, c_compil) = get_c_compilation(state)?;
    let parameters = state.parameters.clone();
    let (state, kappa_handler) = get_handler(state)?;
    let map = &c_compil.working_set_valuations;
    let nsites = kappa_kasa::frontend::handler::get_nsites(&kappa_handler);
    let mut errors = state.errors.clone();
    let mut vars: Vec<i64> = Vec::new();
    for elt in l {
        let (e, (id, _)) = map::find_default(&parameters, errors, (-1, Some(false)), elt, map);
        errors = e;
        vars.insert(0, kappa_kasa::frontend::ckappa_sig::mvbdu_var_of_guard(id, nsites));
    }
    vars.sort();
    let state = State { errors, ..state };
    match export::get_reachability_result(&state) {
        None => Ok(state),
        Some(x) => {
            use kappa_kasa::frontend::ckappa_sig::views_bdu;
            // UB-165 (fixed): the list of the variables is built in the
            // handler of the analysis, which removes them with it, and the
            // state gets the analysis' handler (upstream built the list in
            // the state's handler and removed the variables with the
            // analysis' one: the two handlers' tables diverged, and the
            // resumed analysis repeated `project_keep_only` until
            // `Stack_overflow`)
            let mut a = x.borrow_mut();
            let bdu_handler = kappa_reachability::analyzer_headers::get_mvbdu_handler(&a.global).clone();
            let (errors, bdu_handler, hl) = views_bdu::build_variables_list(&parameters, bdu_handler, state.errors.clone(), &vars);
            let state = rs::set_bdu_handler(bdu_handler.clone(), state);
            kappa_reachability::analyzer_headers::set_mvbdu_handler(bdu_handler, &mut a.global);
            let errors = a.map_mvbdu(errors, &mut |parameters, errors, handler, mvbdu| {
                views_bdu::mvbdu_definitely_remove(parameters, handler, errors, mvbdu, &hl)
            });
            let errors = a.remove_rule_list(errors, lrules);
            // the local `set_reachability_result`: the state's handler is
            // the analysis' one
            let state = rs::set_bdu_handler(kappa_reachability::analyzer_headers::get_mvbdu_handler(&a.global).clone(), state);
            Ok(State { errors, ..state })
        }
    }
}

/// `Remanent_state.rename_pos` (the reachability result is not renamed;
/// the imperative arrays of the cckappa compilation are renamed in place,
/// they are shared with the analysis' copy, as upstream)
fn rename_pos_state(rename: kappa_grammar::ast_pos::Rename<'_>, state: State) -> State {
    use kappa_grammar::ast_pos::rename_loc;
    let parameters = state.parameters.clone();
    let errors = state.errors.clone();
    let (errors, handler) = match &state.handler {
        None => (errors, None),
        Some(h) => {
            let (errors, h) = pos::rename_pos_kappa_handler(&parameters, errors, rename, h);
            (errors, Some(Rc::new(h)))
        }
    };
    let compilation = state.compilation.as_ref().map(|c| {
        let mut c = (**c).clone();
        kappa_grammar::ast_pos::rename_pos_parsing_compil(&mut c, rename);
        Rc::new(c)
    });
    let refined_compilation = state.refined_compilation.as_ref().map(|c| {
        let mut c = (**c).clone();
        pos::rename_pos_refined_compil(&mut c, rename);
        Rc::new(c)
    });
    let (errors, c_compil) = match &state.c_compil {
        None => (errors, None),
        Some(c) => {
            let (errors, c) = pos::rename_pos_compil_with_errors(&parameters, errors, rename, c);
            (errors, Some(Rc::new(c)))
        }
    };
    let rule = |r: &kappa_kasa::public_data::Rule| kappa_kasa::public_data::Rule { rule_position: rename_loc(rename, &r.rule_position), ..r.clone() };
    let agent_kind = |a: &kappa_kasa::public_data::AgentKind| kappa_kasa::public_data::AgentKind {
        agent_position: a.agent_position.iter().map(|(l, o)| (rename_loc(rename, l), *o)).collect(),
        ..a.clone()
    };
    let dead_rules = state.dead_rules.as_ref().map(|l| l.iter().map(rule).collect());
    let conditionally_dead_rules = state.conditionally_dead_rules.as_ref().map(|l| l.iter().map(|(r, f)| (rule(r), f.clone())).collect());
    let dead_agents = state.dead_agents.as_ref().map(|l| l.iter().map(agent_kind).collect());
    let conditionally_dead_agents =
        state.conditionally_dead_agents.as_ref().map(|l| l.iter().map(|(a, f)| (agent_kind(a), f.clone())).collect());
    let separating_transitions = state.separating_transitions.as_ref().map(|l| l.iter().map(|(r, x)| (rule(r), x.clone())).collect());
    State {
        errors,
        handler,
        compilation,
        refined_compilation,
        c_compil,
        dead_rules,
        conditionally_dead_rules,
        dead_agents,
        conditionally_dead_agents,
        separating_transitions,
        ..state
    }
}

/// `parse_token show_title ~diff ~patch:state' ~current:state`: the
/// handler of the current model gets the new declarations of the patch
/// (not declared: the scan only checks them)
fn parse_token(diff: &Diff, state2: State, state: State) -> Result<(State, State), Fatal> {
    let (state2, refined2) = export::get_refined_compil(state2)?;
    let parameters = state.parameters.clone();
    let (state, handler) = get_handler(state)?;
    let errors = state.errors.clone();
    let (errors, handler) = kappa_kasa::frontend::list_tokens::scan_incremental_compil(
        true,
        &parameters,
        errors,
        Some((&diff.diff_init.new_elt, &diff.diff_rules.new_elt)),
        &refined2,
        &handler,
    );
    Ok((State { errors, handler: Some(Rc::new(handler)), ..state }, state2))
}

/// `update_reachability_result ?do_not_restart_fixpoint_computation
/// show_title new_indexs state`
fn update_reachability_result(do_not_restart_fixpoint_computation: bool, new_indexs: &NewIndexs, state: State) -> Result<State, Fatal> {
    let (state, c_compil) = get_c_compilation(state)?;
    let (state, handler) = get_handler(state)?;
    let bdu_handler = rs::get_bdu_handler(&state).clone();
    let log_info = state.log_info.clone();
    let parameters = state.parameters.clone();
    let error = state.errors.clone();
    let (state, analyzer, error, log_info) = match export::get_reachability_result(&state) {
        Some(analyzer) => {
            let (error, log_info) = analyzer.borrow_mut().update_main(
                &parameters,
                log_info,
                error,
                bdu_handler,
                c_compil.clone(),
                handler,
                new_indexs,
                do_not_restart_fixpoint_computation,
            );
            (state, analyzer, error, log_info)
        }
        // no former result: `main` (with its printing)
        None => {
            let (state, analyzer) = export::compute_reachability_result(&|_| (), state)?;
            let error = state.errors.clone();
            let log_info = state.log_info.clone();
            (state, analyzer, error, log_info)
        }
    };
    let error = analyzer.borrow_mut().enable_or_disable_rule(error, c_compil);
    let state = reset_reachability_memoized_values(state);
    let state = reachability_export(&analyzer, error, state);
    Ok(State { log_info, ..state })
}

/// `Export.patch ?debug ?do_not_restart_fixpoint_computation
/// ?do_we_show_title ~called_from ?compil ?patch_file_name ~old_file_name
/// ~summary state` (no title shown); `init_patch` builds the state of the
/// patch (`init ?compil ?files ~is_a_patch:true`)
pub fn patch(
    debug: Option<bool>,
    do_not_restart_fixpoint_computation: bool,
    old_file_name: &str,
    summary: Summary,
    state: State,
    init_patch: impl FnOnce() -> Result<State, Fatal>,
) -> Result<(Summary, State), Fatal> {
    let parameters = state.parameters.clone();
    let log = get_logger(&parameters).clone();
    let summary_ast = summary;
    let errors = state.errors.clone();
    let (errors, log_info) = kappa_params::story_profiling::add_event(
        &parameters,
        errors,
        kappa_params::story_profiling::StepKind::KaSaIncrementalDiff,
        None,
        state.log_info.clone(),
    );
    let state = State { log_info: log_info.clone(), ..state };
    let state2 = init_patch()?;
    let state2 = State { errors, ..state2 };
    let (state2, _) = get_compilation(state2)?;
    let old_file = old_file_name.to_string();
    let rename_file = move |loc: &kappa_ds::loc::Loc| Some(kappa_ds::loc::Loc::new(&old_file, loc.from(), loc.to()));
    let state2 = rename_pos_state(&rename_file, state2);
    let (state2, summary_ast2) = summarize_from_ast(state2)?;
    let errors = state2.errors.clone();
    let summary_file = diff::get_file(old_file_name, &summary_ast2);
    let (state, kappa_handler) = get_handler(state)?;
    let next_rule = kappa_kasa::frontend::handler::nrules(&parameters, &errors, &kappa_handler);
    let next_init = kappa_kasa::frontend::handler::ninit(&parameters, &errors, &kappa_handler);
    let next_agent_sig = kappa_kasa::frontend::handler::nagents(&parameters, &errors, &kappa_handler);
    let (errors, the_diff, summary_file) =
        diff::diff(errors, &summary_ast, old_file_name, summary_file, next_rule, next_agent_sig, next_init);
    let summary = diff::update_file(old_file_name, summary_file, summary_ast.clone());
    let removed = diff::remove_of_diff(&the_diff);
    let (errors, kappa_handler) = pos::remove_pos_kappa_handler(&parameters, errors, &|l| removed.contains(l), &kappa_handler);
    let state = State { errors, handler: Some(Rc::new(kappa_handler)), ..state };
    let renaming = diff::renaming_of_diff(&the_diff);
    let rename_diff = |l: &kappa_ds::loc::Loc| renaming.get(l).cloned();
    let state = rename_pos_state(&rename_diff, state);
    let (state, acc) = permanently_disable_c_id_list(true, &the_diff.diff_rules.removed_elt, state, Vec::new())?;
    let (state, acc) = permanently_disable_c_id_list(false, &the_diff.diff_init.removed_elt, state, acc)?;
    let state = permanently_remove(&acc, &the_diff.diff_rules.removed_elt, state)?;
    let (state, handler) = get_handler(state)?;
    let (state, cc_compil) = get_c_compilation(state)?;
    let (errors, new_indexs) = diff::get_new_indexs(&parameters, state.errors.clone(), &handler, &cc_compil);
    let state = State { errors, ..state };
    let (state, state2) = parse_token(&the_diff, state2, state)?;
    let (state, handler) = get_handler(state)?;
    let (_state2, compil) = get_compilation(state2)?;
    let compil_new_elt = diff::cut(&the_diff, &compil);
    let errors = state.errors.clone();
    let (state, old_compilation) = get_compilation(state)?;
    let (compil_new_elt, updated_compilation) = diff::update_ast(compil_new_elt, &old_compilation);
    let state = State { compilation: Some(Rc::new(updated_compilation)), ..state };
    let (errors, c_compil_new_elt) = crate::fe::translate_compil(&parameters, errors, &compil_new_elt);
    let (errors, handler2) = kappa_kasa::frontend::list_tokens::scan_incremental_compil(
        false,
        &parameters,
        errors,
        None,
        &c_compil_new_elt,
        &handler,
    );
    let (errors, handler2, cc_compil2) = crate::fe::translate_c_compil(&parameters, errors, &handler2, &c_compil_new_elt);
    let state = State { errors, ..state };
    let (state, cc_compil) = get_c_compilation(state)?;
    let errors = state.errors.clone();
    let (errors, handler, cc_compil, new_indexs) =
        diff::fuse(&parameters, errors, &handler, &cc_compil, &handler2, &cc_compil2, new_indexs);
    let handler = Rc::new(handler);
    let cc_compil = Rc::new(cc_compil);
    let state = State { errors: errors.clone(), c_compil: Some(cc_compil.clone()), handler: Some(handler.clone()), ..state };
    // UB-166 (fixed): `Remanent_state.reset_patch_memoized_values`: the
    // quark map, the positions of the rules and variables and every
    // influence map (internal, public, bidirectional) of the former model
    // are dropped (upstream kept them: a later influence map converted the
    // stale map with the patched numbers of rules and variables,
    // `Invalid_argument "index out of bounds"` when the patch had fewer
    // variables, and the local influence map read the stale bidirectional
    // map)
    let state = State {
        quark_map: None,
        pos_of_rules_and_vars: None,
        internal_influence_map: Default::default(),
        influence_map: Default::default(),
        bidirectional_influence_map: Default::default(),
        ..state
    };
    let (errors, log_info) = kappa_params::story_profiling::close_event(
        &parameters,
        errors,
        kappa_params::story_profiling::StepKind::KaSaIncrementalDiff,
        None,
        log_info,
    );
    let state = State { log_info, ..state };
    let state = update_reachability_result(do_not_restart_fixpoint_computation, &new_indexs, state)?;
    let debug_mode = match debug {
        None | Some(false) => rp::get_trace(&parameters),
        Some(true) => true,
    };
    let state = if debug_mode {
        let title = |t: &str| {
            fprintf(&log, t, &mut []);
            print_newline(&log);
            print_newline(&log);
            print_newline(&log);
        };
        title("SUMMARIES");
        diff::dump_summary(&state.parameters, &summary_ast);
        title("SUMMARIES (PATCH)");
        diff::dump_summary(&state.parameters, &summary_ast2);
        title("SUMMARIES (OUTPUT)");
        diff::dump_summary(&state.parameters, &summary);
        fprintf(&log, "DIFF", &mut []);
        print_newline(&log);
        // upstream: the error log of the patch before the reachability
        // update (the later errors are dropped)
        let errors = diff::dump_diff(&parameters, errors, &the_diff);
        print_newline(&log);
        if kappa_logging::loggers::formatter_of_logger(&log).is_some() {
            fprintf(&log, "AST (NEW RULES)", &mut []);
            print_newline(&log);
            fprintf(&log, "%a", &mut [Arg::A(&mut |f| kappa_grammar::ast::print_parsing_compil_kappa(f, &compil_new_elt))]);
        }
        fprintf(&log, "CCKAPPA", &mut []);
        print_newline(&log);
        let errors = crate::fe::print_compil(&parameters, errors, &handler, &cc_compil);
        fprintf(&log, "KAPPA HANDLER", &mut []);
        print_newline(&log);
        let errors = crate::fe::print_handler(&parameters, errors, &handler);
        match new_indexs.there_are_new_sites_in_former_agent_types {
            None => fprintf(&log, "some agents have new sites: UNKNOWN", &mut []),
            Some(true) => fprintf(&log, "some agents have new sites", &mut []),
            Some(false) => fprintf(&log, "No agent has new sites", &mut []),
        }
        print_newline(&log);
        let errors = match &new_indexs.this_agent_has_new_sites {
            None => errors,
            Some(a) => {
                let (errors, ()) = kappa_kasa::ok(kappa_toolset::int_storage::QuickNearlyInfImperatif::fold(
                    &parameters,
                    errors,
                    &mut |_, errors, i, b: bool, ()| {
                        fprintf(&log, "Agent: %i %s", &mut [Arg::I(i), Arg::s(if b { "true" } else { "false" })]);
                        print_newline(&log);
                        Ok((errors, ()))
                    },
                    a,
                    (),
                ));
                errors
            }
        };
        State { errors, ..state }
    } else {
        state
    };
    Ok((summary, state))
}
