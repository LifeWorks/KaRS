//! Port of mvbdu_algebra.ml, instantiated with the memoised functions of
//! boolean_mvbdu.ml (see there). Every lookup, allocation, store and
//! warning happens in the OCaml order; upstream quirks are kept (e.g.
//! `keep_head_only*` never store their result). Fixed in batch b5 (with
//! the OCaml oracle, dev/oracle/known_diffs/UB-111.patch): `width` adds the
//! widths of both branches (UB-111; upstream the true branch's twice) and
//! `height` visits every node below the head variable (UB-112; upstream
//! it stopped, with a warning, at the first one).

use crate::boolean_mvbdu::{
    BinaryMemo, Handler, Hash1, Hash2, Hash3, T2, UnaryMemo, binary_f, binary_get, binary_store,
    ok, unary_f, unary_get, unary_store,
};
use crate::list_sig::{List, ListCell};
use crate::mvbdu_core::{compress_node, mvbdu_equal};
use crate::mvbdu_sig::{Cell, Mvbdu, Precell};
use kappa_params::exception::warn;
use kappa_params::exception_without_parameter::Errors;
use kappa_params::exn::Exn;
use kappa_params::remanent_parameters_sig::Parameters;
use kappa_toolset::int_storage::Storage;

const FILE: &str = "core/KaSa_rep/abstract_domains/mvbdu/mvbdu_algebra.ml";

// DV-3 (docs/rust-rewrite/DEVIATIONS.md): no depth limit and no emulated
// `Stack_overflow`. Since UB-116 is fixed (a resumed handler gets its own
// memo tables) every recursion below terminates; its depth is bounded by the
// length of the operands' paths (about the number of states of one agent's
// sites, plus list lengths) and the callers run on a big stack (KaSa: 1 GiB),
// so Rust computes the result where OCaml's native stack may overflow.

/// `downgrade parameters mh message value mvbdu`
fn downgrade(
    parameters: &Parameters,
    error: Errors,
    line: i64,
    value: impl FnOnce() -> Mvbdu,
    mvbdu: Option<Mvbdu>,
) -> (Errors, Mvbdu) {
    match mvbdu {
        Some(x) => (error, x),
        None => warn(parameters, error, (FILE, line), "", Exn::Exit, value()),
    }
}

/// `generic_zeroary allocate handler f error parameters` (`f error` gives
/// `cell`)
pub fn generic_zeroary(
    parameters: &Parameters,
    handler: &mut Handler,
    error: Errors,
    cell: Cell,
) -> (Errors, Option<Mvbdu>) {
    // upstream 9eab3046a: the cell is compressed (`compress_node`), and a
    // failed allocation is no longer logged (17d, uncommitted)
    compress(parameters, error, handler, cell)
}

fn node_with(x: &Precell, bt: Mvbdu, bf: Mvbdu) -> Cell {
    Cell::Node(Precell {
        variable: x.variable,
        upper_bound: x.upper_bound,
        branch_true: bt,
        branch_false: bf,
    })
}

/// `compress_node` returning the mvbdu (`None` on failure)
fn compress(
    parameters: &Parameters,
    error: Errors,
    handler: &mut Handler,
    cell: Cell,
) -> (Errors, Option<Mvbdu>) {
    match compress_node(parameters, error, handler, cell) {
        (error, None) => (error, None),
        (error, Some((_, _, m))) => (error, Some(m)),
    }
}

/// `generic_unary allocate memoized_fun handler error parameters mvbdu_input`
pub fn generic_unary(
    parameters: &Parameters,
    memo: UnaryMemo,
    handler: &mut Handler,
    error: Errors,
    input: &Mvbdu,
) -> (Errors, Option<Mvbdu>) {
    match unary_get(parameters, error, handler, memo, input) {
        (error, Some(o)) => (error, Some(o)),
        (error, None) => {
            let (error, output) = match &input.value {
                Cell::Leaf(a) => {
                    let (error, cell) = unary_f(parameters, error, memo, *a);
                    generic_zeroary(parameters, handler, error, cell)
                }
                Cell::Node(x) => {
                    match generic_unary(parameters, memo, handler, error, &x.branch_true) {
                        (error, None) => (error, None),
                        (error, Some(mt)) => {
                            match generic_unary(parameters, memo, handler, error, &x.branch_false) {
                                (error, None) => (error, None),
                                (error, Some(mf)) => {
                                    compress(parameters, error, handler, node_with(x, mt, mf))
                                }
                            }
                        }
                    }
                }
            };
            match output {
                None => (error, None),
                Some(o) => {
                    let error = unary_store(parameters, error, handler, memo, input, o.clone());
                    (error, Some(o))
                }
            }
        }
    }
}

/// `less parameters error x y`
fn less(_parameters: &Parameters, error: Errors, x: &Precell, y: &Precell) -> (Errors, i64) {
    match x.variable.cmp(&y.variable) {
        std::cmp::Ordering::Equal => (error, x.upper_bound.cmp(&y.upper_bound) as i64),
        o => (error, o as i64),
    }
}

/// `cut x t1`
fn cut(x: i64, t1: &Mvbdu) -> Mvbdu {
    match &t1.value {
        Cell::Node(y) if x == y.variable => y.branch_true.clone(),
        _ => t1.clone(),
    }
}

