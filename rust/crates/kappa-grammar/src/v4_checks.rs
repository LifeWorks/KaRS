//! The sanity checks of the syntax-4 grammar (the header of
//! `core/grammar/kparser4.mly`, upstream `9eab3046a`): agent signatures,
//! lhs/rhs agreement of the rules, internal and binding states, counters,
//! dangling bonds. `Kparser4.model` runs [`check_body`] on the whole model
//! once it is parsed; the first failure is an `ExceptionDefn.Malformed_Decl`.
//!
//! The functions follow the OCaml ones one to one, including where they
//! take their locations from (the rule's, a mixture's, an agent name's, or
//! the whole model's for `%init`, `%var`, `%obs`, ...) and the order in
//! which the checks run (the first failure wins).
//!
//! One deviation, a fixed upstream bug (UB-157, `dev/oracle/known_diffs/UB-157.patch`,
//! (17d, uncommitted)): the counter values of created agents and mixtures and the
//! updates of counters the lhs does not mention are accepted, as in the base version.

use crate::ast::{
    Agent, AgentMod, AgentSig, Counter, InitT, Mixture, ModifExpr, ParametricAgent, ParsingInstruction,
    ParsingModif, ParsingPerturbation, Port, Rule, RuleContent, Site,
};
use crate::parser4::{Raised, R};
use kappa_ds::loc::{Annoted, Loc};
use kappa_terms::alg_expr::{AlgExpr, BoolExpr};
use kappa_terms::counters_info::CounterSig;
use kappa_terms::lkappa::Link;
use kappa_terms::primitives::PrintExpr;
use ocaml_compat::ostr::OBytes;
use std::cmp::Ordering;

type PortLink = crate::ast::PortLink;

fn malformed<T>(msg: impl OBytes, loc: &Loc) -> R<T> {
    Err(Raised::Malformed(msg.obytes().into_owned(), loc.clone()))
}

const AGENT_MISMATCH: &str = "Left hand side/right hand side agent mismatch";
const SITE_MISMATCH: &str = "Left hand side/right hand side site mismatch";

/// `fail_with_two_occurrences_of_a_site _ site`: located at the site name.
fn two_occurrences<T>(site: &Annoted<String>) -> R<T> {
    malformed(format!("The site {} occurs several times in the interface.", site.0), &site.1)
}

/// OCaml's `compare` on links (after `anonym`, the locations of a
/// `LNK_TYPE` are dummies): the constant constructors `ANY_FREE`,
/// `LNK_FREE`, `LNK_ANY`, `LNK_SOME` in that order, then `LNK_VALUE`
/// (by its integer), then `LNK_TYPE` (by its two names).
fn link_rank(l: &PortLink) -> (u8, i64, &str, &str) {
    match l {
        Link::AnyFree => (0, 0, "", ""),
        Link::LnkFree => (1, 0, "", ""),
        Link::LnkAny => (2, 0, "", ""),
        Link::LnkSome => (3, 0, "", ""),
        Link::LnkValue(i, ()) => (4, *i, "", ""),
        Link::LnkType(p, a) => (5, 0, p.0.as_str(), a.0.as_str()),
    }
}

/// `check_port_int_link_sig anonym m s _e a`: sort the states (stable) and
/// fail at the second of the first two equal neighbours.
fn check_states_sig<T>(
    s: &str,
    a: &[Annoted<T>],
    cmp: impl Fn(&T, &T) -> Ordering,
    msg: impl Fn(&str) -> String,
) -> R<()> {
    let mut v: Vec<&Annoted<T>> = a.iter().collect();
    v.sort_by(|x, y| cmp(&x.0, &y.0));
    for w in v.windows(2) {
        if cmp(&w[0].0, &w[1].0) == Ordering::Equal {
            return malformed(msg(s), &w[1].1);
        }
    }
    Ok(())
}

/// `check_port_link_sig`
fn check_port_link_sig(s: &str, a: &[Annoted<PortLink>]) -> R<()> {
    check_states_sig(s, a, |x, y| link_rank(x).cmp(&link_rank(y)), |s| {
        format!("Multiple occurrence of the link state {s}")
    })
}

/// `check_port_int_sig` (the message names the site, not the state)
fn check_port_int_sig(s: &str, a: &[Annoted<Option<String>>]) -> R<()> {
    check_states_sig(s, a, Ord::cmp, |s| format!("Multiple occurrence of the internal state {s}"))
}

