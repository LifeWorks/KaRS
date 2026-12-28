//! Port of core/KaSa_rep/reachability_analysis/bdu_static_views.ml: the
//! static mvbdus of the views domain (creations, modifications, potential
//! side effects and tests of each rule, restricted to each covering
//! class). OCaml lists are `Vec`s head first.

use crate::covering_classes_type::{
    AgentCvMap, AgentRuleCvMap, AgentSiteCvMap, AgentSiteRuleCvMap, AgentsCvMap, AgentsRuleCvMap,
    CvId,
};
use kappa_kasa::frontend::cckappa_sig::{
    Agent, Compil, DiffViews, IntervalAgent, KappaHandler, Mixture, Port, Rule,
};
use kappa_kasa::frontend::ckappa_sig::{
    self as ck, AgentRuleMap, AgentTypeMvbduVarNearlyInfIntIntStorageImperatifImperatif as AMv,
    CAgentId, CAgentName, CMvbduVar, CRuleId, CSiteName, CSiteOrGuardP, CState, DUMMY_MVBDU_VAR,
    DUMMY_MVBDU_VAR_1, DUMMY_STATE_INDEX, Interval, MvbduVarMap, QuickNearlyInf, RuleMap, SiteMap,
    SiteOrGuardMap, SiteOrGuardSet, views_bdu,
};
use kappa_kasa::frontend::ckappa_sig::views_bdu::{mvbdu_and, mvbdu_or
};
use kappa_kasa::frontend::handler;
use kappa_kasa::ok;
use kappa_mvbdu::boolean_mvbdu::Handler;
use kappa_mvbdu::mvbdu_sig::Mvbdu;
use kappa_mvbdu::mvbdu_wrapper::HconsedAssociationList;
use kappa_params::exception::{check_point, warn};
use kappa_params::exception_without_parameter::Errors;
use kappa_params::exn::Exn;
use kappa_params::remanent_parameters_sig::Parameters;
use kappa_params::story_profiling::{self, LogInfo, StepKind};
use kappa_toolset::int_storage::{NearlyInfImperatif as N, QuickNearlyInfImperatif as Q, Storage};
use kappa_toolset::map_wrapper::map as wmap;

const FILE: &str = "core/KaSa_rep/reachability_analysis/bdu_static_views.ml";

pub const LOCAL_TRACE: bool = false;

/// the elements of `store_remanent_triple`
pub type Triple = (CvId, Vec<CSiteOrGuardP>, SiteOrGuardSet);
/// `Potential side effects` (`Common_static.store_potential_side_effects`)
pub type PotentialSideEffects = AgentRuleMap<
    Vec<(
        (CAgentId, CAgentName, CSiteName, CState),
        (CSiteName, CState),
    )>,
>;

/// `bdu_analysis_static_pattern`
#[derive(Clone, Debug, Default)]
pub struct BduAnalysisStaticPattern {
    pub store_proj_bdu_test_restriction_pattern: Vec<(CvId, MvbduVarMap<Interval<CState>>)>,
}

/// `init_bdu_analysis_static_pattern`
pub fn init_bdu_analysis_static_pattern() -> BduAnalysisStaticPattern {
    BduAnalysisStaticPattern::default()
}

/// `site_to_renamed_site_list`
pub type SiteToRenamedSiteList = <AMv as Storage>::T<Vec<(CvId, CMvbduVar)>>;

/// `bdu_analysis_static`
#[derive(Clone, Debug)]
pub struct BduAnalysisStatic {
    pub store_proj_bdu_creation_restriction_map: RuleMap<AgentCvMap<Mvbdu>>,
    pub store_modif_list_restriction_map: AgentsRuleCvMap<HconsedAssociationList>,
    /// `store_patch_modif_list_restriction_map` (the wake-up relation is
    /// completed with it; reset by a patch) (17e2, uncommitted)
    pub store_patch_modif_list_restriction_map: AgentsRuleCvMap<HconsedAssociationList>,
    pub store_proj_bdu_potential_restriction_map:
        RuleMap<AgentSiteCvMap<(Mvbdu, HconsedAssociationList)>>,
    pub store_proj_bdu_test_restriction: RuleMap<AgentsCvMap<Mvbdu>>,
    pub site_to_renamed_site_list: SiteToRenamedSiteList,
}

/// the context of a former rule scanned again after a patch
/// (`?start_cv ~new_rule:false ~modified_agents`); `None` for a new rule
/// (17e2, uncommitted)
pub type OldRuleCtx<'a> = Option<(Option<&'a kappa_kasa::frontend::ckappa_sig::NearlyInf<CvId>>, &'a crate::covering_classes_main::ModifiedAgents)>;

/// `is_there_new_cv_in_agent ~modified_agents || new_rule`, then
/// `compute_cv_max ?start_cv` (17e2, uncommitted)
fn old_rule_filter(ctx: OldRuleCtx<'_>, parameters: &Parameters, error: Errors, agent_type: CAgentName) -> (Errors, Option<i64>) {
    match ctx {
        None => (error, Some(-1)),
        Some((start_cv, modified_agents)) => {
            let (error, b) = crate::covering_classes_main::is_there_new_cv_in_agent(modified_agents, parameters, error, agent_type);
            if !b {
                return (error, None);
            }
            let (error, cv_max) = crate::covering_classes_main::compute_cv_max(start_cv, parameters, error, agent_type);
            (error, Some(cv_max))
        }
    }
}

/// `reset store_result` (17e2, uncommitted)
pub fn reset(store_result: &BduAnalysisStatic) -> BduAnalysisStatic {
    BduAnalysisStatic { store_patch_modif_list_restriction_map: AgentsRuleCvMap::empty(), ..store_result.clone() }
}

/// `init_bdu_analysis_static parameters error`
pub fn init_bdu_analysis_static(
    parameters: &Parameters,
    error: Errors,
) -> (Errors, BduAnalysisStatic) {
    let (error, init_site_to_renamed_site_list) = ok(AMv::create(parameters, error, (0, 0)));
    (
        error,
        BduAnalysisStatic {
            store_proj_bdu_creation_restriction_map: RuleMap::empty(),
            store_modif_list_restriction_map: AgentsRuleCvMap::empty(),
            store_patch_modif_list_restriction_map: AgentsRuleCvMap::empty(),
            store_proj_bdu_potential_restriction_map: RuleMap::empty(),
            store_proj_bdu_test_restriction: RuleMap::empty(),
            site_to_renamed_site_list: init_site_to_renamed_site_list,
        },
    )
}

