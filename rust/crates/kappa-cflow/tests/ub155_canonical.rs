//! Regression tests of UB-155 (docs/rust-rewrite/UPSTREAM_BUGS.md): the
//! canonical form of a story graph (`Dag.canonicalize`) must describe the
//! whole graph, so that the story tables, which merge the stories of equal
//! canonical forms, only merge isomorphic stories.
//!
//! Upstream, `best_sibbling` replaced its record with a sibling whose
//! encoding only tied with it, and kept the tied sibling's residue, which was
//! computed against the record (an empty suffix), as the bound of the rest of
//! the encoding: every later candidate was then cut, the visit failed up to
//! the root and the canonical form was `[]`. Every story with two tied
//! siblings (e.g. two causes with the same label and no cause of their own)
//! had the empty form, and the tables merged all such stories of one prehash
//! (same multiset of labels), whatever their shape.
//!
//! The checks: two stories of different depths with the same labels (the
//! shape of the repro, `create.ka` seed 1, stories 43 and 78: two binds then
//! two `x++` in a chain or in parallel); on random story DAGs, the canonical
//! form decodes back to a graph isomorphic to the story (so the form is
//! injective), isomorphic renumberings get the same form (it is canonical),
//! and both story tables only merge isomorphic stories (brute-force
//! isomorphism on the small graphs).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // test helpers

use kappa_cflow::causal;
use kappa_cflow::cflow_handler::{self as h, Handler, Parameter};
use kappa_cflow::dag::{self, bucket_table as bt, list_table as lt, Graph, Key, NodeKind, StoryInfo};
use kappa_ds::dyn_array::DynArray;
use kappa_logging::exn::Exn;
use kappa_params::exception_without_parameter::{self as ewp, Errors};
use kappa_params::kappa_files;
use kappa_params::remanent_parameters_sig::CalledFrom;
use kappa_params::story_profiling::{self as sp, LogInfo};
use kappa_trace::read::{fold_trace_file, TraceError};
use kappa_trace::SimulationInfo;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::rc::Rc;

/// the cause sets and conflict-cause sets of the two graphs
type EdgePair<'a> = (&'a Vec<BTreeSet<usize>>, &'a Vec<BTreeSet<usize>>);
/// a decoded node: its label, causes and conflict causes
type DecodedNode = (Rc<(NodeKind, String)>, Vec<i64>, Vec<i64>);

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..").canonicalize().unwrap()
}

