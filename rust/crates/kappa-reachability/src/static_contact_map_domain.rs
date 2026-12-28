//! Port of core/KaSa_rep/reachability_analysis/static_contact_map_domain.ml:
//! the static contact map (every bond of the signature is seen at
//! initialisation).

use crate::analyzer_domain_sig::Domain;
use crate::analyzer_headers::{self, GlobalDynamic, GlobalStatic};
use crate::communication::Event;
use kappa_kasa::frontend::ckappa_sig::{
    AgentTypeSiteStateNearlyInfIntIntIntStorageImperatifImperatifImperatif as S3, CAgentName, CSiteName, CState,
};
use kappa_kasa::ok;
use kappa_params::exception_without_parameter::Errors;
use kappa_toolset::int_storage::Storage;

/// `Static_contact_map_domain.Domain`
pub struct StaticContactMapDomain;

/// `initialize`: a `See_a_new_bond` event per entry of the dual map (the
/// fold conses, so the list is in decreasing key order)
pub fn initialize(static_: &GlobalStatic, _dynamic: &mut GlobalDynamic, error: Errors) -> (Errors, Box<dyn Domain>, Vec<Event>) {
    let parameter = analyzer_headers::get_parameter(static_);
    let kappa_handler = analyzer_headers::get_kappa_handler(static_);
    let (error, event_list) = ok(S3::fold(
        parameter,
        error,
        &mut |_, error, (i, (j, k)), (i2, j2, k2): (CAgentName, CSiteName, CState), mut event_list: Vec<Event>| {
            event_list.push(Event::SeeANewBond(((i, j, k), (i2, j2, k2))));
            Ok((error, event_list))
        },
        &kappa_handler.dual,
        Vec::new(),
    ));
    let mut event_list = event_list;
    event_list.reverse();
    (error, Box::new(StaticContactMapDomain), event_list)
}

impl Domain for StaticContactMapDomain {
    /// `initialize ?patch`: a "see a new bond" event for each new entry of
    /// the dual relation (all of them when the former one is unknown)
    /// (17e2, uncommitted)
    fn patch(
        &mut self,
        static_: &GlobalStatic,
        dynamic: &mut GlobalDynamic,
        error: Errors,
        new_elts: &kappa_kasa::frontend::diff::NewIndexs,
        _modified_agents: &mut crate::analyzer_domain_sig::ModifiedAgents,
    ) -> (Errors, Vec<Event>) {
        match &new_elts.former_dual {
            None => {
                let (error, _, ev) = initialize(static_, dynamic, error);
                (error, ev)
            }
            Some(former_dual) => {
                let parameter = analyzer_headers::get_parameter(static_);
                let kappa_handler = analyzer_headers::get_kappa_handler(static_);
                let (error, event_list) = ok(S3::fold2(
                    parameter,
                    error,
                    &mut |_, error, _, _, list: Vec<Event>| Ok((error, list)),
                    &mut |_, error, (i, (j, k)), (i2, j2, k2): (CAgentName, CSiteName, CState), mut list: Vec<Event>| {
                        list.push(Event::SeeANewBond(((i, j, k), (i2, j2, k2))));
                        Ok((error, list))
                    },
                    &mut |_, error, _, _, _, list: Vec<Event>| Ok((error, list)),
                    former_dual,
                    &kappa_handler.dual,
                    Vec::new(),
                ));
                let mut event_list = event_list;
                event_list.reverse();
                (error, event_list)
            }
        }
    }

    crate::trivial_domain_methods!(
        complete_wake_up_relation,
        add_initial_state,
        is_enabled,
        maybe_reachable,
        apply_rule,
        apply_one_side_effect,
        apply_event_list,
        stabilize,
        export,
        print,
        get_dead_rules,
        get_side_effects,
        as_any
    );
}