/// `check_port_int _e s a`
fn check_port_int(s: &Annoted<String>, a: &[Annoted<Option<String>>]) -> R<()> {
    match a {
        [_, (_, pos), ..] => malformed(format!("Site {} has several internal states", s.0), pos),
        _ => Ok(()),
    }
}

/// `check_port_link _e s a`
fn check_port_link(s: &Annoted<String>, a: &[Annoted<PortLink>]) -> R<()> {
    match a {
        [_, (_, pos), ..] => malformed(format!("Several Lnk states in the  site {}.", s.0), pos),
        _ => Ok(()),
    }
}

fn no_mod(a: &Port) -> bool {
    a.port_int_mod.is_none() && a.port_link_mod.is_none()
}

/// `check_port_sig`
fn check_port_sig(e: &Loc, a: &Port) -> R<()> {
    if no_mod(a) {
        check_port_int_sig(&a.port_name.0, &a.port_int)?;
        check_port_link_sig(&a.port_name.0, &a.port_link)
    } else {
        malformed("Internal states should not be updated in the lhs of a rule.", e)
    }
}

/// `check_port_lhs`
fn check_port_lhs(e: &Loc, a: &Port) -> R<()> {
    if no_mod(a) {
        check_port_int(&a.port_name, &a.port_int)?;
        check_port_link(&a.port_name, &a.port_link)
    } else {
        malformed("Internal states should not be updated in the lhs of a rule.", e)
    }
}

/// `check_port_rhs`
fn check_port_rhs(e: &Loc, a: &Port) -> R<()> {
    if no_mod(a) {
        check_port_int(&a.port_name, &a.port_int)?;
        check_port_link(&a.port_name, &a.port_link)
    } else {
        malformed("Internal states should not be updated in a created agent", e)
    }
}

fn underspecified_binding<T>(side: &str, s: &str, pos: &Loc) -> R<T> {
    malformed(format!("The binding state of the site {s} is not specified enough in the {side}"), pos)
}

fn underspecified_internal<T>(side: &str, s: &str, pos: &Loc) -> R<T> {
    malformed(format!("The internal state of the site {s} is not specified enough in the {side}"), pos)
}

/// `check_port_both e s sa sb` (with `syntax_version = V4`: the `V3`
/// cases never match)
fn check_port_both(e: &Loc, s: &str, sa: &Port, sb: &Port) -> R<()> {
    use Link::{AnyFree, LnkAny, LnkFree, LnkSome, LnkType, LnkValue};
    check_port_lhs(e, sa)?;
    check_port_rhs(e, sb)?;
    let free = |l: &PortLink| matches!(l, LnkFree | AnyFree);
    match (sa.port_link.as_slice(), sb.port_link.as_slice()) {
        ([(LnkAny, _)], [(LnkAny, _)])
        | ([(LnkSome, _)], [(LnkSome | LnkValue(..), _)])
        | ([(LnkAny, _)], [(LnkFree | AnyFree | LnkValue(..), _)])
        | ([(LnkSome | LnkType(..), _)], [(LnkFree | AnyFree, _)])
        | ([(LnkType(..), _)], [(LnkValue(..), _)])
        | ([(LnkFree | AnyFree, _)], [(LnkValue(..) | LnkFree | AnyFree, _)])
        | ([(LnkValue(..), _)], [(LnkValue(..) | LnkFree | AnyFree, _)]) => {}
        ([(LnkType(p2, t2), _)], [(LnkType(p1, t1), _)]) if p2.0 == p1.0 && t2.0 == t1.0 => {}
        ([], []) => {}
        (_, [(LnkAny | LnkSome | LnkType(..), pos)]) => return underspecified_binding("rhs", s, pos),
        ([(_, pos)], []) => return underspecified_binding("rhs", s, pos),
        ([], [(l, pos)]) if free(l) || matches!(l, LnkValue(..)) => return underspecified_binding("lhs", s, pos),
        (_, [_, (_, pos), ..]) | ([_, (_, pos), ..], _) => {
            return malformed(format!("Site {s} has several binding states"), pos)
        }
        _ => return Err(Raised::Bug("v4_checks: Match_failure in check_port_both (links)".into())),
    }
    match (sa.port_int.as_slice(), sb.port_int.as_slice()) {
        ([], []) | ([(None, _)], [_]) | ([(Some(_), _)], [(Some(_), _)]) => Ok(()),
        ([], [(_, pos)]) => underspecified_internal("lhs", s, pos),
        ([(_, pos)], [(None, _)] | []) => underspecified_internal("rhs", s, pos),
        ([_, (_, pos), ..], _) | (_, [_, (_, pos), ..]) => {
            malformed(format!("Site {s} has several internal states"), pos)
        }
    }
}

