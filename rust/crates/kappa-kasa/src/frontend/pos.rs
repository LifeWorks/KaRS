//! The position helpers of the KaSa frontend (incremental KaSa, 9eab3046a)
//! (17e2, uncommitted): `Ckappa_sig.rename_pos_*` (the refined
//! compilation), `Cckappa_sig.rename_pos_*_with_errors` (the c compilation),
//! `Cckappa_sig.rename_pos_kappa_handler_with_errors` and
//! `remove_pos_kappa_handler_with_errors`.
//!
//! Only the locations OCaml renames are: in a ckappa port only the link,
//! in a cckappa port the site position (not the state), in a cckappa rule
//! the mixtures, the removed agents and the diff views.

use crate::frontend::cckappa_sig as cc;
use crate::frontend::ckappa_sig as ck;
use crate::ok;
use kappa_ds::loc::Loc;
use kappa_grammar::ast_pos::{rename_loc, rename_pos_compil, Rename, RenamePos};
use kappa_params::exception_without_parameter::Errors;
use kappa_params::remanent_parameters_sig::Parameters;
use kappa_toolset::int_storage::{NearlyInfImperatif, QuickNearlyInfImperatif, Storage};
use std::rc::Rc;

// ---------------------------------------------------------------------------
// Ckappa_sig

impl RenamePos for ck::Link {
    fn rename_pos(&mut self, rename: Rename) {
        match self {
            ck::Link::LnkValue(_, _, _, _, loc) | ck::Link::LnkAny(loc) | ck::Link::LnkSome(loc) => {
                loc.rename_pos(rename)
            }
            ck::Link::LnkType(a, b) => {
                a.1.rename_pos(rename);
                b.1.rename_pos(rename);
            }
            ck::Link::Free | ck::Link::LnkMissing => {}
        }
    }
}

impl RenamePos for ck::Port {
    fn rename_pos(&mut self, rename: Rename) {
        self.port_link.rename_pos(rename)
    }
}

/// the counters are not renamed (`rename_pos_counter _rename c = c`)
impl RenamePos for ck::Counter {
    fn rename_pos(&mut self, _: Rename) {}
}
impl RenamePos for ck::CounterSig {
    fn rename_pos(&mut self, _: Rename) {}
}

impl<C: RenamePos + Clone> RenamePos for ck::Interface<C> {
    fn rename_pos(&mut self, rename: Rename) {
        match self {
            ck::Interface::EmptyIntf => {}
            ck::Interface::PortSep(p, i) => {
                p.rename_pos(rename);
                Rc::make_mut(i).rename_pos(rename);
            }
            ck::Interface::CounterSep(c, i) => {
                c.rename_pos(rename);
                Rc::make_mut(i).rename_pos(rename);
            }
        }
    }
}

impl<C: RenamePos + Clone> RenamePos for ck::ParametricAgent<C> {
    fn rename_pos(&mut self, rename: Rename) {
        self.ag_intf.rename_pos(rename);
        self.agent_name_pos.rename_pos(rename);
    }
}

impl RenamePos for ck::Mixture {
    fn rename_pos(&mut self, rename: Rename) {
        match self {
            ck::Mixture::Skip(m) => Rc::make_mut(m).rename_pos(rename),
            ck::Mixture::Comma(a, m) | ck::Mixture::Dot(_, a, m) | ck::Mixture::Plus(_, a, m) => {
                a.rename_pos(rename);
                Rc::make_mut(m).rename_pos(rename);
            }
            ck::Mixture::EmptyMix => {}
        }
    }
}

/// `Ckappa_sig.rename_pos_rule rename_pos_mixture`
impl RenamePos for ck::Rule<ck::Mixture> {
    fn rename_pos(&mut self, rename: Rename) {
        self.position.rename_pos(rename);
        self.lhs.rename_pos(rename);
        self.rhs.rename_pos(rename);
        self.k_def.rename_pos(rename);
        if let Some(k) = &mut self.k_un {
            k.rename_pos(rename);
        }
    }
}