/// `get_bdu_guard guard_mvbdus rule_id parameters handler error`
pub fn get_bdu_guard(
    guard_mvbdus: &RuleMap<Mvbdu>,
    rule_id: CRuleId,
    parameters: &Parameters,
    handler: Handler,
    error: Errors,
) -> (Errors, Handler, Mvbdu) {
    match guard_mvbdus.find_option(&rule_id) {
        None => views_bdu::mvbdu_true(parameters, handler, error),
        Some(bdu) => (error, handler, bdu.clone()),
    }
}

/// `SetMap.Proj2 (A) (B) (C).proj2_monadic parameter handler f g identity_elt merge map`
#[allow(clippy::too_many_arguments)]
fn proj2_monadic<KA: Ord + Clone, KB: Ord + Clone, KC: Ord + Clone, A: Clone, B: Clone, H>(
    parameters: &Parameters,
    handler: H,
    f: &dyn Fn(&KA) -> KB,
    g: &dyn Fn(&KA) -> KC,
    identity_elt: &B,
    merge: &mut dyn FnMut(&Parameters, H, &B, &A) -> (H, B),
    map: &kappa_ds::map::Map<KA, A>,
) -> (H, kappa_ds::map::Map<KB, kappa_ds::map::Map<KC, B>>) {
    map.fold((handler, kappa_ds::map::Map::empty()), &mut |key_a,
                                                           data_a,
                                                           (
        handler,
        map_b,
    )| {
        let key_b = f(key_a);
        let key_c = g(key_a);
        let submap = map_b.find_default(kappa_ds::map::Map::empty(), &key_b);
        let (handler, data2) = merge(
            parameters,
            handler,
            &submap.find_default(identity_elt.clone(), &key_c),
            data_a,
        );
        let submap = submap.add(key_c, data2);
        (handler, map_b.add(key_b, submap))
    })
}

/// `Rule_setmap.Map.fold Rule_setmap.Map.add store_result' store_result`
fn add_all<V: Clone>(from: &RuleMap<V>, to: RuleMap<V>) -> RuleMap<V> {
    from.fold(to, &mut |k, v, acc| acc.add(*k, v.clone()))
}

// ---------------------------------------------------------------- creation

/// `get_bdu_map_and_set error bdu_false (agent_type, rule_id, cv_id) store_result`
fn get_bdu_map_and_set(
    error: Errors,
    bdu_false: &Mvbdu,
    key: &(CAgentName, CRuleId, CvId),
    store_result: &AgentRuleCvMap<Mvbdu>,
) -> (Errors, Mvbdu) {
    match store_result.find_option(key) {
        None => (error, bdu_false.clone()),
        Some(bdu) => (error, bdu.clone()),
    }
}

/// `add_dependency_triple_bdu parameters handler error key bdu store_result guard_bdu restriction_bdu`
#[allow(clippy::too_many_arguments)]
fn add_dependency_triple_bdu(
    parameters: &Parameters,
    handler: Handler,
    error: Errors,
    key: (CAgentName, CRuleId, CvId),
    bdu: &Mvbdu,
    store_result: AgentRuleCvMap<Mvbdu>,
    guard_bdu: &Mvbdu,
) -> (Errors, Handler, AgentRuleCvMap<Mvbdu>) {
    let (error, handler, bdu) = mvbdu_and(parameters, handler, error, bdu, guard_bdu);
    let (error, handler, bdu_false) = views_bdu::mvbdu_false(parameters, handler, error);
    let (error, old_bdu) = get_bdu_map_and_set(error, &bdu_false, &key, &store_result);
    let (error, handler, bdu_new) =
        mvbdu_or(parameters, handler, error, &old_bdu, &bdu);
    (error, handler, store_result.add(key, bdu_new))
}

/// `add_dependency_site parameters map_new_index_forward site state (error, store_result)`
fn add_dependency_site(
    parameters: &Parameters,
    map_new_index_forward: &SiteOrGuardMap<CMvbduVar>,
    site: &CSiteOrGuardP,
    state: CState,
    (error, store_result): (Errors, MvbduVarMap<CState>),
) -> (Errors, MvbduVarMap<CState>) {
    let (error, site2) = match wmap::find_option(parameters, error, site, map_new_index_forward) {
        (error, None) => warn(
            parameters,
            error,
            (FILE, 159),
            "",
            Exn::Exit,
            DUMMY_MVBDU_VAR,
        ),
        (error, Some(s)) => (error, s),
    };
    wmap::add(parameters, error, site2, state, &store_result)
}

/// `to_site_or_guard_map parameters error site_map`
fn to_site_or_guard_map<V: Clone>(
    parameters: &Parameters,
    error: Errors,
    site_map: &SiteMap<V>,
) -> (Errors, SiteOrGuardMap<V>) {
    site_map.fold(
        (error, SiteOrGuardMap::empty()),
        &mut |site, value, (error, new_set)| {
            wmap::add(
                parameters,
                error,
                CSiteOrGuardP::Site(*site),
                value.clone(),
                &new_set,
            )
        },
    )
}

/// `get_pair_cv_map_with_missing_association_creation parameters error agent triple_list`
pub fn get_pair_cv_map_with_missing_association_creation(
    parameters: &Parameters,
    error: Errors,
    agent: &IntervalAgent,
    triple_list: &[Triple],
) -> (Errors, Vec<(CvId, MvbduVarMap<CState>)>) {
    let mut error = error;
    let mut current_list = Vec::new();
    for (cv_id, list, set) in triple_list {
        let (e, (map_new_index_forward, _)) =
            crate::common_map::new_index_pair_map(parameters, error, list);
        let (e, agent_interface) = to_site_or_guard_map(parameters, e, &agent.agent_interface);
        // `try ... with Exit`: after the raise, f and g do nothing
        let mut raised = false;
        let r = {
            let raised_f = std::cell::Cell::new(false);
            let (error2, map_res) = wmap::fold_restriction_with_missing_associations(
                parameters,
                e.clone(),
                &mut |site, port: &Port<Interval<CState>>, (error, m)| {
                    if raised_f.get() {
                        return (error, m);
                    }
                    match (port.site_state.min, port.site_state.max) {
                        (Some(a), Some(b)) if a == b => add_dependency_site(
                            parameters,
                            &map_new_index_forward,
                            site,
                            a,
                            (error, m),
                        ),
                        _ => {
                            raised_f.set(true);
                            (error, m)
                        }
                    }
                },
                &mut |site, (error, m)| {
                    if raised_f.get() {
                        return (error, m);
                    }
                    match site {
                        CSiteOrGuardP::Site(_) => add_dependency_site(
                            parameters,
                            &map_new_index_forward,
                            site,
                            DUMMY_STATE_INDEX,
                            (error, m),
                        ),
                        CSiteOrGuardP::GuardP(_) => (error, m),
                    }
                },
                set,
                &agent_interface,
                MvbduVarMap::empty(),
            );
            raised = raised || raised_f.get();
            (error2, map_res)
        };
        let (error2, map_res) = if raised {
            warn(
                parameters,
                e.clone(),
                (FILE, 211),
                "",
                Exn::Exit,
                MvbduVarMap::empty(),
            )
        } else {
            r
        };
        error = check_point(parameters, e, error2, (FILE, 215), "", Exn::Exit);
        current_list.insert(0, (*cv_id, map_res));
    }
    (error, current_list)
}

