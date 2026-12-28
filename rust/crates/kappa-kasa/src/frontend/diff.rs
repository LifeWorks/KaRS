//! Port of core/KaSa_rep/frontend/diff.ml (incremental KaSa, 9eab3046a)
//! (17e2, uncommitted): the summaries of a model (its rules, initial
//! states and agent signatures, per file, keyed by their printed form),
//! the diff of two summaries of a file, the extraction of the new elements
//! of a patch (`cut`, `update_ast`) and the fusion of their compilation
//! with the current one (`get_new_indexs`, `fuse`).
//!
//! The summaries built from the ckappa / cckappa compilations
//! (`summarize_from_ckappa`, `summarize_from_cckappa`, `is_new_*`) are not
//! used by the tools and are not ported.

use crate::frontend::cckappa_sig::{Compil, KappaHandler};
use crate::frontend::ckappa_sig::{
    AgentSiteStateStorage, CAgentName, CGuardParameter, CRuleId, CSiteName, NearlyInf, QuickNearlyInf, DUMMY_SITE_NAME,
};
use crate::frontend::handler;
use crate::ok;
use kappa_ds::loc::Loc;
use kappa_grammar::ast::{
    print_ast_agent_sig, print_ast_mix, print_ast_rule, AgentSig, InitStatement, InitT, Mixture, ParametricAgent,
    ParsingCompil, Rule, RuleDef,
};
use kappa_grammar::ast_pos::{diff_locs, PosAcc, locs_agent_sig, locs_compil_rule, locs_init_statement};
use kappa_logging::lfprintf;
use kappa_logging::loggers::print_newline as lprint_newline;
use kappa_params::exception_without_parameter::Errors;
use kappa_params::remanent_parameters::{get_dump_reachability_analysis_diff, get_logger, get_trace};
use kappa_params::remanent_parameters_sig::Parameters;
use kappa_toolset::dictionary::Dictionary;
use kappa_toolset::int_storage::{NearlyInfImperatif, QuickNearlyInfImperatif, Storage};
use ocaml_compat::format::Formatter;
use std::collections::{BTreeMap, HashMap, HashSet};

const FILE: &str = "core/KaSa_rep/frontend/diff.ml";

/// `local_trace`
const LOCAL_TRACE: bool = false;

/// `check ?force (a, b, c, d) parameters string`
fn check(pos: (i64, i64), parameters: &Parameters, string: &str) {
    if LOCAL_TRACE || get_trace(parameters) || get_dump_reachability_analysis_diff(parameters) {
        let s = format!("{}.{}.{}.{} {}", FILE, pos.0, pos.1, pos.1 + 7, string);
        lfprintf!(get_logger(parameters), "%s", s.as_str());
        lprint_newline(get_logger(parameters));
    }
}

/// `print_newline ?force parameters`
fn print_newline(parameters: &Parameters) {
    if LOCAL_TRACE || get_trace(parameters) || get_dump_reachability_analysis_diff(parameters) {
        lprint_newline(get_logger(parameters));
    }
}

/// an element of a summary: the parsed rule (with its working-set index,
/// label and guard), the initial state or the agent signature
pub type SumRule = RuleDef<Rule>;
pub type SumInit = InitStatement<Mixture, Mixture, String>;
pub type SumSig = AgentSig;

/// `summary_file`: the elements of a file by their printed form (OCaml
/// strings: bytes), each with its id
#[derive(Clone, Debug, Default)]
pub struct SummaryFile {
    pub summary_rule_map: BTreeMap<Vec<u8>, (i64, SumRule)>,
    pub summary_init_state_map: BTreeMap<Vec<u8>, (i64, SumInit)>,
    pub summary_agent_sig_map: BTreeMap<Vec<u8>, (i64, SumSig)>,
}

/// `summary`: the summaries of the files, by file name
pub type Summary = BTreeMap<String, SummaryFile>;

