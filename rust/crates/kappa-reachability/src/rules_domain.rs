//! Port of core/KaSa_rep/reachability_analysis/rules_domain.ml: for each
//! rule, the values of the guard parameters for which it has been applied.

use crate::analyzer_domain_sig::{map_mvbdu_array, dummy_side_effects, DeadRulesFn, Domain, SideEffectsFn};
use crate::analyzer_headers::{self, GlobalDynamic, GlobalStatic};
use crate::communication::{self, Event, Precondition};
use crate::mvbdu_api as views_bdu;
use crate::mvbdu_api::{Mvbdu, MvbduHandler};
use kappa_kasa::frontend::ckappa_sig::CRuleId;
use kappa_kasa::frontend::handler::{self, InfoFlags};
use kappa_kasa::ok;
use kappa_kasa::remanent_state::{self, State};
use kappa_logging::lfprintf;
use kappa_logging::loggers::{self, Logger};
use kappa_params::exception::{check_point, warn};
use kappa_params::exception_without_parameter::Errors;
use kappa_params::exn::Exn;
use kappa_params::remanent_parameters::{
    get_dump_reachability_analysis_iteration, get_dump_reachability_analysis_result,
    get_hide_reverse_rule_without_label_from_dead_rules, get_logger, get_trace, update_prefix,
};
use kappa_params::remanent_parameters_sig::Parameters;
use kappa_toolset::int_storage::{NearlyInfImperatif, Storage};
use std::rc::Rc;

const FILE: &str = "core/KaSa_rep/reachability_analysis/rules_domain.ml";

pub const LOCAL_TRACE: bool = false;

type DeadRuleArray = <NearlyInfImperatif as Storage>::T<Mvbdu>;

/// `Rules_domain.Domain`
pub struct RulesDomain {
    /// `local_dynamic_information`
    pub local: DeadRuleArray,
}

fn take_handler(dynamic: &mut GlobalDynamic) -> MvbduHandler {
    analyzer_headers::get_mvbdu_handler(dynamic).clone()
}

/// `is_false_mvbdu` (an equality test since 9eab3046a) (17d2, uncommitted)
fn is_false_mvbdu(parameters: &Parameters, error: Errors, dynamic: &mut GlobalDynamic, mvbdu: &Mvbdu) -> (Errors, bool) {
    let h = take_handler(dynamic);
    let (error, h, bdu_false) = views_bdu::mvbdu_false(parameters, h, error);
    let is_false = views_bdu::equal(mvbdu, &bdu_false);
    analyzer_headers::set_mvbdu_handler(h, dynamic);
    (error, is_false)
}

/// `is_true_mvbdu` (no restriction since 9eab3046a) (17d2, uncommitted)
fn is_true_mvbdu(parameters: &Parameters, error: Errors, dynamic: &mut GlobalDynamic, mvbdu: &Mvbdu) -> (Errors, bool) {
    let h = take_handler(dynamic);
    let (error, h, bdu_true) = views_bdu::mvbdu_true(parameters, h, error);
    let is_true = views_bdu::equal(mvbdu, &bdu_true);
    analyzer_headers::set_mvbdu_handler(h, dynamic);
    (error, is_true)
}

/// `get_dead_rule_without_working_set_vars parameters error static dynamic`:
/// the liveness of the rules enabled in the current working set, with the
/// working-set parameters abstracted away (17d2, uncommitted)
fn get_dead_rule_without_working_set_vars(
    local: &DeadRuleArray,
    parameters: &Parameters,
    error: Errors,
    static_: &GlobalStatic,
    dynamic: &mut GlobalDynamic,
) -> (Errors, DeadRuleArray) {
    let compilation = analyzer_headers::get_cc_code(static_);
    let (error, h, result) =
        analyzer_headers::abstract_ws_rule(parameters, error, take_handler(dynamic), static_, local, &mut |parameters, error, rule_id| {
            kappa_kasa::frontend::cckappa_sig::rule_is_enabled_in_current_working_set(parameters, error, rule_id, compilation)
        });
    analyzer_headers::set_mvbdu_handler(h, dynamic);
    (error, result)
}

