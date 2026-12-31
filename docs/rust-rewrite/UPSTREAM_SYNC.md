# Following upstream Kappa (KaSim / KappaTools) in KaRS, the Rust port

The Rust port reproduces KappaTools at upstream commit `9eab3046a`
(2026-12-23, KaSa `4.01 (incremental)`), merged and ported in Phase 17
(17g, ef4540b87); the base of the rewrite was `7f8fd869c` (2026-04-17, the
parent of `9b723f752`, "Phase 0").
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
  The golden set (`b9-v1`, upstream `9eab3046a` with batch ub20) only covers the version
  it was recorded from: a new upstream
  feature needs a new OCaml oracle build to record what the Rust port must
  produce.
- **The known-diff patches.** The fixed upstream bugs are patches on the OCaml
  sources (`dev/oracle/known_diffs/UB-*.patch`); they must be rebased onto the
  new upstream version, and some may become unnecessary when upstream fixes
  the bug itself.

The Rust tools (KaRS) are the product (README, releases, pyKaRS wheels, GUI); the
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
   the CI files, README, and the lockstep instrumentation in `core/`:
   `dataStructures/lockstep.ml`, `random_tree.ml`, `siteGraphs/edges.ml`,
   `simulation/{generic_rule,state}_interpreter.ml`, which `kafuzz.py` and
   `lockstep_suite.sh` need (`KAPPA_LOCKSTEP`); it applies to `9eab3046a`
   without a conflict (17a, 2e16a7765)).
3. **Rebuild the oracles.** Build the unpatched OCaml tools
   (`dune build @install`, OCaml 4.14, docs/rust-rewrite/ORACLE.md), then the
   patched oracle with `dev/oracle/known_diffs/build_patched.sh OUT`. Rebase
   every `UB-*.patch` that no longer applies; drop the ones upstream has
   fixed (record it in UPSTREAM_BUGS.md and close the fork's own tracking
   issue; upstream bugs are not reported to the Kappa project, user decision
   2026-12-27). Run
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
7. **Carry kappy changes into kars** (Phase 18): see "pyKaRS and upstream
   kappy" below.
8. **Update this file** (last synced upstream commit), PLAN.md, TESTING.md,
   the upstream commit named in README.md and docs/kars, and the
   performance tables of docs/kars/performance.md (S4 re-measure for the
   tools that changed).

**README.md is KaRS's own** (since v0.1.0): the KaRS front page, not
upstream's README. On a sync, keep ours (resolve a README.md conflict with
`git checkout --ours README.md`) and port upstream's README changes into
[docs/upstream/KappaTools-README.md](../upstream/KappaTools-README.md),
which holds upstream's README as of the last synced commit (with the
relative image paths adjusted to its location): for example
`git diff <last synced> upstream/master -- README.md`, applied there.

## pyKaRS and upstream kappy (Phase 18)

pyKaRS (`pip install pykars`, `import kars`) is a copy of upstream's Python
client kappy under its own name, so that it installs next to the official
`kappy`. The layout keeps upstream merges free of conflicts:

- **Upstream's files stay as upstream has them**: `kappy/` (with
  `kappy/dummy.c`), `tests/kappy/`, `setup.py` and `MANIFEST.in` are
  byte-identical to upstream `9eab3046a` (Phase 14 had changed them in place
  and deleted `setup.py`, `MANIFEST.in` and `dummy.c`; Phase 18 restored
  them). KaRS neither builds nor tests them (upstream's `ci.yml` still runs
  `nosetests tests/kappy` with the OCaml build, as upstream does).
- **pyKaRS lives in `python/`**, a directory upstream does not have:
  `python/kars/` (the module), `python/tests/` (the tests, run against the
  installed wheel and by `agent_compare.sh` against the Rust stack),
  `python/pyproject.toml`, `python/hatch_build.py`, `python/README.md` and a
  copy of `LGPL-LICENSE`. Its tools are `dev/pykars/` and
  `.github/workflows/pykars.yml`.
- **What kars changes relative to kappy** (re-apply when porting):
  `import kars` / `kars.` in place of `kappy` in the tests; in
  `kars/__init__.py` the docstring and `__version__` (from `_version.py`,
  written by `hatch_build.py`); in `kars/kappa_common.py` `KARS_DIR`
  (`$KARS_DIR`, else `$KAPPY_DIR`, else the package directory; `KAPPY_DIR`
  kept as an alias) and `KASIM_DIR` two levels up (`python/kars`); in
  `kars/kappa_std.py` `candidate_bin_dirs()` / `find_agent_bin()` (the
  bundled `kars/bin` and `rust/target/release`; the Phase 14 change) and the
  `KappaError` texts; `python/tests/util.py` has two more tests (17f,
  `test_incremental_force_and_chapters`, `test_current_chapter_switch`).
  `kars/kappa_graph.py` is kappy's, unchanged.

On each sync, after the merge:

```sh
git diff OLD_UPSTREAM NEW_UPSTREAM -- kappy tests/kappy setup.py   # what upstream changed
```

Port every hunk of `kappy/*.py` to `python/kars/` (the same file names), and
of `tests/kappy/` to `python/tests/` (with `kars` for `kappy`); new
dependencies of kappy's `setup.py` go into `python/pyproject.toml`
(`dependencies`). Then run `dev/pykars/build-wheel.sh` and
`dev/pykars/test-wheel.sh` (TESTING.md §9) and `agent_compare.sh` (the gate,
harness `agent_kappy`). A quick check that nothing was missed:

```sh
for f in kappa_common kappa_graph kappa_std __init__; do
  diff <(sed 's/\bkappy\b/kars/g' kappy/$f.py) python/kars/$f.py
done   # only the changes listed above may remain
```

## Golden set storage

The golden set is the only reference left if the OCaml tools cannot be built.
It lives on the cluster (`/data/fengs/kappa-hpc/golden/`); archives of
`b9-v1` (upstream `9eab3046a` with batch ub20, the current set;
`golden-b9-v1.tar`, 825 MB, PBS 382418; TESTING.md, "Set b9-v1"), of
`b8-v1` (upstream `9eab3046a` (17g, ef4540b87);
`golden-b8-v1.tar`, 827 MB, PBS 377797) and of `b7-v1` (the base version;
`golden-b7-v1.tar`, 713 MB) with their manifests and checksums
(`SHA256SUMS`) are in `/data/fengs/kappa-hpc/archive/`. They are kept on
the cluster (user decision 2026-12-27).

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

Porting this is a phase of its own (Phase 17 in PLAN.md): the grammar
changes first (they change the parse tables and the AST every tool uses),
then the term changes, then incremental KaSa, then the GUI hooks. The
measured porting list is in the next section.

## Phase 17a survey (2026-12-27) (17a, 2e16a7765)

Analysis only: nothing was ported, `rust-rewrite` and its OCaml tree are
unchanged. Everything is under `/data/fengs/kappa-hpc/runs/17/`:
`upstream/` (a `git worktree` of `upstream/master` `9eab3046a`, detached,
with `dev/oracle` copied in), `upstream-ls/` (the same plus the rewrite's
lockstep instrumentation), `patched-up87/` (patched oracle), `cargo-target/`
(Rust HEAD `e3d369f3a`), `rebase/`, `grammar/`, `diff/{A,B,C}/` (harness
outputs), `scripts/` (every job script; `diff.sh MODE PART`).

### What builds

| What | Result | PBS |
|---|---|---|
| `dune build @install` of `9eab3046a` (OCaml 4.14.2, switch `kappa-oracle`) | OK; the tools print version `9eab3046a`; one new binary, `KaSaIncremental` | 376034 |
| `dev/oracle/*.exe` in that tree | 11 of 19 build (`oracle_blackboard`, `_causal`, `_cflow1`, `_heuristics`, `_infra`, `_kasa_mvbdu`, `_kasa_numerical`, `_kasa_symmetries`, `_kastor`, `_toolset`, `_trace`). 8 fail on API changes: `kappa_oracle` (`Ast.rules` is now a 4-tuple `compil_rule`), `oracle_kasa_ast` and `oracle_kasa_influence` (the parsed compil and `Prepreprocess.translate_compil` take `~current_chapter ~rules_in_ws ~removed_rules`), `oracle_kasa_f1` and `oracle_kasa_frontend` (field `Ckappa_sig.from_a_biderectional_rule` gone), `oracle_kasa_f2` and `oracle_kasa_reachability` (`Public_data.agent_position` is now `(Loc.t * ast_origin option) list`), `oracle_kasa_json` (`Export_to_json.get_constraints_list` renamed `get_constraint_list`). `oracle_kasa_reachability` is a copy of KaSa's main, which moved to `core/KaSa_rep/main/KaSaUtil.ml`: it has to be copied again | 376034 |
| `build_patched.sh` on that tree with the 87 patches that still apply (copy with `R=` the worktree and the 11 oracles that build) | OK, `patched-up87/bin`; `KASA_PATCHES` lists 34 (42 in `patched-b7`) | 376036 |
| `9eab3046a` + the rewrite's `core/` diff (lockstep instrumentation, `runs/17/ls.diff`, applies cleanly) | OK, `upstream-ls`, version `9eab3046a+lockstep`. Needed by `kafuzz.py run` and `lockstep_suite.sh`: without it every kafuzz run differs (1064 of 1064 in a first attempt) | 376061 |
| Rust release build of HEAD in a separate `CARGO_TARGET_DIR` | OK, 1 min 35 s | 376035 |

### Rebase of the known-diff patches

`git apply --check` of each `UB-*.patch` alone on `9eab3046a`: 81 of 96
apply. Applied in `PATCHES` order the way `build_patched.sh` does it
(`patch -p1 --forward`, fuzz allowed; `runs/17/rebase/up.tsv`): **87 apply,
9 fail** (all 96 apply on the base). The six that only fail alone (UB-3,
UB-78, UB-117, UB-121, UB-129, UB-134) depend on an earlier patch or on a
`dev/oracle` file.