/// `generic_binary allocate memoized_fun handler error parameters mvbdu_a mvbdu_b`
pub fn generic_binary(
    parameters: &Parameters,
    memo: BinaryMemo,
    handler: &mut Handler,
    error: Errors,
    a: &Mvbdu,
    b: &Mvbdu,
) -> (Errors, Option<Mvbdu>) {
    match binary_get(parameters, error, handler, memo, a, b) {
        (error, Some(o)) => (error, Some(o)),
        (error, None) => {
            let (error, output) = match (&a.value, &b.value) {
                (Cell::Leaf(x), _) => {
                    let (error, d) = binary_f(parameters, error, memo, true, *x);
                    generic_unary(parameters, d, handler, error, b)
                }
                (_, Cell::Leaf(y)) => {
                    let (error, d) = binary_f(parameters, error, memo, false, *y);
                    generic_unary(parameters, d, handler, error, a)
                }
                (Cell::Node(x), Cell::Node(y)) => {
                    let (error, cmp) = less(parameters, error, x, y);
                    let (cell, xt, xf, yt, yf) = match cmp {
                        0 => (
                            x,
                            x.branch_true.clone(),
                            x.branch_false.clone(),
                            y.branch_true.clone(),
                            y.branch_false.clone(),
                        ),
                        -1 => (
                            x,
                            x.branch_true.clone(),
                            x.branch_false.clone(),
                            cut(x.variable, b),
                            b.clone(),
                        ),
                        _ => (
                            y,
                            cut(y.variable, a),
                            a.clone(),
                            y.branch_true.clone(),
                            y.branch_false.clone(),
                        ),
                    };
                    match generic_binary(parameters, memo, handler, error, &xt, &yt) {
                        (error, None) => (error, None),
                        (error, Some(mt)) => {
                            match generic_binary(parameters, memo, handler, error, &xf, &yf) {
                                (error, None) => (error, None),
                                (error, Some(mf)) => {
                                    compress(parameters, error, handler, node_with(cell, mt, mf))
                                }
                            }
                        }
                    }
                }
            };
            match output {
                None => (error, None),
                Some(o) => {
                    let error = binary_store(parameters, error, handler, memo, a, b, o.clone());
                    (error, Some(o))
                }
            }
        }
    }
}

/// `union parameters handler error parameters t a` = `boolean_mvbdu_or`
fn union(
    parameters: &Parameters,
    handler: &mut Handler,
    error: Errors,
    t: &Mvbdu,
    a: &Mvbdu,
) -> (Errors, Option<Mvbdu>) {
    generic_binary(parameters, BinaryMemo::Or, handler, error, t, a)
}

/// `clean_head _allocate memo_clean_head boolean_mvbdu_or handler error parameters mvbdu_input`
pub fn clean_head(
    parameters: &Parameters,
    handler: &mut Handler,
    error: Errors,
    input: &Mvbdu,
) -> (Errors, Option<Mvbdu>) {
    match ok(Hash1::unsafe_get(
        parameters,
        error,
        input.id,
        &handler.memo(parameters).boolean_mvbdu_clean_head,
    )) {
        (error, Some(o)) => (error, Some(o)),
        (error, None) => {
            let (error, output) = match &input.value {
                Cell::Leaf(_) => (error, Some(input.clone())),
                Cell::Node(x) => {
                    let var_ref = x.variable;
                    let mut stack: Vec<Mvbdu> = vec![input.clone()];
                    let mut output: Option<Mvbdu> = None;
                    let mut error = error;
                    // aux handler error mvbdu_input_list mvbdu_output (the
                    // list is a stack: its head is the last element)
                    loop {
                        let Some(t) = stack.pop() else {
                            break (error, output);
                        };
                        match &t.value {
                            Cell::Node(y) if y.variable == var_ref => {
                                stack.push(y.branch_false.clone());
                                stack.push(y.branch_true.clone());
                            }
                            _ => match output {
                                None => output = Some(t),
                                Some(a) => {
                                    let (e, o) = union(parameters, handler, error, &t, &a);
                                    error = e;
                                    match o {
                                        None => {
                                            break warn(
                                                parameters,
                                                error,
                                                (FILE, 279),
                                                "",
                                                Exn::Exit,
                                                None,
                                            );
                                        }
                                        Some(a) => output = Some(a),
                                    }
                                }
                            },
                        }
                    }
                }
            };
            match output {
                None => (error, None),
                Some(o) => {
                    let t = handler.memo_mut().boolean_mvbdu_clean_head.clone();
                    let (error, t) = ok(Hash1::set(parameters, error, input.id, o.clone(), t));
                    handler.memo_mut().boolean_mvbdu_clean_head = t;
                    (error, Some(o))
                }
            }
        }
    }
}