/// `Ckappa_sig.rename_pos_compil` (the refined compilation)
pub fn rename_pos_refined_compil(c: &mut ck::CkCompil, rename: Rename) {
    rename_pos_compil(c, rename)
}

// ---------------------------------------------------------------------------
// Cckappa_sig

fn rename_pos_interface<S: Clone>(i: &ck::SiteMap<cc::Port<S>>, rename: Rename) -> ck::SiteMap<cc::Port<S>> {
    i.map(&mut |p: &cc::Port<S>| cc::Port { site_position: rename_loc(rename, &p.site_position), ..p.clone() })
}

fn rename_pos_proper_agent<S: Clone>(
    a: &cc::ProperAgent<ck::SiteMap<cc::Port<S>>>,
    rename: Rename,
) -> cc::ProperAgent<ck::SiteMap<cc::Port<S>>> {
    cc::ProperAgent {
        agent_interface: rename_pos_interface(&a.agent_interface, rename),
        agent_position: rename_loc(rename, &a.agent_position),
        ..a.clone()
    }
}

fn rename_pos_agent(a: &cc::Agent, rename: Rename) -> cc::Agent {
    match a {
        cc::Agent::Agent(p) => cc::Agent::Agent(rename_pos_proper_agent(p, rename)),
        cc::Agent::DeadAgent(p, a, m, m2) => {
            cc::Agent::DeadAgent(rename_pos_proper_agent(p, rename), a.clone(), m.clone(), m2.clone())
        }
        cc::Agent::Ghost | cc::Agent::UnknownAgent(..) => a.clone(),
    }
}

/// `Int_storage.rename_pos` of a 1-D storage: every element renamed, in
/// place (fold, then set)
fn rename_storage<S: Storage<Key = i64>, A: Clone>(
    parameters: &Parameters,
    errors: Errors,
    t: S::T<A>,
    f: &mut dyn FnMut(Errors, &A) -> (Errors, A),
) -> (Errors, S::T<A>) {
    let (errors, l) = ok(S::fold(
        parameters,
        errors,
        &mut |_p, e, k, x: A, mut acc: Vec<(i64, A)>| {
            acc.push((k, x));
            Ok((e, acc))
        },
        &t,
        Vec::new(),
    ));
    let mut errors = errors;
    let mut t = t;
    for (k, x) in l {
        let (e, x) = f(errors, &x);
        let (e, t2) = ok(S::set(parameters, e, k, x, t));
        errors = e;
        t = t2;
    }
    (errors, t)
}

fn rename_pos_mixture(parameters: &Parameters, errors: Errors, rename: Rename, m: &cc::Mixture) -> (Errors, cc::Mixture) {
    let (errors, views) = rename_storage::<QuickNearlyInfImperatif, _>(parameters, errors, m.views.clone(), &mut |e, a| {
        (e, rename_pos_agent(a, rename))
    });
    (errors, cc::Mixture { views, ..m.clone() })
}

fn rename_pos_diff_views(parameters: &Parameters, errors: Errors, rename: Rename, v: &cc::DiffViews) -> (Errors, cc::DiffViews) {
    rename_storage::<QuickNearlyInfImperatif, _>(parameters, errors, v.clone(), &mut |e, a| {
        (e, rename_pos_proper_agent(a, rename))
    })
}

fn rename_pos_rule(parameters: &Parameters, errors: Errors, rename: Rename, r: &cc::Rule) -> (Errors, cc::Rule) {
    let (errors, rule_lhs) = rename_pos_mixture(parameters, errors, rename, &r.rule_lhs);
    let (errors, rule_rhs) = rename_pos_mixture(parameters, errors, rename, &r.rule_rhs);
    let mut actions = r.actions.clone();
    for (_, b, _) in actions.remove.iter_mut() {
        *b = rename_pos_proper_agent(b, rename);
    }
    let (errors, diff_direct) = rename_pos_diff_views(parameters, errors, rename, &r.diff_direct);
    let (errors, diff_reverse) = rename_pos_diff_views(parameters, errors, rename, &r.diff_reverse);
    (errors, cc::Rule { rule_lhs, rule_rhs, actions, diff_direct, diff_reverse, ..r.clone() })
}

