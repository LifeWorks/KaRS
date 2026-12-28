//! Regressions of UB-154 and UB-130 (docs/rust-rewrite/UPSTREAM_BUGS.md):
//! `Parallel_bonds.apply_gen` must record a non-parallel pair when a rule
//! creates one bond of a pair while the first agent's other site is bound
//! to the expected site of the second agent's type and the second agent's
//! site is not bound back (the partner is another agent). Upstream recorded
//! nothing there, so "always parallel" could be printed for pairs that a
//! simulation shows non-parallel; in the `Snd` case the hole was hidden by
//! UB-130 (both pre-states read from the first tuple). KaSa built with
//! `dev/oracle/known_diffs/UB-154.patch` gives the same outputs.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]
use std::path::PathBuf;
use std::process::Command;

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

/// The "Properties of pairs of bonds" lines of KaSa on `model`
fn pairs_of_bonds(name: &str, model: &PathBuf, flags: &[&str]) -> (Vec<String>, String) {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("ub154_{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_KaSa"))
        .current_dir(&dir)
        .arg(model)
        .args(["--output-directory", "."])
        .args(flags)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(out.status.success(), "{stdout}{}", String::from_utf8_lossy(&out.stderr));
    let lines: Vec<String> = stdout
        .lines()
        .skip_while(|l| !l.contains("Properties of pairs of bonds"))
        .skip(2)
        .take_while(|l| !l.starts_with("----"))
        .filter(|l| !l.trim().is_empty())
        .map(str::to_string)
        .collect();
    (lines, stdout)
}

#[test]
fn ub154_parallel_bonds_complex_init_yes() {
    // the model's own comment: "the answer is yes/true for A, the answer is
    // maybe for B" (r2, r7 then r3 give a B bound to two different A; KaSim
    // shows it). With the UB-130 fix alone KaSa printed B as always parallel.
    let m = repo().join("tests/integration/reachability_analysis/parallel_bonds_complex_init_yes/parallel_bonds.ka");
    let (lines, out) = pairs_of_bonds("complex_init_yes", &m, &[]);
    assert_eq!(lines, ["A(t[t.B],z[z.B]) => A(t[2],z[1]),B(t[2],z[1])"], "{out}");
}

#[test]
fn ub154_closure_keeps_the_dimer_precision() {
    // scc4: the y-z bonds are only made between the two R of an x dimer;
    // up to the base version, the closure through the x bond
    // (R(x[x.R],z[y.R]) always parallel) proved that the other site's
    // partner is the rule's agent, so the new non-parallel case was
    // impossible: no potential polymer (README: "No cycle, asymmetric
    // dimerisation only"). Since upstream 9eab3046a the closure conjoins the
    // entries instead of stopping at the first one that proves the pair
    // parallel, and the y-z pair gets no value: no line for it and a
    // potential polymer (UB-164, reproduced; same as the patched OCaml)
    // (17d2, uncommitted)
    let m = repo().join("tests/integration/scc/scc4/scc4.ka");
    let (lines, out) = pairs_of_bonds("scc4", &m, &["--compute-potential-cycles"]);
    assert!(!lines.iter().any(|l| l.starts_with("R(y[z.R],z[y.R])")), "{out}");
    assert!(lines.contains(&"R(x[x.R],z[y.R]) => R(x[1],z[2]),R(x[1],y[2])".to_string()), "{out}");
    let poly: Vec<&str> = out.lines().skip_while(|l| !l.starts_with("Potential polymerization:")).skip(1).take_while(|l| !l.starts_with("Generating")).filter(|l| !l.trim().is_empty()).collect();
    assert_eq!(poly, ["   (R,z)--(R,y); ", "   (R,y)--(R,z); "], "{out}");
}

#[test]
fn ub154_no_always_parallel_for_a_polymer() {
    // kafuzz kasa_compare model 9760256: r6 binds a Kin's y to the z of
    // another Kin, so y-z chains form (KaSim: a Kin bound by y and z to two
    // different Kin in 13 of 20 seeds, runs/11/ub155/pbcheck2). Upstream
    // (live: the unpatched KaSa) printed `Kin(y[z.Kin],z[y.Kin]) => [
    // Kin(y[2],z[1]),Kin(y[1],z[2]) v Kin(y[1],z[1]) ]`: the partners always
    // the same (another Kin or the Kin itself).
    let m = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/ub154_kin.ka");
    let (lines, out) = pairs_of_bonds("kin", &m, &[]);
    assert!(!lines.iter().any(|l| l.starts_with("Kin(y[z.Kin],z[y.Kin])")), "{out}");
    assert!(lines.contains(&"Kin(l[b.Kin],z[l.Kin]) => [ Kin(l[1],z[2]),Kin(b[1],l[2]) v Kin(b[1],l[1],z[l.Kin]) ]".to_string()), "{out}");
}