/// `keep_head_only_with_threshold allocate memo union handler error parameters (threshold, mvbdu_input)`
pub fn keep_head_only_with_threshold(
    parameters: &Parameters,
    handler: &mut Handler,
    error: Errors,
    threshold: i64,
    input: &Mvbdu,
) -> (Errors, Option<Mvbdu>) {
    match ok(Hash2::unsafe_get(
        parameters,
        error,
        (threshold, input.id),
        &handler.memo(parameters).boolean_mvbdu_keep_head_only_with_threshold,
    )) {
        (error, Some(o)) => (error, Some(o)),
        (error, None) => match &input.value {
            Cell::Leaf(_) => (error, Some(input.clone())),
            Cell::Node(p) if p.variable > threshold => (error, Some(input.clone())),
            Cell::Node(x) => {
                fn aux(
                    parameters: &Parameters,
                    handler: &mut Handler,
                    error: Errors,
                    threshold: i64,
                    var_ref: i64,
                    mvbdu: &Mvbdu,
                ) -> (Errors, Option<Mvbdu>) {
                    match &mvbdu.value {
                        Cell::Node(x) if x.variable == var_ref => {
                            let (error, bt) = aux(
                                parameters,
                                handler,
                                error,
                                threshold,
                                var_ref,
                                &x.branch_true,
                            );
                            let (error, bf) = aux(
                                parameters,
                                handler,
                                error,
                                threshold,
                                var_ref,
                                &x.branch_false,
                            );
                            match (bt, bf) {
                                (Some(bt), Some(bf)) => {
                                    match compress(parameters, error, handler, node_with(x, bt, bf))
                                    {
                                        (error, None) => warn(
                                            parameters,
                                            error,
                                            (FILE, 383),
                                            "",
                                            Exn::Exit,
                                            None,
                                        ),
                                        (error, Some(b)) => (error, Some(b)),
                                    }
                                }
                                _ => (error, None),
                            }
                        }
                        Cell::Leaf(_) => (error, Some(mvbdu.clone())),
                        Cell::Node(p) if p.variable > threshold => (error, Some(mvbdu.clone())),
                        Cell::Node(x) => {
                            let (error, bt) = aux(
                                parameters,
                                handler,
                                error,
                                threshold,
                                var_ref,
                                &x.branch_true,
                            );
                            let (error, bf) = aux(
                                parameters,
                                handler,
                                error,
                                threshold,
                                var_ref,
                                &x.branch_false,
                            );
                            match (bt, bf) {
                                (Some(bt), Some(bf)) => {
                                    match union(parameters, handler, error, &bt, &bf) {
                                        (error, None) => warn(
                                            parameters,
                                            error,
                                            (FILE, 403),
                                            "",
                                            Exn::Exit,
                                            None,
                                        ),
                                        (error, Some(a)) => (error, Some(a)),
                                    }
                                }
                                _ => (error, None),
                            }
                        }
                    }
                }
                aux(parameters, handler, error, threshold, x.variable, input)
            }
        },
    }
}

/// `keep_head_only allocate memo bdu_true handler error parameters mvbdu_input`
pub fn keep_head_only(
    parameters: &Parameters,
    handler: &mut Handler,
    error: Errors,
    input: &Mvbdu,
) -> (Errors, Option<Mvbdu>) {
    match ok(Hash1::unsafe_get(
        parameters,
        error,
        input.id,
        &handler.memo(parameters).boolean_mvbdu_keep_head_only,
    )) {
        (error, Some(o)) => (error, Some(o)),
        (error, None) => match &input.value {
            Cell::Leaf(_) => (error, Some(input.clone())),
            Cell::Node(x) => {
                fn aux(
                    parameters: &Parameters,
                    handler: &mut Handler,
                    error: Errors,
                    var_ref: i64,
                    mvbdu: &Mvbdu,
                ) -> (Errors, Option<Mvbdu>) {
                    match &mvbdu.value {
                        Cell::Node(x) if x.variable == var_ref => {
                            let (error, bt) =
                                aux(parameters, handler, error, var_ref, &x.branch_true);
                            let (error, bf) =
                                aux(parameters, handler, error, var_ref, &x.branch_false);
                            match (bt, bf) {
                                (Some(bt), Some(bf)) => {
                                    match compress(parameters, error, handler, node_with(x, bt, bf))
                                    {
                                        (error, None) => warn(
                                            parameters,
                                            error,
                                            (FILE, 439),
                                            "",
                                            Exn::Exit,
                                            None,
                                        ),
                                        (error, Some(b)) => (error, Some(b)),
                                    }
                                }
                                _ => (error, None),
                            }
                        }
                        Cell::Leaf(_) => (error, Some(mvbdu.clone())),
                        Cell::Node(_) => {
                            match generic_zeroary(parameters, handler, error, Cell::Leaf(true)) {
                                (error, None) => {
                                    warn(parameters, error, (FILE, 448), "", Exn::Exit, None)
                                }
                                (error, Some(a)) => (error, Some(a)),
                            }
                        }
                    }
                }
                aux(parameters, handler, error, x.variable, input)
            }
        },
    }
}

/// The tables of the `(mvbdu, list)` memoised functions
#[derive(Clone, Copy)]
pub enum ListMemo {
    Redefine,
    RedefineRange,
    Rename,
    ProjectKeepOnly,
    ProjectAbstractAway,
    /// upstream 9eab3046a
    DefinitelyRemove,
}

fn list_table(handler: &mut Handler, m: ListMemo) -> &mut T2<Mvbdu> {
    let d = handler.memo_mut();
    match m {
        ListMemo::Redefine => &mut d.boolean_mvbdu_redefine,
        ListMemo::RedefineRange => &mut d.boolean_mvbdu_redefine_range,
        ListMemo::Rename => &mut d.boolean_mvbdu_monotonicaly_rename,
        ListMemo::ProjectKeepOnly => &mut d.boolean_mvbdu_project_keep_only,
        ListMemo::ProjectAbstractAway => &mut d.boolean_mvbdu_project_abstract_away,
        ListMemo::DefinitelyRemove => &mut d.boolean_mvbdu_definitely_remove,
    }
}

fn list_get(
    parameters: &Parameters,
    error: Errors,
    handler: &mut Handler,
    m: ListMemo,
    a: i64,
    l: i64,
) -> (Errors, Option<Mvbdu>) {
    handler.refresh(parameters);
    ok(Hash2::unsafe_get(
        parameters,
        error,
        (a, l),
        list_table(handler, m),
    ))
}