| Patch | Why it fails | Fixed upstream? |
|---|---|---|
| UB-41 (+UB-42..45) | `int_storage.ml` `expand_and_copy` rewritten | **Partly**: upstream now blits `dimension + 1` slots and keeps `size + 1` (the core of UB-41). The negative-size logging of hunk 1 and the UB-42..45 hunks are still needed |
| UB-46 (+UB-47..49) | context in `dynamic_contact_map_domain.ml` | No (`setMap.ml` still evaluates the `failwith` as the warning's argument) |
| UB-105 (+UB-106) | `algebraic_construction.ml` reformatted (+181/−166) | No (`scan_var` unchanged) |
| UB-115 | `covering_classes_main.ml` (+302/−118) | No (logs still dropped; site-dependency dump still on stdout) |
| UB-120 | `site_across_bonds_domain.ml` (+374/−191) | No (`state_list ... site_type_y`) |
| UB-128 (+UB-126, UB-131) | KaSa's main moved to `KaSaUtil.ml`; `agents_domain.ml`, `parallel_bonds.ml` reworked | No (the backdoor section still drops the state of `get_constraint_list`) |
| UB-133 | `views_domain.ml` (+865/−585) | No (stale log in `smash_map`) |
| UB-144 (+UB-145) | `kfiles.ml` (+104/−54) | No (no slot check) |
| UB-154 (+UB-130) | `parallel_bonds.ml` (+365/−245) | No (still reads `x'`, still requires both states) |

So one patch shrinks (UB-41) and none can be dropped. The 87 that apply
still find the code they change. No upstream commit refers to these bugs.

### Grammar tables

`ocamlyacc -v` (4.14.2) and `kappa-yacc --tables` on the new `.mly` files
(`runs/17/grammar`, PBS 376033):

| Grammar | Terminals | Nonterminals | Rules | States | `kappa-yacc` = ocamlyacc | Checked-in module |
|---|---|---|---|---|---|---|
| `kappaParser.mly` (syntax 3) | 88 → 95 | 49 → 57 | 208 → 233 | 390 → 441 | byte-identical, no conflict | `tables3.rs` differs (57 lines) |
| `kparser4.mly` (syntax 4) | 95 → 94 | 77 → 78 | 272 → 274 | 688 → 693 | byte-identical, no conflict | `tables4.rs` differs (30 lines) |

`kappa-yacc` handles the new grammars without a change; the work is in the
semantic actions (`parser3.rs`, `parser4.rs`). Syntax 3 gains guards
(`#[...]` before a rule or `%init`), `%guard_param`, `%conflict`,
`%sequential_bond` and working-set blocks; the rule tuple gains a
working-set index and `%init` a flag. Syntax 4 gains about 600 lines of
sanity checks in the header of `kparser4.mly` (agent signatures, dangling
bonds, link states on both sides, bidirectional rules), raised as
`Malformed_Decl`. The syntax-3 working-set `INIT` action prints
`adding init` on stdout (a debugging print left in the grammar).

### Differential reach

Three comparisons, on the gate corpora (old corpus = this repository's
`tests/integration` and `examples/`):

- **A**: the base OCaml (`_build`, `7f8fd869c` + lockstep) against the new
  unpatched OCaml, strict (`KNOWN_DIFFS=0`): what upstream changed.
- **B**: the Rust tools (HEAD) against the new unpatched OCaml, registry
  on, no patched oracle: what a gate would report today. B minus A is the
  fixed upstream bugs (Rust follows the patched oracle).
- **C**: B on the **new** upstream corpus (harness run from the worktree).

| Harness (cases) | A: old vs new OCaml | B: Rust vs new | B only (= fixed UBs) |
|---|---|---|---|
| `integration_compare.sh`, all tools, 15 kinds (264 tests) | 110 FAIL, 154 OK | 139 FAIL, 125 OK | 29 (26 `cflows`, 3 `simulation`) |
| `kasa_cli_compare.sh` (140) | 54 FAIL | 56 FAIL | 2 (UB-107) |
| `kasa_compare.py` integration/examples/cli/fuzz 500 models (4488) | 2623 DIFF, 1857 SAME, 8 SKIP | 2893 DIFF | 266 |
| `examples_compare.sh` KaSim, 2 seeds (284 pairs) | 4 differ, 194 same, 86 skipped | 110 differ, 86 same, 88 skipped | 108, only `trace.json` (Rust writes the DAG's `nodes_by_type`) |
| `kafuzz.py run` KaSim, 500 models (1076 runs; upstream + lockstep) | 280 DIFF runs in 120 models | 459 DIFF runs in 239 models | 125 models (6 A-only models: new OCaml rejects the corpus mutant, skipped in B) |
| `kafuzz.py kasa`, 300 models (600 runs) | 367 DIFF, 224 same | 388 DIFF, 212 same | |
| KaStor, 180 corpus traces × `--none`/`--weak` (360) | 351 SAME, 9 TIMEOUT | 134 DIFF, 217 SAME, 9 TIMEOUT | 134 |
| `kade_compare.py` integration/cli/fuzz 300 models (stopped by the job's 1300 s limit: A 2685, B 2261 fuzz cases) | integ 67 SAME; cli 3 DIFF; fuzz 651 DIFF, 1836 SAME, 198 SKIP | cli 11, fuzz 680 DIFF | (partial) |
| C: `integration_compare.sh` on the upstream corpus (277 tests, 13 new `incremental`) | | 79 FAIL, 198 OK | 29 |

Classes of the A differences (each case counted once):

- **New compiler checks (all tools)**: "Counter should not be tested in the
  rhs of a rule." and "Left hand side/right hand side site mismatch" (the
  second replaces "Site 'z' was not mentionned in the left-hand side." with
  a wider location). Integration: 13 KaSim tests (9 and 4); kafuzz: all 120
  divergent models (108 and 12); KaDE fuzz: 534 and 99 cases (61 and 13
  models). The counter check also fires on rules that only modify a
  counter, sometimes with a location `lines 1-N, characters 0-0`.
- **KaSa stops with an uncaught `Malformed_Decl`** (exit 2, `Fatal error:
  exception ...Malformed_Decl(_)`) on the models those checks reject
  (KaSim prints such errors as messages): kasa_compare 781 cases (examples
  `n_phos_sites_1..10` read with `-syntax 4` as the harness chooses them,
  the TGF `scenario1..4bis` models of KaSa-tool-paper and TCCB2018,
  `minikai_counters`; 11 integration models; 154 fuzz models).
- **KaSa `--debugging-mode` output changed** (new dumps such as `Signature:
  agents info`, removed ones such as `Scan rules!`, `INTENSIONAL
  DESCRIPTION`): kasa_compare 1302 cases, integration 77 of the 97 KaSa
  tests.
- **KaSa default output changed**: a "Non relational properties" section is
  printed, agent-trace node numbers move (`CMSB_paper/sos`), output files
  change; kasa_compare 369 (stdout) + 136 (files); 20 integration KaSa
  tests without `--debugging-mode`. 34 fuzz cases lose the old exception log
  "there should be no dead agent in rhs" (preprocess.ml). `profiling.html`
  has new phases (domain initialisation per rule; 19 kasa_cli cases). The
  KaSa version is now `4.01 (incremental)`. New options:
  `--current-chapter` (Expert), `--rules-in-working-set`, `--remove-rules`,
  `--do-restart-fixpoint-iterations` (Hidden).
- **Upstream fixed a bug the Rust port reproduces** (not in the registry):
  KaDE `--with-symmetries` with `--no-views-domain` stopped on
  `export.ml` line 1261 `Assertion failed` (no Medium contact map); it now
  runs (18 KaDE fuzz cases, about 15 models). The port must follow.
- **KaSim simulation and KaStor are unchanged**: `core/simulation`,
  `runtime`, `cflow`, `odes` (except two lines of `kade_backend.ml`) are not
  touched; KaStor gives 351/351 identical; examples differ only on the new
  working-set example and on `minikai_counters` (rejected).

C (new corpus): 79 FAIL = 29 fixed UBs + 16 KaSim tests (the 13 above and
3 simulation tests of UB fixes) + 37 KaSa tests (fewer than with the old
corpus because upstream removed `--debugging-mode` from most KaSa READMEs and
regenerated their `.ref` files). The 13 `incremental` tests show OK only
because the Rust side has no `KaSaIncremental` and the harness took the
OCaml one.

The new checks, the uncaught `Malformed_Decl`, the `adding init` print and
the counter-check location are candidates for UPSTREAM_BUGS.md triage when
the port starts (reproduce or fix through the known-diff mechanism, as in
the rewrite).

### Porting list (OCaml lines changed in `core/`, `7f8fd869c..9eab3046a`)

| Upstream module | + / − | Rust crate | What |
|---|---|---|---|
| `grammar/` (18 files) | +2127 / −263 | `kappa-grammar` (`parser3/4.rs`, `ast.rs`, `cst.rs`, lexers, `lkappa_compiler.rs`, `counters_compiler.rs`), `kamoha` (`kfiles`) | grammar and AST (working sets, guards in V3, compil JSON), V4 sanity checks, compiler checks, `ast.ml` +980 (printers, `rename_pos_*`) |
| `dataStructures/` | +384 / −5 | `kappa-ds` | `loc.ml` +133 (renaming), `setMap` +82, `jsonUtil`, `logical_formulae`, `tools` |
| `term/`, `siteGraphs/` | +507 / −13 | `kappa-terms`, `kappa-sitegraph` | new `alg_expr_extra.ml` (294), `lKappa`, `primitives`, `model`, `counters_info` |
| `parameters/`, `cli/`, `profiling/` | +231 / −49 | `kappa-params`, `kasim`, `kasa` (`get_option`, `superarg`) | working-set options, `Int_list`/`String_list` arguments, profiling phases |
| `KaSa_rep/frontend` | +2355 / −219 | `kappa-kasa` frontend | new `diff.ml` (947, model patches), positions with `ast_origin`, `list_tokens`, `preprocess`, printers |
| `KaSa_rep/reachability_analysis` (38 files) | +5464 / −2766 | `kappa-reachability` | incremental preprocessing in every domain, `views_domain` (+865/−585), `bdu_static_views`, `parallel_bonds`, `site_across_bonds`, `agents_domain`, `analyzer`, natural-language output |
| `KaSa_rep/abstract_domains` (mvbdu) | +753 / −177 | `kappa-mvbdu`, `kasa-sanity-test` | Boolean parameters in BDDs, new operations, sanity tests |
| `KaSa_rep/export`, `main`, `remanent_state`, `type_interface`, `influence_map` | +3036 / −977 | `kasa`, `kappa-kasa` | `export.ml` +1015, new `KaSaUtil.ml` and `KaSaIncremental.ml` (new binary), `public_data` (working-set elements), KaSaAgent `PATCH` |
| `KaSa_rep/more_datastructures` | +297 / −27 | `kappa-toolset` | `int_storage` (+172), `map_wrapper` |
| `api/`, `agents/` | +290 / −54 | `switchman`, `kamoha`, `kasa` agent | new requests (`secret_project_parse` with chapter, `project_overwrite_ast`, `file_update_ws`, `patch_static_analyser`, `get_working_set_elements`, `enable_or_disable_rule`), `dead_agents` types |
| outside `core/` | gui +467 / −73, kappy +70 | `rust/gui` (egui), kappy wheel | per-rule checkboxes for the incremental analysis, pykappa calls |

Not touched upstream (no port): the KaSim engine, KaStor (`cflow`), KaDE's
ODE back ends, `classical_graphs`, `logging`.

### Recommended order and effort

In units of the rewrite's phases (Phase 2, the grammar front end of about
4k OCaml lines, is one unit; Phase 8, KaSa with 62k lines, was four):

1. **17b, oracle and tooling** (about 0.5): merge `upstream/master` on the
   sync branch (the OCaml side only), keep the lockstep instrumentation,
   rebase the 9 patches (UB-41 shrinks), fix the 8 `dev/oracle`
   executables, rebuild the patched oracle, record the new pending list
   (the A numbers above) in the registry or a "pending port" list so that
   gates fail only on new differences.
2. **17c, grammar, AST and compiler** (about 1.5): regenerate the tables
   with `kappa-yacc`, port the new semantic actions and V4 checks, the AST
   4-tuple and its JSON, `Loc`, the compiler checks (counter in rhs, site
   mismatch), `alg_expr_extra` and the term additions. Every tool depends
   on it; it clears all KaSim/KaDE differences and the kafuzz ones.
3. **17d, KaSa non-incremental output** (about 1.5): frontend positions,
   the reachability domains' refactor, mvbdu, `export`, the default output
   ("Non relational properties", agent traces), debugging dumps, profiling
   phases, options, the KaDE symmetries fix. Gates: kasa_compare,
   kasa_cli, KaSa stage oracles.
4. **17e, incremental KaSa** (about 1.5): `diff.ml`, `KaSaUtil`,
   `KaSaIncremental` (new Rust binary), incremental preprocessing and
   fixpoint restart in the domains, KaSaAgent `PATCH` and working-set
   requests; a new harness for the `incremental` integration kind (13
   tests) and a kafuzz mode with random rule patches.
5. **17f, agents, GUI and kappy** (about 1): switchman/KaMoHa/API
   requests, the egui per-rule checkboxes, kappy.
6. **17g, close** (about 0.5): golden set `b8-v1` (kept on the cluster),
   full gates, S4 re-measure for KaSa, docs.

Total about 6 units. The order follows the dependencies (grammar → terms →
KaSa → agents → GUI); 17c alone already makes KaSim, KaStor and KaDE
equal to upstream again.

### Branch strategy (the user decides)

- **A long-lived `sync-upstream` branch** (from `rust-rewrite`/`main`,
  which are at the same commit): the upstream merge commit first, then the
  ports, with its own gate scripts (new oracle, new patched oracle, new
  golden set) and merged back when green. Pros: `main` stays green and
  releasable against `b7-v1` during the port; the port can be reviewed and
  dropped as a whole; the two oracles stay side by side on the cluster.
  Cons: fixes made on `main` meanwhile must be merged into the branch
  (the OCaml tree only changes there, so conflicts are limited to Rust
  files); two gate setups to maintain for some weeks.
- **Merge upstream into `rust-rewrite` and port in place.** Pros: one
  branch, one gate setup. Cons: from the merge on, the oracle is the new
  upstream and every gate shows the differences above (hundreds of cases)
  until 17c–17e are done; no green release point in between; harder to
  tell a regression from a pending port.

Recommendation: the `sync-upstream` branch, with per-step gates that
compare against the new oracle and a pending list that shrinks with each
step (17b), merged into `main` once the full gate is green and `b8-v1` is
recorded. When later upstream versions arrive, the same branch can be
reused (merge, rebase the patches, port).

## Phase 17b oracle and tooling (17b, 103d94064)

Done in the worktree of the `sync-upstream` branch (from `rust-rewrite`
`233064bf2`). Nothing is committed yet: the staged index is the pure merge,
and the 17b edits below are unstaged, so they can be committed in two
steps (merge first, tooling second).

**Merge.** `git merge --no-commit --no-ff upstream/master` (`9eab3046a`)
merged cleanly, with no conflicts. The only file changed on both sides
since `7f8fd869c` is `kappy/kappa_std.py`. Git combined the rewrite's
binary lookup (`candidate_bin_dirs`, `find_agent_bin`) with upstream's
new methods (`project_parse(force)`, `file_set_current_chapter`,
`update_file`, `analyses_conditionally_dead_rules`, working-set and
enable/disable rule calls). The merged index has 779 files changed,
+87248/−92002. Against `upstream/master`, only the rewrite's own files
differ: `rust/`, `dev/oracle/`, `docs/rust-rewrite/`, the Rust/GUI/kappy
workflows, the kappy packaging, the README, `.ocamlformat-ignore`, and the
lockstep instrumentation in `core/` (`lockstep.ml`, `random_tree.ml`,
`generic_rule_interpreter.ml`, `rule_interpreter.mli`,
`state_interpreter.ml`, `edges.ml`), which upstream did not touch.
Upstream's `ci.yml` (OCaml 4.14.2 only, nightly deploy steps) is taken
as is.

**The 19 `dev/oracle` executables build** (PBS 376074: `dune build
@install` and `@dev/oracle/all @dev/oracle/kade/all`, exit 0). API fixes:

- `kappa_oracle`: `compil_rule` is now a 4-tuple and `init` is
  `(int option * init_statement)`. The JSON output keeps its old format.
- `oracle_kasa_ast` and `oracle_kasa_f2`:
  `Cli_init.get_ast_from_list_of_files` now takes `~current_chapter`,
  `~rules_in_ws` and `~removed_rules` (all `[]`). `agent_position` is now
  `(Loc.t * ast_origin option) list`.
- `oracle_kasa_influence`: the three labels come from the
  `Remanent_parameters` getters.
- `oracle_kasa_f1` and `oracle_kasa_frontend`: the field is renamed
  `from_a_bidirectional_rule`, plus the new rule and init tuples.
- `oracle_kasa_json`: `Export_to_json.get_constraint_list`.
- `oracle_kasa_reachability`: the old copy of KaSa's main is replaced. It
  now runs the new `KaSaUtil.KaSaUtil (Export_to_KaSa)` functor (Get_option,
  init, symmetries, `print_analysis_result`, which returns the state),
  then calls `dump_oracle`. The functor is applied to a local, unsealed
  copy of `Export_to_KaSa`'s structure, because `export_to_KaSa.mli` makes
  the state abstract.

**Patch rebase.** The 9 patches that 17a found failing now apply, and the
full patched oracle builds on the merged tree (`build_patched.sh`,
PBS 376075, 95 patches, exit 0). `known_diffs.py validate` and `selftest`
pass. Every edit keeps the patch line-neutral where `__POS__` follows,
except UB-144 (`kfiles.ml` has no `__POS__`).

| UB | Result |
|---|---|
| UB-41 | Upstream fixed the `blit`/`sub` bounds. Only the `size < 0` guard and the `Array.sub` of length `size + 1` remain, plus the UB-42..45 hunks. |
| UB-46 | `Set.minus` hunk moved to the new line 349 of `dynamic_contact_map_domain.ml`. |
| UB-105 | The 4 `filter_influence_high` hunks were re-applied with the new indentation (34/34 hunks, the quark part 23/23). |
| UB-115 | The `site_covering_classes` part is fixed upstream. The `aux error tl potential_supersets` fix and the dump through `Loggers` remain. |
| UB-120 | Hunk moved to line 1309 (`site_type'_y`). |
| UB-128 | Only the `KaSaUtil.ml` state threading of the backdoor remains. The `agents_domain` hunk (UB-126) and the `parallel_bonds_domain` hunk (UB-131) are fixed upstream and were dropped. The old second `parallel_bonds` hunk would now be wrong, and the oracle hunk is gone. |
| UB-133 | Fixed upstream by `38ade7404` (`smash_map` no longer logs the stale error). The patch is deleted and `oracle_patch` is removed from `UB-133.json`. **Correction to 17a**, which had listed it as not fixed. |
| UB-144 | `check_slot` put with `catalog.ast := Empty`. |
| UB-154 | Ported to the new parallel-bonds domain: the values are now mvbdus over the first variable, so the fix goes through `add_first_variable_to_mvbdu`. The UB-130 hunk stays (still not fixed upstream). |

The fuzz-applied patches (UB-3, UB-121, UB-129, UB-134) were read and
are correct. The registry entries and UPSTREAM_BUGS.md carry a
"(17b, 103d94064)" status for UB-41, 115, 126, 128, 130, 131, 133 and
154.

### Expected differences (17b)

The Rust port stays at the base version until 17c–17f, so every gate run
against the new oracle shows differences. `dev/oracle/sync_expected/`
lists them:

- `HARNESS.tsv` has one `CASE<TAB>CLASS` line per expected difference.
- `counts.tsv` is for harnesses whose case names change between runs
  (fuzz and recorded sessions). Each line is `HARNESS<TAB>MAX<TAB>CLASS`.
- `check.py OUT` reads a gate run's output directory and prints, per
  harness, "expected diff / unexpected diff / now same". It exits 1 on
  any unexpected difference.
  - `--record` writes the lists from a run, using the heuristics in
    `classify.py`.
  - `--prune` drops the cases that now agree.
- Each port step must keep "unexpected diff 0" and prune the cases it
  fixes. 17g is done when the lists are empty.
- `gates.sh` runs the whole gate on PBS: part A builds, then the scripts
  in `gate/` run (B1 cargo tests, B2 `oracle_influence`, C1 integration,
  kasa cli, kade and upstream `.ref`, C2 kasa agent, lockstep against a
  reference re-recorded with the new patched KaSim, kamoha and agents
  cli, C3 the agent stack and switchman). It then runs `check.py`.
  Settings: `SYNC_V`, `KNOWN_DIFFS_PATCHED_BIN`, `CARGO_TARGET_DIR`,
  `KARS_PYTHON` (`KAPPY_PYTHON` before Phase 18, still read) and
  `SYNC_HOSTS`.

Classes and the step expected to remove them:

| Class | Step | Cases (17b run) |
|---|---|---|
| grammar (new AST/JSON, V4 sanity checks, working sets, lexer) | 17c | 5896 |
| compiler-checks (counter tested in rhs, lhs/rhs site and agent mismatch, mod-component check) | 17c | 724 |
| kasa-malformed-decl | 17c | 20 |
| line-shifts (`__POS__` lines of moved upstream modules) | 17c–17d | 6 |
| data-structures (`int_storage`, `graphs`) | 17c–17d | 8 |
| kasa-output | 17d | 73 |
| kasa-stage (sanity, reachability, frontend, influence oracles) | 17d | 4 |
| kade-upstream-fix | 17d | 15 |
| agents (kamoha `ProjectParse` force, switchman, kappy) | 17f | 4950 |
| new-corpus | 17g | 1 |

Most of the count is in the agents and grammar classes: 3467 kamoha
cases, 1413 switchman cases, 1489 kasa-agent streams and 430 direct-agent
streams. The Rust agents cannot read the new AST JSON. The 724
compiler-checks cases are mostly kade (668 cases, where the new compiler
rejects models that Rust still accepts).

Gate run on the merged tree with the current Rust code (all on PBS):

- build: 376076 (release, clippy 0 warnings, 127 test executables).
- B1: 376080 (291 passed, 43 failed, all listed).
- B2: 376081 (`oracle_influence` timed out, exit 124, listed as
  kasa-stage).
- C1: 376082 (integ 145/14, integ_all 228/49, kasa cli 84/56, kade
  1936 SAME / 684 DIFF / 69 KNOWN, upstream `.ref` 277/0).
- C2: 376087, with the lockstep compare rerun as 376091 (49 OK,
  8 DIVERGED, all counters models).
- C3: 376084.
- The final `check.py` run (376118) reports **expected diff 11697,
  unexpected diff 0**. `validate` and `selftest` pass.

Findings for later steps:

- The new OCaml V3 lexer raises `Invalid_argument` (index out of bounds)
  in `oracle_lexer`. This is a candidate upstream bug for 17c triage.
- The new OCaml KaSaAgent reports an uncaught `Exit` at `preprocess.ml`
  line 1370 and a `SetMap` "already elt" on some INIT streams. Patched and
  unpatched builds behave the same way (probe 376114), so this comes from
  upstream, not from the patches.
- The `compare_ocaml` KaStor mutant 38 segfaults in the old OCaml too
  (probe 376090). The new upstream corpus only changed which trace gets
  mutated.

## Phase 17c grammar, AST and compiler (17c, 856303c8f)

Ported from upstream `9eab3046a` into the Rust crates (worktree
runs/17/sync, branch `sync-upstream`):

- **Grammars.** `kappaParser.mly` and `kparser4.mly` copied from
  `core/grammar`; `tables3.rs`, `tables4.rs`, `tokens3.rs`, `tokens4.rs`
  regenerated by `kappa-yacc` (PBS 376133; syntax 3 gains `GUARD_PARAM`,
  `SHARP_OP_BRA`, `OP_BRA`, `CL_BRA`, `CONFLICT`, `WORKING_SET`,
  `SEQUENTIAL_BOND`; syntax 4 loses `IF`). The syntax-3 lexer has the new
  tokens `[`, `]`, `#[` and directives (`lexer3.rs`).
- **Syntax 3** (`parser3.rs`): guards (`[...]` before a rule or `%init`),
  `%guard_param`, `%conflict`, `%sequential_bond`, `%working_set` blocks
  (with the `adding init` print, UB-159). `driver::compile3` is
  `KappaLexer.compile` (rules and inits parsed into an empty list, then
  `Cst.compute_ws_values`).
- **Syntax 4** (`parser4.rs`, new `v4_checks.rs`): the sanity checks of the
  `kparser4.mly` header (agent signatures, interfaces, lhs/rhs agreement,
  bidirectional rules, binding labels, counters, perturbations), run by the
  `model` action; their `Malformed_Decl` escapes the parse
  (`ParseOutcome::MalformedDecl`, KaSim prints it after `Parsing m.ka...`,
  KaSa dies, UB-158).
- **AST** (`ast.rs`, `cst.rs`): rules are `(working-set id, label, guard,
  rule)`, inits `(working-set id, init)`, the compil has
  `working_set_values` and `nr_working_set_params`; the AST JSON has the
  new shape (14 fields, rules as `first`..`fourth`, inits as pairs) both
  ways, with OCaml's evaluation order for the reader's errors.
  `Cst.append_to_ast_compil ~all_rules_in_ws ~rules_in_ws` and
  `compute_ws_values`: inits are numbered first, then rules; rules and
  inits of a later file come after the earlier files' (other lists are
  still prepended). `Cli_init.get_ast_from_list_of_files ~current_chapter
  ~rules_in_ws ~removed_rules` (`driver::get_ast_from_list_of_files`,
  with `remove_rules`).