/// `initialize`
pub fn initialize(static_: &GlobalStatic, dynamic: &mut GlobalDynamic, error: Errors) -> (Errors, Box<dyn Domain>, Vec<Event>) {
    let kappa_handler = analyzer_headers::get_kappa_handler(static_);
    let parameters = analyzer_headers::get_parameter(static_);
    let nrules = handler::nrules(parameters, &error, kappa_handler);
    // 9eab3046a: mvbdu_false is only built when there is a rule
    // (17d2, uncommitted)
    let (error, init) = if nrules == 0 {
        ok(NearlyInfImperatif::create(parameters, error, 0))
    } else {
        let h = take_handler(dynamic);
        let (error, h, mvbdu_false) = views_bdu::mvbdu_false(parameters, h, error);
        analyzer_headers::set_mvbdu_handler(h, dynamic);
        ok(NearlyInfImperatif::init(parameters, error, nrules - 1, &mut |_, error, _| {
            Ok((error, mvbdu_false.clone()))
        }))
    };
    (error, Box::new(RulesDomain { local: init }), Vec::new())
}

impl RulesDomain {
    fn print_dead_rule(&self, static_: &GlobalStatic, dynamic: &mut GlobalDynamic, error: Errors) -> Errors {
        let parameters = analyzer_headers::get_parameter(static_);
        let (error, result) = get_dead_rule_without_working_set_vars(&self.local, parameters, error, static_, dynamic);
        let result = &result;
        let compiled = analyzer_headers::get_cc_code(static_);
        let kappa_handler = analyzer_headers::get_kappa_handler(static_);
        if !get_dump_reachability_analysis_result(parameters) {
            return error;
        }
        let (error, all_true) = ok(NearlyInfImperatif::fold(
            parameters,
            error,
            &mut |_, error, _k, mvbdu: Mvbdu, b: bool| {
                let (error, is_true) = is_true_mvbdu(parameters, error, dynamic, &mvbdu);
                Ok((error, if is_true { b } else { false }))
            },
            result,
            true,
        ));
        if !all_true {
            let parameters = update_prefix(parameters, "");
            let log = get_logger(&parameters);
            loggers::print_newline(log);
            lfprintf!(log, "------------------------------------------------------------");
            loggers::print_newline(log);
            lfprintf!(log, "* There are some non applyable rules");
            loggers::print_newline(log);
            lfprintf!(log, "------------------------------------------------------------");
            loggers::print_newline(log);
            let (error, ()) = ok(NearlyInfImperatif::fold(
                &parameters,
                error,
                &mut |parameters, error, k, mvbdu: Mvbdu, ()| {
                    let (error, is_true) = is_true_mvbdu(parameters, error, dynamic, &mvbdu);
                    if is_true {
                        return Ok((error, ()));
                    }
                    let (error2, rule_string) = communication::string_of_rule_or_id_with(
                        FILE,
                        InfoFlags {
                            with_ast: false,
                            ..Default::default()
                        },
                        parameters,
                        error.clone(),
                        compiled,
                        k,
                        527,
                    );
                    let error = check_point(parameters, error, error2, (FILE, 532), "", Exn::Exit);
                    let (error, is_false) = is_false_mvbdu(parameters, error, dynamic, &mvbdu);
                    let log = get_logger(parameters);
                    let error = if is_false {
                        lfprintf!(log, "%s will never be applied.", rule_string);
                        error
                    } else {
                        lfprintf!(log, "%s could be applied if ", rule_string);
                        let h = take_handler(dynamic);
                        let (error, h, f) = views_bdu::mvbdu_to_string_formula(parameters, error, kappa_handler, h, &mvbdu);
                        handler::print_formula(parameters, &f);
                        analyzer_headers::set_mvbdu_handler(h, dynamic);
                        lfprintf!(log, ".");
                        error
                    };
                    loggers::print_newline(log);
                    Ok((error, ()))
                },
                result,
                (),
            ));
            error
        } else {
            let log = get_logger(parameters);
            lfprintf!(log, "------------------------------------------------------------");
            loggers::print_newline(log);
            lfprintf!(log, "every rule may be applied");
            loggers::print_newline(log);
            error
        }
    }
}