/// `collect_bdu_creation_restriction_map parameters handler error rule_id rule store_remanent_triple store_result guard_mvbdus restriction_bdu`
#[allow(clippy::too_many_arguments)]
pub fn collect_bdu_creation_restriction_map(
    parameters: &Parameters,
    handler: Handler,
    error: Errors,
    rule_id: CRuleId,
    rule: &Rule,
    store_remanent_triple: &QuickNearlyInf<Vec<Triple>>,
    store_result: AgentRuleCvMap<Mvbdu>,
    guard_mvbdus: &RuleMap<Mvbdu>,
) -> (Errors, (Handler, AgentRuleCvMap<Mvbdu>)) {
    ok(Q::fold(
        parameters,
        error,
        &mut |parameters, error, agent_type2, triple_list: Vec<Triple>, (handler, store_result)| {
            let mut acc = (error, (handler, store_result));
            for (agent_id, agent_type) in &rule.actions.creation {
                let (error, (handler, store_result)) = acc;
                let (error, agent) = Q::get(parameters, error, *agent_id, &rule.rule_rhs.views)?;
                acc = match agent {
                    Some(Agent::UnknownAgent(..)) | Some(Agent::DeadAgent(..)) | None => warn(
                        parameters,
                        error,
                        (FILE, 238),
                        "",
                        Exn::Exit,
                        (handler, store_result),
                    ),
                    Some(Agent::Ghost) => (error, (handler, store_result)),
                    Some(Agent::Agent(agent)) => {
                        if agent_type2 == *agent_type {
                            let (error, get_pair_list) =
                                get_pair_cv_map_with_missing_association_creation(
                                    parameters,
                                    error,
                                    &agent,
                                    &triple_list,
                                );
                            let mut acc2 = (error, handler, store_result);
                            for (cv_id, map_res) in &get_pair_list {
                                let (error, handler, store_result) = acc2;
                                let pair_list: Vec<(CMvbduVar, CState)> =
                                    map_res.fold(Vec::new(), &mut |site2, state, mut l| {
                                        l.insert(0, (*site2, *state));
                                        l
                                    });
                                let (error, handler, bdu_creation) =
                                    views_bdu::mvbdu_of_reverse_sorted_association_list(
                                        parameters, handler, error, &pair_list,
                                    );
                                let (error, handler, guard_bdu) = get_bdu_guard(
                                    guard_mvbdus,
                                    rule_id,
                                    parameters,
                                    handler,
                                    error,
                                );
                                acc2 = add_dependency_triple_bdu(
                                    parameters,
                                    handler,
                                    error,
                                    (*agent_type, rule_id, *cv_id),
                                    &bdu_creation,
                                    store_result,
                                    &guard_bdu,
                                );
                            }
                            let (error, handler, store_result) = acc2;
                            (error, (handler, store_result))
                        } else {
                            (error, (handler, store_result))
                        }
                    }
                };
            }
            Ok(acc)
        },
        store_remanent_triple,
        (handler, store_result),
    ))
}

/// `collect_proj_bdu_creation_restriction_map parameters handler_bdu error rule_id rule store_remanent_triple store_result guard_mvbdus restriction_bdu`
#[allow(clippy::too_many_arguments)]
pub fn collect_proj_bdu_creation_restriction_map(
    parameters: &Parameters,
    handler_bdu: Handler,
    error: Errors,
    rule_id: CRuleId,
    rule: &Rule,
    store_remanent_triple: &QuickNearlyInf<Vec<Triple>>,
    store_result: RuleMap<AgentCvMap<Mvbdu>>,
    guard_mvbdus: &RuleMap<Mvbdu>,
) -> ((Errors, Handler), RuleMap<AgentCvMap<Mvbdu>>) {
    let (error, (handler_bdu, store_bdu_creation_restriction_map)) =
        collect_bdu_creation_restriction_map(
            parameters,
            handler_bdu,
            error,
            rule_id,
            rule,
            store_remanent_triple,
            AgentRuleCvMap::empty(),
            guard_mvbdus,
        );
    let (error, handler_bdu, bdu_true) = views_bdu::mvbdu_true(parameters, handler_bdu, error);
    let ((error, handler_bdu), store_result2) = proj2_monadic(
        parameters,
        (error, handler_bdu),
        &|(_, rule_id, _): &(CAgentName, CRuleId, CvId)| *rule_id,
        &|(agent_type, _, cv_id): &(CAgentName, CRuleId, CvId)| (*agent_type, *cv_id),
        &bdu_true,
        &mut |parameters, (error, handler_bdu), bdu, bdu2| {
            let (error, handler_bdu, bdu_union) =
                mvbdu_and(parameters, handler_bdu, error, bdu, bdu2);
            ((error, handler_bdu), bdu_union)
        },
        &store_bdu_creation_restriction_map,
    );
    // `Rule_setmap.Map.fold add_map store_result' store_result`: a rule's
    // former map is merged with the new one (`Map.merge`, a concatenation:
    // the new keys follow the former ones; a model patch adds the entries of
    // the new covering classes of a former rule) (17e2, uncommitted)
    let store_result = store_result2.fold(store_result, &mut |k, data, m| {
        let new_data = match m.find_option(k) {
            None => data.clone(),
            Some(a) => AgentCvMap::merge(a, data),
        };
        m.add(*k, new_data)
    });
    ((error, handler_bdu), store_result)
}

// ---------------------------------------------------------------- modification

