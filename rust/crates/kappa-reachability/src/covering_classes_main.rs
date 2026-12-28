//! Port of core/KaSa_rep/reachability_analysis/covering_classes_main.ml:
//! the covering classes of each agent (the sites some rule tests
//! together), cleaned of the classes included in another one, and the
//! site <-> mvbdu variable correspondence of each class.

use crate::common_map;
use crate::covering_classes_type::{
    self as cct, AgentCvMap, CoveringClasses, CvId, CvIdNearlyInfIntStorageImperatif as CvS, CvSet,
    DUMMY_CV_ID, PairDic, PredicateCoveringClasses, Remanent, get_pair_agent_cv,
};
use kappa_kasa::frontend::cckappa_sig::{Agent, Compil, DiffViews, KappaHandler, Views};
use kappa_kasa::frontend::ckappa_sig::{
    AgentSiteOrGuardMap, CAgentName, CGuardParameter, CMvbduVar, CSiteName, CSiteOrGuardP, DUMMY_MVBDU_VAR_1,
    NearlyInf, QuickNearlyInf, SiteMap, SiteOrGuardSet,
};
use kappa_kasa::frontend::handler;
use kappa_kasa::ok;
use kappa_params::exception::{check_point, warn};
use kappa_params::exception_without_parameter::Errors;
use kappa_params::exn::Exn;
use kappa_params::remanent_parameters::{get_logger, update_prefix};
use kappa_params::remanent_parameters_sig::Parameters;
use kappa_toolset::int_storage::{NearlyInfImperatif as N, QuickNearlyInfImperatif as Q, Storage};
use kappa_toolset::map_wrapper::{map as wmap, set as wset};
use kappa_logging::lfprintf;

const FILE: &str = "core/KaSa_rep/reachability_analysis/covering_classes_main.ml";

type DiffAgent = kappa_kasa::frontend::cckappa_sig::ProperAgent<
    SiteMap<
        kappa_kasa::frontend::cckappa_sig::Port<
            kappa_kasa::frontend::cckappa_sig::Interval<kappa_kasa::frontend::ckappa_sig::CState>,
        >,
    >,
>;

pub const TRACE: bool = false;

/// `compare_unit_covering_class_id _ _`
fn compare_unit_covering_class_id<A>(_: &A, _: &A) -> i64 {
    DUMMY_CV_ID
}

/// the agents with a new covering class, and whether there is one
/// (`bool Agent_type_quick_nearly_Inf_Int_storage_Imperatif.t * bool`,
/// 9eab3046a) (17d2, uncommitted)
pub type ModifiedAgents = (QuickNearlyInf<bool>, bool);

/// the contribution of `clean_classes`: the new covering classes, the
/// last allocated first (17d2, uncommitted)
pub type NewCvList = Vec<(CvId, Vec<CSiteOrGuardP>)>;

/// the triples `(cv_id, list, set)` of an agent type
pub type TripleList = Vec<(CvId, Vec<CSiteOrGuardP>, SiteOrGuardSet)>;

/// an empty `modified_agents` (17d2, uncommitted)
pub fn empty_modified_agents(parameters: &Parameters, error: Errors) -> (Errors, ModifiedAgents) {
    let (error, a) = ok(Q::create(parameters, error, 0));
    (error, (a, false))
}

/// `compute_cv_max ?start_cv parameters error agent_type` (17d2, uncommitted)
pub fn compute_cv_max(
    start_cv: Option<&NearlyInf<CvId>>,
    parameters: &Parameters,
    error: Errors,
    agent_type: CAgentName,
) -> (Errors, i64) {
    match start_cv {
        None => (error, -1),
        Some(a) => match ok(N::get(parameters, error, agent_type, a)) {
            (error, None) => (error, -1),
            (error, Some(i)) => (error, cct::int_of_cv_id(i)),
        },
    }
}

/// `ignore_cv ~cv_max cv_id` (17d2, uncommitted)
pub fn ignore_cv(cv_max: i64, cv_id: CvId) -> bool {
    cct::int_of_cv_id(cv_id) < cv_max
}

/// `is_new_rule ~start k` (17d2, uncommitted)
pub fn is_new_rule(start: Option<i64>, k: i64) -> bool {
    match start {
        None => true,
        Some(max_rule) => k > max_rule,
    }
}

/// `see_agent ~modified_agents parameters error agent_type`
/// (17d2, uncommitted)
pub fn see_agent(
    modified_agents: ModifiedAgents,
    parameters: &Parameters,
    error: Errors,
    agent_type: CAgentName,
) -> (Errors, ModifiedAgents) {
    let (a, _) = modified_agents;
    let (error, a) = ok(Q::set(parameters, error, agent_type, true, a));
    (error, (a, true))
}

/// `is_there_new_cv ~modified_agents` (17d2, uncommitted)
pub fn is_there_new_cv(modified_agents: &ModifiedAgents) -> bool {
    modified_agents.1
}