/// `Alg_expr_extra.rename_pos_alg_expr_with_errors rename_pos_mixture_with_errors`
fn rename_pos_c_alg_expr(
    parameters: &Parameters,
    errors: Errors,
    rename: Rename,
    e: &kappa_terms::alg_expr::AlgExpr<cc::Mixture, String>,
) -> (Errors, kappa_terms::alg_expr::AlgExpr<cc::Mixture, String>) {
    use kappa_terms::alg_expr::AlgExpr as E;
    let annot = |errors: Errors, (x, p): &(E<cc::Mixture, String>, Loc)| {
        let (errors, x) = rename_pos_c_alg_expr(parameters, errors, rename, x);
        (errors, (x, rename_loc(rename, p)))
    };
    match e {
        E::BinAlgOp(op, e1, e2) => {
            let (errors, e1) = annot(errors, e1);
            let (errors, e2) = annot(errors, e2);
            (errors, E::BinAlgOp(*op, Box::new(e1), Box::new(e2)))
        }
        E::UnAlgOp(op, e1) => {
            let (errors, e1) = annot(errors, e1);
            (errors, E::UnAlgOp(*op, Box::new(e1)))
        }
        E::KappaInstance(m) => {
            let (errors, m) = rename_pos_mixture(parameters, errors, rename, m);
            (errors, E::KappaInstance(m))
        }
        E::If(a, b, c) => {
            let (errors, a2) = rename_pos_c_bool(parameters, errors, rename, &a.0);
            let a2 = (a2, rename_loc(rename, &a.1));
            let (errors, b) = annot(errors, b);
            let (errors, c) = annot(errors, c);
            (errors, E::If(Box::new(a2), Box::new(b), Box::new(c)))
        }
        E::DiffToken(a, b) => {
            let (errors, a) = annot(errors, a);
            (errors, E::DiffToken(Box::new(a), b.clone()))
        }
        E::DiffKappaInstance(a, m) => {
            let (errors, a) = annot(errors, a);
            let (errors, m) = rename_pos_mixture(parameters, errors, rename, m);
            (errors, E::DiffKappaInstance(Box::new(a), m))
        }
        E::AlgVar(_) | E::TokenId(_) | E::Const(_) | E::StateAlgOp(_) => (errors, e.clone()),
    }
}

fn rename_pos_c_bool(
    parameters: &Parameters,
    errors: Errors,
    rename: Rename,
    e: &kappa_terms::alg_expr::BoolExpr<cc::Mixture, String>,
) -> (Errors, kappa_terms::alg_expr::BoolExpr<cc::Mixture, String>) {
    use kappa_terms::alg_expr::BoolExpr as B;
    match e {
        B::BinBoolOp(op, a, b) => {
            let (errors, a2) = rename_pos_c_bool(parameters, errors, rename, &a.0);
            let (errors, b2) = rename_pos_c_bool(parameters, errors, rename, &b.0);
            (errors, B::BinBoolOp(*op, Box::new((a2, rename_loc(rename, &a.1))), Box::new((b2, rename_loc(rename, &b.1)))))
        }
        B::UnBoolOp(op, a) => {
            let (errors, a2) = rename_pos_c_bool(parameters, errors, rename, &a.0);
            (errors, B::UnBoolOp(*op, Box::new((a2, rename_loc(rename, &a.1)))))
        }
        B::CompareOp(op, a, b) => {
            let (errors, a2) = rename_pos_c_alg_expr(parameters, errors, rename, &a.0);
            let (errors, b2) = rename_pos_c_alg_expr(parameters, errors, rename, &b.0);
            (errors, B::CompareOp(*op, Box::new((a2, rename_loc(rename, &a.1))), Box::new((b2, rename_loc(rename, &b.1)))))
        }
        B::True | B::False => (errors, e.clone()),
    }
}