- **Compiler and consumers**: `lkappa_compiler`, `counters_compiler`,
  `eval`, `Model.ast_rules` (4-tuples; `to_yojson` unchanged), KaSa
  frontend (`prepreprocess`, `preprocess`, `list_tokens`: the working-set
  id is carried, not used yet: 17d/17e), symmetries, KaDE, KaSim, KaMoHa
  (`append_to_ast_compil` with no working set; the Current/Patched files
  are 17f).
- **Not ported here:** the `rename_pos`/`diff_pos`/`fold_pos` helpers of
  `alg_expr_extra`, `lKappa`, `primitives`, `counters_info`, `user_graph`,
  `contact_map`, `logical_formulae` (only used by incremental KaSa,
  `diff.ml`: 17e); `kfiles.ml`/`kamoha_mpi.ml` (17f).
- **Oracle** (`dev/oracle`): the token-name tables of `kappa_oracle.ml`
  were out of date (syntax 4 lost `IF`, syntax 3 gained 7 tokens); this,
  not upstream, was the 17b "V3 lexer `Invalid_argument`". The syntax-3
  paths of `kappa_oracle.ml` and `oracle_trace.ml` now do what
  `KappaLexer.compile` does, with stdout sent to /dev/null during the
  parse (`adding init`, UB-159); `parse` answers `malformed_decl`. The
  unpatched and patched oracles were rebuilt (PBS 376152,
  runs/17/c/patched-17c).