/// `is_there_new_cv_in_agent ~modified_agents parameters error agent`
/// (17d2, uncommitted)
pub fn is_there_new_cv_in_agent(
    modified_agents: &ModifiedAgents,
    parameters: &Parameters,
    error: Errors,
    agent: CAgentName,
) -> (Errors, bool) {
    match ok(Q::unsafe_get(parameters, error, agent, &modified_agents.0)) {
        (error, None) => (error, false),
        (error, Some(a)) => (error, a),
    }
}

/// `collect_modified_map parameters error kappa_handler diff_reverse store_modified_map`
pub fn collect_modified_map(
    parameters: &Parameters,
    error: Errors,
    kappa_handler: &KappaHandler,
    diff_reverse: &DiffViews,
    store_modified_map: QuickNearlyInf<SiteMap<CSiteName>>,
) -> (Errors, QuickNearlyInf<SiteMap<CSiteName>>) {
    ok(Q::fold(
        parameters,
        error,
        &mut |parameters,
              error,
              _agent_id,
              site_modif: DiffAgent,
              store_modified_map: QuickNearlyInf<SiteMap<CSiteName>>| {
            let agent_type = site_modif.agent_name;
            let (error, old_map) =
                match Q::unsafe_get(parameters, error, agent_type, &store_modified_map)? {
                    (error, None) => (error, SiteMap::empty()),
                    (error, Some(m)) => (error, m),
                };
            let (error2, new_map) =
                site_modif
                    .agent_interface
                    .fold(
                        (error.clone(), old_map),
                        &mut |site, _port, (error, current_map)| {
                            let (error, b) = handler::is_counter(
                                parameters,
                                error,
                                kappa_handler,
                                agent_type,
                                *site,
                            );
                            if b {
                                (error, current_map)
                            } else {
                                wmap::add_or_overwrite(
                                    parameters,
                                    error,
                                    *site,
                                    *site,
                                    &current_map,
                                )
                            }
                        },
                    );
            let error = check_point(parameters, error, error2, (FILE, 90), "", Exn::Exit);
            let (error2, store_modified_map) = if new_map.is_empty() {
                (error.clone(), store_modified_map)
            } else {
                Q::set(
                    parameters,
                    error.clone(),
                    agent_type,
                    new_map,
                    store_modified_map,
                )?
            };
            let error = check_point(parameters, error, error2, (FILE, 103), "", Exn::Exit);
            Ok((error, store_modified_map))
        },
        diff_reverse,
        store_modified_map,
    ))
}

/// `collect_covering_classes_regular parameters error kappa_handler views diff_reverse store_result`
pub fn collect_covering_classes_regular(
    parameters: &Parameters,
    error: Errors,
    kappa_handler: &KappaHandler,
    views: &Views,
    diff_reverse: &DiffViews,
    store_result: QuickNearlyInf<Vec<Vec<CSiteName>>>,
) -> (Errors, QuickNearlyInf<Vec<Vec<CSiteName>>>) {
    type St = QuickNearlyInf<Vec<Vec<CSiteName>>>;
    ok(Q::fold2_common(
        parameters,
        error,
        &mut |parameters,
              error,
              _agent_id,
              agent: Agent,
              site_modif: DiffAgent,
              store_result: St| {
            if site_modif.agent_interface.is_empty() {
                return Ok((error, store_result));
            }
            match agent {
                Agent::Ghost | Agent::UnknownAgent(..) => Ok((error, store_result)),
                Agent::DeadAgent(agent, ..) | Agent::Agent(agent) => {
                    let agent_type = agent.agent_name;
                    // the sites, decreasing
                    let (error, site_list) = agent.agent_interface.fold(
                        (error, Vec::new()),
                        &mut |site, _, (error, mut current_list)| {
                            let (error, b) = handler::is_counter(
                                parameters,
                                error,
                                kappa_handler,
                                agent_type,
                                *site,
                            );
                            if !b {
                                current_list.insert(0, *site);
                            }
                            (error, current_list)
                        },
                    );
                    if site_list.is_empty() {
                        return Ok((error, store_result));
                    }
                    let (error, mut old_list) =
                        match Q::unsafe_get(parameters, error, agent_type, &store_result)? {
                            (error, None) => (error, Vec::new()),
                            (error, Some(l)) => (error, l),
                        };
                    let mut rev = site_list;
                    rev.reverse();
                    old_list.insert(0, rev);
                    Q::set(parameters, error, agent_type, old_list, store_result)
                }
            }
        },
        views,
        diff_reverse,
        store_result,
    ))
}