fn list_store(
    parameters: &Parameters,
    error: Errors,
    handler: &mut Handler,
    m: ListMemo,
    a: i64,
    l: i64,
    v: Mvbdu,
) -> Errors {
    let t = list_table(handler, m).clone();
    let (error, t) = ok(Hash2::set(parameters, error, (a, l), v, t));
    *list_table(handler, m) = t;
    error
}

/// the `build_true var bound mvbdu_false mvbdu_true` of `reset_handler`
fn build_true(var: i64, bound: i64, mvbdu_false: Mvbdu, mvbdu_true: Mvbdu) -> Cell {
    if mvbdu_equal(&mvbdu_true, &mvbdu_false) {
        mvbdu_true.value.clone()
    } else {
        Cell::Node(Precell {
            variable: var,
            upper_bound: bound,
            branch_true: mvbdu_true,
            branch_false: mvbdu_false,
        })
    }
}

/// `generic_unary ... memo_clean_head` (the `clean_head` of `reset_handler`)
fn clean_head_memo(
    parameters: &Parameters,
    handler: &mut Handler,
    error: Errors,
    input: &Mvbdu,
) -> (Errors, Option<Mvbdu>) {
    generic_unary(parameters, UnaryMemo::CleanHead, handler, error, input)
}

/// `boolean_mvbdu_false parameters handler error parameters`
fn mvbdu_false(parameters: &Parameters, handler: &mut Handler, error: Errors) -> (Errors, Option<Mvbdu>) {
    generic_zeroary(parameters, handler, error, Cell::Leaf(false))
}

/// `keep_false_and_remove allocate memoized_fun mvbdu_false handler error
/// parameters mvbdu_input` (upstream 9eab3046a) with the first
/// `memo_keep_false_and_remove` (a plain table): the part of the mvbdu
/// where its head variable is 0, without that variable
pub fn keep_false_and_remove(
    parameters: &Parameters,
    handler: &mut Handler,
    error: Errors,
    input: &Mvbdu,
) -> (Errors, Option<Mvbdu>) {
    match ok(Hash1::unsafe_get(
        parameters,
        error,
        input.id,
        &handler.memo(parameters).boolean_mvbdu_keep_false_and_remove,
    )) {
        (error, Some(o)) => (error, Some(o)),
        (error, None) => {
            let (error, output) = match &input.value {
                Cell::Leaf(_) => (error, Some(input.clone())),
                Cell::Node(x) => {
                    let var_ref = x.variable;
                    let var_lbound = x.upper_bound;
                    if 0 <= var_lbound {
                        (error, Some(x.branch_true.clone()))
                    } else {
                        let mut t = input.clone();
                        let mut lbound = var_lbound;
                        loop {
                            match &t.value {
                                Cell::Node(y) if y.variable == var_ref => {
                                    let ubound = y.upper_bound;
                                    if lbound < 0 && 0 <= ubound {
                                        break (error, Some(y.branch_true.clone()));
                                    }
                                    let next = y.branch_false.clone();
                                    t = next;
                                    lbound = ubound;
                                }
                                Cell::Node(y) if y.variable > var_ref => {
                                    break if 0 < lbound {
                                        (error, Some(t.clone()))
                                    } else {
                                        mvbdu_false(parameters, handler, error)
                                    };
                                }
                                Cell::Node(_) => {
                                    // y.variable < var_ref (the "Ill formed
                                    // mvbdu" case of OCaml is unreachable)
                                    break if lbound >= 1 {
                                        (error, Some(t.clone()))
                                    } else {
                                        mvbdu_false(parameters, handler, error)
                                    };
                                }
                                Cell::Leaf(_) => {
                                    break if lbound >= 1 {
                                        (error, Some(t.clone()))
                                    } else {
                                        mvbdu_false(parameters, handler, error)
                                    };
                                }
                            }
                        }
                    }
                }
            };
            match output {
                None => (error, None),
                Some(o) => {
                    let t = handler.memo_mut().boolean_mvbdu_keep_false_and_remove.clone();
                    let (error, t) = ok(Hash1::set(parameters, error, input.id, o.clone(), t));
                    handler.memo_mut().boolean_mvbdu_keep_false_and_remove = t;
                    (error, Some(o))
                }
            }
        }
    }
}

/// `definitely_remove ~boolean_setting allocate memoized_fun error
/// parameters handler mvbdu_input list_input` (upstream 9eab3046a): every
/// variable of the list is removed, keeping the part where it is 0
pub fn definitely_remove(
    parameters: &Parameters,
    error: Errors,
    handler: &mut Handler,
    input: &Mvbdu,
    list: &List<()>,
) -> (Errors, Option<Mvbdu>) {
    let m = ListMemo::DefinitelyRemove;
    match list_get(parameters, error, handler, m, input.id, list.id) {
        (error, Some(o)) => (error, Some(o)),
        (error, None) => {
            let (error, output) = match &list.value {
                ListCell::Empty => generic_unary(parameters, UnaryMemo::Identity, handler, error, input),
                ListCell::Cons { variable, tail, .. } => match &input.value {
                    Cell::Leaf(_) => (error, Some(input.clone())),
                    Cell::Node(mv) => {
                        if *variable > mv.variable {
                            let (error, bt) = definitely_remove(parameters, error, handler, &mv.branch_true, list);
                            let (error, mt) = downgrade(parameters, error, 742, || mv.branch_true.clone(), bt);
                            let (error, bf) = definitely_remove(parameters, error, handler, &mv.branch_false, list);
                            let (error, mf) = downgrade(parameters, error, 751, || mv.branch_false.clone(), bf);
                            compress(parameters, error, handler, node_with(mv, mt, mf))
                        } else if *variable == mv.variable {
                            let (error, o) =
                                generic_unary(parameters, UnaryMemo::KeepFalseAndRemove, handler, error, input);
                            let (error, mvbdu) = downgrade(parameters, error, 777, || input.clone(), o);
                            definitely_remove(parameters, error, handler, &mvbdu, list)
                        } else {
                            definitely_remove(parameters, error, handler, input, tail)
                        }
                    }
                },
            };
            match output {
                None => (error, None),
                Some(o) => {
                    let error = list_store(parameters, error, handler, m, input.id, list.id, o.clone());
                    (error, Some(o))
                }
            }
        }
    }
}