fn setup() -> (Parameter, Handler) {
    let dir = std::env::temp_dir().join(format!("ub155_canonical_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    kappa_files::set_dir(dir.to_str().unwrap());
    let p = h::build_parameter(CalledFrom::KaSim, None, true, true, true).unwrap();
    let p = h::set_log_step(&p, false);
    let p = h::use_bucket_sort(&p);
    let trace = repo().join("tests/integration/cflows/side-effects3/output/trace.json.ref");
    let (env, _) = fold_trace_file::<(), TraceError>(trace.to_str().unwrap(), |_, (), _| Ok(()), |_| Ok(())).unwrap();
    let hd = h::init_handler(Rc::new(env)).unwrap();
    (p, hd)
}

fn canon(g: &Graph) -> Vec<Key> {
    let (p, hd) = setup();
    let (_, _, c) = dag::canonicalize(&p, &hd, sp::init_log_info(), ewp::empty_exceptions_caught_and_uncaught(), g);
    c
}

/// A graph from `(label, causes, conflict causes)`, the last node the root
/// (an observable)
fn graph(nodes: &[(&str, &[usize], &[usize])]) -> Graph {
    let n = nodes.len();
    let mut labels = DynArray::make(n, Rc::new((NodeKind::Fictitious, String::new())));
    let mut pred = DynArray::make(n, Vec::new());
    let mut conflict = DynArray::make(n, Vec::new());
    for (i, (l, p, c)) in nodes.iter().enumerate() {
        let k = if i + 1 == n { NodeKind::Obs } else { NodeKind::Rule };
        labels.set(i, Rc::new((k, (*l).to_string())));
        pred.set(i, p.iter().map(|&j| j as i64).collect());
        conflict.set(i, c.iter().map(|&j| j as i64).collect());
    }
    Graph { root: n as i64 - 1, labels, pred, conflict_pred: conflict }
}

/// The nodes of `g` reachable from the root (through causal and conflict
/// edges): `(labels, causes, conflict causes)` renumbered `0 ..`, root 0
type Small = (Vec<Rc<(NodeKind, String)>>, Vec<BTreeSet<usize>>, Vec<BTreeSet<usize>>);

fn small(g: &Graph) -> Small {
    let mut id = BTreeMap::new();
    let mut order = vec![g.root];
    id.insert(g.root, 0usize);
    let mut k = 0;
    while k < order.len() {
        let i = order[k] as usize;
        for &j in g.pred.get(i).iter().chain(g.conflict_pred.get(i).iter()) {
            if let std::collections::btree_map::Entry::Vacant(v) = id.entry(j) {
                v.insert(order.len());
                order.push(j);
            }
        }
        k += 1;
    }
    let labels = order.iter().map(|&i| g.labels.get(i as usize).clone()).collect();
    let set = |a: &DynArray<Vec<i64>>| order.iter().map(|&i| a.get(i as usize).iter().map(|j| id[j]).collect()).collect();
    (labels, set(&g.pred), set(&g.conflict_pred))
}

/// Brute-force isomorphism (labels, both edge kinds and the root kept)
fn isomorphic(a: &Graph, b: &Graph) -> bool {
    let (la, pa, ca) = small(a);
    let (lb, pb, cb) = small(b);
    let n = la.len();
    if n != lb.len() {
        return false;
    }
    fn extend(
        k: usize,
        m: &mut Vec<usize>,
        used: &mut Vec<bool>,
        la: &[Rc<(NodeKind, String)>],
        lb: &[Rc<(NodeKind, String)>],
        e: &[EdgePair],
    ) -> bool {
        let n = la.len();
        if k == n {
            return e.iter().all(|(x, y)| (0..n).all(|i| x[i].iter().map(|&j| m[j]).collect::<BTreeSet<_>>() == y[m[i]]));
        }
        for v in 0..n {
            if !used[v] && la[k] == lb[v] && (k != 0 || v == 0) {
                used[v] = true;
                m.push(v);
                if extend(k + 1, m, used, la, lb, e) {
                    return true;
                }
                m.pop();
                used[v] = false;
            }
        }
        false
    }
    extend(0, &mut Vec::new(), &mut vec![false; n], &la, &lb, &[(&pa, &pb), (&ca, &cb)])
}

/// The graph a canonical form describes: `Fresh l` opens a node (the next
/// position), followed by its causes, `Stop`, its conflict causes, `Stop`; a
/// cause is a node or `Former p`. `None` if the form is not such an encoding.
fn decode(form: &[Key]) -> Option<Graph> {
    fn node(form: &[Key], k: &mut usize, nodes: &mut Vec<DecodedNode>) -> Option<usize> {
        let Some(Key::Fresh(l)) = form.get(*k) else { return None };
        *k += 1;
        let me = nodes.len();
        nodes.push((l.clone(), Vec::new(), Vec::new()));
        for kind in 0..2 {
            loop {
                let c = match form.get(*k)? {
                    Key::Stop => {
                        *k += 1;
                        break;
                    }
                    Key::Former(p) => {
                        *k += 1;
                        usize::try_from(*p).ok().filter(|&p| p < nodes.len())?
                    }
                    Key::Fresh(_) => node(form, k, nodes)?,
                };
                let edges = if kind == 0 { &mut nodes[me].1 } else { &mut nodes[me].2 };
                edges.push(c as i64);
            }
        }
        Some(me)
    }
    let mut nodes = Vec::new();
    let mut k = 0;
    node(form, &mut k, &mut nodes)?;
    if k != form.len() {
        return None;
    }
    let n = nodes.len();
    let mut labels = DynArray::make(n, Rc::new((NodeKind::Fictitious, String::new())));
    let mut pred = DynArray::make(n, Vec::new());
    let mut conflict = DynArray::make(n, Vec::new());
    for (i, (l, p, c)) in nodes.into_iter().enumerate() {
        labels.set(i, l);
        pred.set(i, p);
        conflict.set(i, c);
    }
    Some(Graph { root: 0, labels, pred, conflict_pred: conflict })
}

/// The two stories of the repro: two binds `B` then two `x++` (`X`) before
/// the goal `O`, as a chain `B -> X -> B -> X -> O` (depth 5) and as two
/// independent binds each causing an `X` (depth 3, the `X` both causes of
/// `O`); the second has two tied sibling pairs
fn repro() -> (Graph, Graph) {
    let chain = graph(&[("B", &[], &[]), ("X", &[0], &[]), ("B", &[1], &[]), ("X", &[2], &[]), ("O", &[3], &[])]);
    let par = graph(&[("B", &[], &[]), ("B", &[], &[]), ("X", &[0], &[]), ("X", &[1], &[]), ("O", &[2, 3], &[])]);
    (chain, par)
}

#[test]
fn ub155_tied_siblings_keep_the_whole_graph() {
    // the minimal case: two causes with the same label and no cause
    let two_leaves = graph(&[("A", &[], &[]), ("A", &[], &[]), ("O", &[0, 1], &[])]);
    let c = canon(&two_leaves);
    assert!(!c.is_empty(), "empty canonical form for two tied causes");
    assert!(isomorphic(&decode(&c).expect("not an encoding"), &two_leaves));
    let (chain, par) = repro();
    let (cc, cp) = (canon(&chain), canon(&par));
    assert!(!cp.is_empty(), "empty canonical form for the parallel story");
    assert_ne!(cc, cp, "stories of depth 5 and 3 share a canonical form");
    assert!(isomorphic(&decode(&cp).unwrap(), &par));
    assert!(isomorphic(&decode(&cc).unwrap(), &chain));
    // both tables keep them apart (upstream: one class, with the summed count)
    let stories = vec![chain.clone(), par.clone(), par, chain];
    let expected: Classes = [vec![0, 3], vec![1, 2]].into_iter().collect();
    assert_eq!(bucket_classes(&stories), (2, expected.clone()));
    assert_eq!(list_classes(&stories), (2, expected));
}

/// xorshift64*: deterministic, no dependency
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33) as usize % n
    }
}