/// `collect_covering_classes_side_effects parameters error _kappa_handler remove store_result`
pub fn collect_covering_classes_side_effects(
    parameters: &Parameters,
    error: Errors,
    remove: &[(
        kappa_kasa::frontend::ckappa_sig::CAgentId,
        kappa_kasa::frontend::cckappa_sig::ProperAgent<
            kappa_kasa::frontend::cckappa_sig::Interface<()>,
        >,
        Vec<CSiteName>,
    )],
    store_result: QuickNearlyInf<Vec<Vec<CSiteName>>>,
) -> (Errors, QuickNearlyInf<Vec<Vec<CSiteName>>>) {
    let mut acc = (error, store_result);
    for (_, agent, list) in remove {
        let (error, store_result) = acc;
        // increasing
        let declared: Vec<CSiteName> =
            agent
                .agent_interface
                .fold(Vec::new(), &mut |site, _, mut l| {
                    l.push(*site);
                    l
                });
        let (error, mut new_list) = match ok(Q::unsafe_get(
            parameters,
            error,
            agent.agent_name,
            &store_result,
        )) {
            (error, None) => (error, Vec::new()),
            (error, Some(l)) => (error, l),
        };
        for site in list {
            // List.merge compare declared [site]
            let pos = declared.iter().take_while(|d| *d <= site).count();
            let mut merged = declared.clone();
            merged.insert(pos, *site);
            new_list.insert(0, merged);
        }
        acc = ok(Q::set(
            parameters,
            error,
            agent.agent_name,
            new_list,
            store_result,
        ));
    }
    acc
}

/// `scan_rule_covering_classes parameters error kappa_handler rule classes`
pub fn scan_rule_covering_classes(
    parameters: &Parameters,
    error: Errors,
    kappa_handler: &KappaHandler,
    rule: &kappa_kasa::frontend::cckappa_sig::Rule,
    classes: CoveringClasses,
) -> (Errors, CoveringClasses) {
    let (error, store_modified_map) = collect_modified_map(
        parameters,
        error,
        kappa_handler,
        &rule.diff_reverse,
        classes.store_modified_map,
    );
    let (error, store_covering_classes) = collect_covering_classes_regular(
        parameters,
        error,
        kappa_handler,
        &rule.rule_lhs.views,
        &rule.diff_reverse,
        classes.store_covering_classes,
    );
    let (error, store_covering_classes) = collect_covering_classes_side_effects(
        parameters,
        error,
        &rule.actions.remove,
        store_covering_classes,
    );
    (
        error,
        CoveringClasses {
            store_modified_map,
            store_covering_classes,
        },
    )
}

/// `scan_rule_set_covering_classes parameters error handler rules`
pub fn scan_rule_set_covering_classes(
    parameters: &Parameters,
    error: Errors,
    handler: &KappaHandler,
    rules: &<N as Storage>::T<kappa_kasa::frontend::cckappa_sig::EnrichedRule>,
) -> (Errors, CoveringClasses) {
    scan_rule_set_covering_classes_gen(None, parameters, error, handler, rules)
}

/// `scan_rule_set_covering_classes ?start`: with new indexes, only the
/// new sites become singleton classes and only the new rules are scanned
/// (17e2, uncommitted)
pub fn scan_rule_set_covering_classes_gen(
    start: Option<&kappa_kasa::frontend::diff::NewIndexs>,
    parameters: &Parameters,
    error: Errors,
    handler: &KappaHandler,
    rules: &<N as Storage>::T<kappa_kasa::frontend::cckappa_sig::EnrichedRule>,
) -> (Errors, CoveringClasses) {
    let n_agents = handler.nagents;
    let (error, init_modif_map) = ok(Q::create_biggest_key(parameters, error, n_agents));
    let (error, init_class) = ok(Q::create_biggest_key(parameters, error, n_agents));
    let last_site = |parameters: &Parameters, error: Errors, ag: CAgentName| -> (Errors, CSiteName) {
        match start {
            None => (error, -1),
            Some(new_index) => match &new_index.next_site_per_agent {
                None => (error, -1),
                Some(a) => match ok(N::unsafe_get(parameters, error, ag, a)) {
                    (error, None) => {
                        if ag >= new_index.next_agent {
                            (error, -1)
                        } else {
                            warn(parameters, error, (FILE, 265), "This agent should be in the data-structure", Exn::Exit, -1)
                        }
                    }
                    (error, Some(a)) => (error, a),
                },
            },
        }
    };
    // add each singleton as a covering class
    let (error, init_class) = ok(N::fold(
        parameters,
        error,
        &mut |parameters,
              error,
              agent_type,
              b: kappa_kasa::frontend::ckappa_sig::SiteDic,
              init_class: QuickNearlyInf<Vec<Vec<CSiteName>>>| {
            type St = QuickNearlyInf<Vec<Vec<CSiteName>>>;
            let (error, last_site) = last_site(parameters, error, agent_type);
            let r = kappa_kasa::frontend::ckappa_sig::SiteDic::fold(
                &mut |_, _, b, acc: Result<(Errors, St), Exn>| {
                    let (error, init_class) = acc?;
                    if b <= last_site {
                        return Ok((error, init_class));
                    }
                    let (error, bool) =
                        handler::is_counter(parameters, error, handler, agent_type, b);
                    if bool {
                        Ok((error, init_class))
                    } else {
                        let (error, l2) =
                            match Q::unsafe_get(parameters, error, agent_type, &init_class)? {
                                (error, None) => (error, vec![vec![b]]),
                                (error, Some(mut l)) => {
                                    l.insert(0, vec![b]);
                                    (error, l)
                                }
                            };
                        Q::set(parameters, error, agent_type, l2, init_class)
                    }
                },
                &b,
                Ok((error, init_class)),
            );
            let (error, init_class) = r?;
            Ok((error, init_class))
        },
        &handler.sites,
        init_class,
    ));
    let init_class = CoveringClasses {
        store_modified_map: init_modif_map,
        store_covering_classes: init_class,
    };
    let start_rule = start.map(|a| a.next_rule).unwrap_or(0);
    ok(N::fold(
        parameters,
        error,
        &mut |parameters,
              error,
              rule_id,
              rule: kappa_kasa::frontend::cckappa_sig::EnrichedRule,
              classes| {
            if rule_id < start_rule {
                return Ok((error, classes));
            }
            Ok(scan_rule_covering_classes(
                parameters,
                error,
                handler,
                &rule.e_rule_c_rule,
                classes,
            ))
        },
        rules,
        init_class,
    ))
}

