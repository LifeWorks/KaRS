//! The position helpers of `Ast` (core/grammar/ast.ml, "rename pos"), with
//! the ones of `Loc`, `LKappa`, `Logical_formulae`, `Alg_expr_extra`,
//! `Primitives` and `Counters_info` that they use (incremental KaSa,
//! 9eab3046a) (17e2, uncommitted).
//!
//! * `rename_pos_*`: every location of the parsing AST is renamed (the
//!   `rename` function returns `None` to keep a location): [`RenamePos`].
//! * `diff_pos_*` and `fold_pos_*` visit the same locations in the same
//!   order: [`locs_compil_rule`], [`locs_init_statement`], [`locs_agent_sig`]
//!   list them (the diff of two structures of the same shape is the list of
//!   the pairs of their locations, see [`diff_locs`]).

use crate::ast::{
    ArrowNotation, Counter, EditNotation, InitStatement, InitT, ModifExpr, ParametricAgent, ParsingCompil, Port, Rule,
    RuleContent, RuleDef, Site,
};
use kappa_ds::logical_formulae::Formula;
use kappa_ds::loc::Loc;
use kappa_sitegraph::counters_info::{CounterSig, Origin};
use kappa_terms::alg_expr::{AlgExpr, BoolExpr};
use kappa_terms::lkappa::Link;
use kappa_terms::primitives::PrintExpr;

/// `'a Loc.rename_pos`: the renaming of the locations (`None`: unchanged)
pub type Rename<'a> = &'a dyn Fn(&Loc) -> Option<Loc>;

/// `Loc.rename_loc rename pos`
pub fn rename_loc(rename: Rename, pos: &Loc) -> Loc {
    match rename(pos) {
        None => pos.clone(),
        Some(p) => p,
    }
}

/// The locations of a value renamed in place
pub trait RenamePos {
    fn rename_pos(&mut self, rename: Rename);
}

impl RenamePos for Loc {
    fn rename_pos(&mut self, rename: Rename) {
        if let Some(p) = rename(self) {
            *self = p;
        }
    }
}

macro_rules! no_pos {
    ($($t:ty),*) => { $(impl RenamePos for $t { fn rename_pos(&mut self, _: Rename) {} })* };
}
no_pos!(String, i64, bool, f64, (), kappa_ds::nbr::Nbr, crate::ast::AgentMod, crate::ast::CounterTest,
    kappa_terms::primitives::DinKind, Option<String>, Option<i64>);