fn rename_guard<A: Clone>(g: &kappa_terms::lkappa::Guard<A>, rename: Rename) -> kappa_terms::lkappa::Guard<A> {
    use kappa_ds::logical_formulae::Formula as F;
    match g {
        F::P((a, p)) => F::P((a.clone(), rename_loc(rename, p))),
        F::Not(a) => F::Not(Box::new(rename_guard(a, rename))),
        F::Imply(a, b) => F::Imply(Box::new(rename_guard(a, rename)), Box::new(rename_guard(b, rename))),
        F::And(a, b) => F::And(Box::new(rename_guard(a, rename)), Box::new(rename_guard(b, rename))),
        F::Or(a, b) => F::Or(Box::new(rename_guard(a, rename)), Box::new(rename_guard(b, rename))),
        F::False | F::True => g.clone(),
    }
}

/// `rename_pos_enriched_var_with_errors`
fn rename_pos_enriched_var(parameters: &Parameters, errors: Errors, rename: Rename, v: &cc::EnrichedVariable) -> (Errors, cc::EnrichedVariable) {
    let ((a, pa), (e, pe)) = &v.e_variable;
    let (errors, e) = rename_pos_c_alg_expr(parameters, errors, rename, e);
    let e_variable = ((a.clone(), rename_loc(rename, pa)), (e, rename_loc(rename, pe)));
    let mut c_variable = v.c_variable.clone();
    c_variable.rename_pos(rename);
    (
        errors,
        cc::EnrichedVariable {
            e_id: (v.e_id.0.clone(), rename_loc(rename, &v.e_id.1)),
            c_variable,
            e_variable,
            expr_loc: rename_loc(rename, &v.expr_loc),
            ..v.clone()
        },
    )
}

/// `rename_pos_enriched_rule_with_errors`
fn rename_pos_enriched_rule(parameters: &Parameters, errors: Errors, rename: Rename, r: &cc::EnrichedRule) -> (Errors, cc::EnrichedRule) {
    let (errors, e_rule_c_rule) = rename_pos_rule(parameters, errors, rename, &r.e_rule_c_rule);
    let lab = |l: &Option<(String, Loc)>| l.as_ref().map(|(s, p)| (s.clone(), rename_loc(rename, p)));
    let mut e_rule_rule = r.e_rule_rule.clone();
    e_rule_rule.rename_pos(rename);
    (
        errors,
        cc::EnrichedRule {
            e_rule_c_rule,
            e_rule_label: lab(&r.e_rule_label),
            e_rule_label_dot: lab(&r.e_rule_label_dot),
            e_rule_guard_string: r.e_rule_guard_string.as_ref().map(|g| rename_guard(g, rename)),
            e_rule_rule,
            ..r.clone()
        },
    )
}

/// `rename_pos_enriched_init_with_errors`
fn rename_pos_enriched_init(parameters: &Parameters, errors: Errors, rename: Rename, i: &cc::EnrichedInit) -> (Errors, cc::EnrichedInit) {
    let e_init_guard = i.e_init_guard.as_ref().map(|g| rename_guard(g, rename));
    let mut e_init_factor = i.e_init_factor.clone();
    e_init_factor.rename_pos(rename);
    let (errors, e_init_c_factor) = rename_pos_c_alg_expr(parameters, errors, rename, &i.e_init_c_factor);
    let mut e_init_mixture = i.e_init_mixture.clone();
    e_init_mixture.rename_pos(rename);
    let (errors, e_init_c_mixture) = rename_pos_mixture(parameters, errors, rename, &i.e_init_c_mixture);
    (
        errors,
        cc::EnrichedInit {
            e_init_guard,
            e_init_working_set_id: i.e_init_working_set_id,
            e_init_factor,
            e_init_c_factor,
            e_init_mixture,
            e_init_c_mixture,
            e_init_position: rename_loc(rename, &i.e_init_position),
        },
    )
}