/// `length_sorted l`
pub fn length_sorted(l: &[Vec<CSiteName>]) -> Vec<Vec<CSiteName>> {
    // List.rev_map, List.sort (stable) on the length, List.rev_map
    let mut v: Vec<Vec<CSiteName>> = l.iter().rev().cloned().collect();
    v.sort_by_key(|x| x.len());
    v.reverse();
    v
}

/// `store_remanent parameters error covering_class _modified_map remanent
/// _nr_guard_parameters`: the guard parameters are no longer added to the
/// covering classes; the new class is also returned (9eab3046a)
/// (17d2, uncommitted)
pub fn store_remanent(
    parameters: &Parameters,
    error: Errors,
    covering_class: &[CSiteName],
    remanent: &Remanent,
    _nr_guard_parameters: CGuardParameter,
) -> (Errors, Remanent, (CvId, Vec<CSiteOrGuardP>)) {
    let covering_class_with_guard_p: Vec<CSiteOrGuardP> =
        covering_class.iter().map(|x| CSiteOrGuardP::Site(*x)).collect();
    let pointer_backward = remanent.store_pointer_backward.clone();
    let good_covering_class = &remanent.store_dic;
    let (error, output) = PairDic::allocate(
        parameters,
        error,
        &mut compare_unit_covering_class_id,
        covering_class_with_guard_p.clone(),
        (),
        &mut |_| (),
        good_covering_class,
    );
    let (error, (cv_id, store_dic)) = match output {
        Some((id, _, _, dic)) => (error, (id, dic)),
        None => warn(
            parameters,
            error,
            (FILE, 371),
            "",
            Exn::Exit,
            (DUMMY_CV_ID, good_covering_class.clone()),
        ),
    };
    let mut acc = (error, pointer_backward);
    for old_cv_id in covering_class {
        let (error, pointer_backward) = acc;
        let (error, old_cv_set) = match ok(N::unsafe_get(
            parameters,
            error,
            *old_cv_id,
            &pointer_backward,
        )) {
            (error, None) => (error, CvSet::empty()),
            (error, Some(s)) => (error, s),
        };
        let (error2, new_cv_set) = wset::add(parameters, error.clone(), cv_id, &old_cv_set);
        let error = check_point(parameters, error, error2, (FILE, 392), "", Exn::Exit);
        acc = ok(N::set(
            parameters,
            error,
            *old_cv_id,
            new_cv_set,
            pointer_backward,
        ));
    }
    let (error, pointer_backward) = acc;
    (
        error,
        Remanent {
            store_pointer_backward: pointer_backward,
            store_dic,
        },
        (cv_id, covering_class_with_guard_p),
    )
}

/// `clean_classes ?patch parameters error covering_classes modified_map
/// nr_guard_parameters`: also whether a class was added and the new
/// classes, the last one first (9eab3046a) (17d2, uncommitted)
pub fn clean_classes(
    parameters: &Parameters,
    error: Errors,
    covering_classes: &[Vec<CSiteName>],
    nr_guard_parameters: CGuardParameter,
) -> (Errors, bool, Remanent, NewCvList) {
    clean_classes_patch(None, parameters, error, covering_classes, nr_guard_parameters)
}