impl<T: RenamePos> RenamePos for Vec<T> {
    fn rename_pos(&mut self, rename: Rename) {
        for x in self.iter_mut() {
            x.rename_pos(rename);
        }
    }
}
impl<T: RenamePos> RenamePos for Box<T> {
    fn rename_pos(&mut self, rename: Rename) {
        (**self).rename_pos(rename)
    }
}
impl<T: RenamePos> RenamePos for Option<Box<T>> {
    fn rename_pos(&mut self, rename: Rename) {
        if let Some(x) = self {
            x.rename_pos(rename)
        }
    }
}
impl<A: RenamePos, B: RenamePos> RenamePos for (A, B) {
    fn rename_pos(&mut self, rename: Rename) {
        self.0.rename_pos(rename);
        self.1.rename_pos(rename);
    }
}
impl<A: RenamePos, B: RenamePos, C: RenamePos> RenamePos for (A, B, C) {
    fn rename_pos(&mut self, rename: Rename) {
        self.0.rename_pos(rename);
        self.1.rename_pos(rename);
        self.2.rename_pos(rename);
    }
}
impl<A: RenamePos> RenamePos for Formula<A> {
    fn rename_pos(&mut self, rename: Rename) {
        match self {
            Formula::P(a) => a.rename_pos(rename),
            Formula::Not(a) => a.rename_pos(rename),
            Formula::Imply(a, b) | Formula::And(a, b) | Formula::Or(a, b) => {
                a.rename_pos(rename);
                b.rename_pos(rename);
            }
            Formula::False | Formula::True => {}
        }
    }
}
/// `LKappa.rename_pos_link`
impl<A: RenamePos, B: RenamePos> RenamePos for Link<A, B> {
    fn rename_pos(&mut self, rename: Rename) {
        match self {
            Link::AnyFree | Link::LnkFree | Link::LnkAny | Link::LnkSome => {}
            Link::LnkValue(_, b) => b.rename_pos(rename),
            Link::LnkType(a, b) => {
                a.rename_pos(rename);
                b.rename_pos(rename);
            }
        }
    }
}
/// `Alg_expr_extra.rename_pos_alg_expr`
impl<M: RenamePos, I: RenamePos> RenamePos for AlgExpr<M, I> {
    fn rename_pos(&mut self, rename: Rename) {
        match self {
            AlgExpr::BinAlgOp(_, e1, e2) => {
                e1.rename_pos(rename);
                e2.rename_pos(rename);
            }
            AlgExpr::UnAlgOp(_, e) => e.rename_pos(rename),
            AlgExpr::AlgVar(id) | AlgExpr::TokenId(id) => id.rename_pos(rename),
            AlgExpr::KappaInstance(m) => m.rename_pos(rename),
            AlgExpr::If(a, b, c) => {
                a.rename_pos(rename);
                b.rename_pos(rename);
                c.rename_pos(rename);
            }
            AlgExpr::DiffToken(a, b) => {
                a.rename_pos(rename);
                b.rename_pos(rename);
            }
            AlgExpr::DiffKappaInstance(a, b) => {
                a.rename_pos(rename);
                b.rename_pos(rename);
            }
            AlgExpr::Const(_) | AlgExpr::StateAlgOp(_) => {}
        }
    }
}
/// `Alg_expr_extra.rename_pos_bool`
impl<M: RenamePos, I: RenamePos> RenamePos for BoolExpr<M, I> {
    fn rename_pos(&mut self, rename: Rename) {
        match self {
            BoolExpr::BinBoolOp(_, a, b) => {
                a.rename_pos(rename);
                b.rename_pos(rename);
            }
            BoolExpr::UnBoolOp(_, a) => a.rename_pos(rename),
            BoolExpr::CompareOp(_, a, b) => {
                a.rename_pos(rename);
                b.rename_pos(rename);
            }
            BoolExpr::True | BoolExpr::False => {}
        }
    }
}
/// `Primitives.rename_pos_print_expr`
impl<A: RenamePos> RenamePos for PrintExpr<A> {
    fn rename_pos(&mut self, rename: Rename) {
        match self {
            PrintExpr::StrPexpr(s) => s.rename_pos(rename),
            PrintExpr::AlgPexpr(e) => e.rename_pos(rename),
        }
    }
}
/// `Counters_info.rename_pos_counter_sig`
impl RenamePos for CounterSig {
    fn rename_pos(&mut self, rename: Rename) {
        self.counter_sig_name.rename_pos(rename);
        if let Some(x) = &mut self.counter_sig_min {
            x.rename_pos(rename);
        }
        if let Some(x) = &mut self.counter_sig_max {
            x.rename_pos(rename);
        }
        if let Origin::FromClteElimination(c) = &mut self.counter_sig_visible {
            c.from_sig_name.rename_pos(rename);
        }
    }
}
impl RenamePos for Port {
    fn rename_pos(&mut self, rename: Rename) {
        self.port_name.rename_pos(rename);
        self.port_int.rename_pos(rename);
        self.port_int_mod.rename_pos(rename);
        self.port_link.rename_pos(rename);
        if let Some(b) = &mut self.port_link_mod {
            if let Some(x) = &mut **b {
                x.rename_pos(rename);
            }
        }
    }
}
impl RenamePos for Counter {
    fn rename_pos(&mut self, rename: Rename) {
        self.counter_name.rename_pos(rename);
        if let Some(x) = &mut self.counter_test {
            x.rename_pos(rename);
        }
        self.counter_delta.rename_pos(rename);
    }
}
impl<C: RenamePos> RenamePos for Site<C> {
    fn rename_pos(&mut self, rename: Rename) {
        match self {
            Site::Port(p) => p.rename_pos(rename),
            Site::Counter(c) => c.rename_pos(rename),
        }
    }
}
impl<C: RenamePos> RenamePos for ParametricAgent<C> {
    fn rename_pos(&mut self, rename: Rename) {
        match self {
            ParametricAgent::Present(a, l, _) => {
                a.rename_pos(rename);
                l.rename_pos(rename);
            }
            ParametricAgent::Absent(loc) => loc.rename_pos(rename),
        }
    }
}
impl RenamePos for EditNotation {
    fn rename_pos(&mut self, rename: Rename) {
        self.mix.rename_pos(rename);
        self.delta_token.rename_pos(rename);
    }
}
impl RenamePos for ArrowNotation {
    fn rename_pos(&mut self, rename: Rename) {
        self.lhs.rename_pos(rename);
        self.rhs.rename_pos(rename);
        self.rm_token.rename_pos(rename);
        self.add_token.rename_pos(rename);
    }
}
impl RenamePos for RuleContent {
    fn rename_pos(&mut self, rename: Rename) {
        match self {
            RuleContent::Edit(e) => e.rename_pos(rename),
            RuleContent::Arrow(e) => e.rename_pos(rename),
        }
    }
}
/// `Ast.rename_pos_rule`
impl RenamePos for Rule {
    fn rename_pos(&mut self, rename: Rename) {
        self.rewrite.rename_pos(rename);
        self.k_def.rename_pos(rename);
        self.k_un.rename_pos(rename);
        if let Some(x) = &mut self.k_op {
            x.rename_pos(rename);
        }
        self.k_op_un.rename_pos(rename);
    }
}
impl<A: RenamePos> RenamePos for Option<(A, Loc)> {
    fn rename_pos(&mut self, rename: Rename) {
        if let Some(x) = self {
            x.rename_pos(rename)
        }
    }
}
impl<P: RenamePos, Id: RenamePos, R: RenamePos> RenamePos for ModifExpr<P, Id, R> {
    fn rename_pos(&mut self, rename: Rename) {
        match self {
            ModifExpr::Apply(e, r) => {
                e.rename_pos(rename);
                r.rename_pos(rename);
            }
            ModifExpr::Update(id, e) => {
                id.rename_pos(rename);
                e.rename_pos(rename);
            }
            ModifExpr::Stop(l) | ModifExpr::Snapshot(_, l) | ModifExpr::Din(_, l) | ModifExpr::DinOff(l) => {
                l.rename_pos(rename)
            }
            ModifExpr::Print(a, b) => {
                a.rename_pos(rename);
                b.rename_pos(rename);
            }
            ModifExpr::CflowLabel(_, s) => s.rename_pos(rename),
            ModifExpr::CflowMix(_, m) => m.rename_pos(rename),
            ModifExpr::SpeciesOf(_, l, m) => {
                l.rename_pos(rename);
                m.rename_pos(rename);
            }
            ModifExpr::PlotEntry => {}
        }
    }
}
impl<Mx: RenamePos, Id: RenamePos> RenamePos for InitT<Mx, Id> {
    fn rename_pos(&mut self, rename: Rename) {
        match self {
            InitT::InitMix(m) => m.rename_pos(rename),
            InitT::InitTok(l) => l.rename_pos(rename),
        }
    }
}