/// A random story DAG (as in `ub61_story_table.rs`, up to 7 events): every
/// event is a cause of a later node, plus random extra causal and conflict
/// edges
fn random_dag(r: &mut Rng, alphabet: &[&str]) -> Graph {
    let n = 1 + r.below(7);
    let total = n + 1;
    let mut labels = DynArray::make(total, Rc::new((NodeKind::Fictitious, String::new())));
    let mut pred = DynArray::make(total, Vec::<i64>::new());
    let mut conflict = DynArray::make(total, Vec::<i64>::new());
    for i in 0..n {
        labels.set(i, Rc::new((NodeKind::Rule, alphabet[r.below(alphabet.len())].to_string())));
    }
    labels.set(n, Rc::new((NodeKind::Obs, "O".to_string())));
    let add = |v: &mut DynArray<Vec<i64>>, j: usize, k: usize| {
        let mut l = v.get(k).clone();
        if !l.contains(&(j as i64)) {
            l.push(j as i64);
            l.sort_unstable();
            v.set(k, l);
        }
    };
    for j in 0..n {
        let k = j + 1 + r.below(total - j - 1);
        add(&mut pred, j, k);
    }
    for _ in 0..r.below(3) {
        let j = r.below(total - 1);
        let k = j + 1 + r.below(total - j - 1);
        add(&mut pred, j, k);
    }
    for _ in 0..r.below(2) {
        let j = r.below(total - 1);
        let k = j + 1 + r.below(total - j - 1);
        add(&mut conflict, j, k);
    }
    Graph { root: n as i64, labels, pred, conflict_pred: conflict }
}

/// The same story renumbered along a random topological order
fn renumber(r: &mut Rng, g: &Graph) -> Graph {
    let total = g.root as usize + 1;
    let preds = |i: usize| g.pred.get(i).iter().chain(g.conflict_pred.get(i).iter()).map(|&j| j as usize).collect::<Vec<_>>();
    let mut placed = vec![false; total];
    let mut order = Vec::with_capacity(total);
    while order.len() < total {
        let ready: Vec<usize> = (0..total).filter(|&i| !placed[i] && preds(i).iter().all(|&j| placed[j])).collect();
        let i = ready[r.below(ready.len())];
        placed[i] = true;
        order.push(i);
    }
    let mut new_id = vec![0usize; total];
    for (k, &i) in order.iter().enumerate() {
        new_id[i] = k;
    }
    let mut labels = DynArray::make(total, Rc::new((NodeKind::Fictitious, String::new())));
    let mut pred = DynArray::make(total, Vec::<i64>::new());
    let mut conflict = DynArray::make(total, Vec::<i64>::new());
    for i in 0..total {
        labels.set(new_id[i], g.labels.get(i).clone());
        let mut p: Vec<i64> = g.pred.get(i).iter().map(|&j| new_id[j as usize] as i64).collect();
        p.sort_unstable();
        pred.set(new_id[i], p);
        let mut c: Vec<i64> = g.conflict_pred.get(i).iter().map(|&j| new_id[j as usize] as i64).collect();
        c.sort_unstable();
        conflict.set(new_id[i], c);
    }
    Graph { root: new_id[g.root as usize] as i64, labels, pred, conflict_pred: conflict }
}