impl Domain for RulesDomain {
    /// `initialize ?patch`: the rule liveness array is expanded to the new
    /// rules, which are dead (17e2, uncommitted)
    fn patch(
        &mut self,
        static_: &GlobalStatic,
        dynamic: &mut GlobalDynamic,
        error: Errors,
        new_elts: &kappa_kasa::frontend::diff::NewIndexs,
        _modified_agents: &mut crate::analyzer_domain_sig::ModifiedAgents,
    ) -> (Errors, Vec<Event>) {
        let kappa_handler = analyzer_headers::get_kappa_handler(static_);
        let parameters = analyzer_headers::get_parameter(static_);
        let nrules = handler::nrules(parameters, &error, kappa_handler);
        if new_elts.next_rule == nrules {
            return (error, Vec::new());
        }
        let h = take_handler(dynamic);
        let (error, h, mvbdu_false) = views_bdu::mvbdu_false(parameters, h, error);
        analyzer_headers::set_mvbdu_handler(h, dynamic);
        let (mut error, mut array) =
            ok(NearlyInfImperatif::expand_and_copy(parameters, error, self.local.clone(), nrules - 1));
        let mut k = nrules - 1;
        while k >= new_elts.next_rule {
            let (e, a) = ok(NearlyInfImperatif::set(parameters, error, k, mvbdu_false.clone(), array));
            error = e;
            array = a;
            k -= 1;
        }
        self.local = array;
        (error, Vec::new())
    }

    fn map_mvbdu(
        &mut self,
        static_: &GlobalStatic,
        dynamic: &mut GlobalDynamic,
        error: Errors,
        f: &mut crate::analyzer_domain_sig::MvbduMap<'_>,
    ) -> Errors {
        let parameters = analyzer_headers::get_parameter(static_).clone();
        let (error, (handler, array)) = map_mvbdu_array(&parameters, error, take_handler(dynamic), &self.local, f);
        analyzer_headers::set_mvbdu_handler(handler, dynamic);
        self.local = array;
        error
    }

    crate::trivial_domain_methods!(
        complete_wake_up_relation,
        add_initial_state,
        maybe_reachable,
        apply_one_side_effect,
        apply_event_list,
        stabilize,
        as_any
    );

    fn is_enabled(
        &mut self,
        static_: &GlobalStatic,
        dynamic: &mut GlobalDynamic,
        error: Errors,
        rule_id: CRuleId,
        precondition: Precondition,
    ) -> (Errors, Option<Precondition>) {
        let parameters = analyzer_headers::get_parameter(static_);
        let (error, mvbdu) = ok(NearlyInfImperatif::get(parameters, error, rule_id, &self.local));
        match mvbdu {
            None => {
                let (error, precondition) =
                    communication::the_rule_is_applied_for_the_first_time(parameters, error, precondition);
                (error, Some(precondition))
            }
            Some(mvbdu) => {
                let (error, is_false) = is_false_mvbdu(parameters, error, dynamic, &mvbdu);
                let guard_mvbdus = analyzer_headers::get_guard_mvbdus(static_);
                let h = take_handler(dynamic);
                let (error, h, guard_bdu) = views_bdu::get_bdu_guard(guard_mvbdus, rule_id, parameters, h, error);
                let (error, h, precondition) =
                    communication::update_state_of_guard_parameters(parameters, error, h, precondition, &guard_bdu);
                analyzer_headers::set_mvbdu_handler(h, dynamic);
                let (error, precondition) = if is_false {
                    communication::the_rule_is_applied_for_the_first_time(parameters, error, precondition)
                } else {
                    communication::the_rule_is_not_applied_for_the_first_time(parameters, error, precondition)
                };
                (error, Some(precondition))
            }
        }
    }

    fn apply_rule(
        &mut self,
        static_: &GlobalStatic,
        dynamic: &mut GlobalDynamic,
        error: Errors,
        rule_id: CRuleId,
        precondition: Precondition,
    ) -> (Errors, (Precondition, Vec<Event>)) {
        let parameters = analyzer_headers::get_parameter(static_);
        let compil = analyzer_headers::get_cc_code(static_);
        let (error, rule_id_string) = communication::string_of_rule_or_id_in(FILE, parameters, error, compil, rule_id, 330);
        let error = match ok(NearlyInfImperatif::get(parameters, error, rule_id, &self.local)) {
            (error, Some(mvbdu)) => {
                let h = take_handler(dynamic);
                let (error, h, state_guard_parameters) =
                    communication::get_state_of_guard_parameters(parameters, h, error, &precondition);
                let (error, h, bdu_union) = views_bdu::mvbdu_or(parameters, h, error, &mvbdu, &state_guard_parameters);
                analyzer_headers::set_mvbdu_handler(h, dynamic);
                let (error, dead_rule_array) =
                    ok(NearlyInfImperatif::set(parameters, error, rule_id, bdu_union, self.local.clone()));
                let error = if LOCAL_TRACE || get_trace(parameters) || get_dump_reachability_analysis_iteration(parameters) {
                    let log = get_logger(parameters);
                    let (error, is_false) = is_false_mvbdu(parameters, error, dynamic, &mvbdu);
                    if is_false {
                        loggers::print_newline(log);
                        lfprintf!(log, "\t\t%s is applied for the first time", rule_id_string);
                        loggers::print_newline(log);
                    }
                    error
                } else {
                    error
                };
                self.local = dead_rule_array;
                error
            }
            (error, None) => warn(parameters, error, (FILE, 379), "", Exn::Exit, ()).0,
        };
        (error, (precondition, Vec::new()))
    }