/// `get_pair_cv_map_with_restriction_modification parameters error agent triple_list`
fn get_pair_cv_map_with_restriction_modification(
    cv_max: i64,
    parameters: &Parameters,
    error: Errors,
    agent: &kappa_kasa::frontend::cckappa_sig::ProperAgent<SiteMap<Port<Interval<CState>>>>,
    triple_list: &[Triple],
) -> (Errors, Vec<(CvId, MvbduVarMap<Option<CState>>)>) {
    let mut error = error;
    let mut current_list = Vec::new();
    for (cv_id, list, set) in triple_list {
        if crate::covering_classes_main::ignore_cv(cv_max, *cv_id) {
            continue;
        }
        let (e, (map_new_index_forward, _)) =
            crate::common_map::new_index_pair_map(parameters, error, list);
        let (e, agent_interface) = to_site_or_guard_map(parameters, e, &agent.agent_interface);
        let (e, map_res) = wmap::fold_restriction(
            parameters,
            e,
            &mut |site, port: &Port<Interval<CState>>, (error, store_result)| {
                let state = port.site_state.min;
                let (error, ()) = if state == port.site_state.max {
                    (error, ())
                } else {
                    warn(parameters, error, (FILE, 358), "", Exn::Exit, ())
                };
                let (error, site2) = wmap::find_default_without_logs(
                    parameters,
                    error,
                    DUMMY_MVBDU_VAR,
                    site,
                    &map_new_index_forward,
                );
                wmap::add(parameters, error, site2, state, &store_result)
            },
            set,
            &agent_interface,
            MvbduVarMap::empty(),
        );
        error = e;
        current_list.insert(0, (*cv_id, map_res));
    }
    (error, current_list)
}

/// `collect_modif_list_restriction_map parameters handler error rule_id rule store_remanent_triple store_result`
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn collect_modif_list_restriction_map(
    ctx: OldRuleCtx<'_>,
    parameters: &Parameters,
    handler: Handler,
    error: Errors,
    rule_id: CRuleId,
    rule: &Rule,
    store_remanent_triple: &QuickNearlyInf<Vec<Triple>>,
    store_result: (AgentsRuleCvMap<HconsedAssociationList>, AgentsRuleCvMap<HconsedAssociationList>),
) -> (Errors, (Handler, (AgentsRuleCvMap<HconsedAssociationList>, AgentsRuleCvMap<HconsedAssociationList>))) {
    type St = (AgentsRuleCvMap<HconsedAssociationList>, AgentsRuleCvMap<HconsedAssociationList>);
    let diff_direct: &DiffViews = &rule.diff_direct;
    ok(Q::fold(
        parameters,
        error,
        &mut |parameters,
              error,
              agent_id,
              agent_modif: kappa_kasa::frontend::cckappa_sig::ProperAgent<SiteMap<Port<Interval<CState>>>>,
              (handler, store_result): (Handler, St)| {
            if agent_modif.agent_interface.is_empty() {
                return Ok((error, (handler, store_result)));
            }
            let agent_type = agent_modif.agent_name;
            let (error, cv_max) = match old_rule_filter(ctx, parameters, error, agent_type) {
                (error, None) => return Ok((error, (handler, store_result))),
                (error, Some(cv_max)) => (error, cv_max),
            };
            let (error, triple_list) = match Q::get(parameters, error, agent_type, store_remanent_triple)? {
                (error, None) => warn(parameters, error, (FILE, 423), "", Exn::Exit, Vec::new()),
                (error, Some(x)) => (error, x),
            };
            let (error, get_pair_list) =
                get_pair_cv_map_with_restriction_modification(cv_max, parameters, error, &agent_modif, &triple_list);
            let mut acc = (error, handler, store_result);
            for (cv_id, map_res) in &get_pair_list {
                let (error, handler, store_result) = acc;
                if map_res.is_empty() {
                    acc = (error, handler, store_result);
                    continue;
                }
                let (error, pair_list) = map_res.fold((error, Vec::new()), &mut |site2, state, (error, mut l)| match state {
                    Some(state) => {
                        l.insert(0, (*site2, *state));
                        (error, l)
                    }
                    None => warn(parameters, error, (FILE, 453), "", Exn::Exit, l),
                });
                let (error, handler, list_a) = views_bdu::build_association_list(parameters, handler, error, &pair_list);
                let (main, patch) = store_result;
                let (error, main) =
                    wmap::add_or_overwrite(parameters, error, (agent_id, agent_type, rule_id, *cv_id), list_a.clone(), &main);
                let (error, patch) =
                    wmap::add_or_overwrite(parameters, error, (agent_id, agent_type, rule_id, *cv_id), list_a, &patch);
                acc = (error, handler, (main, patch));
            }
            let (error, handler, store_result) = acc;
            Ok((error, (handler, store_result)))
        },
        diff_direct,
        (handler, store_result),
    ))
}

// ---------------------------------------------------------------- potential side effects

/// `get_triple_map parameters error pair_list triple_list`
fn get_triple_map(
    parameters: &Parameters,
    error: Errors,
    pair_list: &[(
        (CAgentId, CAgentName, CSiteName, CState),
        (CSiteName, CState),
    )],
    triple_list: &[Triple],
) -> (Errors, Vec<(CvId, CMvbduVar, Vec<CState>)>) {
    let mut error = error;
    let mut current_list: Vec<(CvId, CMvbduVar, Vec<CState>)> = Vec::new();
    for (cv_id, list, set) in triple_list {
        let (e, (map_new_index_forward, _)) =
            crate::common_map::new_index_pair_map(parameters, error, list);
        let mut acc = (e.clone(), MvbduVarMap::<Vec<CState>>::empty());
        for (_, (site, state)) in pair_list {
            let (error, map_res) = acc;
            acc = if set.mem(&CSiteOrGuardP::Site(*site)) {
                let (error, site2) = wmap::find_default_without_logs(
                    parameters,
                    error,
                    DUMMY_MVBDU_VAR,
                    &CSiteOrGuardP::Site(*site),
                    &map_new_index_forward,
                );
                let (error, mut old) = wmap::find_default_without_logs(
                    parameters,
                    error,
                    Vec::new(),
                    &site2,
                    &map_res,
                );
                old.insert(0, *state);
                wmap::add_or_overwrite(parameters, error, site2, old, &map_res)
            } else {
                (error, map_res)
            };
        }
        let (error2, map_res) = acc;
        error = check_point(parameters, e, error2, (FILE, 519), "", Exn::Exit);
        current_list = map_res.fold(current_list, &mut |site2, list_state, mut l| {
            l.insert(0, (*cv_id, *site2, list_state.clone()));
            l
        });
    }
    (error, current_list)
}