/// `Ast.rename_pos_compil` (the parts with locations; `filenames`,
/// `volumes`, the guard parameters and the working sets have none)
pub fn rename_pos_compil<AS, P, Mx, R>(c: &mut crate::ast::Compil<AS, P, Mx, String, R>, rename: Rename)
where
    AS: RenamePos,
    P: RenamePos,
    Mx: RenamePos,
    R: RenamePos,
{
    for (a, b) in c.variables.iter_mut() {
        a.rename_pos(rename);
        b.rename_pos(rename);
    }
    c.signatures.rename_pos(rename);
    for (_, label, guard, rule) in c.rules.iter_mut() {
        label.rename_pos(rename);
        if let Some(g) = guard {
            g.rename_pos(rename);
        }
        rule.rename_pos(rename);
    }
    c.observables.rename_pos(rename);
    for (_, (g, e, init_t)) in c.init.iter_mut() {
        if let Some(g) = g {
            g.rename_pos(rename);
        }
        e.rename_pos(rename);
        init_t.rename_pos(rename);
    }
    for (body, pos) in c.perturbations.iter_mut() {
        let (_, b, m, d) = body;
        if let Some(b) = b {
            b.rename_pos(rename);
        }
        m.rename_pos(rename);
        if let Some(d) = d {
            d.rename_pos(rename);
        }
        pos.rename_pos(rename);
    }
    for (a, b) in c.configurations.iter_mut() {
        a.rename_pos(rename);
        b.rename_pos(rename);
    }
    c.tokens.rename_pos(rename);
    c.conflicts.rename_pos(rename);
    c.sequential_bonds.rename_pos(rename);
}