/// The name a site is sorted and compared by.
trait CounterName {
    fn counter_name(&self) -> &Annoted<String>;
}

impl CounterName for Counter {
    fn counter_name(&self) -> &Annoted<String> {
        &self.counter_name
    }
}

impl CounterName for CounterSig {
    fn counter_name(&self) -> &Annoted<String> {
        &self.counter_sig_name
    }
}

fn site_name<C: CounterName>(s: &Site<C>) -> &Annoted<String> {
    match s {
        Site::Port(p) => &p.port_name,
        Site::Counter(c) => c.counter_name(),
    }
}

/// `sort_interface`: ports (by name) before counters (by name), stable
fn sort_interface<C: CounterName>(intf: &[Site<C>]) -> Vec<&Site<C>> {
    let mut v: Vec<&Site<C>> = intf.iter().collect();
    v.sort_by(|x, y| match (x, y) {
        (Site::Port(a), Site::Port(b)) => a.port_name.0.cmp(&b.port_name.0),
        (Site::Counter(a), Site::Counter(b)) => a.counter_name().0.cmp(&b.counter_name().0),
        (Site::Port(_), Site::Counter(_)) => Ordering::Less,
        (Site::Counter(_), Site::Port(_)) => Ordering::Greater,
    });
    v
}

/// `check_interface_gen check_port get_counter_name check_counter e inta`
fn check_interface_gen<C: CounterName>(
    check_port: fn(&Loc, &Port) -> R<()>,
    check_counter: fn(&Loc, &C) -> R<()>,
    e: &Loc,
    inta: &[Site<C>],
) -> R<()> {
    let mut former: Option<&str> = None;
    for a in sort_interface(inta) {
        let name = site_name(a);
        if former == Some(name.0.as_str()) {
            return two_occurrences(name);
        }
        match a {
            Site::Port(p) => check_port(e, p)?,
            Site::Counter(c) => check_counter(e, c)?,
        }
        former = Some(name.0.as_str());
    }
    Ok(())
}

/// `check_counter_lhs`
fn check_counter_lhs(e: &Loc, a: &Counter) -> R<()> {
    if a.counter_delta.0 == 0 {
        Ok(())
    } else {
        malformed("Counter should not be updated in the lhs of a rule.", e)
    }
}

/// `check_counter_rhs`
fn check_counter_rhs(e: &Loc, a: &Counter) -> R<()> {
    if a.counter_test.is_none() {
        Ok(())
    } else {
        malformed("Counter should not be tested in the rhs of a rule.", e)
    }
}

fn check_counter_sig(_: &Loc, _: &CounterSig) -> R<()> {
    Ok(())
}

fn check_interface_lhs(e: &Loc, intf: &[Site<Counter>]) -> R<()> {
    check_interface_gen(check_port_lhs, check_counter_lhs, e, intf)
}

/// `check_interface_rhs`: the agents a rule creates and the agents of a
/// mixture (`%init`, observables, perturbations). Upstream checks their
/// counters with `check_counter_rhs`, which rejects every counter value
/// (`c{=4}` is a `counter_test`); fixed (UB-157, `UB-157.patch`): their
/// counters are not checked, as in the base version (the compiler needs
/// the value of a created agent's counter)
fn check_interface_rhs(e: &Loc, intf: &[Site<Counter>]) -> R<()> {
    check_interface_gen(check_port_rhs, |_, _| Ok(()), e, intf)
}

fn check_interface_sig(e: &Loc, intf: &[Site<CounterSig>]) -> R<()> {
    check_interface_gen(check_port_sig, check_counter_sig, e, intf)
}