/// `diff_elt`; the position lists are in OCaml list order (head first)
#[derive(Clone, Debug, Default)]
pub struct DiffElt {
    pub new_elt: Vec<i64>,
    pub removed_elt: Vec<i64>,
    pub pos_renaming: Vec<(Loc, Loc)>,
    pub pos_removing: Vec<Loc>,
}

/// `diff`
#[derive(Clone, Debug, Default)]
pub struct Diff {
    pub diff_rules: DiffElt,
    pub diff_init: DiffElt,
    pub diff_agent_sig: DiffElt,
}

/// `new_indexs`
#[derive(Clone, Debug)]
pub struct NewIndexs {
    pub next_rule: CRuleId,
    pub next_init: i64,
    pub next_nsites: CSiteName,
    pub next_nr_predicates: CGuardParameter,
    pub next_agent: CAgentName,
    pub this_agent_has_new_sites: Option<QuickNearlyInf<bool>>,
    pub there_are_new_sites_in_former_agent_types: Option<bool>,
    pub next_site_per_agent: Option<NearlyInf<CSiteName>>,
    pub former_dual: Option<AgentSiteStateStorage<(CAgentName, CSiteName, i64)>>,
}

/// `starting_new_elt`
pub fn starting_new_elt() -> NewIndexs {
    NewIndexs {
        next_rule: 0,
        next_init: 0,
        next_nsites: 0,
        next_agent: 0,
        next_site_per_agent: None,
        next_nr_predicates: 0,
        former_dual: None,
        this_agent_has_new_sites: None,
        there_are_new_sites_in_former_agent_types: None,
    }
}

/// `get_file _parameters errors ~filename summary`
pub fn get_file(filename: &str, summary: &Summary) -> SummaryFile {
    summary.get(filename).cloned().unwrap_or_default()
}

/// `renaming_of_diff diff`: `Loc.fun_of_list` of the three renaming lists
/// (a later binding overwrites an earlier one)
pub fn renaming_of_diff(diff: &Diff) -> HashMap<Loc, Loc> {
    let mut m = HashMap::new();
    for l in [&diff.diff_rules.pos_renaming, &diff.diff_init.pos_renaming, &diff.diff_agent_sig.pos_renaming] {
        for (a, b) in l.iter() {
            m.insert(a.clone(), b.clone());
        }
    }
    m
}

/// `remove_of_diff diff`
pub fn remove_of_diff(diff: &Diff) -> HashSet<Loc> {
    let mut s = HashSet::new();
    for l in [&diff.diff_rules.pos_removing, &diff.diff_init.pos_removing, &diff.diff_agent_sig.pos_removing] {
        for a in l.iter() {
            s.insert(a.clone());
        }
    }
    s
}

fn bytes(b: &[u8]) -> String {
    ocaml_compat::ostr::of_bytes(b)
}

/// `dump_summary parameters _error summary`
pub fn dump_summary(parameters: &Parameters, summary: &Summary) {
    let logger = get_logger(parameters);
    lfprintf!(logger, "     RULE_MAP");
    lprint_newline(logger);
    for (s, i) in summary {
        lfprintf!(logger, "         FILE: %s", s.as_str());
        lprint_newline(logger);
        lfprintf!(logger, "             Agent_sig:");
        lprint_newline(logger);
        for (s, (i, _)) in &i.summary_agent_sig_map {
            lfprintf!(logger, "                %s -> %i", bytes(s).as_str(), *i);
            lprint_newline(logger);
        }
        lprint_newline(logger);
        lfprintf!(logger, "             Rules:");
        lprint_newline(logger);
        for (s, (i, _)) in &i.summary_rule_map {
            lfprintf!(logger, "                %s -> %i", bytes(s).as_str(), *i);
            lprint_newline(logger);
        }
        lprint_newline(logger);
        lfprintf!(logger, "             Init:");
        lprint_newline(logger);
        for (s, (i, _)) in &i.summary_init_state_map {
            lfprintf!(logger, "                %s -> %i", bytes(s).as_str(), *i);
            lprint_newline(logger);
        }
        lprint_newline(logger);
        lprint_newline(logger);
    }
}