/// `store_bdu_potential_restriction_map_aux parameters handler error store_remanent_triple store_potential_side_effects store_result guard_mvbdus restriction_bdu`
#[allow(clippy::too_many_arguments)]
fn store_bdu_potential_restriction_map_aux(
    parameters: &Parameters,
    handler: Handler,
    error: Errors,
    store_remanent_triple: &QuickNearlyInf<Vec<Triple>>,
    store_potential_side_effects: &PotentialSideEffects,
    store_result: AgentSiteRuleCvMap<(Mvbdu, HconsedAssociationList)>,
    guard_mvbdus: &RuleMap<Mvbdu>,
) -> (
    Errors,
    (Handler, AgentSiteRuleCvMap<(Mvbdu, HconsedAssociationList)>),
) {
    type St = AgentSiteRuleCvMap<(Mvbdu, HconsedAssociationList)>;
    let (error, handler, bdu_false) = views_bdu::mvbdu_false(parameters, handler, error);
    let add_link = |handler: Handler,
                    error: Errors,
                    key: (CAgentName, CMvbduVar, CRuleId, CvId),
                    bdu: Mvbdu,
                    store_result: St|
     -> (Errors, Handler, St) {
        let (error, handler, list) = views_bdu::build_reverse_sorted_association_list(
            parameters,
            handler,
            error,
            &[(key.1, DUMMY_STATE_INDEX)],
        );
        (error, handler, store_result.add(key, (bdu, list)))
    };
    ok(Q::fold(
        parameters,
        error,
        &mut |parameters,
              error,
              agent_type2,
              triple_list: Vec<Triple>,
              (handler, store_result): (Handler, St)| {
            Ok(store_potential_side_effects.fold(
                (error, (handler, store_result)),
                &mut |(agent_type, rule_id), pair_list, (error, (handler, store_result))| {
                    if agent_type2 != *agent_type {
                        return (error, (handler, store_result));
                    }
                    let (error, get_triple_list) =
                        get_triple_map(parameters, error, pair_list, &triple_list);
                    let mut acc = (error, handler, store_result);
                    for (cv_id, site2, map_res) in &get_triple_list {
                        let (error, handler, store_result) = acc;
                        let mut acc2 = (error, handler, bdu_false.clone());
                        for state in map_res {
                            let (error, handler, bdu) = acc2;
                            let (error, handler, bdu_potential_effect) =
                                views_bdu::mvbdu_of_reverse_sorted_association_list(
                                    parameters,
                                    handler,
                                    error,
                                    &[(*site2, *state)],
                                );
                            let (error, handler, guard_bdu) =
                                get_bdu_guard(guard_mvbdus, *rule_id, parameters, handler, error);
                            let (error, handler, with_guards) = mvbdu_and(parameters,
                                handler,
                                error,
                                &guard_bdu,
                                &bdu_potential_effect);
                            acc2 = mvbdu_or(parameters,
                                handler,
                                error,
                                &bdu,
                                &with_guards);
                        }
                        let (error, handler, bdu) = acc2;
                        acc = add_link(
                            handler,
                            error,
                            (*agent_type, *site2, *rule_id, *cv_id),
                            bdu,
                            store_result,
                        );
                    }
                    let (error, handler, store_result) = acc;
                    (error, (handler, store_result))
                },
            ))
        },
        store_remanent_triple,
        (handler, store_result),
    ))
}

/// `store_bdu_potential_effect_restriction_map`
#[allow(clippy::too_many_arguments)]
fn store_bdu_potential_effect_restriction_map(
    parameters: &Parameters,
    handler: Handler,
    error: Errors,
    store_remanent_triple: &QuickNearlyInf<Vec<Triple>>,
    store_potential_side_effects: &PotentialSideEffects,
    store_result: AgentSiteRuleCvMap<(Mvbdu, HconsedAssociationList)>,
    guard_mvbdus: &RuleMap<Mvbdu>,
) -> (
    Errors,
    (Handler, AgentSiteRuleCvMap<(Mvbdu, HconsedAssociationList)>),
) {
    let (error2, (handler, store_result)) = store_bdu_potential_restriction_map_aux(
        parameters,
        handler,
        error.clone(),
        store_remanent_triple,
        store_potential_side_effects,
        store_result,
        guard_mvbdus,
    );
    let error = check_point(parameters, error, error2, (FILE, 626), "", Exn::Exit);
    (error, (handler, store_result))
}

/// `collect_site_to_renamed_site_list parameters error store_remanent_triple nsites output`
pub fn collect_site_to_renamed_site_list(
    parameters: &Parameters,
    error: Errors,
    store_remanent_triple: &QuickNearlyInf<Vec<Triple>>,
    nsites: CSiteName,
    output: SiteToRenamedSiteList,
) -> (Errors, SiteToRenamedSiteList) {
    ok(Q::fold(
        parameters,
        error,
        &mut |parameters,
              error,
              agent_type2,
              triple_list: Vec<Triple>,
              output: SiteToRenamedSiteList| {
            let mut acc = (error, output);
            for (cv_id, list, _) in &triple_list {
                let (mut error, mut output) = acc;
                let mut site: CMvbduVar = DUMMY_MVBDU_VAR_1;
                for x in list {
                    match x {
                        CSiteOrGuardP::GuardP(_) => break,
                        CSiteOrGuardP::Site(h) => {
                            let h =
                                ck::mvbdu_var_of_site_or_guard_p(CSiteOrGuardP::Site(*h), nsites);
                            let key = (agent_type2, h);
                            let (e, mut old) =
                                match AMv::unsafe_get(parameters, error, key, &output)? {
                                    (e, None) => (e, Vec::new()),
                                    (e, Some(l)) => (e, l),
                                };
                            old.insert(0, (*cv_id, site));
                            let (e, o) = AMv::set(parameters, e, key, old, output)?;
                            error = e;
                            output = o;
                            site += 1;
                        }
                    }
                }
                acc = (error, output);
            }
            Ok(acc)
        },
        store_remanent_triple,
        output,
    ))
}

/// `collect_proj_bdu_potential_restriction_map parameters handler error store_remanent_triple store_potential_side_effects store_result guard_mvbdus restriction_bdu`
#[allow(clippy::too_many_arguments)]
pub fn collect_proj_bdu_potential_restriction_map(
    parameters: &Parameters,
    handler: Handler,
    error: Errors,
    store_remanent_triple: &QuickNearlyInf<Vec<Triple>>,
    store_potential_side_effects: &PotentialSideEffects,
    guard_mvbdus: &RuleMap<Mvbdu>,
) -> (
    (Errors, Handler),
    RuleMap<AgentSiteCvMap<(Mvbdu, HconsedAssociationList)>>,
) {
    let (error, (handler, store_bdu_potential_restriction_map)) =
        store_bdu_potential_effect_restriction_map(
            parameters,
            handler,
            error,
            store_remanent_triple,
            store_potential_side_effects,
            AgentSiteRuleCvMap::empty(),
            guard_mvbdus,
        );
    let (error, handler, bdu_true) = views_bdu::mvbdu_true(parameters, handler, error);
    let (error, handler, empty) =
        views_bdu::build_reverse_sorted_association_list(parameters, handler, error, &[]);
    let ((error, handler), store_result2) = proj2_monadic(
        parameters,
        (error, handler),
        &|(_, _, rule_id, _): &(CAgentName, CMvbduVar, CRuleId, CvId)| *rule_id,
        &|(agent_type, new_site_name, _, cv_id): &(CAgentName, CMvbduVar, CRuleId, CvId)| {
            (*agent_type, *new_site_name, *cv_id)
        },
        &(bdu_true, empty),
        &mut |_, (error, handler), _, pair2: &(Mvbdu, HconsedAssociationList)| {
            ((error, handler), pair2.clone())
        },
        &store_bdu_potential_restriction_map,
    );
    ((error, handler), store_result2)
}