/// `check_interface_both e inta intb`
fn check_interface_both(e: &Loc, inta: &[Site<Counter>], intb: &[Site<Counter>]) -> R<()> {
    // UB-157 (fixed, `UB-157.patch`): an update of a counter that the lhs
    // does not mention is no site mismatch (`Counters_compiler.prepare_counters`
    // adds it to the lhs, as in the base version), nor is a counter of the
    // lhs that the rhs does not mention (17d, uncommitted)
    let in_lhs = |b: &Counter| {
        inta.iter().any(|a| matches!(a, Site::Counter(a) if a.counter_name.0 == b.counter_name.0))
    };
    let in_rhs = |a: &Counter| {
        intb.iter().any(|b| matches!(b, Site::Counter(b) if a.counter_name.0 == b.counter_name.0))
    };
    let (mut inta, mut intb) = (sort_interface(inta), sort_interface(intb));
    inta.retain(|a| match a {
        Site::Port(_) => true,
        Site::Counter(a) => in_rhs(a),
    });
    intb.retain(|b| match b {
        Site::Port(_) => true,
        Site::Counter(b) => b.counter_test.is_some() || in_lhs(b),
    });
    let mut former: Option<&str> = None;
    let mut ia = inta.iter();
    let mut ib = intb.iter();
    loop {
        match (ia.next(), ib.next()) {
            (Some(a), Some(b)) => {
                former = Some(match (a, b) {
                    (Site::Port(a), Site::Port(b)) => {
                        if a.port_name.0 != b.port_name.0 {
                            return malformed(SITE_MISMATCH, e);
                        }
                        if former == Some(a.port_name.0.as_str()) {
                            return two_occurrences(&a.port_name);
                        }
                        check_port_both(e, &a.port_name.0, a, b)?;
                        a.port_name.0.as_str()
                    }
                    (Site::Counter(a), Site::Counter(b)) => {
                        if a.counter_name.0 != b.counter_name.0 {
                            return malformed(SITE_MISMATCH, e);
                        }
                        if former == Some(a.counter_name.0.as_str()) {
                            return two_occurrences(&a.counter_name);
                        }
                        check_counter_lhs(e, a)?;
                        check_counter_rhs(e, b)?;
                        a.counter_name.0.as_str()
                    }
                    _ => return malformed(SITE_MISMATCH, e),
                })
            }
            (None, None) => return Ok(()),
            _ => return malformed(SITE_MISMATCH, e),
        }
    }
}

/// `check_agent_sig e a`
fn check_agent_sig(e: &Loc, a: &AgentSig) -> R<()> {
    match a {
        ParametricAgent::Absent(pos) => malformed("Absent agents are not allowed in agent signature", pos),
        ParametricAgent::Present(_, intf, AgentMod::NoMod) => check_interface_sig(e, intf),
        ParametricAgent::Present(_, _, AgentMod::Erase | AgentMod::Create) => {
            malformed("The mod component is not consistent (signature compilation).", e)
        }
    }
}

/// `check_agent_both e lhs rhs`
fn check_agent_both(e: &Loc, lhs: &Agent, rhs: &Agent) -> R<()> {
    use ParametricAgent::{Absent, Present};
    match (lhs, rhs) {
        (Absent(_), Absent(_)) => Ok(()),
        (Absent(_), Present(_, intb, AgentMod::Create | AgentMod::NoMod)) => check_interface_rhs(e, intb),
        (Present(_, intb, AgentMod::Erase | AgentMod::NoMod), Absent(_)) => check_interface_lhs(e, intb),
        (Present(a, inta, AgentMod::NoMod), Present(b, intb, AgentMod::NoMod)) => {
            if a.0 != b.0 {
                return malformed(AGENT_MISMATCH, e);
            }
            check_interface_both(e, inta, intb)
        }
        _ => malformed("The mod component is not consistent (lhs/rhs compilation).", e),
    }
}

/// `check_list2 get_pos fail fail check_both e a b`, where both failures
/// are the agent mismatch at `e`
fn check_list2<T>(e: &Loc, a: &[T], b: &[T], mut check_both: impl FnMut(&Loc, &T, &T) -> R<()>) -> R<()> {
    let mut ia = a.iter();
    let mut ib = b.iter();
    loop {
        match (ia.next(), ib.next()) {
            (Some(x), Some(y)) => check_both(e, x, y)?,
            (None, None) => return Ok(()),
            _ => return malformed(AGENT_MISMATCH, e),
        }
    }
}