/// `update_file ~filename summary_file summary`
pub fn update_file(filename: &str, summary_file: SummaryFile, mut summary: Summary) -> Summary {
    summary.insert(filename.to_string(), summary_file);
    summary
}

fn printed(f: impl FnOnce(&mut Formatter)) -> Vec<u8> {
    let mut fmt = Formatter::new();
    f(&mut fmt);
    fmt.print_flush();
    fmt.take_buffer()
}

/// `summarize_from_ast parameters error compil`
pub fn summarize_from_ast(_parameters: &Parameters, error: Errors, compil: &ParsingCompil) -> (Errors, Summary) {
    let is_permanently_disabled = |ws_id: &Option<i64>| match ws_id {
        None => false,
        Some(id) => !matches!(compil.working_set_values.get(id), Some(Some(_))),
    };
    let mut summary = Summary::new();
    for (id, rule) in compil.rules.iter().enumerate() {
        if is_permanently_disabled(&rule.0) {
            continue;
        }
        // `summarize_rule_from_ast`
        let file = rule.3 .1.file().to_string();
        let mut key = match &rule.1 {
            None => Vec::new(),
            Some((x, _)) => x.as_bytes().to_vec(),
        };
        key.push(b'.');
        key.extend(printed(|f| print_ast_rule(f, &rule.3 .0)));
        summary.entry(file).or_default().summary_rule_map.insert(key, (id as i64, rule.clone()));
    }
    for (id, (ws_id, (a, b, init))) in compil.init.iter().enumerate() {
        if is_permanently_disabled(ws_id) {
            continue;
        }
        match init {
            InitT::InitTok(_) => {}
            InitT::InitMix((mix, loc)) => {
                // `summarize_init_state_from_ast`
                let file = loc.file().to_string();
                let key = printed(|f| print_ast_mix(f, mix));
                summary
                    .entry(file)
                    .or_default()
                    .summary_init_state_map
                    .insert(key, (id as i64, (a.clone(), b.clone(), init.clone())));
            }
        }
    }
    for (id, agent_sig) in compil.signatures.iter().enumerate() {
        // `summarize_agent_sig_from_ast`
        let loc = match agent_sig {
            ParametricAgent::Absent(loc) | ParametricAgent::Present((_, loc), _, _) => loc,
        };
        let file = loc.file().to_string();
        let key = printed(|f| print_ast_agent_sig(f, agent_sig));
        summary.entry(file).or_default().summary_agent_sig_map.insert(key, (id as i64, agent_sig.clone()));
    }
    (error, summary)
}

