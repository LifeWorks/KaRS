//! Port of mvbdu_core.ml.

use crate::boolean_mvbdu::{Handler, mvbdu_allocate};
use crate::mvbdu_sig::{Cell, HashKey, Mvbdu, Skeleton};
use kappa_logging::lfprintf;
use kappa_logging::loggers::print_newline;
use kappa_params::exception_without_parameter::Errors;
use kappa_params::remanent_parameters::{get_logger, get_prefix, update_prefix};
use kappa_params::remanent_parameters_sig::Parameters;
use std::rc::Rc;

/// `get_hash_key`
pub fn get_hash_key(mvbdu: &Mvbdu) -> HashKey {
    mvbdu.id
}

/// `mvbdu_equal a b = a == b`
pub fn mvbdu_equal(a: &Mvbdu, b: &Mvbdu) -> bool {
    Rc::ptr_eq(a, b)
}

/// `get_skeleton`
pub fn get_skeleton(cell: &Cell) -> Skeleton {
    match cell {
        Cell::Leaf(x) => Skeleton::Leaf(*x),
        Cell::Node(x) => Skeleton::Node {
            variable: x.variable,
            upper_bound: x.upper_bound,
            branch_true: x.branch_true.id,
            branch_false: x.branch_false.id,
        },
    }
}

/// `print_flag`
pub fn print_flag(parameters: &Parameters, bool: bool) {
    if bool {
        lfprintf!(get_logger(parameters), "Yes");
    } else {
        lfprintf!(get_logger(parameters), "No");
    }
}

/// `(key, cell, mvbdu)` of a successful allocation (the handler is updated
/// in place)
pub type Allocated = (HashKey, Cell, Mvbdu);

/// `build_already_compressed_cell allocate error handler skeleton cell`
pub fn build_already_compressed_cell(
    parameters: &Parameters,
    error: Errors,
    handler: &mut Handler,
    skeleton: Skeleton,
    cell: Cell,
) -> (Errors, Option<Allocated>) {
    mvbdu_allocate(parameters, error, skeleton, cell, handler)
}

/// `hack_to_separate_sites_id_from_guard_id` (boolean_mvbdu.ml, upstream
/// 9eab3046a): the variables from this id on are Boolean (guard)
/// parameters
pub const HACK_TO_SEPARATE_SITES_ID_FROM_GUARD_ID: i64 = 100000;

/// `boolean_predicate i` (boolean_mvbdu.ml)
pub fn boolean_predicate(i: i64) -> bool {
    i >= HACK_TO_SEPARATE_SITES_ID_FROM_GUARD_ID
}

/// `leave` of `Boolean_mvbdu.boolean_setting`
const LEAVE: bool = false;

/// `('a, 'b) reduction` of `boolean_pattern` (the `leave` is always
/// [`LEAVE`])
enum Reduction {
    Fail,
    /// `Remove (var, branch_true', leave)`
    Remove(Mvbdu),
    /// `Guard_ub (var, bound, branch_true, branch_false, leave)`
    GuardUb(i64, i64, Mvbdu, Mvbdu),
    /// `Guard_lb (var, bound, branch_true, branch_false, leave)`
    GuardLb(i64, i64, Mvbdu, Mvbdu),
}

/// `boolean_pattern ~boolean_setting cell` for the setting `(leave,
/// boolean_predicate, active)` of `Boolean_mvbdu.boolean_setting`
fn boolean_pattern(active: bool, x: &crate::mvbdu_sig::Precell) -> Reduction {
    let var = x.variable;
    let bound = x.upper_bound;
    if !boolean_predicate(var) {
        return Reduction::Fail;
    }
    let remove = |bf: &Cell| match bf {
        Cell::Node(x2) => {
            if var == x2.variable && x2.upper_bound >= 1 && bound <= -1 {
                // if non b then A else if b then A else false ==> A
                Reduction::Remove(x2.branch_true.clone())
            } else {
                Reduction::Fail
            }
        }
        Cell::Leaf(_) => Reduction::Fail,
    };
    if !active {
        return remove(&x.branch_false.value);
    }
    match (&x.branch_false.value, &x.branch_true.value) {
        (Cell::Leaf(a), _) if *a != LEAVE => {
            Reduction::GuardUb(var, bound, x.branch_true.clone(), x.branch_false.clone())
        }
        (_, Cell::Leaf(a)) if *a != LEAVE => {
            Reduction::GuardLb(var, bound, x.branch_true.clone(), x.branch_false.clone())
        }
        (Cell::Leaf(_), _) => Reduction::Fail,
        (bf @ Cell::Node(_), _) => remove(bf),
    }
}

fn node(variable: i64, upper_bound: i64, branch_true: Mvbdu, branch_false: Mvbdu) -> Cell {
    Cell::Node(crate::mvbdu_sig::Precell {
        variable,
        upper_bound,
        branch_true,
        branch_false,
    })
}

/// `compress_node ~boolean_setting allocate error handler cell` with
/// `Boolean_mvbdu.boolean_setting` (the only setting KaSa uses; upstream
/// 9eab3046a)
pub fn compress_node(
    parameters: &Parameters,
    error: Errors,
    handler: &mut Handler,
    cell: Cell,
) -> (Errors, Option<Allocated>) {
    compress_node_gen(parameters, error, handler, cell, true)
}