/// `check_rule_hs`: line by line, agent by agent
fn check_rule_hs(e: &Loc, lhs: &Mixture, rhs: &Mixture) -> R<()> {
    check_list2(e, lhs, rhs, |e, l, r| check_list2(e, l, r, check_agent_both))
}

/// `check_binding_labels e a`
fn check_binding_labels(e: &Loc, a: &Mixture) -> R<()> {
    let mut l: Vec<i64> = Vec::new();
    for ag in a.iter().flatten() {
        if let ParametricAgent::Present(_, intf, _) = ag {
            for site in intf {
                if let Site::Port(port) = site {
                    match port.port_link.as_slice() {
                        [] | [(Link::AnyFree | Link::LnkFree | Link::LnkAny | Link::LnkSome | Link::LnkType(..), _)] => {}
                        [(Link::LnkValue(i, ()), _)] => l.push(*i),
                        [(_, e1), _, ..] => {
                            return malformed(format!("Site {} has several binding states", port.port_name.0), e1)
                        }
                    }
                }
            }
        }
    }
    l.sort_unstable();
    let mut rest = l.as_slice();
    loop {
        match rest {
            [] => return Ok(()),
            [a, b, c, ..] if a == b && a == c => {
                return malformed(
                    format!("This mixture contains more than two occurrences of the binding label {a}"),
                    e,
                )
            }
            [a, b, tail @ ..] if a == b => rest = tail,
            [a, ..] => {
                return malformed(format!("This mixture contains only one occurrence of the binding label {a}"), e)
            }
        }
    }
}

/// `check_rule _e (rule, pos)`: located at the rule
fn check_rule((rule, pos): &Annoted<Rule>) -> R<()> {
    match &rule.rewrite {
        RuleContent::Edit(_) => Ok(()),
        RuleContent::Arrow(r) => {
            check_rule_hs(pos, &r.lhs, &r.rhs)?;
            if rule.bidirectional {
                check_rule_hs(pos, &r.rhs, &r.lhs)?;
            }
            check_binding_labels(pos, &r.lhs)?;
            check_binding_labels(pos, &r.rhs)
        }
    }
}

/// `check_mixture e a`
fn check_mixture(e: &Loc, a: &Mixture) -> R<()> {
    for ag in a.iter().flatten() {
        match ag {
            ParametricAgent::Absent(pos) => return malformed("Missing agents are not allowed in mixtures", pos),
            ParametricAgent::Present(_, intf, AgentMod::NoMod) => check_interface_rhs(e, intf)?,
            ParametricAgent::Present(_, _, AgentMod::Create | AgentMod::Erase) => {
                return malformed("The mod component is not consistent (mixture compilation).", e)
            }
        }
    }
    check_binding_labels(e, a)
}

type E = Annoted<AlgExpr<Mixture, String>>;
type B = Annoted<BoolExpr<Mixture, String>>;

/// `check_expr e a` = `Alg_expr.fold_on_mixture (check_mixture e)`
fn check_expr(e: &Loc, a: &E) -> R<()> {
    match &a.0 {
        AlgExpr::KappaInstance(m) => check_mixture(e, m),
        AlgExpr::DiffKappaInstance(..) => Err(Raised::Bug(
            "Alg_expr.fold_on_mixture doesn't know what to do of DIFF_KAPPA_INSTANCE".into(),
        )),
        AlgExpr::Const(_) | AlgExpr::AlgVar(_) | AlgExpr::TokenId(_) | AlgExpr::StateAlgOp(_) => Ok(()),
        AlgExpr::DiffToken(a, _) | AlgExpr::UnAlgOp(_, a) => check_expr(e, a),
        AlgExpr::BinAlgOp(_, a, b) => {
            check_expr(e, a)?;
            check_expr(e, b)
        }
        AlgExpr::If(b, u, v) => {
            check_expr(e, u)?;
            check_expr(e, v)?;
            check_bexpr(e, b)
        }
    }
}

