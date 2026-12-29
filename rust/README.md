# KaRS: the Kappa tools in Rust

KaRS (repository https://github.com/LifeWorks/KaRS; named KaRS in Phase
18, before that "the Rust port") is this directory: a Rust port of the
KappaTools command-line tools. The tools keep their names (KaSim, KaSa,
KaStor, KaDE, ...), command lines and output; `kars` is an entry point
that lists them and runs them (`kars KaSim ARGS...`), and pyKaRS
(`pip install pykars`, `import kars`) is the Python client. The
OCaml sources it was ported from are in `core/`, at KappaTools 4.1.3,
commit `7f8fd869c`; since Phase 17 (17g) the port follows upstream
KappaTools `master` at commit `9eab3046a` (2026-12-23: incremental and
parametric KaSa, KaSa version `4.01 (incremental)`, working sets, model
patches, the syntax-4 sanity checks), merged into `core/`
([UPSTREAM_SYNC.md](../docs/rust-rewrite/UPSTREAM_SYNC.md)). The port has two goals:

- **Same output as OCaml.** For the same model, options and `-seed`, every
  Rust tool writes the same bytes as the OCaml tool: plots, snapshots,
  stories, KaSa and KaDE outputs, messages and exit codes. This holds down
  to the random draws of a simulation. The only exceptions are the
  documented deviations and the upstream bugs fixed on purpose (see
  "Differences from the OCaml tools" below).
- **Faster and smaller.** In the final measurement every Rust tool is
  faster than the OCaml one on every benchmark case, and uses less memory
  on all but two small cases, where it uses 2% and 5% more (see
  "Performance and memory").

Status (2026-12-25, (wrap, d6796303b); bug counts updated (ub155, 2117e3d42)): the port is complete. Every tool is ported, 136
of the 140 recorded upstream bugs are fixed (3 needed no change, 1 is
open), and the full
gate suite is green against the patched OCaml oracle. Next is replacing
OCaml in the repository (PLAN.md §12, phases 11–16). Phases 11–12 froze
the oracle into golden files and removed every OCaml tool from the build;
Phase 13 (13, a2cbf9958) adds `cargo install`, the `dist` profile,
builds without git, the `KAPPA_ORACLE=none` test mode, Linux aarch64,
macOS and Windows support, and the CI and release workflows; Phase 14
(14, 61f08fd19) packages kappy as wheels that bundle the Rust agents,
renamed pyKaRS (module `kars`) in Phase 18 (see "pyKaRS").

The plan, the test strategy and the full progress log are in
[`docs/rust-rewrite/PLAN.md`](../docs/rust-rewrite/PLAN.md).

## Building from source

Requirements:

- **Rust:** a recent stable Rust toolchain with `cargo`. The workspace
  uses edition 2021. The repository has no `rust-toolchain` file and
  declares no minimum Rust version. It is built and tested with stable
  `rustc 1.100.0`.
- **C compiler:** the `mimalloc` crate compiles C code (`cc` or `clang`
  on Linux and macOS, the MSVC build tools on Windows).
- **Network:** `cargo` fetches the crates.io dependencies (`libc`,
  `mimalloc`, `serde_json`, `md-5`, `lzma-rs`, and `proptest` for the
  tests) on the first build. `Cargo.lock` is committed.
- **Platform:** Linux, macOS or Windows; see "Platforms" below.
- **Not needed:** OCaml, opam, dune, ocamlyacc, Python or git. Nothing
  outside `rust/` is read at build time (Phase 12), and git only provides
  the version string (below).

Build from the `rust/` directory:

```sh
cd rust
cargo build --release
```

From the repository root, use
`cargo build --release --manifest-path rust/Cargo.toml` instead. This one
command builds every tool (the eight binaries of the table below, the
same names as the OCaml `dune build @install`) and the test-only
binaries. They are written to `rust/target/release/`. Use the release
build: the debug build is much slower.

The release profile (`rust/Cargo.toml`) uses `lto = "fat"` and
`codegen-units = 1`, which make simulations 9–21% faster (Phase 6c). It
also keeps `debug = 1`, so that profiles and backtraces have line
numbers; this makes the binaries large (KaSim 25 MB, KaSa 53 MB) but not
slower. `panic` stays `unwind`: the port's OCaml exceptions
(`kappa_params::exception`) are unwinding panics that are caught, so
`panic = "abort"` would turn them into crashes. A full release build
takes a few minutes. The `dist` profile is the release profile with the
debug information stripped after linking (`cargo build --profile dist`,
binaries in `rust/target/dist/`: KaSim 3.9 MB, KaSa 8.9 MB, KaDE 8.9 MB,
KappaSwitchman 1.3 MB); the release archives use it. Its speed is the
release build's: on toy_Wnt (400k events), minikai (1M events), KaSa and
KaDE on `n_phos_sites_10`, five interleaved runs each, the medians differ
by less than 1% (13, a2cbf9958) (job 374588). Setting `debug = 0`
instead of stripping was measured too and dropped: it changes the code
layout, and made minikai 4% and KaSa 9% slower (job 374583).

`--version` prints a version string computed at build time with
`git describe --always --dirty`, as dune does for OCaml. Without git (no
`git` program, or a source tree that is not a git checkout, such as an
unpacked archive) the build still succeeds and the version is `unkown`,
as OCaml's (the same spelling). To set it yourself, set `KAPPA_VERSION`
when you build (see DV-2 below); the release workflow sets it to the tag:

```sh
KAPPA_VERSION=v4.1.3 cargo build --release
```

### Installing

`cargo install` installs the tools into `~/.cargo/bin` (or `--root DIR`
then `DIR/bin`). Install them all into the same directory: `KaSim` starts
`KaStor`, and `KappaSwitchman` starts `KaMoHa`, `KaSimAgent` and
`KaSaAgent`, from the directory of their own executable. From `rust/`:

```sh
cargo install --locked --path crates/kasim      # KaSim, KaSimAgent
cargo install --locked --path crates/kastor     # KaStor
cargo install --locked --path crates/kasa --bin KaSa --bin KaSaAgent
cargo install --locked --path crates/kade       # KaDE
cargo install --locked --path crates/kamoha     # KaMoHa
cargo install --locked --path crates/switchman  # KappaSwitchman (Linux, macOS)
cargo install --locked --path crates/kars       # kars (optional entry point)
```