/// `diff_gen diff_pos scan_pos ... ~before ~after ~delta` over one map of
/// the summaries
fn diff_gen<T: Clone>(
    locs: &dyn Fn(&T, &mut PosAcc),
    map_before: &BTreeMap<Vec<u8>, (i64, T)>,
    map_after: &mut BTreeMap<Vec<u8>, (i64, T)>,
    delta: i64,
) -> DiffElt {
    let mut removed_list: Vec<i64> = Vec::new();
    let mut created_list: Vec<i64> = Vec::new();
    let mut extended_created_list: Vec<(Vec<u8>, (i64, T), i64)> = Vec::new();
    // in visiting order (the OCaml lists are the reverse)
    let mut pos_renaming: Vec<(Loc, Loc)> = Vec::new();
    let mut pos_removing: Vec<Loc> = Vec::new();
    let mut keys: Vec<&Vec<u8>> = map_before.keys().chain(map_after.keys()).collect();
    keys.sort();
    keys.dedup();
    let keys: Vec<Vec<u8>> = keys.into_iter().cloned().collect();
    for key in keys {
        match (map_before.get(&key), map_after.get(&key).cloned()) {
            (Some((id, obj)), Some((_, obj2))) => {
                let mut a = PosAcc::default();
                let mut b = PosAcc::default();
                locs(obj, &mut a);
                locs(&obj2, &mut b);
                // two elements of the same printing but of different
                // shapes: `Invalid_argument` upstream (an escaping
                // exception) (17e2, uncommitted)
                if let Err(msg) = diff_locs(&a, &b, &mut pos_renaming) {
                    kappa_params::exception::raise(kappa_params::exn::Exn::InvalidArgument(msg.into()));
                }
                map_after.insert(key, (*id, obj2));
            }
            (Some((id, obj)), None) => {
                removed_list.push(*id);
                let mut a = PosAcc::default();
                locs(obj, &mut a);
                pos_removing.extend(a.locs);
            }
            (None, Some(elt)) => {
                let id = elt.0;
                created_list.push(id);
                extended_created_list.push((key, elt, id));
            }
            (None, None) => {}
        }
    }
    // `add_correct_id set_id extended_created_list map_after delta`
    // (`List.sort` of a list built in reverse: stable on equal ids)
    extended_created_list.reverse();
    extended_created_list.sort_by_key(|(_, _, id)| *id);
    for (next_id, (key, (_, obj), _)) in (delta..).zip(extended_created_list) {
        map_after.insert(key, (next_id, obj));
    }
    removed_list.reverse();
    created_list.reverse();
    pos_renaming.reverse();
    pos_removing.reverse();
    DiffElt { new_elt: created_list, removed_elt: removed_list, pos_renaming, pos_removing }
}

/// `diff ... parameters errors ~before ~filename ~after ~next_rule
/// ~next_agent_sig ~next_init` (with the `Ast.diff_pos_*` and
/// `Ast.fold_pos_*` of `Export.patch`): the diff and the new summary of
/// the file
pub fn diff(
    error: Errors,
    before: &Summary,
    filename: &str,
    after: SummaryFile,
    next_rule: i64,
    next_agent_sig: i64,
    next_init: i64,
) -> (Errors, Diff, SummaryFile) {
    let before = get_file(filename, before);
    let mut after = after;
    let diff_agent_sig = diff_gen(&locs_agent_sig, &before.summary_agent_sig_map, &mut after.summary_agent_sig_map, next_agent_sig);
    let diff_rules = diff_gen(&locs_compil_rule, &before.summary_rule_map, &mut after.summary_rule_map, next_rule);
    let diff_init = diff_gen(&locs_init_statement, &before.summary_init_state_map, &mut after.summary_init_state_map, next_init);
    (error, Diff { diff_rules, diff_init, diff_agent_sig }, after)
}

/// `dump_diff parameters errors diff`
pub fn dump_diff(parameters: &Parameters, errors: Errors, diff: &Diff) -> Errors {
    let logger = get_logger(parameters);
    let list = |l: &[i64]| {
        for i in l {
            lfprintf!(logger, "                %i", *i);
            lprint_newline(logger);
        }
    };
    lfprintf!(logger, "     DIFF");
    lprint_newline(logger);
    lfprintf!(logger, "         REMOVED: ");
    lprint_newline(logger);
    lfprintf!(logger, "             DECL:");
    lprint_newline(logger);
    list(&diff.diff_agent_sig.removed_elt);
    lprint_newline(logger);
    lfprintf!(logger, "             Init:");
    lprint_newline(logger);
    list(&diff.diff_init.removed_elt);
    lprint_newline(logger);
    lfprintf!(logger, "             Rules:");
    lprint_newline(logger);
    list(&diff.diff_rules.removed_elt);
    lprint_newline(logger);
    lprint_newline(logger);
    lfprintf!(logger, "         NEW: ");
    lprint_newline(logger);
    lfprintf!(logger, "             Decl");
    lprint_newline(logger);
    list(&diff.diff_agent_sig.new_elt);
    lprint_newline(logger);
    lfprintf!(logger, "             Init:");
    lprint_newline(logger);
    list(&diff.diff_init.new_elt);
    lprint_newline(logger);
    lfprintf!(logger, "             Rules:");
    lprint_newline(logger);
    list(&diff.diff_rules.new_elt);
    lprint_newline(logger);
    lprint_newline(logger);
    lfprintf!(logger, "         POS renaming : ");
    lprint_newline(logger);
    for (pos, pos2) in &diff.diff_rules.pos_renaming {
        lfprintf!(logger, "                %s -> %s", pos.to_ocaml_string().as_str(), pos2.to_ocaml_string().as_str());
        lprint_newline(logger);
    }
    errors
}