/// `clean_classes ?patch`: the former remanent of the agent type, if any
/// (17e2, uncommitted)
pub fn clean_classes_patch(
    patch: Option<Remanent>,
    parameters: &Parameters,
    error: Errors,
    covering_classes: &[Vec<CSiteName>],
    nr_guard_parameters: CGuardParameter,
) -> (Errors, bool, Remanent, NewCvList) {
    let (error, init_remanent) = match patch {
        Some(a) => (error, a),
        None => {
            let (error, init_pointer) = ok(N::create(parameters, error, 0));
            let init_store_dic = PairDic::init();
            (
                error,
                Remanent {
                    store_pointer_backward: init_pointer,
                    store_dic: init_store_dic,
                },
            )
        }
    };
    let current_covering_classes = length_sorted(covering_classes);
    let mut acc = (error, false, init_remanent, NewCvList::new());
    for covering_class in &current_covering_classes {
        let (error, bool, remanent, mut contrib) = acc;
        // `store_remanent`, the new class consed onto `contrib`
        let store = |error: Errors, remanent: &Remanent, contrib: NewCvList| {
            let (error, remanent, elt) =
                store_remanent(parameters, error, covering_class, remanent, nr_guard_parameters);
            let mut contrib = contrib;
            contrib.insert(0, elt);
            (error, true, remanent, contrib)
        };
        acc = match covering_class.split_first() {
            None => (error, bool, remanent, contrib),
            Some((t, tl)) => {
                let pointer_backward = &remanent.store_pointer_backward;
                let (error, potential_supersets) =
                    match ok(N::unsafe_get(parameters, error, *t, pointer_backward)) {
                        (error, None) => (error, CvSet::empty()),
                        (error, Some(set)) => (error, set),
                    };
                if potential_supersets.is_empty() {
                    store(error, &remanent, contrib)
                } else {
                    // `aux error to_visit potential_supersets`: the error
                    // log is threaded through the iterations (UB-115;
                    // upstream each one restarted from the closure's log,
                    // dropping the errors of the previous ones)
                    let mut to_visit = tl;
                    let mut potential_supersets = potential_supersets;
                    let mut error = error;
                    loop {
                        match to_visit.split_first() {
                            None => break (error, bool, remanent, std::mem::take(&mut contrib)),
                            Some((t2, tl2)) => {
                                let (e, potential_supersets2) = match ok(N::unsafe_get(
                                    parameters,
                                    error,
                                    *t2,
                                    pointer_backward,
                                )) {
                                    (error, None) => (error, CvSet::empty()),
                                    (error, Some(set)) => (error, set),
                                };
                                let (error2, potential_superset) = wset::inter(
                                    parameters,
                                    e.clone(),
                                    &potential_supersets,
                                    &potential_supersets2,
                                );
                                error = check_point(
                                    parameters,
                                    e,
                                    error2,
                                    (FILE, 492),
                                    "",
                                    Exn::Exit,
                                );
                                if potential_superset.is_empty() {
                                    break store(error, &remanent, std::mem::take(&mut contrib));
                                }
                                to_visit = tl2;
                                potential_supersets = potential_superset;
                            }
                        }
                    }
                }
            }
        };
    }
    acc
}

/// the result of `scan_rule_set_remanent`: the cleaned classes, the
/// agents with new classes, `start_cv` and the new classes per agent
/// (17d2, uncommitted)
pub type RemanentResult = (
    QuickNearlyInf<Remanent>,
    ModifiedAgents,
    Option<NearlyInf<CvId>>,
    QuickNearlyInf<NewCvList>,
);

/// `scan_rule_set_remanent ?patch ~modified_agents parameters error
/// kappa_handler rules` (no patch: `start_cv` is `None`) (9eab3046a)
/// (17d2, uncommitted)
pub fn scan_rule_set_remanent(
    modified_agents: ModifiedAgents,
    parameters: &Parameters,
    error: Errors,
    handler: &KappaHandler,
    rules: &<N as Storage>::T<kappa_kasa::frontend::cckappa_sig::EnrichedRule>,
) -> (Errors, RemanentResult) {
    scan_rule_set_remanent_gen(None, modified_agents, parameters, error, handler, rules)
}

