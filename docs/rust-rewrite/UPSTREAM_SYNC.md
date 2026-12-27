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
   the CI files, README, and the lockstep instrumentation in `core/`:
   `dataStructures/lockstep.ml`, `random_tree.ml`, `siteGraphs/edges.ml`,
   `simulation/{generic_rule,state}_interpreter.ml`, which `kafuzz.py` and
   `lockstep_suite.sh` need (`KAPPA_LOCKSTEP`); it applies to `9eab3046a`
   without a conflict (17a, uncommitted)).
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
7. **Update this file** (last synced upstream commit), PLAN.md, TESTING.md
   and the README tables (S4 re-measure for the tools that changed).

## Golden set storage

The golden set is the only reference left if the OCaml tools cannot be built.
It lives on the cluster (`/data/fengs/kappa-hpc/golden/`); an archive of
`b7-v1` with its manifest and checksums is in
`/data/fengs/kappa-hpc/archive/` (`golden-b7-v1.tar`, 713 MB). It is
kept on the cluster (user decision 2026-12-27).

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

## Phase 17a survey (2026-12-27) (17a, uncommitted)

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

Last synced upstream commit: `7f8fd869c` (the rewrite's base).