/// `Cckappa_sig.rename_pos_compil_with_errors`
pub fn rename_pos_compil_with_errors(parameters: &Parameters, errors: Errors, rename: Rename, c: &cc::Compil) -> (Errors, cc::Compil) {
    let (errors, variables) = rename_storage::<NearlyInfImperatif, _>(parameters, errors, c.variables.clone(), &mut |e, v| {
        rename_pos_enriched_var(parameters, e, rename, v)
    });
    let (errors, signatures) = rename_storage::<NearlyInfImperatif, _>(parameters, errors, c.signatures.clone(), &mut |e, a| {
        (e, rename_pos_proper_agent(a, rename))
    });
    let (errors, rules) = rename_storage::<NearlyInfImperatif, _>(parameters, errors, c.rules.clone(), &mut |e, r| {
        rename_pos_enriched_rule(parameters, e, rename, r)
    });
    let (errors, observables) =
        rename_storage::<NearlyInfImperatif, _>(parameters, errors, c.observables.clone(), &mut |e, (x, p)| {
            let (e, x) = rename_pos_c_alg_expr(parameters, e, rename, x);
            (e, (x, rename_loc(rename, p)))
        });
    let (errors, init) = rename_storage::<NearlyInfImperatif, _>(parameters, errors, c.init.clone(), &mut |e, i| {
        rename_pos_enriched_init(parameters, e, rename, i)
    });
    let (errors, perturbations) =
        rename_storage::<NearlyInfImperatif, _>(parameters, errors, c.perturbations.clone(), &mut |e, pert| {
            // `Ckappa_sig.rename_pos_perturbation_with_errors`
            let (body, pos) = pert;
            let (a, b, mods, d) = body;
            let mut e = e;
            let b = b.as_ref().map(|(x, p)| {
                let (e2, x) = rename_pos_c_bool(parameters, e.clone(), rename, x);
                e = e2;
                (x, rename_loc(rename, p))
            });
            let mut mods2 = Vec::with_capacity(mods.len());
            for m in mods {
                let m2 = rename_pos_ast_modif(parameters, e.clone(), rename, m);
                e = m2.0;
                mods2.push(m2.1);
            }
            let d = d.as_ref().map(|(x, p)| {
                let (e2, x) = rename_pos_c_bool(parameters, e.clone(), rename, x);
                e = e2;
                (x, rename_loc(rename, p))
            });
            (e, ((*a, b, mods2, d), rename_loc(rename, pos)))
        });
    (errors, cc::Compil { variables, signatures, rules, observables, init, perturbations, ..c.clone() })
}