/// `compress_node`; `active` is the third component of the Boolean setting
/// (`deactivate` clears it)
fn compress_node_gen(
    parameters: &Parameters,
    error: Errors,
    handler: &mut Handler,
    cell: Cell,
    active: bool,
) -> (Errors, Option<Allocated>) {
    match cell {
        Cell::Leaf(a) => build_already_compressed_cell(
            parameters,
            error,
            handler,
            Skeleton::Leaf(a),
            Cell::Leaf(a),
        ),
        Cell::Node(x) => {
            if mvbdu_equal(&x.branch_true, &x.branch_false) {
                let bt = x.branch_true;
                return (error, Some((bt.id, bt.value.clone(), bt)));
            }
            if let Cell::Node(y) = &x.branch_false.value {
                if boolean_predicate(y.variable) && y.variable == x.variable && y.upper_bound == x.upper_bound {
                    // overwrite
                    let bf = x.branch_false.clone();
                    return (error, Some((bf.id, bf.value.clone(), bf)));
                }
                if boolean_predicate(y.variable) && y.variable == x.variable && y.upper_bound < x.upper_bound {
                    let inner = node(x.variable, x.upper_bound, x.branch_true.clone(), y.branch_false.clone());
                    return match compress_node_gen(parameters, error, handler, inner, false) {
                        (error, None) => (error, None),
                        (error, Some((_, _, z))) => compress_node_gen(
                            parameters,
                            error,
                            handler,
                            node(x.variable, y.upper_bound, y.branch_true.clone(), z),
                            false,
                        ),
                    };
                }
                if mvbdu_equal(&y.branch_true, &x.branch_true) {
                    let bf = x.branch_false.clone();
                    return (error, Some((bf.id, bf.value.clone(), bf)));
                }
            }
            match boolean_pattern(active, &x) {
                Reduction::Fail => {
                    let skeleton = Skeleton::Node {
                        variable: x.variable,
                        upper_bound: x.upper_bound,
                        branch_true: x.branch_true.id,
                        branch_false: x.branch_false.id,
                    };
                    build_already_compressed_cell(parameters, error, handler, skeleton, Cell::Node(x))
                }
                Reduction::Remove(p) => (error, Some((p.id, p.value.clone(), p))),
                Reduction::GuardUb(var, bound, branch_true, branch_false) => {
                    let (error, leave) = match build_already_compressed_cell(
                        parameters,
                        error,
                        handler,
                        Skeleton::Leaf(LEAVE),
                        Cell::Leaf(LEAVE),
                    ) {
                        (error, None) => return (error, None),
                        (error, Some((_, _, l))) => (error, l),
                    };
                    if bound >= 1 {
                        compress_node_gen(parameters, error, handler, node(var, 1, branch_true, leave), false)
                    } else {
                        match compress_node_gen(parameters, error, handler, node(var, 1, branch_false, leave), false) {
                            (error, None) => (error, None),
                            (error, Some((_, _, bdu))) => {
                                compress_node_gen(parameters, error, handler, node(var, bound, branch_true, bdu), false)
                            }
                        }
                    }
                }
                Reduction::GuardLb(var, bound, branch_true, branch_false) => {
                    let (error, leave) = match build_already_compressed_cell(
                        parameters,
                        error,
                        handler,
                        Skeleton::Leaf(LEAVE),
                        Cell::Leaf(LEAVE),
                    ) {
                        (error, None) => return (error, None),
                        (error, Some((_, _, l))) => (error, l),
                    };
                    if bound == -1 {
                        compress_node_gen(parameters, error, handler, node(var, -1, leave, branch_false), false)
                    } else {
                        match compress_node_gen(
                            parameters,
                            error,
                            handler,
                            node(var, bound, branch_true, branch_false),
                            false,
                        ) {
                            (error, None) => (error, None),
                            (error, Some((_, _, bdu))) => {
                                compress_node_gen(parameters, error, handler, node(var, -1, leave, bdu), false)
                            }
                        }
                    }
                }
            }
        }
    }
}

/// `print_mvbdu error print_leaf string_of_var parameters mvbdu`
pub fn print_mvbdu(
    error: Errors,
    print_leaf: &mut dyn FnMut(Errors, &Parameters, bool) -> Errors,
    string_of_var: &dyn Fn(i64) -> String,
    parameters: &Parameters,
    mvbdu: &Mvbdu,
) -> Errors {
    match &mvbdu.value {
        Cell::Leaf(a) => print_leaf(error, parameters, *a),
        Cell::Node(x) => {
            let parameters2 = update_prefix(parameters, " ");
            lfprintf!(
                get_logger(parameters),
                "%s if(mvbdu_id:%d) %s < %d then ",
                get_prefix(parameters),
                mvbdu.id,
                string_of_var(x.variable).as_str(),
                x.upper_bound + 1
            );
            print_newline(get_logger(parameters));
            let error = print_mvbdu(
                error,
                print_leaf,
                string_of_var,
                &parameters2,
                &x.branch_true,
            );
            lfprintf!(get_logger(parameters), "%s else ", get_prefix(parameters));
            print_newline(get_logger(parameters));
            print_mvbdu(
                error,
                print_leaf,
                string_of_var,
                &parameters2,
                &x.branch_false,
            )
        }
    }
}

/// `id_of_mvbdu`
pub fn id_of_mvbdu(x: &Mvbdu) -> HashKey {
    x.id
}