// ---------------------------------------------------------------- tests

/// `get_pair_cv_map_with_restriction_views parameters error agent triple_list`
pub fn get_pair_cv_map_with_restriction_views(
    parameters: &Parameters,
    error: Errors,
    agent: &IntervalAgent,
    triple_list: &[Triple],
) -> (Errors, Vec<(CvId, MvbduVarMap<Interval<CState>>)>) {
    get_pair_cv_map_with_restriction_views_cv(-1, parameters, error, agent, triple_list)
}

/// `get_pair_cv_map_with_restriction_views ~cv_max` (17e2, uncommitted)
pub fn get_pair_cv_map_with_restriction_views_cv(
    cv_max: i64,
    parameters: &Parameters,
    error: Errors,
    agent: &IntervalAgent,
    triple_list: &[Triple],
) -> (Errors, Vec<(CvId, MvbduVarMap<Interval<CState>>)>) {
    let mut error = error;
    let mut current_list = Vec::new();
    for (cv_id, list, set) in triple_list {
        if crate::covering_classes_main::ignore_cv(cv_max, *cv_id) {
            continue;
        }
        let (e, (map_new_index_forward, _)) =
            crate::common_map::new_index_pair_map(parameters, error, list);
        let (e, agent_interface) = to_site_or_guard_map(parameters, e, &agent.agent_interface);
        let (error2, map_res) = wmap::fold_restriction(
            parameters,
            e.clone(),
            &mut |site, port: &Port<Interval<CState>>, (error, store_result)| {
                let state = port.site_state;
                let (error, site2) = wmap::find_default(
                    parameters,
                    error,
                    DUMMY_MVBDU_VAR,
                    site,
                    &map_new_index_forward,
                );
                wmap::add(parameters, error, site2, state, &store_result)
            },
            set,
            &agent_interface,
            MvbduVarMap::empty(),
        );
        error = check_point(parameters, e, error2, (FILE, 741), "", Exn::Exit);
        current_list.insert(0, (*cv_id, map_res));
    }
    (error, current_list)
}

/// `collect_bdu_test_restriction_map parameters handler error rule_id rule store_remanent_triple store_result guard_mvbdus`
#[allow(clippy::too_many_arguments)]
pub fn collect_bdu_test_restriction_map(
    ctx: OldRuleCtx<'_>,
    parameters: &Parameters,
    handler: Handler,
    error: Errors,
    rule_id: CRuleId,
    rule: &Rule,
    store_remanent_triple: &QuickNearlyInf<Vec<Triple>>,
    store_result: AgentsRuleCvMap<Mvbdu>,
    guard_mvbdus: &RuleMap<Mvbdu>,
) -> (Errors, (Handler, AgentsRuleCvMap<Mvbdu>)) {
    type St = AgentsRuleCvMap<Mvbdu>;
    let (error, handler, bdu_false) = views_bdu::mvbdu_false(parameters, handler, error);
    ok(Q::fold(
        parameters,
        error,
        &mut |parameters, error, agent_id, agent: Agent, (handler, store_result): (Handler, St)| {
            match agent {
                Agent::UnknownAgent(..) | Agent::Ghost => Ok((error, (handler, store_result))),
                Agent::DeadAgent(agent, ..) => {
                    let agent_type = agent.agent_name;
                    let error = match ctx {
                        None => error,
                        Some((_, modified_agents)) => {
                            match crate::covering_classes_main::is_there_new_cv_in_agent(modified_agents, parameters, error, agent_type) {
                                (error, false) => return Ok((error, (handler, store_result))),
                                (error, true) => error,
                            }
                        }
                    };
                    let (error, triple_list) = match Q::unsafe_get(
                        parameters,
                        error,
                        agent_type,
                        store_remanent_triple,
                    )? {
                        (error, None) => (error, Vec::new()),
                        (error, Some(x)) => (error, x),
                    };
                    let store_result =
                        triple_list
                            .iter()
                            .fold(store_result, |store_result, (cv_id, _, _)| {
                                store_result
                                    .add((agent_id, agent_type, rule_id, *cv_id), bdu_false.clone())
                            });
                    Ok((error, (handler, store_result)))
                }
                Agent::Agent(agent) => {
                    let agent_type = agent.agent_name;
                    let (error, cv_max) = match old_rule_filter(ctx, parameters, error, agent_type) {
                        (error, None) => return Ok((error, (handler, store_result))),
                        (error, Some(cv_max)) => (error, cv_max),
                    };
                    let (error, triple_list) = match Q::unsafe_get(
                        parameters,
                        error,
                        agent_type,
                        store_remanent_triple,
                    )? {
                        (error, None) => (error, Vec::new()),
                        (error, Some(x)) => (error, x),
                    };
                    let (error, get_pair_list) = get_pair_cv_map_with_restriction_views_cv(
                        cv_max,
                        parameters,
                        error,
                        &agent,
                        &triple_list,
                    );
                    let mut acc = (error, handler, store_result);
                    for (cv_id, map_res) in &get_pair_list {
                        let (error, handler, store_result) = acc;
                        if map_res.is_empty() {
                            acc = (error, handler, store_result);
                            continue;
                        }
                        let pair_list: Vec<(CMvbduVar, (Option<CState>, Option<CState>))> = map_res
                            .fold(Vec::new(), &mut |site2, state, mut l| {
                                l.insert(0, (*site2, (state.min, state.max)));
                                l
                            });
                        let (error, handler, bdu_test) =
                            views_bdu::mvbdu_of_reverse_sorted_range_list(
                                parameters, handler, error, &pair_list,
                            );
                        let (error, handler, guard_bdu) =
                            get_bdu_guard(guard_mvbdus, rule_id, parameters, handler, error);
                        let (error, handler, bdu_test_with_guards) =
                            mvbdu_and(parameters, handler, error, &guard_bdu, &bdu_test);
                        acc = (
                            error,
                            handler,
                            store_result.add(
                                (agent_id, agent_type, rule_id, *cv_id),
                                bdu_test_with_guards,
                            ),
                        );
                    }
                    let (error, handler, store_result) = acc;
                    Ok((error, (handler, store_result)))
                }
            }
        },
        &rule.rule_lhs.views,
        (handler, store_result),
    ))
}