/// `redefine_range allocate memoized_fun error parameters handler mvbdu_input list_input`
pub fn redefine_range(
    parameters: &Parameters,
    error: Errors,
    handler: &mut Handler,
    input: &Mvbdu,
    list: &List<(Option<i64>, Option<i64>)>,
) -> (Errors, Option<Mvbdu>) {
    let m = ListMemo::RedefineRange;
    match list_get(parameters, error, handler, m, input.id, list.id) {
        (error, Some(o)) => (error, Some(o)),
        (error, None) => {
            let (error, output) = match &list.value {
                ListCell::Empty => {
                    generic_unary(parameters, UnaryMemo::Identity, handler, error, input)
                }
                ListCell::Cons {
                    variable,
                    association,
                    tail,
                } => match &input.value {
                    Cell::Node(mv) if *variable > mv.variable => {
                        let (error, bt) =
                            redefine_range(parameters, error, handler, &mv.branch_true, list);
                        let (error, mt) =
                            downgrade(parameters, error, 477, || mv.branch_true.clone(), bt);
                        let (error, bf) =
                            redefine_range(parameters, error, handler, &mv.branch_false, list);
                        let (error, mf) =
                            downgrade(parameters, error, 486, || mv.branch_false.clone(), bf);
                        compress(parameters, error, handler, node_with(mv, mt, mf))
                    }
                    _ => {
                        let (error, branch_true) = match &input.value {
                            Cell::Node(x) if *variable == x.variable => {
                                clean_head_memo(parameters, handler, error, input)
                            }
                            _ => (error, Some(input.clone())),
                        };
                        let (error, branch_true) =
                            downgrade(parameters, error, 516, || input.clone(), branch_true);
                        let (error, enriched_branch_true) = match association.1 {
                            Some(ub) => {
                                let (error, bf) =
                                    generic_zeroary(parameters, handler, error, Cell::Leaf(false));
                                let (error, bf) =
                                    downgrade(parameters, error, 532, || input.clone(), bf);
                                let cell = build_true(*variable, ub, bf, branch_true);
                                let (error, e) = generic_zeroary(parameters, handler, error, cell);
                                downgrade(parameters, error, 545, || input.clone(), e)
                            }
                            None => (error, branch_true),
                        };
                        let (error, rep) = match association.0 {
                            Some(lb) => {
                                let (error, bf) =
                                    generic_zeroary(parameters, handler, error, Cell::Leaf(false));
                                let (error, bf) =
                                    downgrade(parameters, error, 564, || input.clone(), bf);
                                let cell = build_true(*variable, lb - 1, enriched_branch_true, bf);
                                let (error, r) = generic_zeroary(parameters, handler, error, cell);
                                downgrade(parameters, error, 578, || input.clone(), r)
                            }
                            None => (error, enriched_branch_true),
                        };
                        redefine_range(parameters, error, handler, &rep, tail)
                    }
                },
            };
            match output {
                None => (error, None),
                Some(o) => {
                    let error =
                        list_store(parameters, error, handler, m, input.id, list.id, o.clone());
                    (error, Some(o))
                }
            }
        }
    }
}

/// `redefine allocate memoized_fun error parameters handler mvbdu_input list_input`
pub fn redefine(
    parameters: &Parameters,
    error: Errors,
    handler: &mut Handler,
    input: &Mvbdu,
    list: &List<i64>,
) -> (Errors, Option<Mvbdu>) {
    let m = ListMemo::Redefine;
    match list_get(parameters, error, handler, m, input.id, list.id) {
        (error, Some(o)) => (error, Some(o)),
        (error, None) => {
            let (error, output) = match &list.value {
                ListCell::Empty => {
                    generic_unary(parameters, UnaryMemo::Identity, handler, error, input)
                }
                ListCell::Cons {
                    variable,
                    association,
                    tail,
                } => match &input.value {
                    Cell::Node(mv) if *variable > mv.variable => {
                        let (error, bt) =
                            redefine(parameters, error, handler, &mv.branch_true, list);
                        let (error, mt) =
                            downgrade(parameters, error, 620, || mv.branch_true.clone(), bt);
                        let (error, bf) =
                            redefine(parameters, error, handler, &mv.branch_false, list);
                        let (error, mf) =
                            downgrade(parameters, error, 629, || mv.branch_false.clone(), bf);
                        compress(parameters, error, handler, node_with(mv, mt, mf))
                    }
                    _ => {
                        let (error, branch_true) = match &input.value {
                            Cell::Node(x) if *variable == x.variable => {
                                clean_head_memo(parameters, handler, error, input)
                            }
                            _ => (error, Some(input.clone())),
                        };
                        let (error, branch_true) =
                            downgrade(parameters, error, 659, || input.clone(), branch_true);
                        let (error, bf) =
                            generic_zeroary(parameters, handler, error, Cell::Leaf(false));
                        let (error, branch_false) =
                            downgrade(parameters, error, 672, || input.clone(), bf);
                        let cell =
                            build_true(*variable, *association, branch_false.clone(), branch_true);
                        let (error, e) = generic_zeroary(parameters, handler, error, cell);
                        let (error, enriched) =
                            downgrade(parameters, error, 686, || input.clone(), e);
                        let cell = build_true(*variable, *association - 1, enriched, branch_false);
                        let (error, r) = generic_zeroary(parameters, handler, error, cell);
                        let (error, rep) = downgrade(parameters, error, 701, || input.clone(), r);
                        redefine(parameters, error, handler, &rep, tail)
                    }
                },
            };
            match output {
                None => (error, None),
                Some(o) => {
                    let error =
                        list_store(parameters, error, handler, m, input.id, list.id, o.clone());
                    (error, Some(o))
                }
            }
        }
    }
}