#[test]
fn ub155_canonical_form_is_injective_and_canonical() {
    let mut r = Rng(0x0155_CA90);
    let rounds: usize = std::env::var("KAPPA_UB155_ROUNDS").ok().and_then(|v| v.parse().ok()).unwrap_or(3000);
    let (mut not_canonical, mut empty) = (0usize, 0usize);
    for round in 0..rounds {
        let alphabet: &[&str] = if round % 2 == 0 { &["A", "B"] } else { &["A", "B", "C"] };
        let g = random_dag(&mut r, alphabet);
        let c = canon(&g);
        if c.is_empty() {
            empty += 1;
        }
        let d = decode(&c).unwrap_or_else(|| panic!("round {round}: the canonical form {c:?} is not an encoding"));
        assert!(isomorphic(&d, &g), "round {round}: the canonical form {c:?} describes another graph");
        for _ in 0..3 {
            let g2 = renumber(&mut r, &g);
            if canon(&g2) != c {
                not_canonical += 1;
            }
        }
    }
    eprintln!("{rounds} graphs: {empty} empty forms, {not_canonical} renumberings with another form");
    assert_eq!(not_canonical, 0);
}

fn info(id: usize) -> StoryInfo {
    vec![SimulationInfo { story_id: id as i64, story_time: id as f64, story_event: id as i64, profiling_info: sp::init_log_info() }]
}

type Classes = BTreeSet<Vec<i64>>;

fn bucket_classes(stories: &[Graph]) -> (i64, Classes) {
    let (p, hd) = setup();
    let (mut e, mut l, mut table) = bt::init_table(&p, &hd, sp::init_log_info(), ewp::empty_exceptions_caught_and_uncaught()).unwrap();
    for (i, g) in stories.iter().enumerate() {
        (e, l, table) =
            bt::add_story_graph(&p, &hd, l, e, Rc::new(causal::empty_grid()), g.clone(), Rc::new(Vec::new()), info(i), table).unwrap();
    }
    let (e, l, table) = bt::hash_list(&p, &hd, l, e, table).unwrap();
    let mut f = |_: &Parameter, _: &Handler, l: LogInfo, e: Errors, _: &Rc<Vec<kappa_trace::Step>>, i: &StoryInfo, mut acc: Classes| -> Result<(Errors, LogInfo, Classes), Exn> {
        acc.insert(i.iter().map(|x| x.story_id).collect());
        Ok((e, l, acc))
    };
    let (_, _, c) = bt::fold_table(&p, &hd, l, e, &mut f, &table, Classes::new()).unwrap();
    (bt::count_stories(&table), c)
}

fn list_classes(stories: &[Graph]) -> (i64, Classes) {
    let (p, hd) = setup();
    let (mut e, l, mut table) = lt::init_table(&p, &hd, sp::init_log_info(), ewp::empty_exceptions_caught_and_uncaught());
    for (i, g) in stories.iter().enumerate() {
        (e, table) = lt::add_story_graph(&p, &hd, e, Rc::new(causal::empty_grid()), g.clone(), Rc::new(Vec::new()), info(i), table);
    }
    let (e, l, table) = lt::hash_list(&p, &hd, l, e, table);
    let mut f = |_: &Parameter, _: &Handler, l: LogInfo, e: Errors, _: &Rc<Vec<kappa_trace::Step>>, i: &StoryInfo, mut acc: Classes| -> Result<(Errors, LogInfo, Classes), Exn> {
        acc.insert(i.iter().map(|x| x.story_id).collect());
        Ok((e, l, acc))
    };
    let (_, _, c) = lt::fold_table(&p, &hd, l, e, &mut f, &table, Classes::new()).unwrap();
    (lt::count_stories(&table), c)
}

#[test]
fn ub155_tables_only_merge_isomorphic_stories() {
    let mut r = Rng(0x0155_7AB1);
    let rounds: usize = std::env::var("KAPPA_UB155_ROUNDS").ok().and_then(|v| v.parse().ok()).unwrap_or(400);
    let (mut merged, mut split) = (0usize, 0usize);
    for round in 0..rounds {
        let alphabet: &[&str] = if round % 2 == 0 { &["A", "B"] } else { &["A", "B", "C"] };
        let pool: Vec<Graph> = (0..1 + r.below(6)).map(|_| random_dag(&mut r, alphabet)).collect();
        let mut stories: Vec<Graph> = Vec::new();
        for _ in 0..1 + r.below(12) {
            let k = r.below(pool.len());
            stories.push(renumber(&mut r, &pool[k]));
        }
        for (n, classes) in [bucket_classes(&stories), list_classes(&stories)] {
            for class in &classes {
                let first = &stories[class[0] as usize];
                for &s in &class[1..] {
                    assert!(isomorphic(first, &stories[s as usize]), "round {round}: stories {} and {s} merged, not isomorphic", class[0]);
                    merged += 1;
                }
            }
            // two classes are never isomorphic either (the form is canonical)
            let reps: Vec<&Graph> = classes.iter().map(|c| &stories[c[0] as usize]).collect();
            for (i, a) in reps.iter().enumerate() {
                for b in &reps[i + 1..] {
                    if isomorphic(a, b) {
                        split += 1;
                    }
                }
            }
            assert_eq!(n as usize, classes.len());
        }
    }
    eprintln!("{rounds} rounds: {merged} merges, all isomorphic; {split} pairs of isomorphic classes");
    assert!(merged > 0);
    assert_eq!(split, 0);
}