/// `collect_proj_bdu_test_restriction parameters handler_kappa error rule_id rule store_remanent_triple store_result store_guard_bdu`
#[allow(clippy::too_many_arguments)]
pub fn collect_proj_bdu_test_restriction(
    ctx: OldRuleCtx<'_>,
    parameters: &Parameters,
    handler: Handler,
    error: Errors,
    rule_id: CRuleId,
    rule: &Rule,
    store_remanent_triple: &QuickNearlyInf<Vec<Triple>>,
    store_result: RuleMap<AgentsCvMap<Mvbdu>>,
    store_guard_bdu: &RuleMap<Mvbdu>,
) -> ((Errors, Handler), RuleMap<AgentsCvMap<Mvbdu>>) {
    let (error, (handler, store_bdu_test_restriction_map)) = collect_bdu_test_restriction_map(
        ctx,
        parameters,
        handler,
        error,
        rule_id,
        rule,
        store_remanent_triple,
        AgentsRuleCvMap::empty(),
        store_guard_bdu,
    );
    let (error, handler, bdu_true) = views_bdu::mvbdu_true(parameters, handler, error);
    let ((error, handler), store_result2) = proj2_monadic(
        parameters,
        (error, handler),
        &|(_, _, rule_id, _): &(CAgentId, CAgentName, CRuleId, CvId)| *rule_id,
        &|(agent_id, agent_type, _, cv_id): &(CAgentId, CAgentName, CRuleId, CvId)| {
            (*agent_id, *agent_type, *cv_id)
        },
        &bdu_true,
        &mut |parameters, (error, handler), bdu, bdu2| {
            let (error, handler, bdu_union) =
                mvbdu_and(parameters, handler, error, bdu, bdu2);
            ((error, handler), bdu_union)
        },
        &store_bdu_test_restriction_map,
    );
    ((error, handler), add_all(&store_result2, store_result))
}

/// `collect_proj_bdu_test_restriction_pattern parameters error pattern store_remanent_triple store_result`
/// (upstream: each agent replaces the result, the last one wins)
pub fn collect_proj_bdu_test_restriction_pattern(
    parameters: &Parameters,
    error: Errors,
    pattern: &Mixture,
    store_remanent_triple: &QuickNearlyInf<Vec<Triple>>,
    store_result: Vec<(CvId, MvbduVarMap<Interval<CState>>)>,
) -> (Errors, Vec<(CvId, MvbduVarMap<Interval<CState>>)>) {
    ok(Q::fold(
        parameters,
        error,
        &mut |parameters,
              error,
              _agent_id,
              agent: Agent,
              store_result: Vec<(CvId, MvbduVarMap<Interval<CState>>)>| {
            match agent {
                Agent::UnknownAgent(..) | Agent::Ghost | Agent::DeadAgent(..) => {
                    Ok((error, store_result))
                }
                Agent::Agent(agent) => {
                    let agent_type = agent.agent_name;
                    let (error, triple_list) = match Q::unsafe_get(
                        parameters,
                        error,
                        agent_type,
                        store_remanent_triple,
                    )? {
                        (error, None) => (error, Vec::new()),
                        (error, Some(l)) => (error, l),
                    };
                    let (error, get_pair_list) =
                        get_pair_cv_map_with_restriction_views(parameters, error, &agent, &triple_list);
                    // UB-114: added to the accumulator (`List.rev_append
                    // get_pair_list store_result`; upstream replaced it, so
                    // only the last agent was kept). The field has no
                    // reader: nothing observable changes.
                    let mut out: Vec<_> = get_pair_list.into_iter().rev().collect();
                    out.extend(store_result);
                    Ok((error, out))
                }
            }
        },
        &pattern.views,
        store_result,
    ))
}

// ---------------------------------------------------------------- rules

/// `scan_rule_static parameters log_info error handler_bdu rule_id rule store_remanent_triple store_potential_side_effects _compil store_result guard_mvbdus restriction_bdu`
#[allow(clippy::too_many_arguments)]
pub fn scan_rule_static(
    ctx: OldRuleCtx<'_>,
    parameters: &Parameters,
    log_info: LogInfo,
    error: Errors,
    handler_bdu: Handler,
    rule_id: CRuleId,
    rule: &Rule,
    store_remanent_triple: &QuickNearlyInf<Vec<Triple>>,
    store_potential_side_effects: &PotentialSideEffects,
    store_result: BduAnalysisStatic,
    guard_mvbdus: &RuleMap<Mvbdu>,
) -> (Errors, LogInfo, Handler, BduAnalysisStatic) {
    let (error, log_info) = story_profiling::add_event(
        parameters,
        error,
        StepKind::ScanRuleStatic(rule_id),
        None,
        log_info,
    );
    let ((error, handler_bdu), store_proj_bdu_creation_restriction_map) =
        collect_proj_bdu_creation_restriction_map(
            parameters,
            handler_bdu,
            error,
            rule_id,
            rule,
            store_remanent_triple,
            store_result.store_proj_bdu_creation_restriction_map,
            guard_mvbdus,
        );
    let (error, (handler_bdu, (store_modif_list_restriction_map, store_patch_modif_list_restriction_map))) =
        collect_modif_list_restriction_map(
            ctx,
            parameters,
            handler_bdu,
            error,
            rule_id,
            rule,
            store_remanent_triple,
            (store_result.store_modif_list_restriction_map, store_result.store_patch_modif_list_restriction_map),
        );
    // the potential side effects are no longer collected per rule: once,
    // in `scan_rule_set`, before the rules (9eab3046a) (17d2, uncommitted)
    let _ = store_potential_side_effects;
    let store_proj_bdu_potential_restriction_map = store_result.store_proj_bdu_potential_restriction_map;
    let ((error, handler_bdu), store_proj_bdu_test_restriction) = collect_proj_bdu_test_restriction(
        ctx,
        parameters,
        handler_bdu,
        error,
        rule_id,
        rule,
        store_remanent_triple,
        store_result.store_proj_bdu_test_restriction,
        guard_mvbdus,
    );
    let (error, log_info) = story_profiling::close_event(
        parameters,
        error,
        StepKind::ScanRuleStatic(rule_id),
        None,
        log_info,
    );
    (
        error,
        log_info,
        handler_bdu,
        BduAnalysisStatic {
            store_proj_bdu_creation_restriction_map,
            store_modif_list_restriction_map,
            store_patch_modif_list_restriction_map,
            store_proj_bdu_potential_restriction_map,
            store_proj_bdu_test_restriction,
            site_to_renamed_site_list: store_result.site_to_renamed_site_list,
        },
    )
}