/// `extract index_list list`
fn extract<T: Clone>(index_list: &[i64], list: &[T]) -> Vec<T> {
    let mut idx: Vec<i64> = index_list.to_vec();
    idx.sort();
    let mut out = Vec::new();
    let mut it = idx.into_iter().peekable();
    let mut i = 0i64;
    let mut l = list.iter();
    loop {
        let Some(&h) = it.peek() else { return out };
        match l.next() {
            // `assert false` (an index past the list: the summary is the
            // one of this AST, so not reached)
            None => kappa_params::exception::raise(kappa_params::exn::Exn::Other(
                "Assert_failure(\"core/KaSa_rep/frontend/diff.ml\", 737, 15)".into(),
            )),
            Some(a) => {
                if h == i {
                    out.push(a.clone());
                    it.next();
                }
                i += 1;
            }
        }
    }
}

/// `cut diff ast`: the new rules, initial states and signatures of the patch
pub fn cut(diff: &Diff, ast: &ParsingCompil) -> ParsingCompil {
    ParsingCompil {
        rules: extract(&diff.diff_rules.new_elt, &ast.rules),
        init: extract(&diff.diff_init.new_elt, &ast.init),
        signatures: extract(&diff.diff_agent_sig.new_elt, &ast.signatures),
        ..ast.clone()
    }
}

/// `get_new_indexs parameters errors handler c_compil`
pub fn get_new_indexs(parameters: &Parameters, errors: Errors, h: &KappaHandler, c_compil: &Compil) -> (Errors, NewIndexs) {
    let n = handler::nrules(parameters, &errors, h);
    let (errors, n2) = ok(NearlyInfImperatif::dimension(parameters, errors, &c_compil.init));
    let next_nsites = handler::get_nsites(h);
    let next_nr_predicates = handler::get_nr_guard_parameters(h);
    let dual = h.dual.clone();
    let next_agent = handler::nagents(parameters, &errors, h);
    let (errors, next_site_per_agent) = if next_agent == 0 {
        (errors, None)
    } else {
        let (errors, a) = ok(NearlyInfImperatif::init(parameters, errors, next_agent - 1, &mut |parameters, error, id| {
            check((767, 20), parameters, &format!("init diff agent: {id}"));
            print_newline(parameters);
            let (error, dic) = NearlyInfImperatif::get(parameters, error, id, &h.sites)?;
            match dic {
                None => {
                    check((779, 22), parameters, &format!("init last site {DUMMY_SITE_NAME}"));
                    Ok((error, DUMMY_SITE_NAME))
                }
                Some(dic) => {
                    let (error, a) = Dictionary::last_entry(parameters, error, &dic);
                    check((789, 22), parameters, &format!("init last site {a}"));
                    Ok((error, a))
                }
            }
        }));
        (errors, Some(a))
    };
    (
        errors,
        NewIndexs {
            next_rule: n,
            next_init: n2,
            next_nsites,
            next_nr_predicates,
            next_site_per_agent,
            former_dual: Some(dual),
            next_agent,
            this_agent_has_new_sites: None,
            there_are_new_sites_in_former_agent_types: None,
        },
    )
}