/// `monotonicaly_rename allocate memoized_fun error parameters handler mvbdu_input list_input`
pub fn monotonicaly_rename(
    parameters: &Parameters,
    error: Errors,
    handler: &mut Handler,
    input: &Mvbdu,
    list: &List<i64>,
) -> (Errors, Option<Mvbdu>) {
    let m = ListMemo::Rename;
    match list_get(parameters, error, handler, m, input.id, list.id) {
        (error, Some(o)) => (error, Some(o)),
        (error, None) => {
            let (error, output) = match &input.value {
                Cell::Leaf(_) => (error, Some(input.clone())),
                Cell::Node(mv) => match &list.value {
                    // upstream 9eab3046a: the variables from 10000 on (the
                    // guard parameters) are kept; any other is still
                    // logged, but kept too (17d, uncommitted)
                    ListCell::Empty => {
                        if 10000 <= mv.variable {
                            (error, Some(input.clone()))
                        } else {
                            let message = format!("it remains {}", mv.variable);
                            warn(parameters, error, (FILE, 814), &message, Exn::Exit, Some(input.clone()))
                        }
                    }
                    ListCell::Cons {
                        variable,
                        association,
                        tail,
                    } => {
                        if *variable < mv.variable {
                            monotonicaly_rename(parameters, error, handler, input, tail)
                        } else if *variable == mv.variable {
                            let (error, bt) = monotonicaly_rename(
                                parameters,
                                error,
                                handler,
                                &mv.branch_true,
                                list,
                            );
                            let (error, mt) =
                                downgrade(parameters, error, 827, || mv.branch_true.clone(), bt);
                            let (error, bf) = monotonicaly_rename(
                                parameters,
                                error,
                                handler,
                                &mv.branch_false,
                                list,
                            );
                            let (error, mf) =
                                downgrade(parameters, error, 836, || mv.branch_false.clone(), bf);
                            let cell = Cell::Node(Precell {
                                variable: *association,
                                upper_bound: mv.upper_bound,
                                branch_true: mt,
                                branch_false: mf,
                            });
                            compress(parameters, error, handler, cell)
                        } else {
                            warn(parameters, error, (FILE, 854), "", Exn::Exit, None)
                        }
                    }
                },
            };
            match output {
                None => (error, None),
                Some(o) => {
                    let error =
                        list_store(parameters, error, handler, m, input.id, list.id, o.clone());
                    (error, Some(o))
                }
            }
        }
    }
}

// `project_keep_only` on a non-canonical mvbdu (the guard variables
// definitely removed by a model patch, UB-165) can reach a call with the
// arguments of a call in progress (`clean_head` makes no progress): the
// same computation again, which upstream repeats until `Stack overflow`.
// Past a depth no canonical mvbdu reaches, the calls in progress are
// tracked and such a repetition raises `Stack_overflow`
// (17e2, uncommitted)
const PROJECT_KEEP_ONLY_TRACKED_DEPTH: usize = 4096;
thread_local! {
    static PROJECT_KEEP_ONLY_DEPTH: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static PROJECT_KEEP_ONLY_CALLS: std::cell::RefCell<std::collections::HashSet<(crate::mvbdu_sig::HashKey, crate::mvbdu_sig::HashKey)>> =
        std::cell::RefCell::new(std::collections::HashSet::new());
}

/// a call of `project_keep_only` in progress (see above)
struct KeepOnlyFrame(Option<(crate::mvbdu_sig::HashKey, crate::mvbdu_sig::HashKey)>);

impl KeepOnlyFrame {
    fn enter(key: (crate::mvbdu_sig::HashKey, crate::mvbdu_sig::HashKey)) -> KeepOnlyFrame {
        let depth = PROJECT_KEEP_ONLY_DEPTH.with(|d| {
            d.set(d.get() + 1);
            d.get()
        });
        if depth <= PROJECT_KEEP_ONLY_TRACKED_DEPTH {
            return KeepOnlyFrame(None);
        }
        if !PROJECT_KEEP_ONLY_CALLS.with(|c| c.borrow_mut().insert(key)) {
            PROJECT_KEEP_ONLY_DEPTH.with(|d| d.set(d.get() - 1));
            kappa_params::exception::raise(Exn::StackOverflow);
        }
        KeepOnlyFrame(Some(key))
    }
}

impl Drop for KeepOnlyFrame {
    fn drop(&mut self) {
        PROJECT_KEEP_ONLY_DEPTH.with(|d| d.set(d.get() - 1));
        if let Some(key) = self.0 {
            PROJECT_KEEP_ONLY_CALLS.with(|c| c.borrow_mut().remove(&key));
        }
    }
}