/// `check_bexpr e a` = `Alg_expr.fold_bool_on_mixture (check_mixture e)`
fn check_bexpr(e: &Loc, a: &B) -> R<()> {
    match &a.0 {
        BoolExpr::True | BoolExpr::False => Ok(()),
        BoolExpr::BinBoolOp(_, a, b) => {
            check_bexpr(e, a)?;
            check_bexpr(e, b)
        }
        BoolExpr::UnBoolOp(_, a) => check_bexpr(e, a),
        BoolExpr::CompareOp(_, a, b) => {
            check_expr(e, a)?;
            check_expr(e, b)
        }
    }
}

fn check_print_exprs(e: &Loc, l: &[PrintExpr<AlgExpr<Mixture, String>>]) -> R<()> {
    for p in l {
        if let PrintExpr::AlgPexpr(x) = p {
            check_expr(e, x)?;
        }
    }
    Ok(())
}

/// `check_modif_expr e a`
fn check_modif_expr(e: &Loc, a: &ParsingModif) -> R<()> {
    match a {
        ModifExpr::Apply(expr, rule) => {
            check_expr(e, expr)?;
            check_rule(rule)
        }
        ModifExpr::Update(_, expr) => check_expr(e, expr),
        ModifExpr::CflowMix(_, (m, pos)) => check_mixture(pos, m),
        ModifExpr::DinOff(l) | ModifExpr::Din(_, l) | ModifExpr::Snapshot(_, l) | ModifExpr::Stop(l) => {
            check_print_exprs(e, l)
        }
        ModifExpr::Print(l, l2) => {
            check_print_exprs(e, l)?;
            check_print_exprs(e, l2)
        }
        ModifExpr::SpeciesOf(_, l, (m, pos)) => {
            check_print_exprs(e, l)?;
            check_mixture(pos, m)
        }
        ModifExpr::CflowLabel(..) | ModifExpr::PlotEntry => Ok(()),
    }
}

/// `check_pert e (_, b, expr, b')`
fn check_pert(e: &Loc, ((_, b, effects, b2), _): &ParsingPerturbation) -> R<()> {
    if let Some(b) = b {
        check_bexpr(e, b)?;
    }
    for m in effects {
        check_modif_expr(e, m)?;
    }
    if let Some(b) = b2 {
        check_bexpr(e, b)?;
    }
    Ok(())
}

/// `get_pos_sentence e a`
fn get_pos_sentence<'a>(e: &'a Loc, a: &'a ParsingInstruction) -> &'a Loc {
    use crate::ast::Instruction as I;
    match a {
        I::Rule(_, _, (_, pos), _) | I::GuardParam((_, pos), _) | I::TokenSig((_, pos)) | I::Plot((_, pos)) => pos,
        I::Pert((_, pos)) => pos,
        I::Sig(ParametricAgent::Absent(pos)) | I::Sig(ParametricAgent::Present((_, pos), _, _)) => pos,
        // UB-160: located at their expression, not at the whole model
        I::Init((_, (_, pos), _), _) | I::Obs((_, (_, pos))) | I::Declare((_, (_, pos))) => pos,
        I::Config(_) | I::VolSig(..) | I::Conflict(..) | I::SequentialBond(..) => e,
    }
}

/// `check_sentence e sentence`
fn check_sentence(e: &Loc, sentence: &ParsingInstruction) -> R<()> {
    use crate::ast::Instruction as I;
    match sentence {
        I::Rule(_, _, rule, _) => check_rule(rule),
        I::Init((_, expr, init), _) => {
            check_expr(e, expr)?;
            match init {
                InitT::InitMix((mix, pos)) => check_mixture(pos, mix),
                InitT::InitTok(_) => Ok(()),
            }
        }
        I::Sig(agent_sig) => check_agent_sig(e, agent_sig),
        I::TokenSig(_) | I::VolSig(..) => Ok(()),
        I::Declare((_, a)) | I::Obs((_, a)) => check_expr(e, a),
        I::Plot(plot) => check_expr(e, plot),
        I::Pert(pert) => check_pert(&pert.1, pert),
        I::Config(_) | I::GuardParam(..) | I::Conflict(..) | I::SequentialBond(..) => Ok(()),
    }
}

/// `check_body e model` (`check_list get_pos_sentence check_sentence`):
/// `e` is the location of the whole model.
pub fn check_body<I: std::ops::Deref<Target = ParsingInstruction>>(e: &Loc, model: &[I]) -> R<()> {
    for s in model {
        check_sentence(get_pos_sentence(e, s), s)?;
    }
    Ok(())
}