/// `fuse parameters errors handler c_compil handler' c_compil' diff`
pub fn fuse(
    parameters: &Parameters,
    errors: Errors,
    h: &KappaHandler,
    c_compil: &Compil,
    h2: &KappaHandler,
    c_compil2: &Compil,
    diff: NewIndexs,
) -> (Errors, KappaHandler, Compil, NewIndexs) {
    let n = handler::nrules(parameters, &errors, h);
    let n2 = handler::ninit(parameters, &errors, h);
    let (errors, n3) = ok(NearlyInfImperatif::dimension(parameters, errors, &c_compil2.signatures));
    let (errors, (rules, nrules_pred)) = ok(NearlyInfImperatif::fold(
        parameters,
        errors,
        &mut |parameters, errors, i, rule, (rules, _)| {
            let id = i + n;
            let (errors, rules) = NearlyInfImperatif::set(parameters, errors, id, rule, rules)?;
            Ok((errors, (rules, id)))
        },
        &c_compil2.rules,
        (c_compil.rules.clone(), n - 1),
    ));
    let nrules = nrules_pred + 1;
    let (errors, init) = ok(NearlyInfImperatif::fold(
        parameters,
        errors,
        &mut |parameters, errors, i, init, inits| NearlyInfImperatif::set(parameters, errors, i + n2, init, inits),
        &c_compil2.init,
        c_compil.init.clone(),
    ));
    let ninits = n2 + handler::ninit(parameters, &errors, h2);
    let nagents = handler::nagents(parameters, &errors, h2);
    let (errors, this_agent_has_new_sites) = ok(QuickNearlyInfImperatif::create(parameters, errors, nagents));
    let (errors, signatures) = ok(NearlyInfImperatif::fold(
        parameters,
        errors,
        &mut |parameters, errors, i, s, inits| NearlyInfImperatif::set(parameters, errors, i + n3, s, inits),
        &c_compil2.signatures,
        c_compil.signatures.clone(),
    ));
    let (errors, (there_are_new_sites_in_former_agent_types, this_agent_has_new_sites)) = match &diff.next_site_per_agent {
        None => (errors, (false, this_agent_has_new_sites)),
        Some(map) => ok(NearlyInfImperatif::fold(
            parameters,
            errors,
            &mut |p, e, a, b: crate::frontend::ckappa_sig::SiteDic, (bool, m)| {
                let (e, i) = Dictionary::last_entry(p, e, &b);
                let (e, j) = match NearlyInfImperatif::unsafe_get(p, e, a, map)? {
                    (e, None) => (e, -1),
                    (e, Some(a)) => (e, a),
                };
                if i != j {
                    let (e, m) = QuickNearlyInfImperatif::set(p, e, a, true, m)?;
                    Ok((e, (true, m)))
                } else {
                    Ok((e, (bool, m)))
                }
            },
            &h2.sites,
            (false, this_agent_has_new_sites),
        )),
    };
    (
        errors,
        KappaHandler { nrules, ninits, ..h2.clone() },
        // UB-166 (17g): the variables of the patched model (upstream keeps the
        // former model's, while the handler counts the patched model's)
        Compil {
            rules,
            init,
            signatures,
            working_set_valuations: c_compil2.working_set_valuations.clone(),
            variables: c_compil2.variables.clone(),
            ..c_compil.clone()
        },
        NewIndexs {
            this_agent_has_new_sites: Some(this_agent_has_new_sites),
            there_are_new_sites_in_former_agent_types: Some(there_are_new_sites_in_former_agent_types),
            ..diff
        },
    )
}

/// `update_ast added_elements_compil old_compil`: the new elements (with
/// their working-set indexes) and the updated compilation
pub fn update_ast(added: ParsingCompil, old_compil: &ParsingCompil) -> (ParsingCompil, ParsingCompil) {
    let rules = added.rules.clone();
    let inits = added.init.clone();
    let (updated, (rt, it)) = kappa_grammar::cst::compute_ws_values(true, &[], rules, inits, old_compil.clone());
    let renamed_rules = updated.rules[rt..].to_vec();
    let renamed_init = updated.init[it..].to_vec();
    (
        ParsingCompil {
            init: renamed_init,
            rules: renamed_rules,
            working_set_values: updated.working_set_values.clone(),
            ..added
        },
        updated,
    )
}
