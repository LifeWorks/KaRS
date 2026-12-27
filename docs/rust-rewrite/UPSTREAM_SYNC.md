# Following upstream Kappa (KaSim / KappaTools) in the Rust port

The Rust port reproduces KappaTools at upstream commit `7f8fd869c`
(2026-04-17), the base of the rewrite (the parent of `9b723f752`, "Phase 0").
This repository is a fork with the whole upstream history, so new upstream
work can be merged and compared directly. This file says how to bring a newer
upstream version into the Rust port, and records what upstream has changed
since the base.

## Why the OCaml sources stay in the repository

- **Merging upstream.** Upstream changes apply to the OCaml files in place
  (`git merge upstream/master`). Deleting them would turn every later merge
  into modify/delete conflicts.
- **The reference for porting.** Every Rust module is checked against the
  OCaml tools byte for byte (the oracle, the harnesses, the lockstep traces).
  The golden set (`b7-v1`) only covers the base version: a new upstream
  feature needs a new OCaml oracle build to record what the Rust port must
  produce.
- **The known-diff patches.** The fixed upstream bugs are patches on the OCaml
  sources (`dev/oracle/known_diffs/UB-*.patch`); they must be rebased onto the
  new upstream version, and some may become unnecessary when upstream fixes
  the bug itself.

The Rust tools are the product (README, releases, kappy wheels, GUI); the
OCaml tree is the reference implementation. Phase 16 of PLAN.md is revised
accordingly (OCaml kept as the reference; deleting it only on the user's
explicit request).

## Workflow for one upstream sync

1. **Fetch and survey.**
   ```sh
   git remote add upstream https://github.com/Kappa-Dev/KaSim.git   # once
   git fetch upstream master
   git log --oneline 7f8fd869c..upstream/master -- core/            # what changed
   git diff --stat 7f8fd869c upstream/master -- core/
   ```
   (Replace `7f8fd869c` by the last synced upstream commit, recorded at the
   end of this file.)
2. **Merge on a branch** (`sync-YYYYMMDD` from `rust-rewrite`):
   `git merge upstream/master`; resolve conflicts in the OCaml tree (they come
   from the rewrite's few OCaml edits: `dev/oracle/**`, `.ocamlformat-ignore`,
   the CI files, README).
3. **Rebuild the oracles.** Build the unpatched OCaml tools
   (`dune build @install`, OCaml 4.14, docs/rust-rewrite/ORACLE.md), then the
   patched oracle with `dev/oracle/known_diffs/build_patched.sh OUT`. Rebase
   every `UB-*.patch` that no longer applies; drop the ones upstream has
   fixed (record it in UPSTREAM_BUGS.md and close the issue). Run
   `validate` and `selftest` of the registry.
4. **Get the porting list from the differential tests.** Run the gates
   (TESTING.md: build, testsA, testsB, rest1, rest2) against the new oracle.
   Every failing comparison is either a change to port or a new upstream
   bug; the grammar tables are regenerated with `kappa-yacc` from the new
   `.mly` files (`rust/crates/kappa-grammar/grammar/`), and their bytes
   must again equal ocamlyacc's.
5. **Port**, module by module, until the gates are green again, keeping the
   rewrite's rules (bit-exact output, upstream bugs reproduced and logged
   unless fixed through the known-diff mechanism).
6. **Record a new golden set** (`b8-v1`, ...) from the new oracles
   (dev/oracle/golden.py), and archive it (see "Golden set storage").
7. **Update this file** (last synced upstream commit), PLAN.md, TESTING.md
   and the README tables (S4 re-measure for the tools that changed).

## Golden set storage

The golden set is the only reference left if the OCaml tools cannot be built.
It lives on the cluster (`/data/fengs/kappa-hpc/golden/`); an archive of
`b7-v1` with its manifest and checksums is in
`/data/fengs/kappa-hpc/archive/` (`golden-b7-v1.tar`, 713 MB). It should also
be kept outside the cluster (a release asset, Git LFS or institutional
storage: the user's choice).

## Upstream since the base (surveyed 2026-12-27)

Upstream `master` at `9eab3046a` (2026-12-23) is 449 commits ahead of the
base (`git rev-list --count 7f8fd869c..upstream/master`). Most of it is the
`incremental-KaSa` branch (developed from 2025-09, merged on 2026-12-22,
then a new release):

- **core/**: 162 files changed, +15,696 / −4,651 lines. By directory (files):
  KaSa reachability analysis 23%, other KaSa 20%, KaSa frontend 10%,
  grammar 11%, mvbdu 6%, data structures 6%, term 6%.
- **Incremental / parametric static analysis (KaSa)**: a working set of rules
  that can be enabled, disabled or permanently removed without rerunning the
  whole analysis (`KaSaIncremental` CLI and agent), incremental preprocessing
  in every abstract domain (views, parallel bonds, site across bonds),
  Boolean parameters in the BDDs, new mvbdu operations and sanity tests.
- **Grammar**: `kparser4.mly` +614 lines (sanity checks of agent signatures,
  dangling bonds, bidirectional rules in syntax V4), `kappaParser.mly` +90,
  lexer changes, `kfiles.ml`, `lKappa_compiler.ml`.
- **Terms and site graphs**: new `alg_expr_extra.ml` (+294), `lKappa`,
  `primitives`, `model`, `counters_info` additions.
- **GUI and kappy**: checkboxes per rule for the incremental analysis,
  pykappa integration, plot changes, Windows app deployment fixes, nightly
  builds.
- Outside core/: 617 files changed (tests, models, benchmarks, docs).

Porting this is a phase of its own (Phase 17 in PLAN.md, not started): the
grammar changes first (they change the parse tables and the AST every tool
uses), then the term changes, then incremental KaSa, then the GUI hooks.

Last synced upstream commit: `7f8fd869c` (the rewrite's base).