/// `project_keep_only allocate memoized_fun bdu_true error parameters handler mvbdu_input list_input`
pub fn project_keep_only(
    parameters: &Parameters,
    error: Errors,
    handler: &mut Handler,
    input: &Mvbdu,
    list: &List<()>,
) -> (Errors, Option<Mvbdu>) {
    let m = ListMemo::ProjectKeepOnly;
    match list_get(parameters, error, handler, m, input.id, list.id) {
        (error, Some(o)) => (error, Some(o)),
        (error, None) => {
            let _frame = KeepOnlyFrame::enter((input.id, list.id));
            let (error, output) = match &list.value {
                ListCell::Empty => match &input.value {
                    Cell::Leaf(_) => (error, Some(input.clone())),
                    Cell::Node(_) => generic_zeroary(parameters, handler, error, Cell::Leaf(true)),
                },
                ListCell::Cons { variable, tail, .. } => match &input.value {
                    Cell::Leaf(_) => (error, Some(input.clone())),
                    Cell::Node(mv) => {
                        if *variable > mv.variable {
                            let (error, o) = clean_head_memo(parameters, handler, error, input);
                            let (error, mvbdu) =
                                downgrade(parameters, error, 896, || input.clone(), o);
                            project_keep_only(parameters, error, handler, &mvbdu, list)
                        } else if *variable == mv.variable {
                            let (error, bt) = project_keep_only(
                                parameters,
                                error,
                                handler,
                                &mv.branch_true,
                                list,
                            );
                            let (error, mt) =
                                downgrade(parameters, error, 906, || mv.branch_true.clone(), bt);
                            let (error, bf) = project_keep_only(
                                parameters,
                                error,
                                handler,
                                &mv.branch_false,
                                list,
                            );
                            let (error, mf) =
                                downgrade(parameters, error, 915, || mv.branch_false.clone(), bf);
                            compress(parameters, error, handler, node_with(mv, mt, mf))
                        } else {
                            project_keep_only(parameters, error, handler, input, tail)
                        }
                    }
                },
            };
            match output {
                None => (error, None),
                Some(o) => {
                    let error =
                        list_store(parameters, error, handler, m, input.id, list.id, o.clone());
                    (error, Some(o))
                }
            }
        }
    }
}

/// `width allocate memo_width error parameters handler mvbdu_input`
pub fn width(
    parameters: &Parameters,
    error: Errors,
    handler: &mut Handler,
    input: &Mvbdu,
) -> (Errors, Option<i64>) {
    match ok(Hash1::unsafe_get(
        parameters,
        error,
        input.id,
        &handler.memo(parameters).boolean_mvbdu_width,
    )) {
        (error, Some(o)) => (error, Some(o)),
        (error, None) => {
            let (error, output) = match &input.value {
                Cell::Leaf(true) => (error, 1),
                Cell::Leaf(false) => (error, 0),
                Cell::Node(mv) => {
                    let (error, bt) = width(parameters, error, handler, &mv.branch_true);
                    // UB-111: the false branch (upstream: the true one again)
                    let (error, bf) = width(parameters, error, handler, &mv.branch_false);
                    let (error, bt) = match bt {
                        Some(b) => (error, b),
                        None => warn(parameters, error, (FILE, 964), "", Exn::Exit, 0),
                    };
                    let (error, bf) = match bf {
                        Some(b) => (error, b),
                        None => warn(parameters, error, (FILE, 969), "", Exn::Exit, 0),
                    };
                    (error, bt + bf)
                }
            };
            let t = handler.memo_mut().boolean_mvbdu_width.clone();
            let (error, t) = ok(Hash1::set(parameters, error, input.id, output, t));
            handler.memo_mut().boolean_mvbdu_width = t;
            (error, Some(output))
        }
    }
}

/// `height allocate memo_height error parameters handler mvbdu_input`
pub fn height(
    parameters: &Parameters,
    error: Errors,
    handler: &mut Handler,
    input: &Mvbdu,
) -> (Errors, Option<i64>) {
    match ok(Hash1::unsafe_get(
        parameters,
        error,
        input.id,
        &handler.memo(parameters).boolean_mvbdu_height,
    )) {
        (error, Some(o)) => (error, Some(o)),
        (error, None) => {
            let (error, output) = match &input.value {
                Cell::Leaf(_) => (error, Some(0)),
                Cell::Node(x) => {
                    let var_ref = x.variable;
                    // UB-112: the accumulator starts at 0 and the walk goes
                    // on over the whole list (upstream: it started at
                    // `None`, so the first node below the head logged a
                    // warning and ended the walk)
                    let mut stack = vec![input.clone()];
                    let mut acc: i64 = 0;
                    let mut error = error;
                    loop {
                        let Some(t) = stack.pop() else {
                            break (error, Some(acc));
                        };
                        match &t.value {
                            Cell::Node(y) if y.variable == var_ref => {
                                stack.push(y.branch_false.clone());
                                stack.push(y.branch_true.clone());
                            }
                            _ => {
                                let (e, h_opt) = height(parameters, error, handler, &t);
                                error = e;
                                let (e, h) = match h_opt {
                                    None => warn(parameters, error, (FILE, 1007), "", Exn::Exit, 0),
                                    Some(h) => (error, h),
                                };
                                error = e;
                                acc = acc.max(1 + h);
                            }
                        }
                    }
                }
            };
            match output {
                None => (error, None),
                Some(o) => {
                    let t = handler.memo_mut().boolean_mvbdu_height.clone();
                    let (error, t) = ok(Hash1::set(parameters, error, input.id, o, t));
                    handler.memo_mut().boolean_mvbdu_height = t;
                    (error, Some(o))
                }
            }
        }
    }
}