/// `Ast.rename_pos_parsing_compil`
pub fn rename_pos_parsing_compil(c: &mut ParsingCompil, rename: Rename) {
    rename_pos_compil(c, rename)
}

// ---------------------------------------------------------------------------
// diff_pos / fold_pos: the locations in visiting order

/// The locations of a structure in visiting order, and the "shape" events
/// of its visit: the constructors `Ast.diff_pos_*` matches, the elements
/// and ends of the lists `Loc.diff_pos_list` folds over (`List.fold_left2`
/// fails at the end of the shorter list), the options of
/// `Loc.diff_pos_opt`; each with the `Invalid_argument` message of a
/// mismatch there
#[derive(Default)]
pub struct PosAcc {
    pub locs: Vec<Loc>,
    pub shape: Vec<(u8, &'static str)>,
}

impl PosAcc {
    fn tag(&mut self, t: u8, msg: &'static str) {
        self.shape.push((t, msg));
    }
    fn cons(&mut self) {
        self.tag(1, "List.fold_left2");
    }
    fn nil(&mut self) {
        self.tag(0, "List.fold_left2");
    }
    fn opt<T>(&mut self, o: &Option<T>) {
        self.tag(o.is_some() as u8, "diff_pos_opt");
    }
}

/// `Loc.diff_pos_list` over the location lists of two structures: the
/// pairs of different locations (in visiting order, the reverse of OCaml's
/// accumulator). Structures of different shapes: `Err` with the message of
/// the `Invalid_argument` OCaml raises at the first mismatch.
pub fn diff_locs(a: &PosAcc, b: &PosAcc, l: &mut Vec<(Loc, Loc)>) -> Result<(), &'static str> {
    for (x, y) in a.shape.iter().zip(b.shape.iter()) {
        if x.0 != y.0 {
            return Err(x.1);
        }
    }
    if a.shape.len() != b.shape.len() || a.locs.len() != b.locs.len() {
        // the same events have the same locations
        return Err("diff_pos");
    }
    for (x, y) in a.locs.iter().zip(b.locs.iter()) {
        if x != y {
            l.push((x.clone(), y.clone()));
        }
    }
    Ok(())
}

fn locs_annot_flat<T>(a: &(T, Loc), out: &mut PosAcc) {
    out.locs.push(a.1.clone());
}

fn locs_link(l: &Link<Box<(String, Loc)>, ()>, out: &mut PosAcc) {
    let t = match l {
        Link::AnyFree => 0,
        Link::LnkFree => 1,
        Link::LnkAny => 2,
        Link::LnkSome => 3,
        Link::LnkValue(_, ()) => 4,
        Link::LnkType(_, _) => 5,
    };
    out.tag(t, "diff_pos_link");
    if let Link::LnkType(a, b) = l {
        locs_annot_flat(a, out);
        locs_annot_flat(b, out);
    }
}

fn locs_port(a: &Port, out: &mut PosAcc) {
    locs_annot_flat(&a.port_name, out);
    for x in &a.port_int {
        out.cons();
        locs_annot_flat(x, out);
    }
    out.nil();
    out.opt(&a.port_int_mod);
    if let Some(x) = &a.port_int_mod {
        locs_annot_flat(x, out);
    }
    for (lnk, pos) in &a.port_link {
        out.cons();
        out.locs.push(pos.clone());
        locs_link(lnk, out);
    }
    out.nil();
    out.opt(&a.port_link_mod);
    if let Some(b) = &a.port_link_mod {
        out.opt(&**b);
        if let Some(x) = &**b {
            locs_annot_flat(x, out);
        }
    }
}

fn locs_counter(c: &Counter, out: &mut PosAcc) {
    locs_annot_flat(&c.counter_name, out);
    out.opt(&c.counter_test);
    if let Some(x) = &c.counter_test {
        locs_annot_flat(x, out);
    }
    locs_annot_flat(&c.counter_delta, out);
}