- **Upstream bugs** (UPSTREAM_BUGS.md, reproduced, not fixed, not reported):
  UB-157 (High: the syntax-4 checks reject every counter value of a
  `%init`, observable, perturbation mixture or rule right-hand side, so
  counter models no longer load), UB-158 (KaSa's uncaught
  `Malformed_Decl`), UB-159 (`adding init`), UB-160 (checks located at the
  whole file, `lines 1-N, characters 0-0`). The Rust tests of the counter
  compiler (UB-11, UB-12, UB-150, UB-102, UB-118) now go through
  `driver::parse_files_unchecked` / `pipeline::compile_ast` (the
  unchecked AST that agents receive) or syntax 3; the UB-125 model was
  rewritten without counter values outside rule left-hand sides; the
  lockstep tier-A test accepts that both KaSims reject the 9 counter
  models (`REJECTED`).
- Syntax 3: in a `%working_set` block the label of a rule is located at
  the `%working_set:` token (OCaml evaluates `rhs_pos 1` inside the
  closure, when the block's line is reduced); reproduced.
- Line shifts of core modules (`__POS__`): `setMap.ml` 1360 -> 1420,
  `storyProfiling.ml` 304/347/359/369 -> 336/379/391/403 (Rust
  `map_wrapper.rs`, `story_profiling.rs`); `close_event`'s depth-1 warning
  now names the step kind ("... when closing the event %s"), ported; the
  other line shifts are KaSa modules (17d).
- Test corpus: upstream has 110 KaSim invocations naming `.ka` files in
  `tests/integration` (111 before): the floors of `oracle_parse`,
  `oracle_compile` and `oracle_lkappa_compiler` follow.
- `dev/oracle/sync_expected/gates.sh` passed no settings to its PBS jobs
  (`qrun.sh` does not export the environment); they are now on the job's
  command line.

### Gates (17c)

All on PBS, settings `SYNC_V=runs/17/c/gates/outN`,
`KNOWN_DIFFS_PATCHED_BIN=runs/17/c/patched-17c/bin`,
`CARGO_TARGET_DIR=runs/17/c/target`:

- Run 1 (build 376173; testsA 376176, testsB 376177, rest1 376178,
  rest2 376179, rest3 376180; check 376228, prune 376235): expected diff
  6055, **unexpected diff 0**, now same 5642 (pruned). integ 159/0 (17b
  145/14), every agent_direct, agent_kappy, agent_astfuzz (3953),
  agent_malformed, lockstep, kade_compare compiler-checks case now same.
- Run 2 (build 376242; 376245-376249; check 376265, prune 376287), after
  the working-set label location, the engine-trace test, the
  invocation floors and the lockstep `REJECTED` list: expected diff
  6049, **unexpected diff 0**; the grammar, compiler-checks and
  kasa-malformed-decl classes are empty.
- Run 3 (build 376288; 376289-376293; check 376420) after the
  `setMap.ml`/`storyProfiling.ml` line shifts; the storyProfiling message
  change was checked by `oracle_params` alone (376419: 6/6).
- Run 4, final sources (build 376421: release, clippy 0 warnings, test
  build; testsA 376422, testsB 376423, rest1 376424, rest2 376425, rest3
  376426; check 376436, prune 376485): expected diff 6047, **unexpected
  diff 0**, now same 0 after pruning; `oracle_params::profiling_vs_oracle`
  (line-shifts) now same. `compare_ocaml::malformed_traces_match`
  (new-corpus) passed in this run but failed in run 3 (1 of 40 runs, the
  intermittent KaStor mutant crash), so its entry is kept with a comment.
  integ_all 252/25, kasa-cli 91/49, kade_compare fuzz 15 (kade-upstream-fix).
- Main workspace on the final sources (376414): `cargo clippy --workspace
  --all-targets -- -D warnings` clean, wasm32 clippy of the 14 engine
  crates clean, `KAPPA_ORACLE=none cargo test --workspace` 336 passed,
  1 failed (`sanity_test_expected`, listed as kasa-stage since 17b: the
  new upstream `sanity_test.expected`), 2 ignored; GUI workspace clippy
  clean (376233); agent_astfuzz rerun on the final KaSimAgent 2000/2000
  and 2000/2000 (376232).
- Reclassified, not 17c: the 1022 kasa_agent streams left (KaSaAgent
  export/influence-map answers once the new AST JSON is read) and
  `c8d-sym-dangling` (upstream `export.ml` `compute_env_init` now catches
  the KaSim compilation's exception) go to kasa-output (17d). The
  data-structures (`int_storage`, `graphs`) and the remaining line-shifts
  (`map_wrapper.ml`, `misc_sa.ml`, mvbdu) entries are KaSa modules (17d).

| Class | Step | 17b run | after 17c |
|---|---|---|---|
| grammar | 17c | 5896 | 0 |
| compiler-checks | 17c | 724 | 0 |
| kasa-malformed-decl | 17c | 20 | 0 |
| line-shifts | 17c–17d | 6 | 5 |
| data-structures | 17c–17d | 8 | 8 |
| kasa-output | 17d | 73 | 1096 |
| kasa-stage | 17d | 4 | 4 |
| kade-upstream-fix | 17d | 15 | 15 |
| agents | 17f | 4950 | 4919 |
| new-corpus | 17g | 1 | 1 |

## Phase 17d KaSa, non-incremental part (17d, 03f5753b6)

Worktree runs/17/sync (branch sync-upstream), patched oracle
runs/17/d/patched-17d (PBS 376498, rebuilt with the final UB-157 patch in
376544; `validate` and `selftest` OK).

- **UB-157 fixed** through the known-diff mechanism: `UB-157.patch`
  (kparser4.mly, 3 lines for 3, line-neutral), `UB-157.json` (strict,
  `patched_kasa`, KaDE hook `UB-157.py`); Rust `v4_checks.rs`
  (`check_interface_rhs` without the counter check, `check_interface_both`
  ignores the counters that only one side mentions, unless it is an rhs
  test). Justification in UPSTREAM_BUGS.md, UB-157. The 17c test
  workarounds are reverted; `lockstep_tier_a.rs` compares the counter tests
  against the patched oracle (only `compiler/site_twice_in_agent` is
  rejected by both).
- **Data structures**: `int_storage.ml` (`create` with `size < -1`,
  `init_key`/`compare_key`, `Quick_key_list.fold` skips the keys below the
  start key, i.e. negative keys; line numbers), `map_wrapper.ml` line.
  `fold_two_steps` and `rename_pos` (incremental only) are not ported.
- **Mvbdu**: the Boolean settings of `mvbdu_core.ml` (variables
  >= 100000 are Boolean guards; `compress_node` reductions Remove,
  Guard_ub, Guard_lb), `generic_zeroary` compresses, `monotonicaly_rename`
  keeps the guard variables, `keep_false_and_remove` and
  `definitely_remove` (the `Optimize_internalized` one is
  `project_abstract_away`, as upstream), memo tables and `print_memo`
  entry; the new sanity tests Mvbdu.002–006 (renumbering 007–123).
- **export.ml**: the line numbers; `compute_env_init` catches the KaSim
  compilation's exception (warning at line 264, `c8d-sym-dangling`);
  `get_intermediary_internal_contact_map`, dead rules / conditionally dead
  rules / separating transitions / dead agents / conditionally dead agents:
  a UI warning ("Reachability analysis has not filled ...") and an empty
  default instead of `assert false` (kade-upstream-fix); the separating
  transitions no longer re-run the analysis; the influence-map node
  lookups warn "there is no node in the influence map yet" when the model
  has no rule and no variable.
- **CLI**: version `4.01 (incremental)` (date `<2016.04.03`), the options
  `--do-restart-fixpoint-iterations`, `--rules-in-working-set`,
  `--current-chapter`, `--remove-rules` (Superarg `Int_list`,
  `String_list`), parsed and stored only: the incremental engine is 17e.

### Not ported in 17d (remaining)

The rest of the KaSa changes of 9eab3046a (about 12.7k changed lines) is
intertwined with the working sets and the Boolean guard parameters that
upstream threads through every abstract domain, so it is left for a later
step, with 17e:

- `views_domain.ml` (+865/−585) and `analyzer.ml`: the new fixpoint
  printing (the "Non relational properties" section,
  `print_result_fixpoint_aux`, the results without working-set
  variables), the agent-trace numbering, the `--debugging-mode` dumps and
  the profiling phases; `bdu_static_views`, `parallel_bonds`,
  `site_across_bonds_domain`, `agents_domain`, `rules_domain`,
  `covering_classes_main`, `common_static`, `communication`,
  `counters_domain` (guard parameters);
- `cckappa_sig.ml` / `ckappa_sig.ml` working-set ids
  (`working_set_id_of_rule_id`: the `rule_id N does not exist` warnings of
  the influence map, e.g. `influence_map/test_empty`), `diff.ml`,
  `KaSaUtil.ml`, `KaSaIncremental.ml`, `list_tokens.ml`, `preprocess.ml`;
- `translation_in_natural_language.ml`, `algebraic_construction.ml`,
  `export_to_json.ml`, `export_to_KaSa.ml`, `public_data.ml`,
  `remanent_state.ml` (new fields);
- hence the kasa-output class (the 1022 kasa_agent streams, the KaSa
  integration and kasa-cli cases) and the stage tests `oracle_frontend`,
  `oracle_reachability`, `oracle_influence`.

### Gates (17d)

All on PBS, settings `SYNC_V=runs/17/d/gates/outN`,
`KNOWN_DIFFS_PATCHED_BIN=runs/17/d/patched-17d/bin`,
`CARGO_TARGET_DIR=runs/17/c/target` (driver runs/17/d/scripts/gates2.sh:
each part goes to a batch node with enough free cores, else maggard
n098/n100):

- Run 1 (build 376554; testsA 376578, testsB 376579, rest1 376580, rest2
  376581, rest3 376582; check 376662, prune 376664): expected diff 5411,
  now same 638 (pruned), unexpected diff 8, all handled before run 2:
  `ub_b5_toolset::ub41_*` (upstream `create` now accepts size -1: test
  updated), `oracle_engine::engine4_*` (the unpatched oracle stops one
  step earlier on a counter model: the test uses the patched oracle, else
  skips that step), integ_all `kasa_preprocessing/counters`
  (`bdu_static_views.ml` line numbers remapped), and 5 kasa-cli counter
  models (`b4-ub102-dbg`, `b4-ub118`, `b4-ub125`, `b4-ub129-dbg`,
  `b4-ub149`) that both parsers rejected in 17c and the fixed one now
  reaches: their KaSa output is the unported part (kasa-output). Also
  kade_compare `fuzz-00083-oct-symnodom`, listed as kasa-output: a
  guarded `%init` and rule with counters, now parsed, on which the base
  Rust reachability analysis (guards not threaded through the domains)
  does not terminate while upstream does (stack: `views_domain`
  `update_state_of_guard_parameters` / counters `mat_inter`); the
  same model without guards gives identical ODEs.
- Run 2, final sources (build 376666: release, clippy 0 warnings, test
  build; testsA 376670, testsB 376671, rest1 376672, rest2 376673, rest3
  376674; check 376742): expected diff 5416, **unexpected diff 0**, now
  same 0. integ 159/0, integ_all 252/25, kasa-cli 88/52, kade_compare cli
  SAME 123, fuzz SAME 1764 DIFF 1 (listed), kasa agent SAME 1058 DIFF 487,
  lockstep 57/57, agents cli 81/82 + 1 known, agent stack direct 446/446,
  malformed 540/540, astfuzz 2000/2000 x2.
- Workspace on the final sources (376691): `cargo clippy --workspace
  --all-targets -- -D warnings` clean, wasm32 clippy of the 14 engine
  crates clean, `KAPPA_ORACLE=none cargo test --workspace` 337 passed,
  0 failed, 2 ignored; GUI workspace clippy clean (376693).

| Class | Step | after 17c | after 17d |
|---|---|---|---|
| line-shifts | 17c–17d | 5 | 0 |
| data-structures | 17c–17d | 8 | 0 |
| kasa-output | 17d | 1096 | 565 |
| kasa-stage | 17d | 4 | 3 |
| kade-upstream-fix | 17d | 15 | 0 |
| agents | 17f | 4919 | 4847 |
| new-corpus | 17g | 1 | 1 |

kasa-output 565 = kasa_agent 487, kasa-cli 52, integ_all 25, kade_compare
1; kasa-stage 3 = `oracle_frontend`, `oracle_reachability`,
`oracle_influence` (timeout).

## Phase 17d part 2: the KaSa guard and working-set port (17d2, 60f38573f)

The non-incremental part of the "Not ported in 17d" list above. The
incremental engine (`KaSaIncremental.ml`, `PATCH`, `RULE_ENABLE_OR_DISABLE`,
`WORKING_SET_ELEMENTS`, `Diff.summarize_from_ast`) stays for 17e; the
ported code keeps the working-set valuations and the enable / disable
predicates in the places where 17e will plug them in.

- **The KaDE/KaSa hang on fuzz-00083** (`min.ka`, a guarded `%init` and
  rule with counters): `agents_domain` `add_event_list` now emits an event
  only when `or(old, guard)` differs from `old`, as upstream; the fixpoint
  terminates (0.02 s, PBS 376847) and every variant of the case matches
  OCaml. kade_compare `fuzz-00083-oct-symnodom` is now same.
- **Guard parameters through the reachability domains**: `views_domain`
  (guarded state lists, `glb_list_with_and`, the "Non relational
  properties" printing, the results without working-set variables, the
  `--debugging-mode` dumps), `agents_domain`, `rules_domain`,
  `communication` (guarded `StateList`), `parallel_bonds*`,
  `site_across_bonds_domain*`, `covering_classes_main`, `counters_domain*`,
  `side_effects_domain` (`(agent, site, (state, mvbdu))` targets),
  `bdu_static_views` (the potential side-effect mvbdus are built once, in
  `scan_rule_set`, before any rule: the hash-consing order, hence the node
  ids of the `--debugging-mode` dumps, now match), `analyzer_headers`
  (global working-set mvbdu, the `*_without_working_set_vars`
  abstraction), `analyzer` main (profiling phases "Domains
  initialization", "Initial state i", "Compute fixpoint of reachability
  analysis", "Print result of reachability analysis", "Compute dynamic
  table"; the new `StepKind`s), `translation_in_natural_language`,
  `agent_trace`; the restriction mvbdu and the `*_for_guards` helpers are
  gone, as upstream.
- **Frontend**: working-set ids (`@rule-<ws>` guards added to the rules and
  inits in `prepreprocess`, `working_set_valuations` in `preprocess`,
  `rule_is_enabled_in_current_working_set`,
  `rule_is_permanently_disabled_in_current_working_set`, `AstOrigin` of the
  agents), `handler` / `print_handler` (agents dump), `list_tokens`,
  `print_cckappa`, renames `get_constraint_list` /
  `get_internal_constraint_list`.
- **Influence map**: `filter_influence_high` drops the influences whose
  rules are disabled in the working set (`rule_id N does not exist`
  warnings and the Int_storage prints when an id is a variable).
- **Export**: `compute_reachability_result` keeps main's error log (the
  export's own warnings are dropped, as upstream) and takes the analysis'
  bdu handler; `compute_compilation` logs "Ill-formed model" (export.ml
  line 317) with the parse exception (`Malformed_Decl` printed as
  `msg ^ Loc.to_string pos`, the new `stringlist_of_exception` case:
  `Exn::MalformedDecl`) and raises it again; `export_to_json`: no default
  origin and an empty local influence map for a model without rules and
  variables; the conditionally dead agents give their rule ids as
  `{"rule_id": n}` (`Ckappa_sig.rule_id_to_json`).
- **Public data / remanent state**: agent positions with their
  `ast_origin`, the new state fields.
- **Positions**: every warning position remapped to the 9eab3046a
  `__POS__` lines (tools `runs/17/d2/tools/posmap.py`, `stale.py`,
  `stale2.py`, `ambig.py`).
- **Upstream bugs** (UPSTREAM_BUGS.md, not reported upstream): UB-161
  (Low, fixed in Rust through `UB-161.patch`, line-neutral: the new
  `Misc_sa.inter_list_with_and` returns a decreasing list, the bug of
  UB-51 again); UB-162 (Medium, reproduced: `build_bdu_test_pattern`
  without `modified_agents`); UB-163 (Low, reproduced: the fixpoint loop
  stops at a permanently disabled rule); UB-164 (Low, reproduced: the
  parallel-bonds closure conjoins its entries, scc4). Tests pinned to the
  upstream behaviour: `ub154_parallel_bonds.rs` (UB-164), `ub_b4_kasa.rs`
  (the common_static error is no longer logged).
- Patched oracle: `runs/17/d2/patched-17d2/bin` (PBS 376860; 97 patches
  with UB-161; validate and selftest OK).

### Gates (17d2)

Settings as 17d with `SYNC_V=runs/17/d2/gates/outN`,
`KNOWN_DIFFS_PATCHED_BIN=runs/17/d2/patched-17d2/bin` (driver
`runs/17/d2/scripts/gates2.sh`):

- Run 1 (build 376850; parts 376855–376859): 19 unexpected, all handled
  (the ws guards of `prepreprocess`, the export's dropped warnings, the
  influence-map working-set filter, the two pinned tests, the strays of the
  new UB-161 files).
- Run 2 (build 376899; testsA 376902, testsB 376903, rest1 376904, rest2
  376905, rest3 376906): expected diff 4994, **unexpected 0**, now same
  422; kasa-output 144 (kasa_agent 142, kasa_cli 2), kasa-stage 2.
- Run 3 (build 377015; testsA 377017, testsB 377018, rest1 377019, rest2
  377020, rest3 377021): **unexpected 0**; kasa_agent 487/487 now same,
  integ_all 25/25, kade_compare 1/1, `oracle_frontend` and
  `oracle_reachability` pass; left: kasa_cli `debug-safe`, `cm-safe` (the
  `Malformed_Decl` text of the "Ill-formed model" warning, fixed after
  run 3) and `oracle_influence` (timeout).
- Run 4, final sources (build 377094: release, clippy 0 warnings, test
  build; testsA 377123, testsB 377118 (4 h timeout instead of 3300 s,
  `runs/17/d2/scripts/inflong.sh`), rest1 377119, rest2 377120, rest3
  377108): expected diff 4812 (agents only), **unexpected diff 0**, now
  same 604. integ 159/0, integ_all 277/0, kasa-cli 140/0, kade_compare
  integration SAME 67, cli SAME 123, fuzz SAME 1764 DIFF 0, kasa agent
  SAME 1545 DIFF 0, lockstep 57/57, agents cli 80/82 + 2 known, agent
  stack direct 446/446, malformed 540/540, astfuzz 2000/2000 x2, cargo
  test binaries 335 passed. `oracle_influence` timed out at 14000 s
  in the OCaml oracle on `n_phos_sites_10` variant 0 (model set 275); split
  over 26 jobs instead (KAPPA_KASA_SHARD i/8 x KAPPA_KASA_VARIANTS,
  `runs/17/d2/scripts/infshard.sh`, PBS 377168–377179 and 377275–377288,
  coverage `infcover.py`; the model sets that timed-out shard jobs never
  reached: PBS 377370–377372, `runs/17/d2/probe/infrest/`): no failure;
  every model set passes, every variant, except `n_phos_sites_10` (not
  finished in 14000 s for any variant: the OCaml oracle alone takes more
  than 3.5 h per variant). Pruned with `check.py
  --prune` (603 entries): left kasa-stage 1 (`oracle_influence::<exit
  124>`) and agents 4812.
- Workspace on the final sources (377110): `cargo clippy --workspace
  --all-targets -- -D warnings` clean, wasm32 clippy of the 14 engine
  crates clean, `KAPPA_ORACLE=none cargo test --workspace` 337 passed,
  0 failed, 2 ignored; GUI workspace clippy clean (377137, after
  `rust/gui/core` was adapted to the `(Loc, ast_origin option)` agent
  positions).

| Class | Step | after 17d | after 17d2 |
|---|---|---|---|
| kasa-output | 17d–17d2 | 565 | 0 |
| kasa-stage | 17d–17d2 | 3 | 1 |
| agents | 17f | 4847 | 4812 |
| new-corpus | 17g | 1 | 0 |

`oracle_influence` still times out, for a reason outside the port:
since 9eab3046a the syntax-4 parser rejects the
`examples/benchmarks/CMSB2017-KaDe-tool-paper/n_phos_sites/*.ka` models
(`Malformed_Decl`, OCaml and Rust alike; before, they parsed with every
rule "missaligned" and ignored, PBS 377011), so the test falls back to
syntax 3 and analyses the real models (12k rules for `n_phos_sites_10`).
Plain KaSa on `n_phos_sites_10 -syntax V3` takes 305 s and 20 GB in
patched OCaml, 164 s and 13.7 GB in Rust (PBS 377162, 377161); the
`oracle_kasa_influence` request (every stage, local maps) takes more than
3.5 h per variant on the OCaml side. Also new in the example corpus: the
`incremental-KaSa` benchmarks (korkut, wnt), about 1 h per model set. The
test needs a model list without the largest `n_phos_sites` cases, not a
code change.

Performance (S4 cases of KaSa, KaDE, KaMoHa and KaSaAgent; Rust before
the sync, `runs/11/s4b/bin-rust` at fa24e7da9, against Rust after 17d2,
interleaved, 5 runs each, one 16-core job, PBS 377025,
`runs/17/d2/s4k/`): KaDE `n_phos_sites_10` 2.40 → 2.41 s, with
symmetries 19.53 → 19.47 s, KaSaAgent INIT + contact map + dead rules
18.82 → 18.71 s, KaSa `big_1 -syntax 3` 2.05 → 2.03 s, symmetries
unchanged, peak memory within 1%; KaSa reachability on TGF_21 0.82 →
0.40 s (the 9eab3046a algorithm; patched OCaml 0.68 s, same output,
PBS 377036). The `n_phos_sites_9`/`_10` KaSa rows and KaMoHa
`ProjectParse` are faster only because the models no longer parse as
syntax 4 (above).

## Phase 17e incremental KaSa, enable / disable part (17e, 946ba9bdf)

- **`KaSaIncremental`** (Rust binary of the `kasa` crate,
  `rust/crates/kasa/src/incremental.rs`, `incremental_main.rs`;
  `KaSaIncremental.ml`, `KaSaUtil.ml` and the enable / disable path of
  `export.ml`): the same command line as `KaSa` (with
  `--do-restart-fixpoint-iterations`, `--rules-in-working-set`,
  `--current-chapter`, `--remove-rules` now passed to the compilation, as
  `compute_compilation` does), the command loop (prompt, `help`, `print
  rules`, `print ws`, `print result`, `output contact map` / `influence
  map`, `enable` / `disable` of indexes or quoted labels, `quit`, end of
  input; the parse-error warning at `KaSaIncremental.ml` line 248),
  `toggle_working_set_boolean_parameters_in_compilation` (the "Index out of
  bounds" warning at line 2349, permanent disabling), the label lookup
  (warnings at lines 2447, 2455, 2459), the reset of the memoised results
  and the new analysis. `Analyzer::enable_or_disable_rule`
  (`kappa-reachability`): the working-set mvbdu recomputed from the new
  valuations, then the fixpoint resumed (`StepKind`
  `Enable_or_disable_rule`). The domains' "current working set" caches of
  OCaml are not needed (the Rust domains recompute it from the shared
  static information).
- **KaSaAgent**: `INIT` computes the compilation as upstream's
  `summarize_from_ast` does; `WORKING_SET_ELEMENTS` and
  `RULE_ENABLE_OR_DISABLE`. `PATCH` answers "not ported yet".
- **Not ported (remaining for 17e; ported in 17e2, see "Phase 17e part 2" (17e2, 7110648d3))**: model patches, i.e. `update file`
  of `KaSaIncremental` and the agent's `PATCH`: `diff.ml` (summaries, diff,
  `cut`, `fuse`, `get_new_indexs`, `update_ast`), the `rename_pos` /
  `remove_pos` helpers of the AST and of the remanent state,
  `List_tokens.scan_incremental_compil`, permanent removal
  (`mvbdu_definitely_remove`, `remove_rule_list`), the `?patch` path of
  `Analyzer.main` and of every domain (28 OCaml files carry it), the
  `is_a_patch` compilation and the patch debugging dumps. The Rust binary
  stops on `update file` with `KaSaIncremental (Rust): "update file" is
  not ported yet` (exit 2). 12 of the 13 upstream `incremental`
  integration tests use it; they are listed as expected (class
  `incremental`) in `sync_expected/integ_all.tsv` and `kasa_incr.tsv`.
- **Harness** `dev/oracle/kasa_incremental_compare.py` (gate part C1,
  harness `kasa_incr` of `check.py`): the 13 upstream `incremental`
  tests, plus random command scripts (enable / disable of indexes, lists,
  labels, unknown and malformed ones, the print and output commands, help,
  empty and unknown lines) on every `.ka` of `examples/` and
  `tests/integration/` under 20 kB (three scripts per model: own working
  sets, `--current-chapter`, `--rules-in-working-set` with random indexes)
  and on 150 kafuzz models (`--current-chapter`), with extra options in
  turn (reachability verbosity, `--debugging-mode`, contact / influence
  map accuracy); stdout, stderr, exit code and output files compared
  byte for byte. `kasa_agent_diff.py` streams now contain the two new
  requests. `integration_compare.sh` in gate part C1 runs the Rust
  `KaSaIncremental` in `integ-kade`.
- Upstream bugs: none new.
- Patched oracle: `runs/17/e/patched-17e/bin` (PBS 377353:
  `build_patched.sh` now builds `KaSaIncremental` too and `patched_bin.sh`
  substitutes it with the patched KaSa; validate and selftest OK).
- **`oracle_influence`**: the model sets of the `SLOW` list
  (`n_phos_sites_6` to `_10`, the `incremental-KaSa` korkut and wnt
  models) are skipped unless `KAPPA_SLOW_INFLUENCE` is set; they are
  checked before merging into `main` with
  `dev/oracle/sync_expected/slow_influence.sh` (TESTING.md, part B).
  Outcome of the 17d2 shard runs (PBS 377168–377179, 377275–377288,
  377370–377372): every model set and variant passes with no difference
  except `n_phos_sites_10`, which timed out at 14000 s in all five variants
  (the OCaml oracle request alone takes more than 3.5 h);
  `slow_influence.sh` gives each slow job 40000 s.

### Gates (17e)

Settings as 17d2 with `SYNC_V=runs/17/e/gates/out1`,
`KNOWN_DIFFS_PATCHED_BIN=runs/17/e/patched-17e/bin`,
`CARGO_TARGET_DIR=runs/17/e/target` (driver `runs/17/e/scripts/gates.sh`):

- Run 1 (build 377373: release, clippy 0 warnings, test build; testsA
  377374, testsB 377375 with the regular 3300 s timeout, rest1 377376,
  rest2 377377, rest3 377378): expected diff 4837 (agents 4812,
  incremental 24, new-corpus 1), **unexpected diff 0**, now same 1
  (`oracle_influence::<exit 124>`: the test passes in 2418 s without the
  slow sets; pruned, kasa-stage is empty). integ 159/0, integ_all 265/12
  (the 12 `update file` tests), kasa-cli 140/0, kasa_incr 1345 cases:
  1330 OK, 12 FAIL (the same tests), 3 SKIP (OCaml timeouts on kafuzz
  models); kasa agent SAME 1545 DIFF 0 (with the working-set requests),
  kade_compare OK, lockstep all OK, agents cli 81/82 + 1 known, agent
  stack direct 446/446, malformed 540/540, astfuzz 2000/2000 x2, upstream
  .ref 277/0, `fuzz_regressions` 20/20; cargo test binaries 334 passed,
  1 failed: `compare_ocaml::malformed_traces_match` (KaStor mutant 38: the
  OCaml KaStor dumps core, the intermittent new-corpus case of 17c; the
  17d2 prune had dropped its entry after a run where it passed, so it is
  listed again).
- `kasa_incremental_compare.py` alone before the gate (PBS 377358,
  377359): the same counts; in the 1330 identical cases the OCaml side
  exits 0 in 1009 (2 or 3, a model or option error, in the others), 1005
  cases toggle the working set (4740 `enable` / `disable` answers), 2208
  results printed.
- Workspace (377369): `cargo clippy --workspace --all-targets -- -D
  warnings` clean, wasm32 clippy of the 14 engine crates clean,
  `KAPPA_ORACLE=none cargo test --workspace` 337 passed, 0 failed, 2
  ignored; GUI workspace clippy clean.
- Performance (377382, n049 whole node, 17d2 Rust against 17e Rust, the
  KaSa / KaDE / KaMoHa / KaSaAgent rows of S4, `runs/17/e/s4k`): every
  ratio between 0.99 and 1.01 in time, 1.00 in peak memory.
- Slow influence sets (`slow_influence.sh`, PBS 377386–377435, timeout
  40000 s; status with `slow_influence.sh status`): per variant
  `n_phos_sites_6` 43–57 s, `n_phos_sites_7` 501–832 s, korkut models
  27–375 s (variants 1 and 3 are the slow ones): 19 of 50 jobs passed,
  none failed, when this was written; `n_phos_sites_8` to `_10`, korkut
  20170117, the wnt models and one korkut variant still running
  (`n_phos_sites_10` needs more than 3.5 h per variant in the OCaml
  oracle).

| Class | Step | after 17d2 | after 17e |
|---|---|---|---|
| kasa-stage | 17d–17e | 1 | 0 |
| incremental | 17e | 0 (KaSaIncremental was OCaml) | 24 (`update file`) |
| new-corpus | 17g | 0 | 1 (intermittent) |
| agents | 17f | 4812 | 4812 |

## Phase 17e part 2: model patches in incremental KaSa (17e2, 7110648d3)

- **`update file`** of `KaSaIncremental` (`kasa/src/incremental.rs`
  `update_file`, `patch`; `KaSaIncremental.ml` and `export.ml` `patch`):
  `update file F` and `update file F as G` (the parse warning at
  `KaSaIncremental.ml` line 210 for any other form), in upstream's order:
  the patch compilation (`is_a_patch`), `rename_pos` to the former file
  name, `summarize_from_ast`, `Diff.get_file` / `diff` / `update_file`,
  `remove_pos` of the handler, `rename_pos` by `renaming_of_diff`, the
  permanent disabling of the removed rules and initial states (traces
  `WS OF RULE` / `WS OF INIT`), `permanently_remove`, `get_new_indexs`,
  the incremental token scan, `cut`, `update_ast`, the compilation of the
  new part and `fuse`, the resumed analysis
  (`update_reachability_result`) and the patch debugging dumps.
- **KaSaAgent `PATCH`** (`["PATCH", file_name, compil]`, `kasa_mpi.rs`):
  the same patch on `gState` / `gSummary`, answered with
  `Ast.compil_to_json` of the updated compilation; an exception (also one
  raised inside the patch, such as `Invalid_argument "diff_pos_e"` or
  `Stack_overflow`) is answered with `send_exception` and keeps the former
  state and summary. `INIT` stores the model's summary.
- **Ported OCaml**: `diff.ml` (`kappa-kasa/src/frontend/diff.rs`:
  summaries, `diff`, `cut`, `fuse`, `get_new_indexs`, `update_ast`,
  `update_file`, the dumps); the `rename_pos` / `remove_pos` helpers of
  the AST (`kappa-grammar/src/ast_pos.rs`, with the shape check of
  `Ast.diff_pos`: two elements with the same printed key but different
  shapes raise `Invalid_argument "diff_pos_e"` (and the other
  `diff_pos_*` messages) as OCaml) and of the c compilation and remanent
  state (`kappa-kasa/src/frontend/pos.rs`);
  `List_tokens.scan_incremental_compil`; `mvbdu_definitely_remove`,
  `Common_static.remove_rule_list` (with `Set.minus`, see UB-47);
  `Analyzer.main ?patch`, `map_mvbdu`, `remove_rule_list` and the `?patch`
  path of every domain (`initialize ?patch`, `add_former_initial_state`;
  covering classes, static views, the creation restrictions merged into
  the former ones with `Map.merge` as upstream's `add_map`);
  `Remanent_parameters.get_is_a_patch`.
- **Harnesses**: `kasa_incremental_compare.py` has a source `patch`
  (default on): per syntax-4 model of `examples/` and of the 150 kafuzz
  models, three cases with one to three edited copies (rules, initial
  states and declarations removed, rates changed, rules duplicated, sites
  and agents added, initial states duplicated, a whole chapter of rules
  removed) loaded with `update file vI.ka as BASE` (75 %), `update file
  vI.ka` (10 %), malformed `update file` lines (7 %) and `update file BASE
  as BASE`, with enable / disable / print commands in between; an OCaml
  run killed by SIGKILL (the OOM killer, on an analysis whose mvbdus grow
  without bound on both sides, `examples/abc-by-tok.ka`) is a SKIP like a
  timeout. The `fuzz` source now passes `-syntax 3` to the syntax-3
  kafuzz models (the syntax was compared as a string). `kasa_agent_diff.py`
  streams contain `PATCH` requests (5 % of the requests: an edited copy of
  the model as a patch of its file, the model itself, another model, a
  broken AST, a wrong or ill-typed file name, a missing argument).
- Upstream bugs: UB-165 (Low; `project_keep_only` repeats itself on a
  patched mvbdu: `Stack overflow`), UB-166 (Low; the agent's influence map
  after a `PATCH` with fewer variables: `Invalid_argument "index out of
  bounds"`), both reproduced. The UB-47 fix (`Set.diff` symmetric) now
  also covers the new `Common_static.remove_rule_list`, which wants
  `Set.minus` (with the symmetric difference the removed rules were added
  to every wake-up set): `UB-46.patch` extended (common_static.ml,
  line-neutral).
- Patched oracle: `runs/17/e2/patched-17e2/bin` (PBS 377455: build,
  validate and selftest OK).
- Runs before the gate (`runs/17/e2/incr`, `runs/17/e2/agent`, patched
  oracle 17e2): `kasa_incremental_compare.py` all sources (PBS 377457)
  2851 cases, 2829 OK, 0 FAIL, 22 SKIP (OCaml timeouts); patch source
  alone with other seeds and 300 other kafuzz models (PBS 377458 before
  the SKIP rule: 2556 cases, 1 FAIL, the SIGKILL case above; PBS 377465:
  2544 cases, 2509 OK, 0 FAIL, 35 SKIP, all OCaml timeouts); the 13
  upstream `incremental` integration tests (PBS 377459) 13 OK;
  `kasa_agent_diff.py` with PATCH requests (seed 3, 400 kafuzz models, 6
  streams: SAME 3226 before the last two fixes, the two DIFFs were the
  `PATCH` exception path; seed 11, PBS 377466: SAME 3304, DIFF 0, SKIP 3).
- **Slow influence sets of 17e** (PBS 377386–377435, `slow_influence.sh
  status` with `SYNC_V=runs/17/e/gates/out1` at 07:25): 40 of 50 jobs
  passed, **none failed**: `n_phos_sites_6` (43–57 s), `_7` (501–832 s),
  `_8` (7074–9811 s), the korkut models (all three, up to 8301 s for
  20170117) and the wnt models (both, 2503–5582 s), every variant. Still
  running: `n_phos_sites_9` and `_10` (5 variants each, about 3 h in,
  timeout 40000 s); to be read again with `slow_influence.sh status`
  before merging into `main`.

### Gates (17e2)

Settings as 17e with `SYNC_V=runs/17/e2/gates/out1`,
`KNOWN_DIFFS_PATCHED_BIN=runs/17/e2/patched-17e2/bin`,
`CARGO_TARGET_DIR=runs/17/e2/target` (driver `runs/17/e2/scripts/gates.sh`):

- Run 1 (build 377467: release, clippy 0 warnings, test build; testsA
  377469, testsB 377470 (`oracle_influence` 2451 s without the slow sets),
  rest1 377471, rest2 377472, rest3 377473): expected diff 4813 (agents
  4812, new-corpus 1), **unexpected diff 0**, now same 0; the prune
  removes the emptied lists `integ_all.tsv` and `kasa_incr.tsv`. integ
  159/0, integ_all 277/0 (the 12 `update file` tests pass), kasa-cli
  140/0, kasa_incr 2851 cases: 2829 OK, 0 FAIL, 22 SKIP (OCaml timeouts);
  kasa agent SAME 1545 DIFF 0 (streams with `PATCH` requests), kade_compare
  OK, lockstep 57 OK, agents cli 81/82 + 1 known, agent stack direct
  446/446, malformed 540/540, astfuzz 2000/2000 x2, upstream .ref 277/0,
  `fuzz_regressions` 20/20; cargo test binaries 336 passed, 1 failed:
  `compare_ocaml::malformed_traces_match` (listed, new-corpus).
- Workspace (worker PBS 377442, `runs/17/e2/final/f2`, after the last
  change): `cargo clippy --workspace --all-targets -- -D warnings` clean,
  wasm32 clippy of the 14 engine crates clean, `KAPPA_ORACLE=none cargo
  test --workspace` 337 passed, 0 failed, 2 ignored; GUI workspace clippy
  clean.
- Performance (PBS 377474, n050 whole node, 17e Rust against 17e2 Rust,
  the KaSa / KaDE / KaMoHa / KaSaAgent rows of S4, `runs/17/e2/s4k`):
  KaSa, KaDE and KaMoHa time ratios 0.95 to 1.00 (one 0.09 s row at
  1.11, the 0.01 s granularity), peak memory 0.99 to 1.00; KaSaAgent
  INIT + CONTACT_MAP + DEAD_RULES on `n_phos_sites_10` 1.01 in time, 1.03
  in peak memory (1916 to 1965 MB: `INIT` now keeps the model's summary
  for the later patches, as upstream's `gSummary`).

| Class | Step | after 17e | after 17e2 |
|---|---|---|---|
| incremental | 17e | 24 (`update file`) | 0 |
| new-corpus | 17g | 1 (intermittent) | 1 (intermittent) |
| agents | 17f | 4812 | 4812 |

## Phase 17f agents, UB-165/UB-166, kappy, GUI (17f, 7057a2bb6)

Ported (bit-exact against the patched oracle `runs/17/f/patched-17f/bin`):

- **KaMoHa** (`rust/crates/kamoha/src/kfiles.rs`, `mpi.rs`): the catalog's
  AST state (`AstState`: `Current`, `Patched` after an update of a file,
  `Empty`) and current chapter (`current_ws`, a slot);
  `file_set_working_set` (`FileUpdateWS`, `null` clears it; an unknown
  file is an error); `parse(force)`: `force` parses every file, a patched
  AST with a current chapter parses that file alone (every rule in the
  working set) and answers `[compil, "file"]`, otherwise `[compil, null]`;
  `parse_all_files` puts the current chapter's rules in the working set;
  `ProjectOverwriteAst` (`update_ast`).
- **KappaSwitchman** (`rust/crates/switchman/src/lib.rs`): `ProjectParse`
  with its 4th argument `force`; `project_parse` as upstream's
  `kappaswitchman_agents_client.ml`: KaMoHa's parse, `SimulationLoad`, then
  for a patched parse KaSa `PATCH` (its answer read with
  `Ast.compil_of_json`) and KaMoHa `ProjectOverwriteAst`, else `INIT`,
  then the locators; the directives `FileUpdateWS`, `ProjectOverwriteAst`,
  `PATCH`, `WORKING_SET_ELEMENTS`, `RULE_ENABLE_OR_DISABLE` (booleans
  written with `JsonUtil.of_bool`, strings); `DEAD_AGENTS` and
  `CONDITIONALLY_DEAD_AGENTS` with the clients' strict readers (UB-167).
- **Harnesses:** `kamoha_compare.py` (scripted `ws_basic`, `ws_switch`,
  `ws_moves`, `ws_overwrite_slot0`, `ws_malformed`; `FileUpdateWS`,
  `ProjectParse` with and without `force` and `@OVERWRITEAST` in the
  corpus and random sessions), `switchman_compare.py` (`force`; per corpus
  model a chapter, an edit, a reparse (KaSa `PATCH`), `WORKING_SET_ELEMENTS`
  and `RULE_ENABLE_OR_DISABLE`; scripted `ws-basic`, `ws-errors`,
  `ws-fewer-vars`). `agent_compare.sh` runs `tests/kappy` with pytest
  (else nose; neither: a `FAILED` line instead of the silent skip of 17e2,
  whose gate Python had neither); `check.py` reads pytest's summary.
- **UB-165 fixed, UB-166 fixed in part** (decision of the main session;
  a local influence map after a patch with fewer variables still dies,
  patched OCaml and Rust alike) through
  `UB-165.patch` / `UB-166.patch` and the same change in
  `rust/crates/kasa/src/incremental.rs`; causes confirmed with the patched
  build (UPSTREAM_BUGS.md, KNOWN_DIFFS.md "Patched fixes of Phase 17f").
- **New upstream bugs** (reproduced, not fixed): UB-167 (the clients of
  KaSa die on the conditionally dead agents of a rule: `{"rule_id": n}`
  read as an integer; found by `switchman_compare.py`), UB-168 (an
  incremental parse loads the KaSim agent with the current chapter alone;
  probe `runs/17/f/probe/ub168.py`), UB-169 (`NON_WEAKLY_REVERSIBLE_TRANSITIONS`
  answers an error once the reachability analysis ran: upstream dropped
  its recomputation; probe `runs/17/f/probe/ub169.py`; found by the GUI
  tests, which had not run since 17d2).
- **Rust port fix (17e code):** `kasa::incremental::enable_or_disable_rule`
  went on with the state's errors after `get_reachability_analysis`;
  `export.ml` goes on with the toggle's `error`, so the errors logged by
  an analysis first computed during the toggle are dropped (Rust answered
  `ERROR` where OCaml answers `SUCCESS`, then every later request:
  `tests/integration/compiler/counters/counters.ka` as the current chapter,
  `RULE_ENABLE_OR_DISABLE` before any other analysis request; found by the
  gate's switchman compare, corpus-0050/55/56/60/229, whose sessions have
  no `ProjectOverwrite` because the gate's default `--kamoha` (unpatched,
  UB-157) does not parse counter models).
- **kappy:** `tests/kappy/util.py` `test_incremental_force_and_chapters`
  (`project_parse(force=True)`, `file_set_current_chapter`,
  `analyses_working_set_elements`, `analyses_conditionally_dead_rules`,
  `update_model_file`, `analyses_disable_rule`, `update_file`) and
  `test_current_chapter_switch` (no chapter: empty working set; a chapter
  switch; `update_model_string`; an unknown chapter refused). kappy itself
  is unchanged (upstream's methods were in 17b).
- **GUI** (GUI.md §16): `UpdateProject`, `WorkingSet`, `SetRuleEnabled`,
  `RemoveRule`, `RestartAnalysis` in kappa-gui-api/core (in process,
  server, `KappaSwitchman`), the preference "Enable incremental analysis",
  the working-set panel with checkboxes, "remove" and "Restart analysis";
  the constraints tab shows the views domain's non relational properties.

Runs before the gate (`runs/17/f`): KaMoHa compare (PBS 377482) SAME 3901,
KNOWN(UB-151) 3, DIFF 0; switchman compare (PBS 377512, patched-17f stack)
SAME 1492, SAME(timeout) 2, DIFF 0; `kasa_agent_diff.py` Rust against
patched-17f seeds 0, 3, 11 (PBS 377506, 377507, 377516) SAME 790, 1566
(SKIP 1), 1567, DIFF 0; `kasa_incremental_compare.py --sources patch`
(PBS 377517) 1506 cases, 1497 OK, 0 FAIL, 9 SKIP; tests/kappy (pytest) on
the patched OCaml stack and on the Rust stack (PBS 377499) 14/14 each; the
kappy wheel with the Rust agents (`build-wheel.sh --bin-dir`,
`test-wheel.sh`, PBS 377525) full OK, 14 passed; GUI tests
`core/tests/incremental.rs` 3/3 (with the switchman), `app/tests/incremental.rs`
1/1 (PBS 377521).

### Gates (17f, 7057a2bb6)

- Run 1 (`runs/17/f/gates/out1`, PBS 377527-377532): switchman compare 5
  DIFF (the Rust `enable_or_disable_rule` error flow above; fixed, then
  checked on `runs/17/f/target2`: gate-style switchman compare PBS 377549
  SAME 1531 + 2 SAME(timeout), DIFF 0; `kasa_incremental_compare.py` PBS
  377550 2851 cases, 2839 OK, 0 FAIL; agent diff seed 3 PBS 377551 SAME
  1566, DIFF 0).
- Run 2 (`runs/17/f/gates/out2`, PBS 377557 build, 377559 testsA, 377560
  testsB, 377561 rest1, 377562 rest2, 377563 rest3; rest3 again into
  `runs/17/f/gates/out2b`, PBS 377594, after the scripted `ws-fewer-vars`
  session dropped its local influence map request, which kills the KaSa
  agent on both sides: the remaining part of UB-166): `check.py` 0
  unexpected, 1 expected (`compare_ocaml::malformed_traces_match`,
  new-corpus, 17g), 4812 now same; `--prune` emptied `kamoha.tsv`,
  `switchman.tsv` and `counts.tsv` (removed). Build: release, clippy 0
  warnings, 128 test binaries; cargo tests 334 passed, 1 failed (the
  listed one); `fuzz_regressions` 20/20; integration 159/0, every tool in
  Rust 277/0, kasa cli 140/0, kasa_incr 2851 cases: 2839 OK, 0 FAIL, 12
  SKIP; kade_compare OK; upstream .ref 277/0; kasa agent SAME 1545 DIFF 0;
  lockstep 57 OK; kamoha SAME 3901 + 3 KNOWN (UB-151); agents cli 81/82 +
  1 known; agent stack direct 446/446; switchman 39/39 (agent_compare);
  tests/kappy 14 passed on the Rust stack; malformed 540/540; astfuzz
  2000/2000 x2; switchman compare SAME 1532 + 1 SAME(timeout) (both
  sides' KaSa agent still computing after 120 s, `random-1111003855`),
  DIFF 0.
- `check.py`: a switchman `SAME(timeout)` verdict (the same answers, then
  no answer in time on either side) now counts as same; before 17f the
  only one (`random-1111003855`) was listed.
- Workspace (PBS 377565, `runs/17/f/final/f4`, after the last Rust
  change): workspace clippy `-D warnings` clean, wasm32 clippy of the
  engine crates clean, `KAPPA_ORACLE=none cargo test --workspace` 337
  passed, 0 failed, 2 ignored. GUI (PBS 377564): GUI workspace clippy
  clean, wasm32 clippy of the web GUI clean, 86 tests passed, 0 failed
  (snapshot tests not run: `KAPPA_GUI_SNAPSHOTS` unset).

| Class | Step | after 17e2 | after 17f |
|---|---|---|---|
| new-corpus | 17g | 1 (intermittent) | 1 (intermittent) |
| agents | 17f | 4812 | 0 |

## Phase 17g close: CI, UB-166 rest, new-corpus, golden set b8-v1, final gate (17g, ef4540b87)

- **CI** (GitHub, branch `sync-upstream`): the macOS failure of
  `kappa-cflow`'s UB-155 test ("Too many open files") was a descriptor
  leak in the Rust port itself, present on `rust-rewrite`/`main` too:
  `kappa-logging`'s channel registry kept every file channel opened by
  `open_out` until exit, so each `cflow::build_parameter` (KaStor's
  output files) kept its descriptors; macOS allows 256 per process. OCaml
  frees a dropped channel through its finalizer: an empty buffer closes
  nothing but forgets the channel (the descriptor is released by the GC
  later in practice), a channel with buffered bytes stays registered for
  `flush_all` at exit. The registry now holds weak references and
  emulates this (`Slot::Live`/`Slot::Orphan`; a dropped channel without
  buffered bytes is removed and its file closed, one with buffered bytes
  is kept with its file and bytes and written by `flush_all`). Tests:
  `kappa-logging/tests/channel_fds.rs` (3000 channels under
  `RLIMIT_NOFILE` 64), `kappa-cflow/tests/fd_release.rs` (1100 parameter
  builds and trace reads under the same limit). Verified on Linux with the
  UB-155 test under `ulimit -n 256` (PBS 377642, 377645; with the 17f
  registry it fails at the 59th trace under 64) and by `aarch64-apple-darwin`
  and `x86_64-pc-windows-msvc` cross clippy (PBS 377647). The GUI test
  `non_weakly_reversible_preference` passes since the UB-169 workaround
  (17f). `ci.yml`: the release deploy steps of upstream's webapp jobs run
  only in `Kappa-Dev/KappaTools` (they failed in the fork for lack of its
  secrets); `rust/gui/core/tests/incremental.rs` helpers Unix-only
  (Windows clippy). Runs on ce6c83265: rust 52341592409 (linux x86_64,
  aarch64, windows OK), gui 52341592411 (linux, web, package, windows OK),
  ci 52341592573 (python, lint-ocamlformat, webapp-ubuntu, webapp-windows
  OK); every macOS job was cancelled after 15 min without a runner; kappy
  52337284988 (34f3fff5b; linux and windows OK, "Test the platform wheel"
  included).
- **UB-166 fixed completely**: `Diff.fuse` kept the former model's
  variables (UPSTREAM_BUGS.md, UB-166; `UB-166.patch` extended, Rust
  `kappa-kasa/src/frontend/diff.rs`); `switchman_compare.py`'s
  `ws-fewer-vars` asks for local influence maps again (after the patch
  with fewer variables and after one with more). Patched oracle
  `runs/17/g/patched-17g/bin` (PBS 377638; validate and selftest OK).
- **new-corpus** (`compare_ocaml::malformed_traces_match`, intermittent):
  mutant `m38` makes OCaml KaStor die in the GC (UB-170, new: a step
  naming an agent id below the trace's allocated range writes before a
  `LargeArray` through `unsafe_set`; segfault 30/30 for the 17f patched
  and the unpatched build, PBS 377640; Rust exits 2 with
  `Invalid_argument "index out of bounds"`). The test no longer compares
  a mutant whose OCaml run died of a signal (counted and printed;
  DEVIATIONS.md DV-5 item 6). The class is empty.
- **Harnesses**: `kasa_incremental_compare.py` records and replays golden
  files (harness `kasa_incremental`); `kasa_agent_diff.py` names the
  model's file in the edited copies' ASTs whatever the out directory of
  the recording (the replay of the `PATCH` streams); `integration_compare.sh`
  replays with the Rust `KaSaIncremental` (the `incremental` kind);
  `lockstep_compare.sh` takes `trace-diff` from `$CARGO_TARGET_DIR`.

### Golden set b8-v1

`/data/fengs/kappa-hpc/golden/b8-v1` (manifest
`dev/oracle/golden/b8-v1.json`) replaces `b7-v1`: both flavours recorded
again from the merged tree (patched: `runs/17/g/patched-17g/bin`;
unpatched: the worktree's `_build`), scripts `runs/17/g/scripts/rec.sh`
(parts A, B, C, D, F), `recL.sh` (A, B: the Layer-2 test binaries),
`pack.sh`, `x1.sh`, `x2.sh`. 123 archives (b7-v1: 121, plus
`kasa_incremental` in both flavours), 826 MB compressed (37.5 GiB uncompressed; `l2_oracle_influence` about 9 GB of it per flavour, `kasa_incremental` new); `golden.py verify` OK
(PBS 377711; again after re-packing `l2_oracle_influence`, PBS 377732). Archive: `/data/fengs/kappa-hpc/archive/golden-b8-v1.tar`
with `b8-v1.json` and their lines in `SHA256SUMS` (kept on the cluster).
Recording notes: the Layer-2 recordings must not run next to another user
of the same `CARGO_TARGET_TMPDIR` (the first recording ran next to the
gate's testsA and the other flavour; re-recorded serially, `x1.sh`), and
`oracle_influence` must run without `KAPPA_KASA_OUT` (its requests name
the output directory; `x2.sh`). No patched direct session times out any
more (`fuzz099` of b7-v1 is gone from the corpus), so no `recE99`.

Replay with the oracle hidden (`runs/17/g/scripts/hide.sh`), patched:

| Harness | live gate | replay (PBS) |
|---|---|---|
| integration / every tool in Rust / kasa cli / kasa incremental | 159 / 277 / 140 / 2839 OK + 12 SKIP | the same (377741) |
| kade integration / cli / fuzz | SAME 67 / 123 + KNOWN 8 / 1764 + KNOWN 693, SKIP 243 | the same (377741) |
| upstream `.ref` check | 277, REF-OCAML-FAILS 0 | the same (377741) |
| kasa agent | SAME 1545 | SAME 1545 (377743) |
| lockstep / kamoha / agents cli | 57 / 3901 + 3 KNOWN / 81–82 of 82 | 57 / 3901 + 3 KNOWN / 81 + 1 KNOWN (377738) |
| agent direct / sw / kappy / malformed / astfuzz × 2 | 446 / 39 / OK / 540 / 2000 × 2 | the same (377738) |
| switchman compare | SAME 1532 + 1 SAME(timeout) | the same (377738) |
| Layer 2 test binaries but `oracle_influence` | 129 binaries, 337 passed | the same (377733) |
| `oracle_influence` | 2 passed | 2 passed (377793) |
| `cargo test --workspace` (OCaml and Python hidden) | – | 339 passed, 0 failed, 2 ignored, build included (377793) |
| KaStor CLI / interactive | 5 passed / 124 OK | 5 passed / 124 OK (377793) |

The unpatched flavour (sample, PBS 377734): kasa cli 114 OK 26 FAIL,
kasa incremental 2360 OK 483 FAIL 8 SKIP, kade FAIL (761), as the live
unpatched recording; the integration compare runs the Rust KaSa on every
kind in replay (live: the OCaml KaSa outside `KASA_KINDS`), so its
counts differ from the live recording (replay 212 OK 65 FAIL, live 226
OK 51 FAIL), as documented for `b6-v1`.

### Gates (17g)

Final gate on the merged tree (`runs/17/g/gates/out1`,
`KNOWN_DIFFS_PATCHED_BIN=runs/17/g/patched-17g/bin`): build PBS 377653
(release, clippy 0 warnings, 129 test binaries); testsA PBS 377693
(rerun; 129 binaries, 0 non-zero, 337 passed (its count, 339, includes the 2 of `oracle_influence`, whose log is in the same directory), `fuzz_regressions` 20/20;
the first run, 377665, collided with a recording on `CARGO_TARGET_TMPDIR`);
testsB PBS 377666 (`oracle_influence` 2 passed, 2414 s); rest1 PBS 377667
(integration 159/0, every tool in Rust 277/0, kasa cli 140/0, kasa_incr
2851 cases: 2839 OK, 0 FAIL, 12 SKIP, kade_compare OK, upstream `.ref`
277/0); rest2 PBS 377794 (on ef4540b87, after the 17g harness changes; before: 377668, 377752, the same counts but for the racy UB-152 cases of agents cli and the then untracked manifest as a stray file: kasa agent SAME 1545, DIFF 0; lockstep 57 OK; kamoha SAME 3901 + KNOWN(UB-151) 3; agents cli 81/82 + 1 known); rest3 PBS 377684 (agent stack direct 446/446,
switchman 39/39, tests/kappy 14 passed, malformed 540/540, astfuzz
2000/2000 × 2, switchman compare SAME 1532 + 1 SAME(timeout), DIFF 0).
`check.py`: **0 unexpected, 0 expected**, 1 now same
(`compare_ocaml::malformed_traces_match`); `--prune` removed
`cargo_tests.tsv`, so every class list is empty.

Workspace (PBS 377702, `runs/17/g/final/g1`): workspace clippy
`-D warnings` clean, wasm32 clippy of the engine crates clean,
`KAPPA_ORACLE=none cargo test --workspace` 339 passed, 0 failed, 2
ignored; GUI workspace clippy and wasm32 clippy clean, GUI tests 86
passed, 0 failed; kappy wheel with the Rust agents (`build-wheel.sh
--bin-dir`, `test-wheel.sh`) full OK, 14 passed.

Slow influence sets of 17e (`slow_influence.sh status` with
`SYNC_V=runs/17/e/gates/out1`, PBS 377386–377435): final (15:25): **40 passed, 10 failed, 0 missing**. The 10 failures are
the 5 variants each of `n_phos_sites_9` and `_10` (PBS 377401–377410),
all `exit 124` at the 40000 s timeout **in the OCaml oracle**: gdb on
n100 at 13:45 showed the Rust test waiting for the oracle's answer
(`oracle_client::Live::read_answer`, 94 MB) and `oracle_kasa_influence`
(60 GB) in `Ode_fragmentation.scan_rule_set` (the `ode_flow` stage,
`ode_fragmentation.ml:535`, `SetMap.mem`); its earlier stages (low and
medium maps by 04:47, the local maps by 06:14 for `n_phos_sites_10`
variant 0) had finished. The Rust side of these 10 variants never ran,
so they are not compared (no difference found either); comparing them
needs a longer timeout (`SLOW_TIMEOUT`), or an oracle request that skips
the flow stages (`oracle_kasa_influence.ml` computes every stage;
`KAPPA_KASA_STAGES` only cuts its answer). Every other slow set
(`n_phos_sites_6` to `_8`, the korkut and wnt models, every variant)
passed.

| Class | Step | after 17f | after 17g |
|---|---|---|---|
| new-corpus | 17g | 1 (intermittent) | 0 |
| every other class | 17c–17f | 0 | 0 |

Last synced upstream commit: `9eab3046a` (2026-12-23; Phase 17, merged
into `sync-upstream` in 17b and ported in 17c–17g). Before: `7f8fd869c`
(the rewrite's base).