/// `scan_rule_set_remanent ?patch:(former classes, new_indexs)`: the
/// former remanents are extended with the classes of the new sites and of
/// the new rules; `start_cv` is the first new class id of each former
/// agent type (17e2, uncommitted)
pub fn scan_rule_set_remanent_gen(
    patch: Option<(&PredicateCoveringClasses, &kappa_kasa::frontend::diff::NewIndexs)>,
    modified_agents: ModifiedAgents,
    parameters: &Parameters,
    error: Errors,
    handler: &KappaHandler,
    rules: &<N as Storage>::T<kappa_kasa::frontend::cckappa_sig::EnrichedRule>,
) -> (Errors, RemanentResult) {
    let (error, init_result, start, next_agent) = match patch {
        None => {
            let (error, init) = ok(Q::create(parameters, error, 0));
            (error, init, None, 0)
        }
        Some((init_result, nr)) => (error, init_result.store_covering_classes_predicate.clone(), Some(nr), nr.next_agent),
    };
    let (error, patch_remanent) = ok(Q::create(parameters, error, 0));
    let (error, start_cv): (Errors, Option<NearlyInf<CvId>>) = if next_agent == 0 {
        (error, None)
    } else {
        let (error, a) = ok(N::init(parameters, error, next_agent - 1, &mut |parameters, error, id| {
            match Q::unsafe_get(parameters, error, id, &init_result)? {
                (error, None) => Ok((error, DUMMY_CV_ID)),
                (error, Some(a)) => {
                    let a: Remanent = a;
                    let (error, a) = PairDic::last_entry(parameters, error, &a.store_dic);
                    Ok((error, cct::next_cv_id(a)))
                }
            }
        }));
        (error, Some(a))
    };
    let (error, store_covering_classes) =
        scan_rule_set_covering_classes_gen(start, parameters, error, handler, rules);
    let result_covering_classes = &store_covering_classes.store_covering_classes;
    type Acc = (QuickNearlyInf<Remanent>, ModifiedAgents, QuickNearlyInf<NewCvList>);
    let (error, (remanent_dictionary, modified_agents, patch_remanent)) = ok(Q::fold(
        parameters,
        error,
        &mut |parameters,
              error,
              agent_type,
              covering_class: Vec<Vec<CSiteName>>,
              (init_remanent, modified_agents, patch_remanent): Acc| {
            let (error, _modified_map) = match Q::unsafe_get(
                parameters,
                error,
                agent_type,
                &store_covering_classes.store_modified_map,
            )? {
                (error, None) => (error, SiteMap::empty()),
                (error, Some(m)) => (error, m),
            };
            let (error, patch) = Q::unsafe_get(parameters, error, agent_type, &init_remanent)?;
            let (error, bool, store_remanent_dic, new_cv_list) = clean_classes_patch(
                patch,
                parameters,
                error,
                &covering_class,
                handler::get_nr_guard_parameters(handler),
            );
            let (error, modified_agents) = if bool {
                see_agent(modified_agents, parameters, error, agent_type)
            } else {
                (error, modified_agents)
            };
            let (error, get_number_cv) =
                PairDic::last_entry(parameters, error, &store_remanent_dic.store_dic);
            let number_cv = cct::int_of_cv_id(get_number_cv) + 1;
            // UB-115: the errors of the dump are kept and it prints on the
            // logger (upstream: dropped, and printed on stdout)
            let error = if parameters.marshalisable_parameters.dump_site_dependencies {
                let parameters = update_prefix(parameters, "");
                let logger = get_logger(&parameters);
                let (error, agent_string) =
                    handler::string_of_agent(&parameters, error, handler, agent_type);
                PairDic::iter(
                    &parameters,
                    error,
                    &mut |parameters, error, elt_id, site_type_list, _, _| {
                        lfprintf!(
                            logger,
                            "%s",
                            format!("Potential dependencies between sites:Number of covering classes:{number_cv}\n")
                                .as_str()
                        );
                        lfprintf!(
                            logger,
                            "%s",
                            format!(
                                "Potential dependencies between sites:\nagent_type:{agent_type}:{agent_string}:covering_class_id:{}\n",
                                cct::int_of_cv_id(elt_id)
                            )
                            .as_str()
                        );
                        let mut error = error;
                        for site_type in site_type_list {
                            let (e, site_string) = handler::string_of_site_or_guard(
                                parameters, error, handler, None, false, agent_type, *site_type,
                            );
                            error = e;
                            match site_type {
                                CSiteOrGuardP::Site(s) => {
                                    lfprintf!(logger, "%s", format!("site_type:{s}:{site_string}\n").as_str())
                                }
                                CSiteOrGuardP::GuardP(g) => {
                                    lfprintf!(logger, "%s", format!("guard_parameter:{g}:{site_string}\n").as_str())
                                }
                            }
                        }
                        error
                    },
                    &store_remanent_dic.store_dic,
                )
            } else {
                error
            };
            let (error, store_remanent) = Q::set(
                parameters,
                error,
                agent_type,
                store_remanent_dic,
                init_remanent,
            )?;
            let (error, patch_remanent) = Q::set(parameters, error, agent_type, new_cv_list, patch_remanent)?;
            Ok((error, (store_remanent, modified_agents, patch_remanent)))
        },
        result_covering_classes,
        (init_result, modified_agents, patch_remanent),
    ));
    (error, (remanent_dictionary, modified_agents, start_cv, patch_remanent))
}

/// `covering_classes ?patch ~modified_agents parameters error handler
/// cc_compil` (17d2, uncommitted)
pub fn covering_classes(
    modified_agents: ModifiedAgents,
    parameters: &Parameters,
    error: Errors,
    handler: &KappaHandler,
    cc_compil: &Compil,
) -> (Errors, RemanentResult) {
    let parameters = update_prefix(parameters, "agent_type:");
    scan_rule_set_remanent(modified_agents, &parameters, error, handler, &cc_compil.rules)
}

/// `init_predicate_covering_classes parameters error`
pub fn init_predicate_covering_classes(
    parameters: &Parameters,
    error: Errors,
) -> (Errors, PredicateCoveringClasses) {
    let (error, init_covering_classes) = ok(Q::create(parameters, error, 0));
    let (error, init_remanent_triple) = ok(Q::create(parameters, error, 0));
    let (error, init_site_correspondence) = ok(Q::create(parameters, error, 0));
    (
        error,
        PredicateCoveringClasses {
            store_covering_classes_predicate: init_covering_classes,
            store_list_of_site_type_in_covering_classes: AgentCvMap::empty(),
            store_covering_classes_id: AgentSiteOrGuardMap::empty(),
            store_remanent_triple: init_remanent_triple,
            site_correspondence: init_site_correspondence,
        },
    )
}

/// `site_covering_classes ?patch ~patch_remanent parameters error`: folds
/// over the new classes of each agent (the last allocated first) since
/// 9eab3046a, so that the lists of class ids of the sites are increasing
/// (they were decreasing) (17d2, uncommitted)
pub fn site_covering_classes(
    parameters: &Parameters,
    error: Errors,
    patch_remanent: &QuickNearlyInf<NewCvList>,
) -> (Errors, AgentSiteOrGuardMap<Vec<CvId>>) {
    site_covering_classes_patch(None, parameters, error, patch_remanent)
}

