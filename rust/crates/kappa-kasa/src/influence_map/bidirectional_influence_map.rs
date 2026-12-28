//! Port of core/KaSa_rep/influence_map/bidirectional_influence_map.ml: the
//! influence map as forward / backward adjacency lists per node.
//!
//! The OCaml lists are built by consing during an ascending fold over the
//! map, so each list is in descending key order; the Rust vectors are
//! head first (same order).

use crate::frontend::cckappa_sig::KappaHandler;
use crate::frontend::ckappa_sig::CRuleId;
use crate::frontend::handler;
use crate::remanent_state::{BidirectionalInfluenceMap, InfluenceEdge, InternalInfluenceMap};
use kappa_logging::channel::Fmt;
use kappa_logging::lfprintf;
use kappa_logging::loggers::{self, Logger};
use kappa_params::exception_without_parameter::Errors;
use kappa_params::remanent_parameters::{get_logger, set_logger};
use kappa_params::remanent_parameters_sig::Parameters;

type Adj = Vec<Vec<(CRuleId, InfluenceEdge)>>;

/// `convert ~nrules ~nvars influence_map`
pub fn convert(nrules: i64, nvars: i64, influence_map: &InternalInfluenceMap) -> BidirectionalInfluenceMap {
    let n = (nrules + nvars).max(0) as usize;
    let (_, pos, neg) = influence_map;
    // consing order: per list, the last pushed is the head
    let fill = |map: &crate::frontend::quark_type::InfluenceMap, fwd: &mut Adj, bwd: &mut Adj| {
        map.iter(&mut |&(id1, id2), edge| {
            // `store_direct id1 id2 edge (store_reverse id2 id1 edge map)`:
            // the reverse store first
            // `Array.get` out of the bounds (an influence map with more
            // rules than the handler: a state left by a failed model
            // patch): `Invalid_argument "index out of bounds"`, as OCaml
            // (17e2, uncommitted)
            let slot = |a: &mut Adj, i: CRuleId| -> usize {
                if i < 0 || i as usize >= a.len() {
                    kappa_params::exception::raise(kappa_params::exn::Exn::InvalidArgument(
                        "index out of bounds".into(),
                    ));
                }
                i as usize
            };
            let j = slot(bwd, id2);
            bwd[j].push((id1, edge.clone()));
            let j = slot(fwd, id1);
            fwd[j].push((id2, edge.clone()));
        });
    };
    let mut pf: Adj = vec![Vec::new(); n];
    let mut pb: Adj = vec![Vec::new(); n];
    let mut nf: Adj = vec![Vec::new(); n];
    let mut nb: Adj = vec![Vec::new(); n];
    fill(pos, &mut pf, &mut pb);
    fill(neg, &mut nf, &mut nb);
    for a in [&mut pf, &mut pb, &mut nf, &mut nb] {
        for l in a.iter_mut() {
            l.reverse();
        }
    }
    BidirectionalInfluenceMap {
        positive_influence_fwd: pf,
        positive_influence_bwd: pb,
        negative_influence_fwd: nf,
        negative_influence_bwd: nb,
    }
}

/// `dump parameters handler error bidirectional_map`
pub fn dump(parameters: &Parameters, handler: &KappaHandler, error: Errors, map: &BidirectionalInfluenceMap) -> Errors {
    let nrules = handler::nrules(parameters, &error, handler);
    let f = |loggers: &Logger, error: Errors, adj: &Adj| -> Errors {
        let mut error = error;
        for (i, l) in adj.iter().enumerate() {
            lfprintf!(loggers, "      %i:", i as i64);
            loggers::print_newline(loggers);
            for (node, edge) in l {
                let fmt = Fmt::buffer();
                let p = set_logger(parameters, loggers::open_logger_from_formatter(None, &fmt));
                error = handler::print_labels(&p, error, handler, edge);
                fmt.print_flush();
                let s3 = fmt.contents();
                let name = if *node < nrules { format!("Rule {node}") } else { format!("Var {}", node - nrules) };
                lfprintf!(loggers, "            %s [%s]", name.as_str(), &s3[..]);
                loggers::print_newline(loggers);
            }
        }
        error
    };
    let loggers = get_logger(parameters).clone();
    lfprintf!(&loggers, "Direct\n");
    lfprintf!(&loggers, " Positive\n");
    let error = f(&loggers, error, &map.positive_influence_fwd);
    lfprintf!(&loggers, " Negative\n");
    let error = f(&loggers, error, &map.negative_influence_fwd);
    lfprintf!(&loggers, "Reverse\n");
    lfprintf!(&loggers, " Positive\n");
    let error = f(&loggers, error, &map.positive_influence_bwd);
    lfprintf!(&loggers, " Negative\n");
    f(&loggers, error, &map.negative_influence_bwd)
}
