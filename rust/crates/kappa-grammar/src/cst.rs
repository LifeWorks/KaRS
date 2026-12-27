//! Port of `Cst` (core/grammar/cst.ml): folding parsed instructions into a
//! `compil`.

use crate::ast::{Compil, InitDef, Instruction, RuleDef};
use kappa_terms::alg_expr::AlgExpr;

/// A compil and the starts `(n, m)` of the rules and inits just appended.
pub type WithTails<C> = (C, (usize, usize));

/// `Cst.compute_ws_values ~all_rules_in_ws ~rules_in_ws rules inits
/// compil`: give the next working-set indices (from
/// `compil.nr_working_set_params`, each mapped to `Some true`) first to the
/// inits that are in the working set (or to every init with
/// `all_rules_in_ws`), then to the rules that are in it, or whose position
/// (counted from `compil.rules.len()`) is in `rules_in_ws`, or every rule
/// with `all_rules_in_ws`; then append `rules` and `inits` (source order) to
/// `compil`'s lists.
///
/// OCaml also returns the two renumbered lists: they are the tails
/// `rules[n..]` and `init[m..]` of the result, with `(n, m)` the second
/// component here.
pub fn compute_ws_values<AS, P, Mx, R>(
    all_rules_in_ws: bool,
    rules_in_ws: &[i64],
    rules: Vec<RuleDef<R>>,
    inits: Vec<InitDef<P, Mx, String>>,
    compil: Compil<AS, P, Mx, String, R>,
) -> WithTails<Compil<AS, P, Mx, String, R>> {
    let mut c = compil;
    let mut k = c.nr_working_set_params;
    let tails = (c.rules.len(), c.init.len());
    c.init.reserve(inits.len());
    for (ws, st) in inits {
        if ws.is_some() || all_rules_in_ws {
            c.init.push((Some(k), st));
            c.working_set_values.insert(k, Some(true));
            k += 1;
        } else {
            c.init.push((None, st));
        }
    }
    c.rules.reserve(rules.len());
    for (i, (ws, label, guard, rule)) in (tails.0 as i64..).zip(rules) {
        if ws.is_some() || all_rules_in_ws || rules_in_ws.contains(&i) {
            c.rules.push((Some(k), label, guard, rule));
            c.working_set_values.insert(k, Some(true));
            k += 1;
        } else {
            c.rules.push((None, label, guard, rule));
        }
    }
    c.nr_working_set_params = k;
    (c, tails)
}

/// An instruction as handed to `append_to_ast_compil`: inline, or boxed as
/// the syntax-4 parser keeps them (`internal_memory`), so the parse driver
/// does not unbox the whole model into a second `Vec` first.
pub trait InstrItem<AS, P, Mx, R> {
    fn instr(&self) -> &Instruction<AS, P, Mx, String, R>;
    fn into_instr(self) -> Instruction<AS, P, Mx, String, R>;
}

impl<AS, P, Mx, R> InstrItem<AS, P, Mx, R> for Instruction<AS, P, Mx, String, R> {
    fn instr(&self) -> &Instruction<AS, P, Mx, String, R> {
        self
    }
    fn into_instr(self) -> Instruction<AS, P, Mx, String, R> {
        self
    }
}

impl<AS, P, Mx, R> InstrItem<AS, P, Mx, R> for Box<Instruction<AS, P, Mx, String, R>> {
    fn instr(&self) -> &Instruction<AS, P, Mx, String, R> {
        self
    }
    fn into_instr(self) -> Instruction<AS, P, Mx, String, R> {
        *self
    }
}

/// OCaml prepends each new item (`x :: r.field`) while folding in source
/// order; `new_in_order` holds the new items in that processing order.
fn prepend_all<T>(old: Vec<T>, new_in_order: Vec<T>) -> Vec<T> {
    if new_in_order.is_empty() {
        return old;
    }
    let mut out = new_in_order;
    out.reverse();
    out.extend(old);
    out
}