/// `site_covering_classes ?patch` (17e2, uncommitted)
pub fn site_covering_classes_patch(
    patch: Option<&PredicateCoveringClasses>,
    parameters: &Parameters,
    error: Errors,
    patch_remanent: &QuickNearlyInf<NewCvList>,
) -> (Errors, AgentSiteOrGuardMap<Vec<CvId>>) {
    ok(Q::fold(
        parameters,
        error,
        &mut |parameters,
              error,
              agent_type_cv,
              remanent: NewCvList,
              store_result: AgentSiteOrGuardMap<Vec<CvId>>| {
            let mut acc = (error, store_result);
            for (cv_id, list_of_site_type) in &remanent {
                for site_type_cv in list_of_site_type {
                    let (error, store_result) = acc;
                    acc = common_map::add_dependency_pair_sites_cv(
                        parameters,
                        error,
                        (agent_type_cv, *site_type_cv),
                        *cv_id,
                        &store_result,
                    );
                }
            }
            Ok(acc)
        },
        patch_remanent,
        patch.map(|a| a.store_covering_classes_id.clone()).unwrap_or_else(AgentSiteOrGuardMap::empty),
    ))
}

/// `list_of_site_type_in_covering_class ?patch ~patch_remanent parameters
/// error _covering_classes` (folds over the new classes since 9eab3046a)
/// (17d2, uncommitted)
pub fn list_of_site_type_in_covering_class(
    parameters: &Parameters,
    error: Errors,
    patch_remanent: &QuickNearlyInf<NewCvList>,
) -> (Errors, AgentCvMap<Vec<CSiteOrGuardP>>) {
    list_of_site_type_in_covering_class_patch(None, parameters, error, patch_remanent)
}

/// `list_of_site_type_in_covering_class ?patch` (17e2, uncommitted)
pub fn list_of_site_type_in_covering_class_patch(
    patch: Option<&PredicateCoveringClasses>,
    parameters: &Parameters,
    error: Errors,
    patch_remanent: &QuickNearlyInf<NewCvList>,
) -> (Errors, AgentCvMap<Vec<CSiteOrGuardP>>) {
    ok(Q::fold(
        parameters,
        error,
        &mut |parameters,
              error,
              agent_type_cv,
              l: NewCvList,
              store_result: AgentCvMap<Vec<CSiteOrGuardP>>| {
            let mut acc = (error, store_result);
            for (cv_id, list_of_site_type) in &l {
                let (error, store_result) = acc;
                let (error, old) = get_pair_agent_cv(parameters, error, (agent_type_cv, *cv_id), &store_result);
                let mut new_list = list_of_site_type.clone();
                new_list.extend(old);
                acc = wmap::add_or_overwrite(parameters, error, (agent_type_cv, *cv_id), new_list, &store_result);
            }
            Ok(acc)
        },
        patch_remanent,
        patch.map(|a| a.store_list_of_site_type_in_covering_classes.clone()).unwrap_or_else(AgentCvMap::empty),
    ))
}

/// `collect_remanent_triple ?patch ~patch_remanent parameters error`: the
/// triples of all the classes and of the new ones; each list is consed
/// over the new classes (the last allocated first), so that it is
/// increasing, as before (17d2, uncommitted)
#[allow(clippy::type_complexity)]
pub fn collect_remanent_triple(
    parameters: &Parameters,
    error: Errors,
    patch_remanent: &QuickNearlyInf<NewCvList>,
) -> (Errors, (QuickNearlyInf<TripleList>, QuickNearlyInf<TripleList>)) {
    collect_remanent_triple_patch(None, parameters, error, patch_remanent)
}

/// `collect_remanent_triple ?patch`: the triples of the new classes are
/// consed onto the former ones (17e2, uncommitted)
#[allow(clippy::type_complexity)]
pub fn collect_remanent_triple_patch(
    patch: Option<&PredicateCoveringClasses>,
    parameters: &Parameters,
    error: Errors,
    patch_remanent: &QuickNearlyInf<NewCvList>,
) -> (Errors, (QuickNearlyInf<TripleList>, QuickNearlyInf<TripleList>)) {
    let (error, store_result) = match patch {
        None => ok(Q::create(parameters, error, 0)),
        Some(a) => (error, a.store_remanent_triple.clone()),
    };
    let (error, patch_store_result) = ok(Q::create(parameters, error, 0));
    type Acc = (QuickNearlyInf<TripleList>, QuickNearlyInf<TripleList>);
    ok(Q::fold(
        parameters,
        error,
        &mut |parameters, error, agent_type, remanent: NewCvList, (store_result, patch_store_result): Acc| {
            let (mut error, mut triple_list) = match patch {
                None => (error, TripleList::new()),
                Some(_) => match Q::unsafe_get(parameters, error, agent_type, &store_result)? {
                    (error, None) => (error, TripleList::new()),
                    (error, Some(a)) => (error, a),
                },
            };
            let mut patch_triple_list = TripleList::new();
            for (cv_id, list) in &remanent {
                let (e, set) = common_map::list2set(parameters, error, list);
                error = e;
                triple_list.insert(0, (*cv_id, list.clone(), set.clone()));
                patch_triple_list.insert(0, (*cv_id, list.clone(), set));
            }
            let (error, store_result) = Q::set(parameters, error, agent_type, triple_list, store_result)?;
            let (error, patch_store_result) =
                Q::set(parameters, error, agent_type, patch_triple_list, patch_store_result)?;
            Ok((error, (store_result, patch_store_result)))
        },
        patch_remanent,
        (store_result, patch_store_result),
    ))
}

