//! Regression test of UB-155 (docs/rust-rewrite/UPSTREAM_BUGS.md) on the
//! KaStor command line: stories of different depths are not merged into one
//! class. Input (tests/data): `ub155_create_trace.json`, the trace of
//! `tests/integration/cflows/create/create.ka` (OCaml KaSim, seed 1; the
//! corpus trace of runs/7/causal). Upstream, at `--none`, the stories of
//! events 338 (depth 5: bind, `x++`, bind, `x++`, GOAL) and 498 (depth 4:
//! two independent binds) shared the empty canonical form and were printed
//! as one class of 2 stories.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::Command;

#[test]
fn ub155_create_stories_of_different_depths_kept_apart() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("kastor-ub155");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let trace = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/ub155_create_trace.json");
    let o = Command::new(env!("CARGO_BIN_EXE_KaStor"))
        .args(["--none", "-format", "dot", "--time-independent", "-d", "out"])
        .arg(&trace)
        .current_dir(&dir)
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0), "{}", String::from_utf8_lossy(&o.stderr));
    // #id E T depth size: one line per story, the id of its class
    let summary = std::fs::read_to_string(dir.join("out/cflow_none_Summary.dat")).unwrap();
    let mut by_event: BTreeMap<i64, (i64, i64)> = BTreeMap::new();
    for l in summary.lines().skip(1) {
        let f: Vec<&str> = l.split_whitespace().collect();
        by_event.insert(f[1].parse().unwrap(), (f[0].parse().unwrap(), f[3].parse().unwrap()));
    }
    let (c338, d338) = by_event[&338];
    let (c498, d498) = by_event[&498];
    assert_ne!(c338, c498, "stories 338 and 498 merged:\n{summary}");
    assert_eq!((d338, d498), (5, 4));
    // every class has one depth
    let mut depth: BTreeMap<i64, i64> = BTreeMap::new();
    for (c, d) in by_event.values() {
        assert_eq!(*depth.entry(*c).or_insert(*d), *d, "class {c} with two depths");
    }
}