/// `project_keep_only_with_threshold allocate memoized_fun bdu_true error parameters handler ~threshold mvbdu_input list_input`
pub fn project_keep_only_with_threshold(
    parameters: &Parameters,
    error: Errors,
    handler: &mut Handler,
    threshold: i64,
    input: &Mvbdu,
    list: &List<()>,
) -> (Errors, Option<Mvbdu>) {
    let key = (threshold, (input.id, list.id));
    match ok(Hash3::unsafe_get(
        parameters,
        error,
        key,
        &handler.memo(parameters).boolean_mvbdu_project_keep_only_with_threshold,
    )) {
        (error, Some(o)) => (error, Some(o)),
        (error, None) => {
            let (error, output) = match &list.value {
                ListCell::Empty => match &input.value {
                    Cell::Leaf(_) => (error, Some(input.clone())),
                    Cell::Node(mv) => {
                        if mv.variable <= threshold {
                            let (error, o) = clean_head_memo(parameters, handler, error, input);
                            let (error, mvbdu) =
                                downgrade(parameters, error, 1054, || input.clone(), o);
                            project_keep_only_with_threshold(
                                parameters, error, handler, threshold, &mvbdu, list,
                            )
                        } else {
                            (error, Some(input.clone()))
                        }
                    }
                },
                ListCell::Cons { variable, tail, .. } => match &input.value {
                    Cell::Leaf(_) => (error, Some(input.clone())),
                    Cell::Node(mv) => {
                        let id = mv.variable;
                        if id <= threshold {
                            if *variable > id {
                                let (error, o) = clean_head_memo(parameters, handler, error, input);
                                let (error, mvbdu) =
                                    downgrade(parameters, error, 1079, || input.clone(), o);
                                project_keep_only_with_threshold(
                                    parameters, error, handler, threshold, &mvbdu, list,
                                )
                            } else if *variable == id {
                                let (error, bt) = project_keep_only_with_threshold(
                                    parameters,
                                    error,
                                    handler,
                                    threshold,
                                    &mv.branch_true,
                                    list,
                                );
                                let (error, mt) = downgrade(
                                    parameters,
                                    error,
                                    1093,
                                    || mv.branch_true.clone(),
                                    bt,
                                );
                                let (error, bf) = project_keep_only_with_threshold(
                                    parameters,
                                    error,
                                    handler,
                                    threshold,
                                    &mv.branch_false,
                                    list,
                                );
                                let (error, mf) = downgrade(
                                    parameters,
                                    error,
                                    1103,
                                    || mv.branch_false.clone(),
                                    bf,
                                );
                                compress(parameters, error, handler, node_with(mv, mt, mf))
                            } else {
                                project_keep_only_with_threshold(
                                    parameters, error, handler, threshold, input, tail,
                                )
                            }
                        } else {
                            (error, Some(input.clone()))
                        }
                    }
                },
            };
            match output {
                None => (error, None),
                Some(o) => {
                    let t = handler
                        .memo_mut()
                        .boolean_mvbdu_project_keep_only_with_threshold
                        .clone();
                    let (error, t) = ok(Hash3::set(parameters, error, key, o.clone(), t));
                    handler.memo_mut().boolean_mvbdu_project_keep_only_with_threshold = t;
                    (error, Some(o))
                }
            }
        }
    }
}

/// `project_abstract_away allocate memoized_fun error parameters handler mvbdu_input list_input`
pub fn project_abstract_away(
    parameters: &Parameters,
    error: Errors,
    handler: &mut Handler,
    input: &Mvbdu,
    list: &List<()>,
) -> (Errors, Option<Mvbdu>) {
    let m = ListMemo::ProjectAbstractAway;
    match list_get(parameters, error, handler, m, input.id, list.id) {
        (error, Some(o)) => (error, Some(o)),
        (error, None) => {
            let (error, output) = match &list.value {
                ListCell::Empty => {
                    generic_unary(parameters, UnaryMemo::Identity, handler, error, input)
                }
                ListCell::Cons { variable, tail, .. } => match &input.value {
                    Cell::Leaf(_) => (error, Some(input.clone())),
                    Cell::Node(mv) => {
                        if *variable > mv.variable {
                            let (error, bt) = project_abstract_away(
                                parameters,
                                error,
                                handler,
                                &mv.branch_true,
                                list,
                            );
                            let (error, mt) =
                                downgrade(parameters, error, 1164, || mv.branch_true.clone(), bt);
                            let (error, bf) = project_abstract_away(
                                parameters,
                                error,
                                handler,
                                &mv.branch_false,
                                list,
                            );
                            let (error, mf) =
                                downgrade(parameters, error, 1173, || mv.branch_false.clone(), bf);
                            compress(parameters, error, handler, node_with(mv, mt, mf))
                        } else if *variable == mv.variable {
                            let (error, o) = clean_head_memo(parameters, handler, error, input);
                            let (error, mvbdu) =
                                downgrade(parameters, error, 1198, || input.clone(), o);
                            project_abstract_away(parameters, error, handler, &mvbdu, list)
                        } else {
                            project_abstract_away(parameters, error, handler, input, tail)
                        }
                    }
                },
            };
            match output {
                None => (error, None),
                Some(o) => {
                    let error =
                        list_store(parameters, error, handler, m, input.id, list.id, o.clone());
                    (error, Some(o))
                }
            }
        }
    }
}