/// `Ast.rename_pos_modif_expr_with_errors` on the c compilation's
/// perturbations (patterns: c mixtures, rules: c rules)
fn rename_pos_ast_modif(
    parameters: &Parameters,
    errors: Errors,
    rename: Rename,
    m: &ck::ModifExpr<cc::Mixture, cc::Rule>,
) -> (Errors, ck::ModifExpr<cc::Mixture, cc::Rule>) {
    use kappa_grammar::ast::ModifExpr as M;
    use kappa_terms::primitives::PrintExpr as P;
    let annot_e = |errors: Errors, (x, p): &(kappa_terms::alg_expr::AlgExpr<cc::Mixture, String>, Loc)| {
        let (errors, x) = rename_pos_c_alg_expr(parameters, errors, rename, x);
        (errors, (x, rename_loc(rename, p)))
    };
    let pexprs = |errors: Errors, l: &[P<kappa_terms::alg_expr::AlgExpr<cc::Mixture, String>>]| {
        let mut errors = errors;
        let mut out = Vec::with_capacity(l.len());
        for x in l {
            out.push(match x {
                P::StrPexpr((s, p)) => P::StrPexpr((s.clone(), rename_loc(rename, p))),
                P::AlgPexpr(e) => {
                    let (e2, e) = annot_e(errors.clone(), e);
                    errors = e2;
                    P::AlgPexpr(e)
                }
            });
        }
        (errors, out)
    };
    match m {
        M::Apply(e, (r, p)) => {
            let (errors, e) = annot_e(errors, e);
            let (errors, r) = rename_pos_rule(parameters, errors, rename, r);
            (errors, M::Apply(e, (r, rename_loc(rename, p))))
        }
        M::Update((id, p), e) => {
            let (errors, e) = annot_e(errors, e);
            (errors, M::Update((id.clone(), rename_loc(rename, p)), e))
        }
        M::Stop(l) => {
            let (errors, l) = pexprs(errors, l);
            (errors, M::Stop(l))
        }
        M::Snapshot(b, l) => {
            let (errors, l) = pexprs(errors, l);
            (errors, M::Snapshot(*b, l))
        }
        M::Print(a, b) => {
            let (errors, a) = pexprs(errors, a);
            let (errors, b) = pexprs(errors, b);
            (errors, M::Print(a, b))
        }
        M::CflowLabel(b, (s, p)) => (errors, M::CflowLabel(*b, (s.clone(), rename_loc(rename, p)))),
        M::CflowMix(b, (m, p)) => {
            let (errors, m) = rename_pos_mixture(parameters, errors, rename, m);
            (errors, M::CflowMix(*b, (m, rename_loc(rename, p))))
        }
        M::Din(k, l) => {
            let (errors, l) = pexprs(errors, l);
            (errors, M::Din(*k, l))
        }
        M::DinOff(l) => {
            let (errors, l) = pexprs(errors, l);
            (errors, M::DinOff(l))
        }
        M::SpeciesOf(b, l, (m, p)) => {
            let (errors, l) = pexprs(errors, l);
            let (errors, m) = rename_pos_mixture(parameters, errors, rename, m);
            (errors, M::SpeciesOf(*b, l, (m, rename_loc(rename, p))))
        }
        M::PlotEntry => (errors, M::PlotEntry),
    }
}

/// `Cckappa_sig.rename_pos_kappa_handler_with_errors`
pub fn rename_pos_kappa_handler(parameters: &Parameters, errors: Errors, rename: Rename, h: &cc::KappaHandler) -> (Errors, cc::KappaHandler) {
    let (errors, agents_annotation) =
        rename_storage::<NearlyInfImperatif, _>(parameters, errors, h.agents_annotation.clone(), &mut |e, (a, b)| {
            let v: Vec<(Loc, Option<cc::AgentOrigin>)> =
                b.iter().map(|(l, o)| (rename_loc(rename, l), *o)).collect();
            (e, (a.clone(), kappa_params::plist::PList::of_slice(&v)))
        });
    (errors, cc::KappaHandler { agents_annotation, ..h.clone() })
}

/// `Cckappa_sig.remove_pos_kappa_handler_with_errors parameters error p
/// kappa_handler`: the agents' positions for which `p` holds are dropped
pub fn remove_pos_kappa_handler(
    parameters: &Parameters,
    errors: Errors,
    p: &dyn Fn(&Loc) -> bool,
    h: &cc::KappaHandler,
) -> (Errors, cc::KappaHandler) {
    let (errors, agents_annotation) =
        rename_storage::<NearlyInfImperatif, _>(parameters, errors, h.agents_annotation.clone(), &mut |e, (a, b)| {
            let v: Vec<(Loc, Option<cc::AgentOrigin>)> = b.iter().filter(|(l, _)| !p(l)).cloned().collect();
            (e, (a.clone(), kappa_params::plist::PList::of_slice(&v)))
        });
    (errors, cc::KappaHandler { agents_annotation, ..h.clone() })
}