The `--bin` options keep the test-only binaries of the `kasa` crate
(`kasa-reachability-oracle`, `kasa-json-oracle`) out of the installation.
Each command builds in a fresh temporary directory; set
`CARGO_TARGET_DIR` to one directory to share the work between them. The
installed binaries are the release profile's. Alternatively, copy the
eight binaries of `rust/target/release/` (or `target/dist/`) to a
directory of your choice, or take a release archive (see "Continuous
integration and releases").

## The binaries

Every tool has the same name, command line and output as its OCaml
original:

| Binary | Crate | OCaml original | What it does |
|---|---|---|---|
| `KaSim` | `kasim` | `core/main/KaSim.ml` | The stochastic simulator: batch, interactive (`-mode interactive`) and the default mode with Ctrl-C pause. Writes plots, snapshots, flux maps, `$PRINT` files and traces. Starts `KaStor` for `$TRACK` stories. |
| `KaStor` | `kastor` | `core/agents/KaStor.ml` | Computes causal stories from a KaSim trace, with weak, strong and no compression. |
| `KaSa` | `kasa` | `core/KaSa_rep/main/KaSa.ml` | The static analyser: contact map, influence map, reachability analysis, flow of information, symmetries, and dead rules and agents. |
| `KaDE` | `kade` | `core/odes/KaDE.ml` | Generates ODEs, with the Octave, Matlab, Mathematica, Maple, SBML and DOTNET backends, symmetry reduction and truncation. |
| `KaSimAgent` | `kasim` | `core/agents/KaSimAgent.ml` | The simulation agent of `KappaSwitchman`: JSON messages on stdin and stdout. |
| `KaSaAgent` | `kasa` | `core/agents/KaSaAgent.ml` | The static-analysis agent of `KappaSwitchman`. |
| `KaMoHa` | `kamoha` | `core/agents/KaMoHa.ml` | The model-handler agent: file catalog, parsing, AST output. |
| `KappaSwitchman` | `switchman` | `core/agents/KappaSwitchman.ml` | The front agent of kappy (and pyKaRS). Starts the other agents and routes requests to them. |
| `kars` | `kars` | (none; Phase 18) | The entry point of KaRS: `kars` (or `kars --help`) prints the version and the tools with where each is, `kars --version` the version, and `kars TOOL ARGS...` runs TOOL (one of the binaries above, or `KaSaIncremental`; the name in any case, `kars kasim`) from the directory of `kars` with ARGS unchanged, its exit status being kars's (Unix: the tool replaces the `kars` process). The tools themselves are unchanged. |

The build also writes some binaries that only the tests use:

| Binary | Use |
|---|---|
| `trace-diff` | `trace-diff LEFT.jsonl RIGHT.jsonl`: finds and explains the first divergence between two lockstep traces ([LOCKSTEP.md](../docs/rust-rewrite/LOCKSTEP.md)). |
| `kasa-reachability-oracle`, `kasa-json-oracle` | Rust counterparts of the OCaml stage oracles `oracle_kasa_reachability.exe` and `oracle_kasa_json.exe`. |
| `kade-network-oracle`, `kade-loggers-oracle` | Rust counterparts of `dev/oracle/kade/oracle_kade_{network,loggers}.ml`. |
| `kasa-sanity-test` | The KaSa sanity test (`core/KaSa_rep/sanity_test`). |

The other crates are libraries. Each one ports one OCaml directory, and
its `Cargo.toml` names that directory in its `description`. For example,
`kappa-ds` ports `core/dataStructures`, `kappa-cflow` ports `core/cflow`,
`kappa-kasa` ports `core/KaSa_rep`, and `ocaml-compat` ports the OCaml
4.14 `Random`, `printf` and hashing behaviour.

A tool that starts another tool looks for it in the directory of its own
executable, as OCaml does. `KaSim` looks for `KaStor`, and
`KappaSwitchman` looks for `KaMoHa`, `KaSimAgent` and `KaSaAgent`. Keep
the binaries together, as `rust/target/release/` does.

Not ported: the JavaScript web app and Electron GUI (`gui/`), the
js_of_ocaml builds, and the Tk argument GUI (`superargTk`).

## Platforms

Status (13, a2cbf9958). The CI workflow (`.github/workflows/rust.yml`)
builds, lints and tests every platform below; the full differential gate
suite runs on Linux x86_64 only, where the OCaml oracle is.

| Platform | Tools | Notes |
|---|---|---|
| Linux x86_64 | all | where the port was developed and every gate runs |
| Linux aarch64 | all | CI; `cargo clippy --target aarch64-unknown-linux-gnu` clean |
| macOS (arm64, x86_64) | all | CI on arm64; `KappaSwitchman` uses `pipe` + `FD_CLOEXEC` (no `pipe2`) and finds its agents through `current_exe` (no `/proc`); the `Lwt_unix` notification descriptors are a pipe (two descriptors) instead of an eventfd, as OCaml's |
| Windows x86_64 | all but `KappaSwitchman` | see below |

**Windows.** `KaSim`, `KaStor`, `KaSa`, `KaDE`, `KaSimAgent`, `KaSaAgent`
and `KaMoHa` build and run; `KappaSwitchman` does not: it starts its
agents with `fork`/`execvp`, polls their pipes with `poll` and learns of
a failed `exec` through a close-on-exec pipe, which has no Windows
counterpart without a new process and I/O model. On Windows its binary
only prints that it is not available and exits with code 2 (the
`switchman` library is `#[cfg(unix)]`), and the release archive leaves it
out, as does the Windows pykars wheel (see "pyKaRS"); kars's `KappaStd`
therefore needs Linux or macOS (the agents themselves can be driven
directly). Other differences on Windows
(`ocaml_compat::sys`):

- file and directory permission bits are not set (`0o640` logs, `0o775`
  output directories);
- Ctrl-C reaches `KaSim`/`KaStor` through the C runtime's `signal`; a read
  of the standard input that is waiting (interactive mode, `KaStor` as an
  agent) is not interrupted by it, so the pause or break takes effect at
  the next event or input line;
- `KaSimAgent` reads its standard input on a helper thread (Windows has no
  `poll` on pipes), so that a running simulation keeps going while no
  request is waiting;
- command-line arguments, file names and paths are UTF-16 on Windows: the
  tools see them as UTF-8 (non-UTF-8 names, which the Unix tools keep as
  raw bytes, do not exist there);
- `Sys.time` is `GetProcessTimes`, `Unix.gethostname` is `%COMPUTERNAME%`,
  and the temporary directory is `%TEMP%` (OCaml's `Filename` on Windows).

The tests that compare with the OCaml tools (`integration_tier_a`,
`lockstep_tier_a`, `fuzz_regressions`, `messages_fuzz`, `non_utf8`,
`kastor`'s `compare_ocaml`, `kasa`'s `oracle_reachability`) are compiled on
Unix only (`#![cfg(unix)]`): their harness is bash scripts and symlinked
work trees, and the OCaml oracle is Unix-only anyway. Clone with
`git config core.autocrlf false` on Windows: the tests compare outputs
byte for byte with files of the repository (the Kappa lexers accept CRLF
models either way).

## From make and dune to cargo

The OCaml build is driven by `make` and dune; the Rust build by cargo
alone (run these in `rust/`, or add `--manifest-path rust/Cargo.toml`):

| OCaml | Rust | Notes |
|---|---|---|
| `make all` (`dune build @install`; copies to `bin/`) | `cargo build --release` | binaries in `rust/target/release/` instead of `_build/install/default/bin/` and `bin/` |
| `make agents` | `cargo build --release` | the agents are always built |
| `opam install kappa-binaries kappa-agents`, `dune install` | `cargo install --locked --path crates/...` | see "Installing" |
| `dune runtest` (part of `make check`) | `cargo test --release` | without the OCaml oracle: `KAPPA_ORACLE=none cargo test --release` (see "Cargo tests") |
| `make check` (the integration part) | `make -C tests/integration KAPPABIN=$PWD/rust/target/release/ all` (from the repository root) | runs the upstream integration tests with the Rust tools and compares with the `.ref` files, which the OCaml tools wrote: where Rust fixes an upstream bug, a `.ref` file differs on purpose; the reference comparison is `dev/oracle/integration_compare.sh` (below) or the `integration_tier_a` test |
| `make build-tests` (`dune promote`, rewrite `.ref` files) | none | the `.ref` files stay the OCaml ones until Phase 16 |
| `make clean` | `cargo clean` | |
| `make profiling` (landmarks) | `cargo build --release` + `perf` | the release profile keeps line-level debug information |
| `make doc`, `make doc_html` (the LaTeX manual) | unchanged | the manual is not built by cargo; `cargo doc --no-deps` documents the crates |
| `make Kappapp*`, `*.bc.js` (Electron and JavaScript UI) | none | not ported (PLAN.md §12, Phase 15) |
| `ocamlyacc` parser tables | `cargo run -p kappa-yacc` | regenerates `kappa-grammar`'s tables from `rust/crates/kappa-grammar/grammar/*.mly` (Phase 12) |

## Continuous integration and releases

Status (13, a2cbf9958).

- `.github/workflows/rust.yml` runs on every push and pull request that
  touches `rust/` (or the workflow), except `rust/gui/` (its own workflow
  `gui.yml`, see "GUI"; (15a-egui, 1cfcbc401)): `cargo build --release --workspace`,
  `cargo clippy --workspace --all-targets -- -D warnings` and
  `cargo test --release --workspace` with `KAPPA_ORACLE=none` (and, on
  Linux x86_64, clippy of the GUI's engine crates for
  `wasm32-unknown-unknown`; (15e-egui, 2508b2533)), on Linux
  x86_64 (`ubuntu-latest`), Linux aarch64 (`ubuntu-24.04-arm`), macOS
  arm64 (`macos-15`; `macos-latest` jobs were not picked up for lack of runner capacity in December 2026) and Windows x86_64 (`windows-latest`). The tests
  are built optimised but without the release profile's fat LTO
  (`CARGO_PROFILE_RELEASE_LTO=false`, 16 codegen units), which would make
  each of the ~120 test executables a whole-program link; the LTO build
  itself is checked by the build step. Checkouts keep LF line endings.
  The OCaml workflow `ci.yml` is unchanged.
- `.github/workflows/rust-release.yml` runs only when a tag `v*` is
  pushed. It builds the seven tools (eight on Unix, with
  `KappaSwitchman`) with the `dist` profile and `KAPPA_VERSION` set to the
  tag, for `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu` (both
  on Ubuntu 22.04, for an older glibc), `aarch64-apple-darwin`,
  `x86_64-apple-darwin` and `x86_64-pc-windows-msvc`; packs each with this
  README and `LGPL-LICENSE` (and `kars`, Phase 18) into `kars-<tag>-<target>.tar.gz`
  (`.zip` on Windows) with a `.sha256` file; and creates a GitHub release
  named after the tag with the archives, their checksums and
  `SHA256SUMS`. It also packs the GUI for the same five targets
  (`rust/gui/packaging/package.sh`: Linux tar.gz and AppImage, macOS
  zipped `KaRS.app`, Windows zip) and its static web site, and attaches
  them to the same release ((15f-egui, ed7687af7); see "GUI").
- `.github/workflows/pykars.yml` (14, 61f08fd19, as `kappy.yml`;
  renamed in Phase 18) runs on pushes and pull requests that touch
  pyKaRS (`python/`, `dev/pykars/`, the workflow): it builds a platform
  wheel with `dev/pykars/build-wheel.sh` (the `dist` profile without its
  fat LTO, to be quick), installs it into a new virtual environment and
  runs `dev/pykars/test-wheel.sh` (python/tests against the installed
  wheel), on Linux x86_64, macOS arm64 and Windows x86_64, plus, on
  Linux, the same wheel installed next to the official `kappy` from PyPI
  and the pure wheel. The wheels stay workflow artifacts for 7 days. The
  release workflow also builds a pykars wheel per target from the same
  binaries (on Linux rebuilt against glibc 2.17 with cargo-zigbuild, for
  a `manylinux2014` wheel), tests it where the runner can run it (not
  x86_64 macOS on the arm64 runner), builds the pure wheel, and attaches
  the wheels to the GitHub release. Its job `pypi` uploads the same
  wheels to PyPI (project `pykars`) by trusted publishing (no token is
  stored; PyPI accepts uploads from `rust-release.yml` in the GitHub
  environment `pypi`), only when the repository variable `PYPI_PUBLISH`
  is `true`. The release job publishes even when some platform jobs never
  ran (GitHub has not given this fork's macOS jobs a hosted runner) and
  names the missing platforms in the release notes; `workflow_dispatch`
  runs every build job as a trial, without a release.
- **Toolchain pin** (14, 61f08fd19). The three workflows install Rust
  1.100.0 (`RUST_TOOLCHAIN` in each workflow's `env`), the compiler and
  clippy of the PBS gates, not `stable`: the first CI run of `rust.yml`
  took a newer stable whose clippy has a lint that 1.100.0 does not
  report (`items_after_test_module` for a `use` after the test module of
  `kappa-terms/src/alg_expr.rs`; the module is now at the end of the
  file, and the clippy of the newest stable, 1.101.0, is clean on Linux
  too, job 374788). Raise the pin together with the toolchain of the gates, after
  `cargo clippy --workspace --all-targets -- -D warnings` is clean with
  the new version.
- Neither workflow needs OCaml or the golden set. The differential gates
  (TESTING.md) stay on the cluster: the golden set (`b8-v1`, upstream `9eab3046a`, 826 MB; (17g, ef4540b87); before: `b7-v1`) is
  not published.

## Differences from the OCaml tools

Any difference that is not listed here is a bug.

### Documented deviations

The deviations are listed in
[`docs/rust-rewrite/DEVIATIONS.md`](../docs/rust-rewrite/DEVIATIONS.md).
The ones a user may notice:

- **DV-2, version string.** `--version`, KaSim's usage header and the
  `Kappa Static Analyzer (V)` header lines of KaSa print the version of the
  Rust build, computed when cargo builds it (see "Building from source").
  It matches the OCaml string only if both were built from the same commit,
  or if you set `KAPPA_VERSION`. This applies to every tool.
- **DV-1, `-make-sim` and `-load-sim`.** The Rust KaSim writes its own
  simulation package format, not OCaml's `Marshal`. Rust cannot load an
  OCaml blob, and OCaml cannot load a Rust one.
- **DV-3 and DV-4, stack overflows.** On some pathological inputs, OCaml
  KaSa or KaDE dies with `Stack overflow`. One example is the
  50 000-agent species of `examples/large/big/big_1.ka` with
  `--compute-symmetries` (UB-140). Rust does not copy these crashes: it
  computes the result, which is what OCaml gives once the bug behind the
  overflow is fixed (UB-116, UB-140). The comparison gates report such
  OCaml-only overflows as known differences.
- **DV-5, agent behaviour that is not deterministic in OCaml.** Rust no
  longer copies any of these outcomes: KaMoHa refuses negative file
  positions (UB-144) and answers huge ones (UB-151), and the switchman
  refuses every request when an agent binary is missing (UB-152), where
  OCaml segfaults, runs out of memory, or races. The only difference left
  is that `--backtrace` adds no OCaml backtrace to a fatal error.

### Upstream bugs fixed in Rust

The port first reproduced every OCaml bug on purpose, so that the
differential tests could prove it exact. The bugs are listed in
[`docs/rust-rewrite/UPSTREAM_BUGS.md`](../docs/rust-rewrite/UPSTREAM_BUGS.md)
(140 entries). After the port they were fixed in Rust: 136 are fixed, 1
is open (next section), and 3 needed no change (UB-30, whose
cause was UB-18; UB-37, already equivalent in Rust; UB-69, not a bug).
Each fix changes the output, compared with the OCaml tools, on the inputs
that reach the bug. Many fixes have no visible effect (latent bugs, debug
outputs, error logs); the table lists the fixed bugs by effect:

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
| UB-41..UB-45, UB-47..UB-52, UB-80..UB-82, UB-90, UB-101, UB-103, UB-111..UB-115, UB-132..UB-134, UB-138 | none observable (latent; library helpers, error logs) | Storage, map and set helpers (key lost on growth, asymmetric `diff`, dropped logs), mvbdu `width`/`height`, KaSa error logs and printers. Fixed (b5, 6aa0f8d19); see docs/rust-rewrite/UPSTREAM_BUGS.md. |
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

Because of these fixes, some upstream integration tests no longer match
their `.ref` files when you run them with the Rust tools: for example the
trajectories of `tests/integration/simulation/{distance_unary_a_bn_c,mixture_and_intervention,overlapping_unaries}`
(UB-1), the time of a warning in `cflows/abc/output/error.log.ref`
(UB-22), the counter values of two `counter_perturbation.ka.ref`
snapshots (UB-150), and the `- alpha-conversion` lines of the
`cflows/*/output/LOG.ref` files (UB-75). Those `.ref` files hold the
outputs of the unfixed OCaml tools and are left unchanged on purpose
until the golden files are frozen (PLAN.md, Phase 11); TESTING.md,
"Upstream `.ref` files", has the full count.

### Open upstream bugs

One bug is open: no sound fix has been designed. The Rust tools
reproduce it, as OCaml does, and tests pin it. (UB-155, UB-154 and UB-130,
open until then, were fixed in batch ub155 (ub155, 2117e3d42).)

| Bug | Severity | Tool | Problem |
|---|---|---|---|
| UB-104 | Low | KaSa influence map | `Quark.scan_rule` drops the left-hand side's dead-agent tests, so some `site_test_bound` entries are lost. The proposed fix adds malformed influence-map arcs on six corpus models; it was withdrawn (b5). GitHub #89. |

[`docs/rust-rewrite/KNOWN_DIFFS.md`](../docs/rust-rewrite/KNOWN_DIFFS.md)
explains how the test gates still check the fixed tools strictly. The
current state of every bug is in UPSTREAM_BUGS.md.

## pyKaRS

Status (14, 61f08fd19; renamed in Phase 18). pyKaRS is the Python
client of KaRS: the distribution `pykars`, the module `kars`
(`python/kars`; `KappaStd` in `python/kars/kappa_std.py`). It is a copy of
upstream's kappy (the top-level `kappy/`, kept exactly as upstream has it,
so that upstream merges do not conflict) under its own name, so that it
installs next to the official `kappy`: `import kars` replaces
`import kappy`, the API is the same
([UPSTREAM_SYNC.md](../docs/rust-rewrite/UPSTREAM_SYNC.md), "pyKaRS and
upstream kappy", says how upstream kappy changes are carried over).
Until Phase 18 the wheels were built from `kappy/` itself, as
`kappy`. `KappaStd` starts
`KappaSwitchman`, which starts `KaMoHa`, `KaSimAgent` and `KaSaAgent`
from the directory of its own executable (`/proc/self/exe` on Linux;
Linux and macOS only, see "Platforms"). kars launches nothing else (the
switchman never starts `KaStor`, as upstream).

### Install from a wheel

A platform wheel, `pykars-V-py3-none-PLAT.whl`, holds kars and those four
agents in `kars/bin/`; nothing else is needed (no OCaml, no Rust, no
binary on `PATH`):

```sh
python3 -m venv venv
venv/bin/pip install pykars-4.1.3-py3-none-manylinux2014_x86_64.manylinux_2_17_x86_64.whl
venv/bin/python -c 'import kars; c = kars.KappaStd()
c.add_model_string("%agent: A(x)\n%init: 10 A()\n"); c.project_parse()
print(kars.__version__, c.analyses_contact_map())'
```

The wheels have no Python dependency and work with any Python 3.8 or
later (`py3-none`: the binaries do not link to Python). The release
workflow builds one per target (see "Continuous integration and
releases"): Linux x86_64 and aarch64 (`manylinux2014`, glibc 2.17 or
later), macOS arm64 (11.0 or later) and x86_64 (10.12 or later), and
Windows x86_64. **The Windows wheel has no `KappaSwitchman`** (it does
not exist on Windows), only `KaMoHa`, `KaSimAgent` and `KaSaAgent`:
`KappaStd` needs Linux or macOS and raises `KappaError` on Windows;
the Python part (`KappaComplex`, `KappaSnapshot`, ...) works
everywhere. The pure wheel `pykars-V-py3-none-any.whl` (also what
`pip install python/` or an sdist builds) is the Python code only, for other
platforms or one's own binaries.

Where `KappaStd` finds the binaries (`kars/kappa_std.py`,
`candidate_bin_dirs()`), first match wins:

1. `KappaStd(kappa_bin_path=DIR)`: DIR, no search;
2. `KARS_DIR` (if set; else kappy's `KAPPY_DIR`, if set): `$KARS_DIR/bin`,
   `$KARS_DIR/_build/install/default/bin`, `$KARS_DIR/_build/default/bin`;
3. `kars/bin`, the binaries bundled in the wheel;
4. a source checkout, below `KASIM_DIR` (default: the directory above
   `python/kars`; `$KASIM_DIR` if set): `bin`,
   `_build/install/default/bin`, `_build/default/bin`, `rust/target/release`;
5. the directory of a `KappaSwitchman` on `PATH`.

A directory counts if it holds `KappaSwitchman`. With none, `KappaStd()`
raises `KappaError` and lists where it looked (before Phase 14 it tried
to run a missing `bin/KappaSwitchman`). `kars.__version__` is the wheel
version.

**Next to the official kappy.** pyKaRS and `kappy` share no module, no
file and no entry point, so `pip install kappy pykars` gives both, each
with its own agents (kappy's OCaml ones, kars's Rust ones).
`dev/pykars/test-wheel.sh` checks this with `WITH_KAPPY=kappy` (CI, on
Linux). The one shared setting is `KAPPY_DIR`: kars reads it when
`KARS_DIR` is unset, so set `KARS_DIR` when kappy's `KAPPY_DIR` points
at OCaml binaries.

**Migrating from kappy (the Phase 14 wheels).** `pip install pykars` in
place of `pip install kappy`, `import kars` (or `import kars as kappy`) in
place of `import kappy`; `KARS_DIR` in place of `KAPPY_DIR` (still read);
the build variables are `KARS_BIN_DIR`, `KARS_TARGET`, `KARS_WHEEL_PLAT`
and `KARS_VERSION` (the `KAPPY_*` names still work).

### Build a wheel locally

```sh
python3 -m venv /tmp/wenv && /tmp/wenv/bin/pip install auditwheel patchelf
PYTHON=/tmp/wenv/bin/python dev/pykars/build-wheel.sh          # -> build/wheels/pykars-...whl
PYTHON=/tmp/wenv/bin/python dev/pykars/test-wheel.sh build/wheels/pykars-*-manylinux*.whl /tmp/kenv
```

`dev/pykars/build-wheel.sh` builds the four agents with the `dist` profile
(`cargo build --profile dist --target T --bin ...`), then the wheel with
pip (`pip wheel python/`, build backend hatchling, fetched by pip), with
`KARS_BIN_DIR` pointing at the binaries; on Linux, `auditwheel repair`
then gives it the most compatible manylinux tag the binaries allow (it
only retags: the agents need only libc, libm and libgcc_s). Options:
`--target T` (a Rust target triple; sets the platform tag), `--bin-dir
DIR` (binaries built elsewhere, e.g. `rust/target/T/dist`), `--glibc 2.17`
(Linux: build with `cargo zigbuild` against glibc 2.17, `pip install
ziglang cargo-zigbuild`; gives `manylinux2014`), `--plat TAG`,
`--no-repair`, `--pure`, `--out DIR` (default `build/wheels`, ignored by
git). A native build on a glibc 2.34+ system (RHEL 9, Ubuntu 22.04) is
`manylinux_2_34`. `dev/pykars/test-wheel.sh WHEEL VENV [DATA]` installs a
wheel into a new virtual environment and runs python/tests against it
(docs/rust-rewrite/TESTING.md §9; `WITH_KAPPY=REQ` installs that kappy
first).

**Packaging choices.** `python/pyproject.toml` with the hatchling backend
and a build hook (`python/hatch_build.py`) builds pyKaRS. Everything of
pyKaRS is under `python/` (with its own `README.md` and a copy of
`LGPL-LICENSE`, as hatchling takes no file from above the project
directory), a directory upstream does not have; upstream's `setup.py`,
`MANIFEST.in` and `kappy/` (with `kappy/dummy.c`, the empty C extension
that made setuptools write a platform wheel) are upstream's, untouched
and unused by KaRS (Phase 14 had replaced them in place; Phase 18
restored them). (`dev/build_wheel.sh`/`dev/Dockerfile`, the OCaml
manylinux build, are removed.) The binaries are built by cargo first and put
into the wheel by the hook (`force_include`, platform tag `py3-none-PLAT`,
`Root-Is-Purelib: false`), rather than by maturin with `bindings = "bin"`:
maturin builds the binaries of one crate, and the four agents come from
four crates (`switchman`, `kamoha`, `kasim`, `kasa`), it would install
them as scripts on `PATH` (the switchman then has to be found there), and
it would build the tools a second time in the release workflow instead
of reusing the binaries of the release archives. The cost is the
two-step build, which `build-wheel.sh` hides.

**Version.** Computed by `python/hatch_build.py`, first match wins:
`KARS_VERSION` (or `KAPPY_VERSION`); `KAPPA_VERSION` without its leading `v` (the release
workflow sets it to the tag, so the wheel of `v4.1.3` is `4.1.3`, and the
bundled binaries' `--version` says `v4.1.3`, DV-2); `git describe --tags
--match 'v[0-9]*'` of the checkout (`v4.1.3` → `4.1.3`, 5 commits later
`4.1.3.post5+g<sha>`, `.dirty` with local changes); the version an sdist
recorded; else `fallback-version` of `python/pyproject.toml` (4.1.2, the
version of upstream's `setup.py`) `+g<sha>`. The crate version (0.1.0) is not used.

### Using the agents of a build directory

`rust/target/release/` contains all four agents, so you can pass it
directly:

```python
from kars import KappaStd
client = KappaStd(kappa_bin_path="/path/to/repo/rust/target/release")
```

You can also set the `KARS_DIR` environment variable to a directory with
a `bin/` subdirectory that holds the binaries (`kars/kappa_common.py`).
If you build a bin directory by hand, **copy** `KappaSwitchman` into it;
do not symlink it. The agents are found next to the resolved executable.
Symlinks for the agents themselves are fine.

Mixed stacks also work, because every agent speaks the OCaml protocol
byte for byte. For example, you can run the OCaml switchman with the Rust
`KaSimAgent`. As upstream, the switchman never starts `KaStor` (that code
is commented out).

The protocols, the scheduling of a running simulation, and the details
of every agent are described in
[`docs/rust-rewrite/AGENT.md`](../docs/rust-rewrite/AGENT.md). That file
also covers the interactive mode of `KaSim`.

## GUI

Status (15a-egui, 1cfcbc401): `rust/gui/` is a separate cargo
workspace (not built by `cargo build` in `rust/`) with the replacement of
the OCaml/js_of_ocaml UI: an egui/eframe desktop app (`kappa-gui
[MODEL.ka]`, crate `kappa-gui-app`, wgpu renderer) on an engine API over
the ported crates (`kappa-gui-core`: a KaMoHa project, the KaSim agent's
simulation, the KaSa agent's dead rules and agents), run in the app's
process on its own thread. It has the editor with highlighting and
located errors and KaSa warnings, simulations with pause/continue and
interventions, the plot (log axes, X axis, window, exports CSV/TSV/JSON/SVG),
the log, the `$PRINT` outputs, the outputs zip and the trace; the plot of
a GUI simulation is the `KaSim` CLI's for the same seed (tested, also
through the UI). A headless HTTP backend (`kappa-gui-server`) answers the
same requests as JSON (`POST /api`). Tests run the app headless
(`egui_kittest`). Design, the parity checklist against the old UI and
the build commands: [`docs/rust-rewrite/GUI.md`](../docs/rust-rewrite/GUI.md).
CI: `.github/workflows/gui.yml` (Linux, macOS, Windows).

The same app also runs in a browser (15e-egui, 2508b2533):
`rust/gui/web/build.sh` compiles it to `wasm32-unknown-unknown` (eframe's
web runner, WebGPU or WebGL) with the engine in Web Workers, into a
static site (`web/dist`; GUI.md §7). For it, the engine crates
(`ocaml-compat`, `kappa-logging`, `kappa-params`, ..., `kasim`, `kasa`,
`kamoha`) compile for wasm32: their wasm-only code is behind
`cfg(target_arch = "wasm32")` (the browser's clock and calendar, an
in-memory file system for KaStor's files, no `mimalloc`), so native
builds are unchanged; `rust.yml` checks them with clippy for wasm32.

Remote engines and packages (15f-egui, ed7687af7): a project's engine
can also be a `kappa-gui-server` (`--bind`, `--port`; CORS headers, so
the browser build can use it too) or a `KappaSwitchman` started by the
app (Project > Engine…; the switchman, Unix only, with `KaMoHa`,
`KaSimAgent` and `KaSaAgent` next to it). The release workflow attaches
GUI packages to each `v*` release: Linux `kars-gui-VERSION-linux-ARCH.tar.gz`
(unpack and run `install.sh`, or `./kappa-gui` in place) and
`KaRS-VERSION-ARCH.AppImage`, macOS `kars-gui-VERSION-macos-ARCH.zip`
(`KaRS.app`, not signed: first start with right click > Open), Windows
`kars-gui-VERSION-windows-x86_64.zip`, and the static site
`kars-gui-web-VERSION.zip` (named `kappa-gui-*` and `Kappa` before Phase
18; the binaries are still `kappa-gui` and `kappa-gui-server`, the window
title and app id `KaRS` and `kars-gui`). From source: `cargo install --path
rust/gui/app --locked`. Details: GUI.md §13, §14.

## Performance and memory

Every speed-up keeps the output byte-identical: the random draws, the
events and every float are unchanged.

- **KaSim** (Phase 6c; PLAN.md §11, "6c: performance"). The benchmark
  covers the `examples/large` models, the slowest other examples, and
  three fuzz cases (`dev/bench/bench.sh`, cases in `dev/bench/cases.txt`).
  Rust takes 0.28–0.64 of OCaml's wall time, about half on most models.
  Its peak memory is 0.12–0.90 of OCaml's. For example, `big` takes
  3.7 s and 407 MB, against 6.6 s and 759 MB for OCaml. On the three
  fuzz cases where OCaml needed 11–13 GB, Rust needs 0.26 GB. The main
  changes:
  - rule instances are kept as indices and built only when a rule is
    applied;
  - the parsers no longer build lists in quadratic time;
  - the persistent maps and site-graph tables are more compact;
  - the global allocator is mimalloc, set up to return freed memory at
    once;
  - FxHash is used for lookup-only tables;
  - the release build uses fat LTO.

  All tool binaries now use mimalloc.
- **KaStor, KaSa, KaDE and the agents** were benchmarked when they were
  ported (PLAN.md, Phases 7–10).
  - KaStor is 1.1–2.4 times faster than OCaml on every trace.
  - KaDE takes 0.08–0.81 of OCaml's time.
  - The switchman stack is faster than OCaml's.
- **Memory redesign** (after Phase 10; commits `f390e36c0`, `6f93cb5e4`,
  `c10451f8c` and `a65845e35`). The parser and AST originally made KaSa,
  KaDE and KaMoHa use more memory than OCaml on large models. The
  redesign removes whole-model deep copies, streams the AST JSON output,
  and shrinks `Port`, `Site`, `Loc` and `Rule`.
- **Final measurement** (S4), re-measured after the upstream sync
  (17g, ef4540b87): every tool, Rust at ce6c83265 (upstream `9eab3046a`)
  against the patched 9eab3046a OCaml tools (`runs/17/g/patched-17g`), on
  one idle node taken whole (n051, 64 cores), serially, sides
  interleaved, 3–5 runs per side; median wall time and median peak RSS.
  Script, raw data: `/data/fengs/kappa-hpc/runs/17/g/s4/` (`s4.sh`, PBS
  377700; agent rows `s4c.sh`, `s4d.sh`, PBS 377783, 377785).

  | Case | OCaml s | Rust s | OCaml MB | Rust MB |
  |---|---|---|---|---|
  | KaSa `n_phos_sites_9 -syntax 3`, no reachability | 52.82 | 27.65 | 3406.1 | 2643.5 |
  | KaSa `n_phos_sites_10 -syntax 3`, no reachability | 295.23 | 149.84 | 16827.6 | 12728.3 |
  | KaSa `big_1 -syntax 3`, no reachability | 2.29 | 2.03 | 412.6 | 371.1 |
  | KaSa reachability, TGF_21 | 0.64 | 0.38 | 89.4 | 81.0 |
  | KaSa `--compute-symmetries`, TGF_21 | 0.27 | 0.09 | 23.0 | 23.0 |
  | KaSa `--compute-symmetries`, machine | 0.22 | 0.11 | 20.0 | 18.0 |
  | KaDE `n_phos_sites_10` | 33.04 | 2.10 | 301.0 | 105.1 |
  | KaDE `n_phos_sites_10 --with-symmetries Backward` | 30.04 | 19.25 | 2576.3 | 2014.9 |
  | KaSim `big`, 200k events | 6.75 | 3.17 | 750.1 | 352.5 |
  | KaSim `minikai`, 1M events | 34.70 | 20.71 | 11.7 | 6.0 |
  | KaSim `toy_Wnt`, 400k events | 15.75 | 8.82 | 121.8 | 9.0 |
  | KaSim `egfr_net`, 40k events | 13.30 | 5.87 | 685.0 | 463.0 |
  | KaSim `tgf_21`, 200k events | 12.72 | 6.28 | 53.0 | 26.0 |
  | KaStor `--none`, link_passing_strong3 trace | 2.20 | 1.62 | 75.1 | 49.4 |
  | KaStor `--none`, link_passing_strong1 trace | 0.84 | 0.61 | 37.0 | 22.9 |
  | KaStor `--weak`, link_passing_strong3 trace | 2.61 | 1.39 | 63.9 | 51.8 |
  | KaStor `--weak`, link_passing_strong1 trace | 0.77 | 0.53 | 31.0 | 22.0 |
  | KaStor `--strong`, link_passing_strong3 trace | 2.71 | 1.47 | 66.1 | 51.9 |
  | KaStor `--strong`, link_passing_strong1 trace | 2.16 | 1.46 | 31.0 | **32.4** |
  | KaMoHa `ProjectParse`, `n_phos_sites_10` (an error answer since 9eab3046a) | 0.20 | 0.19 | 58.7 | 49.5 |
  | KaMoHa `ProjectParse`, incremental-KaSa `tgf/20180419/full.ka` | 0.04 | 0.02 | 22.0 | 6.3 |
  | KaSaAgent INIT + contact map + dead rules, `n_phos_sites_10` | 31.47 | 18.62 | 2692.6 | 1965.7 |
  | KaSimAgent session, `toy_Wnt` to 200k events | 6.70 | 3.99 | 88.9 | 9.0 |

  Rust is faster on every case, from 0.95× (KaMoHa's error answer on
  `n_phos_sites_10`) to 16 times faster (KaDE `n_phos_sites_10`); KaSim
  is 1.7–2.3 times faster, KaStor 1.4–1.9 times, KaSa 1.1–3 times. Rust
  uses less memory on every case except two: KaSa `--compute-symmetries`
  on TGF_21 (equal) and KaStor `--strong` on the link_passing_strong1
  trace (+5%, in bold). The KaSimAgent row's Rust peak is bounded by the
  Python driver that is measured with it.

  What changed against the measurement at the base version (S4,
  2026-12-25, (wrap, d6796303b); Rust at c21767c1c against the unpatched
  `7f8fd869c` OCaml tools, n085; re-measured at fa24e7da9 with the same
  result, PBS 375896, `runs/11/s4b/`):
  - the two KaSa `n_phos_sites` rows measured an error exit: these are
    syntax-3 models, and KaSa ran them as syntax 4 (both sides exited
    with `Malformed_Decl` in about 0.1 s, 25–65 MB); they now run with
    `-syntax 3` and analyse the model;
  - KaSa reachability on TGF_21 takes less time on both sides (base:
    OCaml 1.33 s, Rust 0.80 s; 100.0 and 85.0 MB): upstream's KaSa
    changed (Phase 17d);
  - KaSa `--compute-symmetries` on TGF_21: Rust's peak is now equal to
    OCaml's (base: 23.0 vs 23.5 MB, +2%);
  - KaMoHa: upstream's new left-/right-hand side site check rejects
    `n_phos_sites_10` in `ProjectParse` (base: 0.78 s and 0.38 s, 273.9
    and 112.4 MB for the whole parse); the incremental-KaSa TGF model is
    the parse that is measured now; `ProjectParse` takes its `force`
    argument (17f);
  - the KaSimAgent row uses a load request rebuilt from the 9eab3046a
    AST (KaMoHa's parse of `toy_Wnt.ka`; base: 6.57 s and 4.01 s);
  - every other row is within run-to-run noise of the base table.

## Differential testing against OCaml

Correctness is checked by running the Rust and OCaml tools on the same
inputs and comparing their outputs byte for byte. This needs a build of
the OCaml tools, called the *oracle*.

### Building the OCaml oracle

Use OCaml 4.14: OCaml 5 changed `Random`. The setup is described in
[`docs/rust-rewrite/ORACLE.md`](../docs/rust-rewrite/ORACLE.md):

```sh
opam switch create kappa-oracle ocaml-base-compiler.4.14.2
eval $(opam env --switch=kappa-oracle)
opam install . --deps-only -y
dune build @install dev/oracle/kappa_oracle.exe   # OCaml tools in _build/install/default/bin
```

Some tests also need other OCaml executables from `dev/oracle`, such as
the KaSa and KaDE stage oracles. Their executable names are in
`dev/oracle/dune` and `dev/oracle/kade/dune`. The script or test that
needs one names it, for example
`dune build dev/oracle/oracle_kasa_frontend.exe`.

### Cargo tests

```sh
cd rust
cargo test --release
cargo clippy --release --all-targets   # the gates require 0 warnings
```

Many tests compare with the oracle: the Layer-2 module oracles,
`_build/install/default/bin`, and the lockstep traces. There are three
modes:

| Mode | How | What the oracle tests do |
|---|---|---|
| live (default) | nothing set | run the OCaml oracle; they **fail** when it is missing, so that they are never skipped silently. `KAPPA_ORACLE` points at another `kappa_oracle.exe` |
| golden replay | `KAPPA_GOLDEN=SET` | read the OCaml answers from a recorded golden set (TESTING.md §6); a missing record fails the test |
| no oracle | `KAPPA_ORACLE=none` | return at once and print `SKIP (KAPPA_ORACLE=none) <test>` on stderr (shown in `cargo test` output); every other test runs. This is the CI mode. `KAPPA_SKIP_ORACLE=1` is the older spelling. It cannot be combined with `KAPPA_GOLDEN` |

With `KAPPA_ORACLE=none` and no OCaml, Python or golden set on the
machine, `cargo test --release --workspace` passes 327 tests (2 ignored)
in 124 test executables and 26 doc-test groups; 85 of them return at the
`SKIP` check, so 242 run (13, a2cbf9958). The 35 test executables whose tests all skip are the
Layer-2 oracle tests of `kappa-ds`, `kappa-grammar`, `kappa-cflow`,
`kappa-sim`, `kappa-sitegraph`, `kappa-symmetries` and `ocaml-compat`
(all but `oracle_collections` and `oracle_format`), `kappa-kasa`'s
`oracle_frontend`, `kappa-toolset`'s `oracle_setmap`, `kappa-logging`'s
`oracle_loggers` and `kasa`'s `oracle_reachability`, `kasim`'s `integration_tier_a`, `lockstep_tier_a`,
`fuzz_regressions`, `messages_fuzz` and `non_utf8`, and `kastor`'s
`compare_ocaml`; twelve more skip some of their tests and run the
Rust-only ones. The list is in
`docs/rust-rewrite/TESTING.md`, section 8.

Some tests compare with OCaml binaries patched for the fixed upstream
bugs. They take them from `KNOWN_DIFFS_PATCHED_BIN` (see KNOWN_DIFFS.md;
the final gates use `/data/fengs/kappa-hpc/runs/11/patched-b7/bin` (ub155, 2117e3d42; before: patched-b6), which
has every patch, see TESTING.md).

### Comparison scripts

Each script runs the OCaml and the Rust tools and compares everything
they write. Its usage is in its header.

| Script | Compares |
|---|---|
| `dev/oracle/integration_compare.sh OCAMLBIN RUSTBIN OUTDIR [KIND ...]` | the upstream integration tests (`tests/integration`). By default only KaSim is Rust; `RUST_TOOLS="KaSim KaStor KaSa KaDE"` makes the other tools Rust too |
| `dev/oracle/lockstep_suite.sh KAPPABIN/ OUTDIR [EVERY]` + `lockstep_compare.sh REF CAND` | event-by-event simulation traces of the integration tests ([LOCKSTEP.md](../docs/rust-rewrite/LOCKSTEP.md)) |
| `dev/oracle/lockstep_examples.sh`, `examples_compare.sh` | every `examples/**/*.ka`, with several seeds |
| `dev/oracle/interactive_compare.sh` | interactive KaSim sessions |
| `dev/oracle/kasa_cli_compare.sh`, `dev/oracle/kasa_compare.py` | the KaSa binary: command lines, integration tests, examples, fuzz models |
| `dev/oracle/kade_compare.py` | the KaDE binary: every backend and option set |
| `dev/oracle/kasa_agent_compare.sh`, `agent_compare.sh`, `kamoha_compare.py`, `switchman_compare.py`, `agents_cli_compare.py` | the agents, and kappy on a Rust or a mixed stack |
| `dev/oracle/kasa_*_oracle.sh` | KaSa internal stages (frontend, influence, reachability, mvbdu, numerical domains, symmetries) |
| `dev/fuzz/kafuzz.py` | random Kappa models, for KaSim (`run`), KaSa (`kasa`) and KaDE (`kade`) ([FUZZ.md](../docs/rust-rewrite/FUZZ.md)) |

A typical first check, after building both sides:

```sh
dev/oracle/integration_compare.sh _build/install/default/bin rust/target/release /tmp/integ
```

The complete gate suite, how fixed upstream bugs are handled in it (the
known-diff registry and the patched oracle), and how to add a fix are
described in
[`docs/rust-rewrite/TESTING.md`](../docs/rust-rewrite/TESTING.md).
The full gates are heavy: they need hours of CPU time on many cores. On a
shared machine or cluster, run them as batch jobs.