    fn export(&mut self, static_: &GlobalStatic, dynamic: &mut GlobalDynamic, error: Errors, kasa_state: State) -> (Errors, State) {
        let parameters = analyzer_headers::get_parameter(static_);
        let hide_reverse_rule = get_hide_reverse_rule_without_label_from_dead_rules(parameters);
        let original = hide_reverse_rule;
        let compil = analyzer_headers::get_cc_code(static_);
        let (error, array) = get_dead_rule_without_working_set_vars(&self.local, parameters, error, static_, dynamic);
        let kappa_handler = analyzer_headers::get_kappa_handler(static_);
        let (error, (dead_rules_list, conditionally_dead_rules_list)) = ok(NearlyInfImperatif::fold(
            parameters,
            error,
            &mut |_, error, i, mvbdu: Mvbdu, (mut dead, mut cond): (Vec<_>, Vec<_>)| {
                let (error, is_true) = is_true_mvbdu(parameters, error, dynamic, &mvbdu);
                if is_true {
                    return Ok((error, (dead, cond)));
                }
                let (error, info) = handler::info_of_rule(parameters, false, original, error, compil, i);
                let (error, b1) = handler::is_reverse(parameters, error, compil, i);
                let (error, b2) = handler::has_no_label(parameters, error, compil, i);
                let rule = remanent_state::info_to_rule(info);
                let (error, is_permanently_removed) =
                    kappa_kasa::frontend::cckappa_sig::rule_is_permanently_disabled_in_current_working_set(
                        parameters, error, i, compil,
                    );
                let rule = if (b1 && b2 && hide_reverse_rule) || is_permanently_removed { handler::hide(rule) } else { rule };
                let (error, is_false) = is_false_mvbdu(parameters, error, dynamic, &mvbdu);
                if is_false {
                    dead.insert(0, rule);
                    Ok((error, (dead, cond)))
                } else {
                    let h = take_handler(dynamic);
                    let (error, h, formula) = views_bdu::mvbdu_to_string_formula(parameters, error, kappa_handler, h, &mvbdu);
                    analyzer_headers::set_mvbdu_handler(h, dynamic);
                    cond.insert(0, (rule, formula));
                    Ok((error, (dead, cond)))
                }
            },
            &array,
            (Vec::new(), Vec::new()),
        ));
        (
            error,
            remanent_state::set_conditionally_dead_rules(
                conditionally_dead_rules_list,
                remanent_state::set_dead_rules(dead_rules_list, kasa_state),
            ),
        )
    }

    fn print(
        &mut self,
        static_: &GlobalStatic,
        dynamic: &mut GlobalDynamic,
        error: Errors,
        _dead_rules: Option<&DeadRulesFn>,
        _loggers: &Logger,
    ) -> Errors {
        self.print_dead_rule(static_, dynamic, error)
    }

    fn get_dead_rules(&self, static_: &GlobalStatic, dynamic: &GlobalDynamic) -> DeadRulesFn {
        // 9eab3046a: the working-set variables are abstracted away at each
        // call, from the dynamic information of the call to get_dead_rules
        // (17d2, uncommitted)
        let local = self.local.clone();
        let static_ = static_.clone();
        let dynamic = dynamic.clone();
        Rc::new(move |parameters, error, r_id| {
            let mut dynamic = dynamic.clone();
            let (error, dead_rules) = get_dead_rule_without_working_set_vars(&local, parameters, error, &static_, &mut dynamic);
            match ok(NearlyInfImperatif::get(parameters, error, r_id, &dead_rules)) {
                (error, None) => warn(parameters, error, (FILE, 608), "", Exn::Exit, false),
                (error, Some(b)) => {
                    let static_parameters = analyzer_headers::get_parameter(&static_).clone();
                    let (error, is_false) = is_false_mvbdu(&static_parameters, error, &mut dynamic, &b);
                    (error, is_false)
                }
            }
        })
    }

    fn get_side_effects(&self, _: &GlobalStatic, _: &GlobalDynamic) -> SideEffectsFn {
        dummy_side_effects()
    }
}