#[test]
fn ub155_symmetric_and_larger_graphs() {
    // k identical parallel chains B -> X -> O: k! orders of the causes of O,
    // all automorphic (the closed-region rule keeps one per step)
    for k in [2usize, 6, 12] {
        let mut nodes: Vec<(String, Vec<usize>)> = Vec::new();
        for c in 0..k {
            nodes.push(("B".to_string(), vec![]));
            nodes.push(("X".to_string(), vec![2 * c]));
        }
        nodes.push(("O".to_string(), (0..k).map(|c| 2 * c + 1).collect()));
        let v: Vec<(&str, &[usize], &[usize])> = nodes.iter().map(|(l, p)| (l.as_str(), p.as_slice(), &[][..])).collect();
        let g = graph(&v);
        let c = canon(&g);
        assert_eq!(c.iter().filter(|x| matches!(x, Key::Fresh(_))).count(), 2 * k + 1);
        let d = decode(&c).unwrap();
        assert_eq!(canon(&d), c);
        let mut r = Rng(k as u64 + 1);
        for _ in 0..3 {
            assert_eq!(canon(&renumber(&mut r, &g)), c, "{k} chains: another form after renumbering");
        }
    }
    // random DAGs of up to 20 events: canonical under renumbering, and the
    // form decodes to a graph of the same size whose form is the same
    let mut r = Rng(0x0015_5B16);
    let mut n_graphs = 0;
    for round in 0..300 {
        let alphabet: &[&str] = if round % 2 == 0 { &["A", "B"] } else { &["A", "B", "C"] };
        let mut g = random_dag(&mut r, alphabet);
        // grow it: more events, each a cause of a later node
        for _ in 0..r.below(13) {
            g = grow(&mut r, &g, alphabet);
        }
        let c = canon(&g);
        let d = decode(&c).unwrap();
        let (l1, p1, c1) = small(&g);
        let (l2, p2, c2) = small(&d);
        assert_eq!(l1.len(), l2.len(), "round {round}: node count");
        let edges = |p: &Vec<BTreeSet<usize>>| p.iter().map(|s| s.len()).sum::<usize>();
        assert_eq!((edges(&p1), edges(&c1)), (edges(&p2), edges(&c2)), "round {round}: edge count");
        assert_eq!(canon(&d), c, "round {round}: decoded graph has another form");
        for _ in 0..2 {
            assert_eq!(canon(&renumber(&mut r, &g)), c, "round {round}: another form after renumbering");
        }
        n_graphs += 1;
    }
    eprintln!("{n_graphs} larger graphs canonical");
}

/// `g` with one more event (a cause of a random later node, the root
/// included), renumbered so that the root stays last
fn grow(r: &mut Rng, g: &Graph, alphabet: &[&str]) -> Graph {
    let total = g.root as usize + 1;
    // the new event gets id 0, the others shift by one
    let mut labels = DynArray::make(total + 1, Rc::new((NodeKind::Fictitious, String::new())));
    let mut pred = DynArray::make(total + 1, Vec::<i64>::new());
    let mut conflict = DynArray::make(total + 1, Vec::<i64>::new());
    labels.set(0, Rc::new((NodeKind::Rule, alphabet[r.below(alphabet.len())].to_string())));
    for i in 0..total {
        labels.set(i + 1, g.labels.get(i).clone());
        pred.set(i + 1, g.pred.get(i).iter().map(|&j| j + 1).collect());
        conflict.set(i + 1, g.conflict_pred.get(i).iter().map(|&j| j + 1).collect());
    }
    let k = 1 + r.below(total);
    let mut l = pred.get(k).clone();
    l.insert(0, 0);
    pred.set(k, l);
    if r.below(3) == 0 {
        let k2 = 1 + r.below(total);
        if k2 != k {
            let mut l = pred.get(k2).clone();
            l.insert(0, 0);
            pred.set(k2, l);
        }
    }
    Graph { root: total as i64, labels, pred, conflict_pred: conflict }
}