/// `scan_rule_set parameters log_info handler_bdu error handler_kappa compiled store_potential_side_effects store_remanent_triple guard_mvbdus restriction_bdu`
#[allow(clippy::too_many_arguments)]
pub fn scan_rule_set(
    parameters: &Parameters,
    log_info: LogInfo,
    handler_bdu: Handler,
    error: Errors,
    handler_kappa: &KappaHandler,
    compiled: &Compil,
    store_potential_side_effects: &PotentialSideEffects,
    store_remanent_triple: &QuickNearlyInf<Vec<Triple>>,
    guard_mvbdus: &RuleMap<Mvbdu>,
) -> (Errors, (Handler, LogInfo, BduAnalysisStatic)) {
    let (error, init) = init_bdu_analysis_static(parameters, error);
    scan_rule_set_gen(
        None,
        parameters,
        log_info,
        handler_bdu,
        error,
        handler_kappa,
        compiled,
        store_potential_side_effects,
        store_remanent_triple,
        store_remanent_triple,
        guard_mvbdus,
        init,
    )
}

/// the patch arguments of `scan_rule_set ?start ?start_cv
/// ~modified_agents` (17e2, uncommitted)
pub struct ScanPatch<'a> {
    pub start: CRuleId,
    pub start_cv: Option<&'a kappa_kasa::frontend::ckappa_sig::NearlyInf<CvId>>,
    pub modified_agents: &'a crate::covering_classes_main::ModifiedAgents,
}

/// `scan_rule_set ?start ?start_cv ~patch_store_remanent_triple
/// ~modified_agents ... init`: the former rules are scanned on the triples
/// of the new classes, the new ones on all the triples (17e2, uncommitted)
#[allow(clippy::too_many_arguments)]
pub fn scan_rule_set_gen(
    patch: Option<&ScanPatch<'_>>,
    parameters: &Parameters,
    log_info: LogInfo,
    handler_bdu: Handler,
    error: Errors,
    handler_kappa: &KappaHandler,
    compiled: &Compil,
    store_potential_side_effects: &PotentialSideEffects,
    store_remanent_triple: &QuickNearlyInf<Vec<Triple>>,
    patch_store_remanent_triple: &QuickNearlyInf<Vec<Triple>>,
    guard_mvbdus: &RuleMap<Mvbdu>,
    init: BduAnalysisStatic,
) -> (Errors, (Handler, LogInfo, BduAnalysisStatic)) {
    let nsites = handler::get_nsites(handler_kappa);
    // the potential side effects of every rule, before the rules, on the
    // triples of the new covering classes (all of them without a patch)
    // (9eab3046a) (17d2, uncommitted)
    let ((error, handler_bdu), store_proj_bdu_potential_restriction_map) = collect_proj_bdu_potential_restriction_map(
        parameters,
        handler_bdu,
        error,
        patch_store_remanent_triple,
        store_potential_side_effects,
        guard_mvbdus,
    );
    let init = BduAnalysisStatic { store_proj_bdu_potential_restriction_map, ..init };
    let start = patch.map(|p| p.start).unwrap_or(0);
    let (error, (handler_bdu, log_info, store_results)) = ok(N::fold(
        parameters,
        error,
        &mut |parameters,
              error,
              rule_id,
              rule: kappa_kasa::frontend::cckappa_sig::EnrichedRule,
              (handler_bdu, log_info, store_result): (Handler, LogInfo, BduAnalysisStatic)| {
            // `fold_two_steps ?start`
            let (ctx, triples): (OldRuleCtx<'_>, _) = match patch {
                Some(p) if rule_id < start => (Some((p.start_cv, p.modified_agents)), patch_store_remanent_triple),
                _ => (None, store_remanent_triple),
            };
            let (error, log_info, handler_bdu, store_result) = scan_rule_static(
                ctx,
                parameters,
                log_info,
                error,
                handler_bdu,
                rule_id,
                &rule.e_rule_c_rule,
                triples,
                store_potential_side_effects,
                store_result,
                guard_mvbdus,
            );
            Ok((error, (handler_bdu, log_info, store_result)))
        },
        &compiled.rules,
        (handler_bdu, log_info, init),
    ));
    let (error, site_to_renamed_site_list) = collect_site_to_renamed_site_list(
        parameters,
        error,
        if patch.is_none() { store_remanent_triple } else { patch_store_remanent_triple },
        nsites,
        store_results.site_to_renamed_site_list.clone(),
    );
    (
        error,
        (
            handler_bdu,
            log_info,
            BduAnalysisStatic {
                site_to_renamed_site_list,
                ..store_results
            },
        ),
    )
}

/// `scan_rule_static_pattern parameters store_remanent_triple error rule store_result`
pub fn scan_rule_static_pattern(
    parameters: &Parameters,
    store_remanent_triple: &QuickNearlyInf<Vec<Triple>>,
    error: Errors,
    rule: &Rule,
    store_result: BduAnalysisStaticPattern,
) -> (Errors, BduAnalysisStaticPattern) {
    let (error, store_proj_bdu_test_restriction_pattern) =
        collect_proj_bdu_test_restriction_pattern(
            parameters,
            error,
            &rule.rule_lhs,
            store_remanent_triple,
            store_result.store_proj_bdu_test_restriction_pattern,
        );
    (
        error,
        BduAnalysisStaticPattern {
            store_proj_bdu_test_restriction_pattern,
        },
    )
}

/// `scan_rule_set_pattern parameters error store_remanent_triple compiled`
pub fn scan_rule_set_pattern(
    parameters: &Parameters,
    error: Errors,
    store_remanent_triple: &QuickNearlyInf<Vec<Triple>>,
    compiled: &Compil,
) -> (Errors, BduAnalysisStaticPattern) {
    let init = init_bdu_analysis_static_pattern();
    ok(N::fold(
        parameters,
        error,
        &mut |parameters,
              error,
              _,
              rule: kappa_kasa::frontend::cckappa_sig::EnrichedRule,
              store_result| {
            Ok(scan_rule_static_pattern(
                parameters,
                store_remanent_triple,
                error,
                &rule.e_rule_c_rule,
                store_result,
            ))
        },
        &compiled.rules,
        init,
    ))
}