/// `Counters_info.diff_pos_counter_sig` / `fold_pos_counter_sig`: the
/// name, maximum and minimum are "flat" (not visited); only the origin's
/// conversion name is (two origins of different kinds: `assert false`
/// upstream, here the message `"diff_pos_origin"`)
fn locs_counter_sig(c: &CounterSig, out: &mut PosAcc) {
    out.opt(&c.counter_sig_max);
    out.opt(&c.counter_sig_min);
    out.tag(matches!(c.counter_sig_visible, Origin::FromClteElimination(_)) as u8, "diff_pos_origin");
    if let Origin::FromClteElimination(c) = &c.counter_sig_visible {
        locs_annot_flat(&c.from_sig_name, out);
    }
}

fn locs_parametric_agent<C>(a: &ParametricAgent<C>, locs_c: &dyn Fn(&C, &mut PosAcc), out: &mut PosAcc) {
    match a {
        ParametricAgent::Present(name, sites, _) => {
            out.tag(0, "diff_pos_rule_content");
            locs_annot_flat(name, out);
            for s in sites {
                out.cons();
                match s {
                    Site::Port(p) => {
                        out.tag(0, "diff_pos_site");
                        locs_port(p, out)
                    }
                    Site::Counter(c) => {
                        out.tag(1, "diff_pos_site");
                        locs_c(c, out)
                    }
                }
            }
            out.nil();
        }
        ParametricAgent::Absent(pos) => {
            out.tag(1, "diff_pos_rule_content");
            out.locs.push(pos.clone())
        }
    }
}

fn locs_mixture(m: &crate::ast::Mixture, out: &mut PosAcc) {
    for l in m {
        out.cons();
        for a in l {
            out.cons();
            locs_parametric_agent(a, &locs_counter, out);
        }
        out.nil();
    }
    out.nil();
}

/// `Ast.diff_pos_agent_sig` / `fold_pos_agent_sig`
pub fn locs_agent_sig(a: &crate::ast::AgentSig, out: &mut PosAcc) {
    locs_parametric_agent(a, &locs_counter_sig, out)
}

/// `Alg_expr_extra.diff_pos_e diff_pos_mixture diff_pos_id` (ids are
/// plain strings: no location)
fn locs_e(e: &AlgExpr<crate::ast::Mixture, String>, out: &mut PosAcc) {
    let t = match e {
        AlgExpr::BinAlgOp(..) => 0,
        AlgExpr::UnAlgOp(..) => 1,
        AlgExpr::AlgVar(_) => 2,
        AlgExpr::StateAlgOp(_) => 3,
        AlgExpr::KappaInstance(_) => 4,
        AlgExpr::TokenId(_) => 5,
        AlgExpr::DiffKappaInstance(..) => 6,
        AlgExpr::DiffToken(..) => 7,
        AlgExpr::If(..) => 8,
        AlgExpr::Const(_) => 9,
    };
    out.tag(t, "diff_pos_e");
    match e {
        AlgExpr::BinAlgOp(_, e1, e2) => {
            locs_annot_e(e1, out);
            locs_annot_e(e2, out);
        }
        AlgExpr::UnAlgOp(_, e) => locs_annot_e(e, out),
        AlgExpr::AlgVar(_) | AlgExpr::StateAlgOp(_) | AlgExpr::TokenId(_) | AlgExpr::Const(_) => {}
        AlgExpr::KappaInstance(m) => locs_mixture(m, out),
        AlgExpr::DiffKappaInstance(a, m) => {
            locs_annot_e(a, out);
            locs_mixture(m, out);
        }
        AlgExpr::DiffToken(a, _) => locs_annot_e(a, out),
        AlgExpr::If(a, b, c) => {
            locs_annot_bool(a, out);
            locs_annot_e(b, out);
            locs_annot_e(c, out);
        }
    }
}

fn locs_bool(e: &BoolExpr<crate::ast::Mixture, String>, out: &mut PosAcc) {
    let t = match e {
        BoolExpr::BinBoolOp(..) => 0,
        BoolExpr::UnBoolOp(..) => 1,
        BoolExpr::CompareOp(..) => 2,
        BoolExpr::True => 3,
        BoolExpr::False => 4,
    };
    out.tag(t, "diff_pos_bool");
    match e {
        BoolExpr::BinBoolOp(_, a, b) => {
            locs_annot_bool(a, out);
            locs_annot_bool(b, out);
        }
        BoolExpr::UnBoolOp(_, a) => locs_annot_bool(a, out),
        BoolExpr::CompareOp(_, a, b) => {
            locs_annot_e(a, out);
            locs_annot_e(b, out);
        }
        BoolExpr::True | BoolExpr::False => {}
    }
}

