# KaRS developer reference

This is the developer reference of KaRS, the Kappa tools in Rust
(https://github.com/LifeWorks/KaRS): how the tools are built, tested,
packaged and released. `rust/` is the cargo workspace of the command-line
tools; the GUI is the separate workspace `rust/gui/`. The tools keep the
names (KaSim, KaSa, KaStor, KaDE, ...), command lines and output of the
OCaml KappaTools; `kars` is an entry point that lists and runs them, and
pyKaRS (`pip install pykars`, `import kars`) is the Python client.

**User documentation** (installing, the tools, the GUI, pyKaRS, the
differences from the OCaml tools, performance) is in
[docs/kars/](../docs/kars/README.md), online at
https://github.com/LifeWorks/KaRS/tree/main/docs/kars. (A release archive
carries the top-level README.md as its `README.md`.)

The OCaml sources the port was made from are in `core/`, at KappaTools
4.1.3, commit `7f8fd869c`; since Phase 17 (17g) the port follows upstream
KappaTools `master` at commit `9eab3046a` (2026-12-23: incremental and
parametric KaSa, KaSa version `4.01 (incremental)`, working sets, model
patches, the syntax-4 sanity checks), merged into `core/`
([UPSTREAM_SYNC.md](../docs/rust-rewrite/UPSTREAM_SYNC.md)). The port has two goals:

- **Same output as OCaml.** For the same model, options and `-seed`, every
  Rust tool writes the same bytes as the OCaml tool: plots, snapshots,
  stories, KaSa and KaDE outputs, messages and exit codes. This holds down
  to the random draws of a simulation. The only exceptions are the
  documented deviations and the upstream bugs fixed on purpose
  ([docs/kars/compatibility.md](../docs/kars/compatibility.md)).
- **Faster and smaller.** In the final measurement every Rust tool is
  faster than the OCaml one on every benchmark case, and uses less memory
  on all but two cases
  ([docs/kars/performance.md](../docs/kars/performance.md)).

Status (v0.1.0): the port is complete. Every tool is ported; of the 155
recorded upstream bugs, 140 are fixed in Rust, 3 needed no change, 2 are
not fixed by decision and 10 (new in upstream `9eab3046a`, but UB-170) are
reproduced ([UPSTREAM_BUGS.md](../docs/rust-rewrite/UPSTREAM_BUGS.md)); the
full gate suite is green against the patched OCaml oracle. Phases 11–12
froze the oracle into golden files and removed every OCaml tool from the
Rust build; Phase 13 (13, a2cbf9958) added `cargo install`, the `dist`
profile, builds without git, the `KAPPA_ORACLE=none` test mode, Linux
aarch64, macOS and Windows support, and the CI and release workflows;
Phase 14 (14, 61f08fd19) packaged kappy as wheels that bundle the Rust
agents, renamed pyKaRS (module `kars`) in Phase 18 (see "pyKaRS"); Phase 15
is the GUI; Phase 16 keeps the OCaml tree as the reference implementation;
Phase 17 synced with upstream `9eab3046a`.

The plan, the test strategy and the full progress log are in
[`docs/rust-rewrite/PLAN.md`](../docs/rust-rewrite/PLAN.md); the other
development records are listed in
[docs/rust-rewrite/README.md](../docs/rust-rewrite/README.md).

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
command builds every tool (the binaries of
[docs/kars/tools.md](../docs/kars/tools.md#binaries), the same names as
the OCaml `dune build @install`) and the test-only binaries. They are written to `rust/target/release/`. Use the release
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
(`kasa-reachability-oracle`, `kasa-json-oracle`) out of the installation;
add `--bin KaSaIncremental` for the incremental analyser (the release
archives include it).
Each command builds in a fresh temporary directory; set
`CARGO_TARGET_DIR` to one directory to share the work between them. The
installed binaries are the release profile's. Alternatively, copy the
tools of `rust/target/release/` (or `target/dist/`) to a
directory of your choice, or take a release archive (see "Continuous
integration and releases" and
[docs/kars/install.md](../docs/kars/install.md)).

## The binaries

The tools (KaSim, KaStor, KaSa, KaSaIncremental, KaDE, KaSimAgent,
KaSaAgent, KaMoHa, KappaSwitchman, kars), with their crates and OCaml
originals, are listed in
[docs/kars/tools.md](../docs/kars/tools.md#binaries), and the `kars` entry
point is described there.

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
  runs every build job as a trial, without a release, or, with the input
  `add_macos=TAG`, only the macOS jobs, adding them to that release and
  to PyPI (docs/kars/developing.md, "Releases").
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

Any difference that is not listed is a bug. The user-visible summary (the
deviations DV-1 to DV-5, the fixed upstream bugs by effect, the bugs still
reproduced, the upstream `.ref` files that no longer match) is
[docs/kars/compatibility.md](../docs/kars/compatibility.md). The full
records: [`docs/rust-rewrite/DEVIATIONS.md`](../docs/rust-rewrite/DEVIATIONS.md)
and [`docs/rust-rewrite/UPSTREAM_BUGS.md`](../docs/rust-rewrite/UPSTREAM_BUGS.md);
[`docs/rust-rewrite/KNOWN_DIFFS.md`](../docs/rust-rewrite/KNOWN_DIFFS.md)
explains how the test gates still check the fixed tools strictly.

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

Installing a wheel, which wheels exist for which platforms, where
`KappaStd` finds the agents (`candidate_bin_dirs()`), using the agents of a
build directory, installing next to the official kappy and migrating from
kappy: [docs/kars/python.md](../docs/kars/python.md). The wheels have no
Python dependency and are `py3-none` (the binaries do not link to Python);
the release workflow builds one per target (see "Continuous integration
and releases"), and the Windows wheel has no `KappaSwitchman` (see
"Platforms"). With no bin directory found, `KappaStd()` raises
`KappaError` and lists where it looked (before Phase 14 it tried to run a
missing `bin/KappaSwitchman`). `dev/pykars/test-wheel.sh` checks the
installation next to kappy with `WITH_KAPPY=kappy` (CI, on Linux).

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
recorded; else `fallback-version` of `python/pyproject.toml` (0.1.0) `+g<sha>`. The crate version (0.1.0) is not used.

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

User guide of the GUI (install, run, projects, engines, incremental
analysis, browser build): [docs/kars/gui.md](../docs/kars/gui.md).

## Performance and memory

The measurements (KaSim in Phase 6c, KaStor, KaSa, KaDE and the agents when
they were ported, the memory redesign, and the final measurement S4 of
every tool, re-measured after the upstream sync) are in
[docs/kars/performance.md](../docs/kars/performance.md). The benchmark
scripts are `dev/bench/bench.sh` (cases in `dev/bench/cases.txt`); after an
upstream sync, re-measure the tools that changed and update that page.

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
