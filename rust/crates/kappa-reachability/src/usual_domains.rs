//! Port of core/KaSa_rep/reachability_analysis/usual_domains.ml.

use kappa_toolset::misc_sa;

/// `'a bot_or_not`
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum BotOrNot<A> {
    Bot,
    NotBot(A),
}

/// `maybe_bool`
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum MaybeBool {
    SureValue(bool),
    Maybe,
}

/// `'a top_or_not`
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum TopOrNot<A> {
    Top,
    NotTop(A),
}

/// `'a flat_lattice`
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum FlatLattice<A> {
    Val(A),
    Any,
    Undefined,
}

/// `lub`
pub fn lub<A: PartialEq + Clone>(a: &FlatLattice<A>, b: &FlatLattice<A>) -> FlatLattice<A> {
    use FlatLattice::*;
    match (a, b) {
        (Undefined, _) => b.clone(),
        (_, Undefined) => a.clone(),
        (Any, _) | (_, Any) => Any,
        (Val(x), Val(y)) if x == y => a.clone(),
        (Val(_), Val(_)) => Any,
    }
}

/// `glb_list`
pub fn glb_list<A: Ord + Clone>(a: &FlatLattice<Vec<A>>, b: &FlatLattice<Vec<A>>) -> FlatLattice<Vec<A>> {
    use FlatLattice::*;
    match (a, b) {
        (Undefined, _) | (_, Undefined) => Undefined,
        (Any, Val(l)) | (Val(l), Any) => Val(l.clone()),
        (Any, Any) => Any,
        (Val(l), Val(l2)) => Val(misc_sa::inter_list(&mut |a: &A, b: &A| a.cmp(b), l, l2)),
    }
}

/// `lub_with_or fun_or parameters handler error a b` (the values are pairs
/// of a key and a datum, the data of equal keys are joined with `fun_or`)
/// (9eab3046a) (17d2, uncommitted)
#[allow(clippy::type_complexity)]
pub fn lub_with_or<K: PartialEq + Clone, D: Clone, H, E>(
    fun_or: &mut dyn FnMut(&kappa_params::remanent_parameters_sig::Parameters, H, E, &D, &D) -> (E, H, D),
    parameters: &kappa_params::remanent_parameters_sig::Parameters,
    handler: H,
    error: E,
    a: &FlatLattice<(K, D)>,
    b: &FlatLattice<(K, D)>,
) -> (E, H, FlatLattice<(K, D)>) {
    use FlatLattice::*;
    match (a, b) {
        (Undefined, _) => (error, handler, b.clone()),
        (_, Undefined) => (error, handler, a.clone()),
        (Any, _) | (_, Any) => (error, handler, Any),
        (Val((x, assox)), Val((y, assoy))) if x == y => {
            let (error, handler, asso) = fun_or(parameters, handler, error, assox, assoy);
            (error, handler, Val((x.clone(), asso)))
        }
        (Val(_), Val(_)) => (error, handler, Any),
    }
}

/// `glb_list_with_and fun_and parameters handler error a b` (sorted
/// association lists, see `Misc_sa.inter_list_with_and`) (9eab3046a)
/// (17d2, uncommitted)
#[allow(clippy::type_complexity)]
pub fn glb_list_with_and<K: Ord + Clone, D: Clone, H, E>(
    fun_and: &mut dyn FnMut(&kappa_params::remanent_parameters_sig::Parameters, H, E, &D, &D) -> (E, H, D),
    parameters: &kappa_params::remanent_parameters_sig::Parameters,
    handler: H,
    error: E,
    a: &FlatLattice<Vec<(K, D)>>,
    b: &FlatLattice<Vec<(K, D)>>,
) -> (E, H, FlatLattice<Vec<(K, D)>>) {
    use FlatLattice::*;
    match (a, b) {
        (Undefined, _) | (_, Undefined) => (error, handler, Undefined),
        (Any, Val(l)) | (Val(l), Any) => (error, handler, Val(l.clone())),
        (Any, Any) => (error, handler, Any),
        (Val(l), Val(l2)) => {
            let (error, handler, l) =
                misc_sa::inter_list_with_and(fun_and, &mut |a: &K, b: &K| a.cmp(b), parameters, handler, error, l, l2);
            (error, handler, Val(l))
        }
    }
}