/// `Cst.append_to_ast_compil instrs ~all_rules_in_ws ~rules_in_ws compil`.
///
/// `instrs` is the output of `Kparser4.model` (source order). OCaml folds
/// over `List.rev instrs`, prepending each item to its list: the
/// signatures, tokens, variables, ... of the file end up in source order in
/// front of `compil`'s; the rules and inits (with their working-set flag)
/// go through [`compute_ws_values`], which appends them in source order.
pub fn append_to_ast_compil<AS, P, Mx, R, I: InstrItem<AS, P, Mx, R>>(
    instrs: Vec<I>,
    all_rules_in_ws: bool,
    rules_in_ws: &[i64],
    compil: Compil<AS, P, Mx, String, R>,
) -> Compil<AS, P, Mx, String, R> {
    let mut r = compil;
    let mut rules = Vec::with_capacity(instrs.iter().filter(|i| matches!(i.instr(), Instruction::Rule(..))).count());
    let mut init = Vec::new();
    let mut signatures = Vec::new();
    let mut tokens = Vec::new();
    let mut volumes = Vec::new();
    let mut variables = Vec::new();
    let mut observables = Vec::new();
    let mut perturbations = Vec::new();
    let mut configurations = Vec::new();
    let mut conflicts = Vec::new();
    let mut sequential_bonds = Vec::new();
    for instr in instrs.into_iter().rev() {
        match instr.into_instr() {
            Instruction::Rule(label, guard, rule, is_in_working_set) => {
                rules.push((is_in_working_set.then_some(1), label, guard, rule));
            }
            Instruction::Sig(ag) => signatures.push(ag),
            Instruction::TokenSig(t) => tokens.push(t),
            Instruction::VolSig(t, v, p) => volumes.push((t, v, p)),
            Instruction::Init(i, is_in_working_set) => init.push((is_in_working_set.then_some(1), i)),
            Instruction::Declare(var) => variables.push(var),
            Instruction::Obs(var) => {
                let ((lbl, pos), _) = &var;
                observables.push((AlgExpr::AlgVar(lbl.clone()), pos.clone()));
                variables.push(var);
            }
            Instruction::Plot(e) => observables.push(e),
            Instruction::Pert(p) => perturbations.push(p),
            Instruction::Config(c) => configurations.push(c),
            Instruction::GuardParam((name, _), b) => {
                r.guard_param_values.insert(name, b);
            }
            Instruction::Conflict(a, s1, s2) => conflicts.push((a, s1, s2)),
            Instruction::SequentialBond(a, s1, s2) => sequential_bonds.push((a, s1, s2)),
        }
    }
    r.signatures = prepend_all(std::mem::take(&mut r.signatures), signatures);
    r.tokens = prepend_all(std::mem::take(&mut r.tokens), tokens);
    r.volumes = prepend_all(std::mem::take(&mut r.volumes), volumes);
    r.variables = prepend_all(std::mem::take(&mut r.variables), variables);
    r.observables = prepend_all(std::mem::take(&mut r.observables), observables);
    r.perturbations = prepend_all(std::mem::take(&mut r.perturbations), perturbations);
    r.configurations = prepend_all(std::mem::take(&mut r.configurations), configurations);
    r.conflicts = prepend_all(std::mem::take(&mut r.conflicts), conflicts);
    r.sequential_bonds = prepend_all(std::mem::take(&mut r.sequential_bonds), sequential_bonds);
    rules.reverse();
    init.reverse();
    compute_ws_values(all_rules_in_ws, rules_in_ws, rules, init, r).0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::{
        compil_to_json, empty_compil, ArrowNotation, ParsingCompil, ParsingInstruction, Rule, RuleContent,
    };
    use kappa_ds::loc::{Loc, Position};
    use kappa_ds::logical_formulae::Formula;
    use kappa_terms::alg_expr::int;
    use kappa_terms::lkappa::Guard;

    fn loc(line: i64) -> Loc {
        Loc::new("t.ka", Position { line, chr: 0 }, Position { line, chr: 5 })
    }

    fn rule(rate: i64) -> Rule {
        Rule {
            rewrite: RuleContent::Arrow(ArrowNotation { lhs: vec![], rm_token: vec![], rhs: vec![], add_token: vec![] }),
            bidirectional: false,
            k_def: int(rate),
            k_un: None,
            k_op: None,
            k_op_un: None,
        }
    }

    fn rule_instr(name: &str, line: i64, guard: Option<Guard<String>>, ws: bool) -> ParsingInstruction {
        Instruction::Rule(Some((name.into(), loc(line))), guard, (rule(line), loc(line)), ws)
    }

    fn init_instr(line: i64, ws: bool) -> ParsingInstruction {
        Instruction::Init((None, int(line), crate::ast::InitT::InitTok(vec![("t".into(), loc(line))])), ws)
    }

    fn names(c: &ParsingCompil) -> Vec<(&str, Option<i64>)> {
        c.rules.iter().map(|(ws, l, _, _)| (l.as_ref().map(|x| x.0.as_str()).unwrap_or(""), *ws)).collect()
    }

    #[test]
    fn order_and_working_set_indices() {
        let user_guard = Formula::P(("g".to_string(), loc(9)));
        // source order: r1 (ws), tok, r2, r3 (ws, guarded), obs x, init (ws), r4 (ws), guard param, init
        let src: Vec<ParsingInstruction> = vec![
            rule_instr("r1", 1, None, true),
            Instruction::TokenSig(("t".into(), loc(2))),
            rule_instr("r2", 3, None, false),
            rule_instr("r3", 4, Some(user_guard.clone()), true),
            Instruction::Obs((("x".into(), loc(5)), int(3))),
            init_instr(6, true),
            rule_instr("r4", 7, None, true),
            Instruction::GuardParam(("g".into(), loc(8)), false),
            Instruction::VolSig("v".into(), 1.5, "p".into()),
            init_instr(10, false),
        ];
        let c: ParsingCompil = append_to_ast_compil(src, false, &[], empty_compil());
        // the inits are numbered first, then the rules, in source order
        assert_eq!(names(&c), [("r1", Some(1)), ("r2", None), ("r3", Some(2)), ("r4", Some(3))]);
        assert_eq!(c.rules[2].2, Some(user_guard));
        assert_eq!(c.init.iter().map(|(ws, _)| *ws).collect::<Vec<_>>(), [Some(0), None]);
        assert_eq!(c.nr_working_set_params, 4);
        assert_eq!(c.working_set_values.len(), 4);
        let gp: Vec<(&str, bool)> = c.guard_param_values.iter().map(|(k, v)| (k.as_str(), *v)).collect();
        assert_eq!(gp, [("g", false)]);
        assert_eq!(c.tokens, vec![("t".to_string(), loc(2))]);
        assert_eq!(c.variables.len(), 1);
        assert_eq!(c.observables, vec![(AlgExpr::AlgVar("x".to_string()), loc(5))]);
        assert_eq!(c.volumes, vec![("v".to_string(), 1.5, "p".to_string())]);
        let j = compil_to_json(&c).to_compact_string();
        assert!(j.contains(r#""working_set_values":[{"key":0,"value":"true"},{"key":1,"value":"true"},{"key":2,"value":"true"},{"key":3,"value":"true"}],"nr_working_set_params":4,"guard_param_values":[{"key":"g","value":"false"}]"#), "{j}");
        assert!(j.contains(r#""rules":[{"first":1,"second":"#), "{j}");
    }

    #[test]
    fn rules_appended_after_the_previous_files() {
        let first = append_to_ast_compil(vec![rule_instr("a", 1, None, false), rule_instr("b", 2, None, false)], false, &[], empty_compil());
        let second = append_to_ast_compil(
            vec![Instruction::TokenSig(("t2".into(), loc(3))), rule_instr("c", 3, None, true), rule_instr("d", 4, None, false)],
            false,
            &[3],
            first,
        );
        // rule positions count across files: d is rule 3
        assert_eq!(names(&second), [("a", None), ("b", None), ("c", Some(0)), ("d", Some(1))]);
        let all = append_to_ast_compil(vec![rule_instr("e", 5, None, false), init_instr(6, false)], true, &[], second);
        assert_eq!(all.init.iter().map(|(ws, _)| *ws).collect::<Vec<_>>(), [Some(2)]);
        assert_eq!(names(&all)[4], ("e", Some(3)));
        // within a file the first GUARD_PARAM wins (OCaml folds over the
        // reversed instructions, the last `StringMap.add` is the first line)
        let c = append_to_ast_compil(
            vec![Instruction::GuardParam(("g".into(), loc(1)), true), Instruction::GuardParam(("g".into(), loc(2)), false)],
            false,
            &[],
            all,
        );
        assert_eq!(c.guard_param_values.get("g"), Some(&true));
    }
}