fn locs_annot_e(e: &(AlgExpr<crate::ast::Mixture, String>, Loc), out: &mut PosAcc) {
    out.locs.push(e.1.clone());
    locs_e(&e.0, out);
}

fn locs_annot_bool(e: &(BoolExpr<crate::ast::Mixture, String>, Loc), out: &mut PosAcc) {
    out.locs.push(e.1.clone());
    locs_bool(&e.0, out);
}

fn locs_token_delta(l: &[crate::ast::TokenDelta], out: &mut PosAcc) {
    for (e, s) in l {
        out.cons();
        locs_annot_e(e, out);
        locs_annot_flat(s, out);
    }
    out.nil();
}

fn locs_rate_un(r: &crate::ast::OptRateUn, out: &mut PosAcc) {
    out.opt(r);
    if let Some(b) = r {
        let (a, o) = &**b;
        locs_annot_e(a, out);
        out.opt(o);
        if let Some(o) = o {
            locs_annot_e(o, out);
        }
    }
}

/// `Ast.diff_pos_rule` / `fold_pos_rule`
fn locs_rule(rule: &Rule, out: &mut PosAcc) {
    match &rule.rewrite {
        RuleContent::Edit(e) => {
            out.tag(0, "diff_pos_rule_content");
            locs_mixture(&e.mix, out);
            locs_token_delta(&e.delta_token, out);
        }
        RuleContent::Arrow(e) => {
            out.tag(1, "diff_pos_rule_content");
            locs_mixture(&e.lhs, out);
            locs_token_delta(&e.rm_token, out);
            locs_mixture(&e.rhs, out);
            locs_token_delta(&e.add_token, out);
        }
    }
    locs_annot_e(&rule.k_def, out);
    locs_rate_un(&rule.k_un, out);
    out.opt(&rule.k_op);
    if let Some(e) = &rule.k_op {
        locs_annot_e(e, out);
    }
    locs_rate_un(&rule.k_op_un, out);
}

fn locs_guard(g: &kappa_terms::lkappa::Guard<String>, out: &mut PosAcc) {
    let t = match g {
        Formula::P(_) => 0,
        Formula::Not(_) => 1,
        Formula::Imply(..) => 2,
        Formula::Or(..) => 3,
        Formula::And(..) => 4,
        Formula::False => 5,
        Formula::True => 6,
    };
    out.tag(t, "diff_pos");
    match g {
        Formula::P(a) => locs_annot_flat(a, out),
        Formula::Not(a) => locs_guard(a, out),
        Formula::Imply(a, b) | Formula::Or(a, b) | Formula::And(a, b) => {
            locs_guard(a, out);
            locs_guard(b, out);
        }
        Formula::False | Formula::True => {}
    }
}

/// `Ast.diff_pos_parsing_compil_rule Ast.diff_pos_rule` /
/// `fold_pos_parsing_compil_rule Ast.fold_pos_rule`
pub fn locs_compil_rule(r: &RuleDef<Rule>, out: &mut PosAcc) {
    let (_, b, c, d) = r;
    out.opt(b);
    if let Some(b) = b {
        locs_annot_flat(b, out);
    }
    out.opt(c);
    if let Some(c) = c {
        locs_guard(c, out);
    }
    out.locs.push(d.1.clone());
    locs_rule(&d.0, out);
}

/// `Ast.diff_pos_init_statement Ast.diff_pos_mixture Ast.diff_pos_mixture
/// Loc.diff_pos_flat` / the matching `fold_pos_init_statement`
pub fn locs_init_statement(init: &InitStatement<crate::ast::Mixture, crate::ast::Mixture, String>, out: &mut PosAcc) {
    let (g, e, init_t) = init;
    out.opt(g);
    if let Some(g) = g {
        locs_guard(g, out);
    }
    locs_annot_e(e, out);
    match init_t {
        InitT::InitMix((m, pos)) => {
            out.tag(0, "diff_pos_init_t");
            out.locs.push(pos.clone());
            locs_mixture(m, out);
        }
        InitT::InitTok(l) => {
            out.tag(1, "diff_pos_init_t");
            for x in l {
                out.cons();
                locs_annot_flat(x, out);
            }
            out.nil();
        }
    }
}
