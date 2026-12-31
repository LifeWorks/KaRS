# Compatibility with the OCaml tools

For the same model, options and `-seed`, every KaRS tool writes the same
bytes as the OCaml tool of KappaTools: plots, snapshots, stories, KaSa and
KaDE outputs, messages and exit codes, down to the random draws of a
simulation. The reference is upstream KappaTools at commit `9eab3046a`
(2026-12-23), and the differential test suite checks it
([developing.md](developing.md#differential-testing)). There are two kinds
of exceptions, both listed in full in the development records:

- a few **intended deviations**
  ([docs/rust-rewrite/DEVIATIONS.md](../rust-rewrite/DEVIATIONS.md));
- **upstream bugs fixed in KaRS**
  ([docs/rust-rewrite/UPSTREAM_BUGS.md](../rust-rewrite/UPSTREAM_BUGS.md)).

Any other difference is a bug: please report it on the
[issue tracker](https://github.com/LifeWorks/KaRS/issues).

## Intended deviations

- **DV-1, `-make-sim` and `-load-sim`.** KaSim writes its own simulation
  package format, not OCaml's `Marshal`. KaRS cannot load an OCaml package,
  and OCaml cannot load a KaRS one.
- **DV-2, version string.** `--version`, KaSim's usage header and the
  `Kappa Static Analyzer (V)` header lines of KaSa print the version of the
  Rust build ([tools.md](tools.md#version-strings)). It matches the OCaml
  string only if both were built from the same commit, or if you set
  `KAPPA_VERSION`. This applies to every tool.
- **DV-3 and DV-4, stack overflows.** On some pathological inputs, OCaml
  KaSa or KaDE dies with `Stack overflow`; one example is the 50 000-agent
  species of `examples/large/big/big_1.ka` with `--compute-symmetries`.
  KaRS computes the result, which is what OCaml gives once the bug behind
  the overflow is fixed (UB-116, UB-140).
- **DV-5, agent behaviour that is not deterministic in OCaml.** KaMoHa
  refuses negative file positions (UB-144) and answers huge ones (UB-151),
  and the switchman refuses every request when an agent binary is missing
  (UB-152), where OCaml segfaults, runs out of memory, or races. KaStor
  exits with an error on a malformed trace where OCaml dies in the garbage
  collector (UB-170). `--backtrace` adds no OCaml backtrace to a fatal
  error.

## Upstream bugs

The rewrite first reproduced every OCaml bug on purpose, so that the
differential tests could prove it exact; the bugs found on the way were
recorded, and most were then fixed in Rust. Each fix changes the output,
compared with the OCaml tools, on the inputs that reach the bug; the test
gates still check the fixed tools strictly, against OCaml tools patched
with the same fixes
([docs/rust-rewrite/KNOWN_DIFFS.md](../rust-rewrite/KNOWN_DIFFS.md)).

State at upstream `9eab3046a` (batch ub20, 2026-12-30): UPSTREAM_BUGS.md
has 155 entries.

- **150 fixed in KaRS.** Many have no visible effect (latent bugs, debug
  outputs, error logs). The table below lists them by effect.
- **3 need no change**: UB-30 (its cause was UB-18), UB-37 (already
  equivalent in Rust) and UB-69 (not a bug).
- **2 not fixed by decision**: UB-104 (the upstream output is the sound
  one) and UB-156 (latent, reachable only through a UB-104 fix).
- The last ten (nine new in upstream `9eab3046a`, and UB-170) were fixed
  in KaRS only, in batch ub20; the OCaml tools still have them.

UPSTREAM_BUGS.md has the current state, the severity, the cause and the
fix of every entry.

### Fixed upstream bugs, by effect

| Bug | Tool | Effect of the fix |
|---|---|---|
| UB-1, UB-9 | KaSim and agents | `ValMap` double rotations lost weights, so rule instances of unary-rate rules were drawn with the wrong probabilities. Trajectories of models with unary-rate rules change. |
| UB-18 (and the latent UB-8) | KaSim and agents | Two connected components picked on overlapping roots were applied as an event, instead of a null (clashing) event. Trajectories of rules with two or more multi-agent connected components that can overlap change. |
| UB-61, UB-62 | KaStor and KaSim stories | The story table merged stories that are not isomorphic, and dropped stories. Story files, `*_Summary.dat` and occurrence counts change. |
| UB-11, UB-12 | KaSim, KaDE and agents (compiler) | Counter values, tests or maxima below the counter minimum crashed (`Stack overflow`, or an internal error). Models without `%agent` lines now take the smallest counter value as the minimum, so KaSim's own snapshots of counter models compile and run; the other cases are located errors. Long counter chains (a value 10^5 or more above the minimum) are built at any length; the port no longer reports `Stack overflow` past 100 000 chain elements (b6, 08ed64bb9). |
| UB-14 | KaStor (and KaSim stories) | The trace of a model with a unary-rate radius (`@ k {k_un : r}`) could not be read (`Invalid_argument "index out of bounds"`), so KaStor crashed instead of printing stories. It now reads it. |
| UB-15 | KaSim, KaDE and agents (compiler) | A rule or pattern such as `A(x[_]), B(y[s.C])`, where `A.x` can bind several agent types, stopped with an internal error ("Link N is problematic"); the same rule with the agents swapped compiled. It now compiles. |
| UB-23 | KaSim | `$PLOTENTRY` in a model without observables died on `assert false` (exit 3) and the rest of the intervention was lost. It now does nothing. |
| UB-27 | KaSim and agents | With `-u time -l L`, an alarm past `L` reached before the next event made the run loop forever. The run now stops at the limit, with the same output as without the alarm. |
| UB-28 | KaSim and agents | `$ADD`, `$DEL` or `$APPLY` of an infinite quantity (or a float of at least 2^53) never ended when every application leaves a match (`$ADD inf A()` ran out of memory). It is now the error "Cannot apply an intervention an infinite number of times", unless the rule removes more agents than it creates (`$DEL inf` still works). |
| UB-29 | KaSim and KaStor | A snapshot, `inputs.ka` or story file that could not be opened for another reason than an existing file (no file descriptor left, no write permission) made the search for a fresh name loop forever. It is now a `Sys_error`. |
| UB-25 | KaSimAgent | A plot request with an offset past the last plot line, or a negative offset or number of points, killed the agent (`Invalid_argument "Array.sub"`) and the session was lost. The range is now clamped (empty series past the end). |
| UB-26 | KaSimAgent | A bad `%def` value (e.g. `%def: "seed" "abc"`) killed the agent on `SimulationLoad`. It is now an error answer with the value's location, like any model error. |
| UB-31 | KaStor and trace readers | A garbled trace environment with an untyped pattern node (or a link to a missing node or site) failed an assertion. It is now the JSON error "Invalid pattern". |
| UB-32 | KaStor and trace readers | A garbled trace environment with an empty file table, duplicate names or an out-of-range index raised `Failure`, `Malformed_Decl` or `Invalid_argument`. These are now JSON errors ("Empty filenames", "Not a correct environment: ...", "Wrong node type"). |
| UB-120, UB-121 (with UB-122, UB-124) | KaSa | With `--no-views-domain`, the site-across-bonds domain recorded the states of the bond site instead of the tracked site when a rule modified one site of a pair (UB-120), and never re-examined a rule that tests a pair it does not keep, such as a rule that breaks the bond (UB-121). Both made KaSa report reachable rules as "will never be applied". The relations and dead rules of such runs change; with the views domain on, only the working-list traces at High/Full verbosity move. UB-122 and UB-124 have no visible effect. |
| UB-142 | KaDE | `Alg_expr_extra.simplify` rewrote four expression shapes wrongly, for example `6*'k'/3` printed as `0`. ODE files of every backend change on such expressions. |
| UB-148 | KaDE | DOTNET observable groups lost a division by an integer constant. |
| UB-144, UB-145 | KaMoHa and KappaSwitchman | A negative file position read or wrote outside the slot array (segfault, garbage); a refused `FileCreate` or `FileMove` still changed the catalog. Both are now refused with no change (`Invalid position <n>` for a negative position). |
| UB-146 | KaMoHa and KappaSwitchman | An unreadable message after a failed request was answered with that request's id. |
| UB-147 | KappaSwitchman | `LOCAL_INFLUENCE_MAP` replies swapped `fwd` and `bwd`. |
| UB-151 | KaMoHa | A huge file position made OCaml allocate its whole slot array (out of memory); Rust answers. OCaml not patched. |
| UB-152 | KappaSwitchman | With an agent binary missing, OCaml's answers depended on timing (answered, refused, `SIGPIPE`, hang); Rust refuses every request. OCaml not patched. |
| UB-16 | KaSim and agents | A `$SPECIES_OF` file name made of several pieces was written with the pieces reversed (`"sp_".[E].".ka"` gave `.ka10sp_`). The pieces are now in order. |
| UB-150 (with UB-19) | KaSim and agents | Snapshots (`$SNAPSHOT`, `deadlock.ka`, the agents' snapshots) and `$SPECIES_OF` species printed a counter's value minus its declared minimum, so the snapshot of a counter declared `c{=5 / +=10}` could not be read back. They now print the value. A cycle of counter agents (UB-19, which only a raw site graph can have) is an error instead of an endless recursion. |
| UB-20 | KaSim and agents | A token in a `%mod` condition was printed `\|\|t\|\|` in `inputs.ka`, which does not parse back. It is now `\|t\|`. |
| UB-21 | KaSim and agents | The "activity has become negative" error named the wrong rule, or died with `index out of bounds`, and read "ctivity". It now names the rule ("Activity of rule r1 has become negative"). |
| UB-22 | KaSim | Three warnings printed at the end of the run (`... does not apply (anymore)`, a `$DIN` already on, the deadlock warning) showed the time and event of the end of the run. They now show those of the moment they happened. |
| UB-24 | KaSim interactive mode and agents | An intervention whose mixture holds a bond (`$ADD 2 A(x[1]), B(y[1])`) was refused as "Creating new link type is forbidden" even when the model has that link. It is now applied; a link the model does not have is still refused. |
| UB-33 | KaStor (and the KaStor agent) | A trace whose top-level fields were in another order than KaSim writes them (key-sorted by a pretty-printer, extra fields, `trace` before `model`) was refused (`trace lacks the field "dict" (at the right place)`). The fields are now read in any order. Fixed in 21b04e4a2. |
| UB-34, UB-64, UB-65 | KaStor and KaSim stories | `profiling.html` showed a nested "Build configuration" task for every story, a task left open on an empty causal grid, and an interrupted task's cell on stdout. The table now has one row pair per task. Fixed in 21b04e4a2. |
| UB-63 | KaStor and KaSim stories | The depth of a story in `*_Summary.dat` was the depth of its last event, not the largest one. Fixed in 21b04e4a2 (no corpus story was affected). |
| UB-68 | KaStor | A trace (not written by KaSim) whose initial step creates agents and binds them failed with "Problematic initial event". It is now read. Fixed in 21b04e4a2. |
| UB-75 | KaStor and KaSim stories | Story compression printed (and ran) an `alpha-conversion` step after stages that cannot make a trace ambiguous. Fewer `- alpha-conversion` lines on stdout; stories unchanged. Fixed in 21b04e4a2. |
| UB-77, UB-78 | KaStor; the agents' `--delimiter` | A bad `-format` value crashed (`Malformed_Decl`); a second trace file gave "Deals only with 1 file" without a newline. Both are now usage errors (`-format: value X should be dot, html or json`, `only one trace file is accepted, 'F' is a second one`). "delimeter" is spelled "delimiter" in every agent. Fixed in 21b04e4a2. |
| UB-79 | KaStor agent mode | A `CONFIG` message that gave only some levels reset the others to the command line. They now keep their current values; a non-boolean value is the error `CONFIG: <key> must be a boolean`. Fixed in 21b04e4a2. |
| UB-38, UB-39, UB-72 | KaSa, KaStor (error texts) | Garbled error texts (`Scanf.Scan.failure(`, "Not a correct headkind" for a line style, "Compression mode has not been selected"). Fixed in 21b04e4a2. |
| UB-58 | KaStor and KaSim stories (`--weak`, `--strong`) | When a trace needed no fictitious wire (always with `--weak`), the solver ignored the compression's event priorities. Weak compression of the `nasty` model did not finish; it now takes seconds. No other story changed on the corpus. Fixed (b3, 8773dd929). |
| UB-53, UB-54, UB-55, UB-56, UB-57 | KaStor and KaSim stories (`--strong`) | The strong pre-blackboard lost closing cases of side-effect mutexes, closed others twice, and reused step labels after the created agents. Stories unchanged on the corpus. Fixed (b3, 8773dd929). |
| UB-59, UB-67, UB-70, UB-71 | Story compression internals | Off-by-one event counters, a shared predicate map not cleaned after traces using agents they did not create, an all-stories debug dump and branch counter. No story change on the corpus. Fixed (b3, 8773dd929). |
| UB-105, UB-106 | KaSa influence map (all accuracies), `--debugging-mode` quark dump, agent `INFLUENCE_MAP` | A variable that is not a bare Kappa instance (`2 * \|A()\|`, `\|A()\| + \|B()\|`, `[if]`, ...) got no influence arcs. Its instances are now scanned with a sign (`-` and `UMINUS` flip it; other operators give both) and checked by the Medium/High maps. Fixed (b4, 18b3c5336). |
| UB-83 | KaSa influence map of edit-notation rules | An edit rule's common prefix was its number of lines, so a site it sets could add a spurious inhibition arc that its arrow form does not have. Fixed (b4, 18b3c5336). |
| UB-100 | KaSa reachability (dead rules) | A rule testing a state never declared (implicit signature) was not found dead with the High contact map and raised an internal error. Fixed (b4, 18b3c5336). |
| UB-107, UB-108 | KaSa Medium influence map (default) | An unknown agent in a variable stopped KaSa (`Algebraic_construction.False`); two dead agents of the same type kept an influence that their interfaces exclude. Fixed (b4, 18b3c5336). |
| UB-109 | KaSaAgent / KappaSwitchman local influence map | Predecessors through inhibition arcs were explored with the forward radius. Fixed (b4, 18b3c5336). |
| UB-102, UB-118, UB-123 | KaSa `--debugging-mode` and verbose outputs | A removed counter's upper bound printed `-oo` (now `+oo`); octagon matrices printed HTML tags (`<HR>`, `<BR>`) on stdout (now one `Counter: matrix` line each, on the log); `DISTRIB` debugging blocks with `--add-singular-*` are gone. Fixed (b4, 18b3c5336). |
| UB-110, UB-125 | KaSa error log | The errors logged while printing the flow-of-information traces (`--debugging-mode`) and by the reachability analysis run for the High/Full influence map were dropped. They are now reported. Fixed (b4, 18b3c5336). |
| UB-129, UB-149 | KaSa reachability (pairs of bonds), debug trace | A side effect already seen was traced as new; pairs of bonds that use one site twice were tracked, and printing them logged "Attempt to add an association over a former one in a map" (and printed a malformed property). Fixed (b4, 18b3c5336). |
| UB-127 | KaSaAgent / KappaSwitchman `POLYMERS` | The SCC decomposition had an extra empty component (latent: no caller). Fixed (b4, 18b3c5336). |
| UB-153 | KaSa `--compute-stochastic-flow-of-information --debugging-mode` | The stochastic-class dump listed a phantom site for every agent and, since UB-110, reported two errors per agent. Fixed (b5, 6aa0f8d19). |
| UB-139 | KaSa sanity test (counting engine) | `n (n + 1) / 2` computed `n (n + 1)`: the first counting test now finds 31 species (was 41). Fixed (b5, 6aa0f8d19). |
| UB-46 | KaSa, KaSaAgent | A rule with a site twice in an agent (an invalid model) made the preprocessing remove a missing map key, and KaSa stopped with `Fatal error: exception Failure("Try to remove an association ...")`; the error is now logged and the analysis goes on. Fixed (b5, 6aa0f8d19). |
| UB-17 | KaStor and API clients reading a model from a trace; KaSim/KaStor environment JSON | A connected component read back from JSON could explore its embeddings in another order than KaSim. The CC JSON now carries `"nodes_by_type"` where the order cannot be rebuilt (125 corpus models; e.g. `cflow_Weakly_env.json` of `cflows/cflows_json`). Fixed (b6, 08ed64bb9). |
| UB-10 | KaSaAgent, `get_raw_ast` clients | The AST JSON lost the location of `.` (absent) agents, so errors about them had no position. It is now written as `{"absent": LOC}`; `null` still reads. Fixed (b6, 08ed64bb9). |
| UB-2, UB-13, UB-35, UB-36, UB-40 | none observable (latent) | `^` on 64-bit integers from JSON computed the bit-reversed power; the contact map read from model JSON had its agents and sites reversed; a cleaned circular-buffer logger printed stale empty lines; an int field's decoding error said "float"; DOT edges with a label and a style had no space between them. Fixed (b6, 08ed64bb9). |
| UB-41..UB-45, UB-47..UB-52, UB-80..UB-82, UB-90, UB-101, UB-103, UB-111..UB-115, UB-132..UB-134, UB-138 | none observable (latent; library helpers, error logs) | Storage, map and set helpers (key lost on growth, asymmetric `diff`, dropped logs), mvbdu `width`/`height`, KaSa error logs and printers. Fixed (b5, 6aa0f8d19); see [UPSTREAM_BUGS.md](../rust-rewrite/UPSTREAM_BUGS.md). |
| UB-3, UB-4, UB-5, UB-6 | every reader of syntax 4 (UB-5: syntax 3) | `/* "" */` in a syntax-4 model made the readers loop forever (UB-3); an unterminated `/*` swallowed the rest of a syntax-4 file (UB-6) and crashed syntax 3 (UB-5); an integer of 2^62 or more crashed syntax 4 (UB-4). These are now located errors ("Unterminated comment", "<n> is an incorrect integer"). Fixed in f0a93b017. |
| UB-7 | every reader of syntax 4 | A syntax error in a site's internal state was reported at a stale location. Fixed in 3cc11f49f. |
| UB-141 | KaSa reachability (counters) | `--counters-accuracy octagons` silently selected the Mi domain. It now selects the octagons. Fixed in c937c145c and 315ca0d79. |
| UB-116, UB-126, UB-128, UB-131 | KaSa reachability, backdoor dumps, `--debugging-mode` | Copies of the mvbdu handler that were resumed after the handler had moved on read stale memo tables, so reachability results (non-relational properties, pairs of bonds) could be wrong, and the backdoor dumps dropped the analysis state. Fixed in 75f9a2e51 (DV-3 emulation removed). |
| UB-117, UB-119 | KaSa reachability (counters, numerical domains) | Merging two matrices did not terminate when the first ran out before a pivot-less row of the second (latent in KaSa); the first phase of `solve_inf` counted negative coefficients as positive and read a row bound on the wrong matrix, so counter bounds were less precise. Fixed in 6f202357f. |
| UB-135, UB-136, UB-137 | KaSa `--compute-symmetries`, KaDE `--with-symmetries` and printers | Subtracting rates kept the wrong sign for terms only in the second operand, so sites could be reported symmetric and KaDE could lump species that are not equivalent (UB-135); symmetry orbits were checked again from each of their rules (UB-136, cost and trace); KaDE printed the agent of a binding type from the site id, a wrong name or an "index out of bounds" crash (UB-137). Fixed in 6f202357f. |
| UB-143 | KaDE | The unary applications of a binary rule reused a mixture that the first application had consumed: KaDE stopped with an assertion failure (no ODE file) on some valid models. Fixed in 876793a2a. |
| UB-140 | KaSa `--compute-symmetries`, KaDE | `List_util.smart_map` overflowed the stack on huge species (for example `big_1`). Rust computes the result at any size (DV-4 emulation removed). Fixed in 876793a2a. |
| UB-155 | KaStor and KaSim/agents stories (every level) | The canonical form of a story was empty whenever two of its causes tied (for example two causes with the same label), so the story tables merged non-isomorphic stories, of different depths too, into one class: one `cflow_*` file and a summed count. The canonical form is now the exact smallest encoding; such classes split (13 to 15 of 623 corpus traces per level). (ub155, 2117e3d42) |
| UB-154, UB-130 | KaSa reachability, pairs of bonds | When a rule created one bond of a pair while the first agent's other site was bound to another agent, the non-parallel case was dropped, so KaSa could print an unsound "always parallel" line (for example on kafuzz model 9760256, where KaSim reaches the non-parallel state in 13 of 20 runs). It is now recorded; UB-130 (both pre-states read from one agent) is fixed with it. Every changed line on the corpus was checked against KaSim. (ub155, 2117e3d42) |
| UB-66, UB-60, UB-73, UB-74, UB-76 | story compression internals | Dead statistics code and debug-only printers; no output change (Rust only). Fixed in 21b04e4a2 and 8773dd929. |
| UB-157 | KaSim, KaSa, KaDE and agents (syntax 4) | Upstream `9eab3046a` rejected every counter value of a `%init`, `%var`, `%obs`, `%plot`, perturbation mixture or rule right-hand side ("Counter should not be tested in the rhs of a rule."), so counter models no longer loaded. KaRS keeps the check only for counter tests in a rule's right-hand side. Fixed in Phase 17d (03f5753b6). |
| UB-161 | KaSa reachability (views domain) | The intersection of guarded state lists came out decreasing, so the chained intersection of a precondition dropped common states. Fixed in Phase 17d2 (60f38573f). |
| UB-165, UB-166 | KaSaIncremental `update file`, KaSaAgent `PATCH` | After a model patch, the reachability analysis could die with `Stack overflow` (UB-165), and an influence-map request after a patch with fewer `%var` or `%obs` declarations killed the agent (UB-166). Fixed in Phases 17f (7057a2bb6) and 17g (ce6c83265). |
| UB-158 | KaSa (syntax 4) | A model that failed the syntax-4 parser checks made KaSa stop with an uncaught `Malformed_Decl`, without a message. KaSa now prints the message and its location, as for a syntax error, and exits with code 3. Fixed in batch ub20. |
| UB-159 | every tool (syntax 3) | Each `%init` of a `%working_set` block printed `adding init` on standard output. The print is gone. Fixed in batch ub20. |
| UB-160 | every tool (syntax 4) | The syntax-4 checks of `%var`, `%obs` and `%init` expressions pointed at the whole file (`lines 1-N`). They now point at the expression. Fixed in batch ub20. |
| UB-162 | KaSa reachability (views domain) | The precondition of a path without steps never tested the pattern (an empty answer and a spurious warning), which weakened the influence-map refinement and the pattern queries. Fixed in batch ub20. |
| UB-163 | KaSa reachability | With a `%working_set`, the analysis stopped at the first rule of the working list that was permanently disabled, before the fixpoint (unsound). The rule is now skipped. Fixed in batch ub20. |
| UB-164 | KaSa pairs of bonds (`--compute-potential-cycles`) | One closure entry that did not prove a pair of bonds parallel cancelled the others, so pairs lost their value and spurious potential polymers appeared (for example on `scc4`). Fixed in batch ub20. |
| UB-167 | KappaSwitchman (GUI constraints, kappy) | A `CONDITIONALLY_DEAD_AGENTS` request whose answer had an agent occurring in a rule killed the switchman and its agents. Fixed in batch ub20. |
| UB-168 | KappaSwitchman (GUI, kappy) | After an incremental parse of the current chapter, the simulator was loaded with that chapter alone, so the simulation silently ran another model. It now loads the whole patched project. Fixed in batch ub20. |
| UB-169 | KaSaAgent, KappaSwitchman | `NON_WEAKLY_REVERSIBLE_TRANSITIONS` answered an error once another reachability result had been asked for. Fixed in batch ub20. |
| UB-170 | KaStor | On a malformed trace OCaml corrupts its heap; KaRS exits with an error (DV-5). |

Because of these fixes, some upstream integration tests no longer match
their `.ref` files when you run them with the KaRS tools: for example the
trajectories of `tests/integration/simulation/{distance_unary_a_bn_c,mixture_and_intervention,overlapping_unaries}`
(UB-1), the time of a warning in `cflows/abc/output/error.log.ref`
(UB-22), the counter values of two `counter_perturbation.ka.ref`
snapshots (UB-150), the `- alpha-conversion` lines of the
`cflows/*/output/LOG.ref` files (UB-75), KaSa's uncaught exception in
two `error.log.ref` files (UB-158), and the pairs of bonds of `scc/scc4`,
`scc/scc5` and three `incremental` tests (UB-164). Those `.ref` files hold the
outputs of the unfixed OCaml tools and are left unchanged on purpose
([docs/rust-rewrite/TESTING.md](../rust-rewrite/TESTING.md), "Upstream
`.ref` files", has the full count).
