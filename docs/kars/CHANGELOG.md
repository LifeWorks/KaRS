# Changelog

## v0.2.0

Fixes only, against the same upstream version as v0.1.0 (KappaTools
`master` at `9eab3046a`).

### Fixed

The last upstream bugs that KaRS still reproduced are fixed (in KaRS only;
the OCaml tools keep them). Details:
[compatibility.md](compatibility.md#fixed-upstream-bugs-by-effect).

- KaSa reports a model that fails the syntax-4 parser checks with a
  message and its location (exit code 3) instead of an uncaught exception
  (UB-158).
- Syntax 3 no longer prints `adding init` for each `%init` of a
  `%working_set` block (UB-159).
- The syntax-4 checks of `%var`, `%obs` and `%init` expressions point at
  the expression, not at the whole file (UB-160).
- KaSa reachability: the precondition of a path without steps tests the
  pattern again (UB-162); a rule permanently disabled in the working set
  no longer stops the analysis before its fixpoint (UB-163); the pairs of
  bonds keep the precision of their closure, so no spurious potential
  polymer (UB-164).
- KappaSwitchman: `CONDITIONALLY_DEAD_AGENTS` no longer kills it (UB-167);
  after an incremental parse the simulator runs the whole patched project,
  not the current chapter alone (UB-168).
- `NON_WEAKLY_REVERSIBLE_TRANSITIONS` answers after other reachability
  results (UB-169).

## v0.1.0

The first release of KaRS, the Kappa tools rewritten in Rust. It follows
upstream KappaTools `master` at commit `9eab3046a` (2026-12-23; KaSa
`4.01 (incremental)`). The phases named below are those of the rewrite's
plan, [docs/rust-rewrite/PLAN.md](../rust-rewrite/PLAN.md).

### Tools

- Every command-line tool and agent of KappaTools, ported to Rust with the
  same names, command lines and outputs: `KaSim` (batch, interactive and
  default modes; plots, snapshots, flux maps, `$PRINT` files, traces,
  stories), `KaStor` (causal, weak and strong compression), `KaSa`
  (contact and influence maps, reachability, flow of information,
  symmetries, dead rules and agents), `KaSaIncremental`, `KaDE` (Octave,
  Matlab, Mathematica, Maple, SBML and DOTNET backends, symmetry reduction,
  truncation), and the agents `KaSimAgent`, `KaSaAgent`, `KaMoHa` and
  `KappaSwitchman` (Phases 1–10, 17).
- Byte-identical output to the OCaml tools for the same model, options and
  seed, checked by differential testing at every level: module oracles,
  event-by-event lockstep traces, the upstream integration tests, every
  example model, the agents' protocols and random models. The exceptions
  are the documented deviations (mainly the `-make-sim` package format and
  the version string) and the upstream bugs fixed in Rust
  ([compatibility.md](compatibility.md)).
- The upstream features of `9eab3046a`: incremental and parametric KaSa
  (working sets, enabling and disabling rules, model patches), the syntax-4
  sanity checks and the new grammar (Phase 17).
- 140 upstream bugs fixed (of 155 recorded), among them wrong
  probabilities for unary-rate rules (UB-1, UB-9), clashing events applied
  (UB-18), merged and dropped stories (UB-61, UB-62, UB-155), counter
  values that crashed the compiler (UB-11, UB-12), and counter models that
  upstream `9eab3046a` no longer loads (UB-157)
  ([compatibility.md](compatibility.md#upstream-bugs)).
- Faster than the OCaml tools on every benchmark case (KaSim 1.7–2.3
  times, KaStor 1.4–1.9 times, KaSa 1.1–3 times, KaDE up to 16 times), and
  less memory on all cases but two ([performance.md](performance.md)).
- `kars`, an entry point that lists the tools and runs them
  (`kars KaSim ...`) (Phase 18).

### Build and platforms

- One `cargo build --release`, with no OCaml, opam, dune, ocamlyacc,
  Python or git needed: the grammar tables are generated in Rust and match
  ocamlyacc's (Phases 12, 13).
- `cargo install`, a stripped `dist` profile, builds without git.
- Linux x86_64 and aarch64, macOS arm64 and x86_64, and Windows x86_64
  (without `KappaSwitchman`) ([tools.md](tools.md#platforms)).
- CI on every platform, and a release workflow that builds archives,
  wheels and GUI packages and publishes pyKaRS to PyPI (Phases 13–15, 18).

### Python: pyKaRS

- `pip install pykars`, `import kars`: kappy's API with the Rust agents
  bundled in platform wheels (manylinux2014 x86_64 and aarch64, macOS,
  Windows without `KappaSwitchman`) and a pure wheel for other platforms.
  It installs next to the official `kappy` (Phases 14, 18;
  [python.md](python.md)).

### GUI

- A new GUI, `kappa-gui`, in Rust (egui), replacing the OCaml/JavaScript
  web app and its Electron shell: editor with located errors and KaSa
  warnings, simulations with interventions, plots and exports, contact and
  influence maps, constraints, polymers, snapshots, flux maps, stories,
  several projects, a saved workspace, incremental analysis (Phases 15,
  17f; [gui.md](gui.md)).
- The same app in a web browser (WebAssembly, the engine in Web Workers).
- Engines in process, in a `kappa-gui-server` over HTTP, or in a
  `KappaSwitchman` process.
- Packages for Linux (tar.gz, AppImage), macOS (`KaRS.app`), Windows (zip)
  and the browser (a static site).

### Repository

- The OCaml tree stays as the reference implementation and is merged from
  upstream ([docs/rust-rewrite/UPSTREAM_SYNC.md](../rust-rewrite/UPSTREAM_SYNC.md))
  (Phase 16).
- The project is named KaRS, the repository LifeWorks/KaRS (Phase 18).