/// the result of `scan_predicate_covering_classes`: the classes, the
/// agents with new classes, `start_cv` and the triples of the new classes
/// (17d2, uncommitted)
pub type ScanResult = (
    PredicateCoveringClasses,
    ModifiedAgents,
    Option<NearlyInf<CvId>>,
    QuickNearlyInf<TripleList>,
);

/// `scan_predicate_covering_classes ?patch ~modified_agents parameters
/// error handler_kappa compil` (no patch) (9eab3046a) (17d2, uncommitted)
pub fn scan_predicate_covering_classes(
    modified_agents: ModifiedAgents,
    parameters: &Parameters,
    error: Errors,
    handler_kappa: &KappaHandler,
    compil: &Compil,
) -> (Errors, ScanResult) {
    scan_predicate_covering_classes_patch(None, modified_agents, parameters, error, handler_kappa, compil)
}

/// `scan_predicate_covering_classes ?patch:(former classes, new_indexs)`
/// (17e2, uncommitted)
pub fn scan_predicate_covering_classes_patch(
    patch: Option<(&PredicateCoveringClasses, &kappa_kasa::frontend::diff::NewIndexs)>,
    modified_agents: ModifiedAgents,
    parameters: &Parameters,
    error: Errors,
    handler_kappa: &KappaHandler,
    compil: &Compil,
) -> (Errors, ScanResult) {
    let (error, (store_covering_classes, modified_agents, start_cv, patch_remanent)) = {
        let parameters = update_prefix(parameters, "agent_type:");
        scan_rule_set_remanent_gen(patch, modified_agents, &parameters, error, handler_kappa, &compil.rules)
    };
    let former = patch.map(|p| p.0);
    let (error, store_list_of_site_type_in_covering_classes) =
        list_of_site_type_in_covering_class_patch(former, parameters, error, &patch_remanent);
    let (error, store_covering_classes_id) = site_covering_classes_patch(former, parameters, error, &patch_remanent);
    let (error, (store_remanent_triple, patch_store_remanent_triple)) =
        collect_remanent_triple_patch(former, parameters, error, &patch_remanent);
    let (error, init_array) = match former {
        None => ok(Q::create(parameters, error, 0)),
        Some(a) => (error, a.site_correspondence.clone()),
    };
    let (error, site_correspondence) = ok(Q::fold(
        parameters,
        error,
        &mut |parameters, error, ag, list: Vec<(CvId, Vec<CSiteOrGuardP>, SiteOrGuardSet)>, map| {
            let (error, last_site) =
                handler::last_site_of_agent(parameters, error, handler_kappa, ag);
            let size_map1 = 1 + last_site;
            let size_map2 = 1 + list.len() as i64;
            let mut acc = match former {
                None => CvS::create(parameters, error, 0)?,
                Some(_) => match Q::unsafe_get(parameters, error, ag, &map)? {
                    (error, None) => CvS::create(parameters, error, 0)?,
                    (error, Some(a)) => (error, a),
                },
            };
            for (cv_id, list, _) in &list {
                let (error, array) = acc;
                let (error, mut map1) = N::create(parameters, error, size_map1)?;
                let (mut error, mut map2) = N::create(parameters, error, size_map2)?;
                let mut k: CMvbduVar = DUMMY_MVBDU_VAR_1;
                for x in list {
                    match x {
                        CSiteOrGuardP::GuardP(_) => break,
                        CSiteOrGuardP::Site(h) => {
                            let (e, m1) = N::set(parameters, error, *h, k, map1)?;
                            let (e, m2) = N::set(parameters, e, k, *h, map2)?;
                            error = e;
                            map1 = m1;
                            map2 = m2;
                            k += 1;
                        }
                    }
                }
                acc = CvS::set(parameters, error, *cv_id, (map1, map2), array)?;
            }
            let (error, array) = acc;
            Q::set(parameters, error, ag, array, map)
        },
        &patch_store_remanent_triple,
        init_array,
    ));
    (
        error,
        (
            PredicateCoveringClasses {
                store_covering_classes_predicate: store_covering_classes,
                store_list_of_site_type_in_covering_classes,
                store_covering_classes_id,
                store_remanent_triple,
                site_correspondence,
            },
            modified_agents,
            start_cv,
            patch_store_remanent_triple,
        ),
    )
}
