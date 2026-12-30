# Developing KaRS

This page is an overview for people who change KaRS. The details are in the
developer reference, [rust/README.md](../../rust/README.md), and in the
development records of the rewrite, [docs/rust-rewrite/](../rust-rewrite/README.md).

## Repository layout

| Path | Contents |
|---|---|
| `rust/` | the cargo workspace of the tools: one crate per OCaml directory (`kappa-ds`, `kappa-grammar`, `kappa-sim`, `kappa-kasa`, ...) and one per binary (`kasim`, `kasa`, `kastor`, `kade`, `kamoha`, `switchman`, `kars`), plus test-only binaries |
| `rust/gui/` | the GUI's own cargo workspace (`kappa-gui-api`, `-core`, `-app`, `-server`, `-web`, `-worker`) |
| `python/` | pyKaRS: the `kars` package, its tests, `pyproject.toml` and `hatch_build.py` |
| `dev/oracle/`, `dev/fuzz/`, `dev/bench/`, `dev/pykars/` | the differential-test harnesses, the random-model fuzzer, the benchmarks, the wheel scripts |
| `core/`, `gui/`, `kappy/`, `tests/`, dune and opam files | the OCaml tree of upstream KappaTools: the reference implementation, kept as upstream has it apart from a few test hooks |
| `docs/kars/` | user documentation |
| `docs/rust-rewrite/` | the records of the rewrite: plan, test gates, deviations, upstream bugs |

## Building

```sh
cd rust && cargo build --release        # the tools, rust/target/release/
cd rust/gui && cargo build --release    # the GUI
```

The requirements, the `release` and `dist` profiles, the version string,
`cargo install` and the table from `make`/dune to cargo:
[rust/README.md](../../rust/README.md#building-from-source). The GUI's build,
tests and browser build: [docs/rust-rewrite/GUI.md](../rust-rewrite/GUI.md)
§7.

## Tests

```sh
cd rust
KAPPA_ORACLE=none cargo test --release --workspace   # no OCaml needed (as CI)
cargo clippy --workspace --all-targets -- -D warnings
```

Without `KAPPA_ORACLE=none`, the tests that compare with the OCaml tools
run them and fail when they are missing. They can also replay recorded
OCaml answers from a golden set (`KAPPA_GOLDEN=SET`). The three modes:
[rust/README.md](../../rust/README.md#cargo-tests).

### Differential testing

Correctness is checked by running the Rust and the OCaml tools (the
*oracle*, built with OCaml 4.14) on the same inputs and comparing their
outputs byte for byte, at several levels:

- module oracles: OCaml functions called from the Rust tests;
- lockstep traces: event-by-event simulation traces, compared line by line
  ([LOCKSTEP.md](../rust-rewrite/LOCKSTEP.md));
- whole tools: the upstream integration tests, every example model, the
  agents' protocols ([INTEGRATION.md](../rust-rewrite/INTEGRATION.md));
- random models from `dev/fuzz/kafuzz.py` ([FUZZ.md](../rust-rewrite/FUZZ.md)).

Fixed upstream bugs are handled by patching the same fixes into the OCaml
oracle and a registry of known differences
([KNOWN_DIFFS.md](../rust-rewrite/KNOWN_DIFFS.md)). The full gate suite
takes hours of CPU time on many cores and runs as batch jobs on a cluster;
the golden set it records (826 MB) is not published. Building the oracle:
[ORACLE.md](../rust-rewrite/ORACLE.md); the gates and how to fix an upstream
bug: [TESTING.md](../rust-rewrite/TESTING.md); the comparison scripts:
[rust/README.md](../../rust/README.md#comparison-scripts).

## Continuous integration

GitHub Actions workflows (`.github/workflows/`), all with Rust 1.100.0,
the toolchain of the test gates:

| Workflow | When | What |
|---|---|---|
| `rust.yml` | pushes and pull requests that touch `rust/` (not `rust/gui/`) | build, clippy `-D warnings` and `cargo test` with `KAPPA_ORACLE=none` on Linux x86_64 and aarch64 and Windows x86_64; macOS arm64 in manual runs |
| `gui.yml` | changes to `rust/gui/` or `rust/crates/` | the GUI's build, clippy and tests on Linux and Windows (macOS in manual runs); the browser build and its test; a Linux package dry run |
| `pykars.yml` | changes to `python/` or `dev/pykars/` | a platform wheel built and tested on Linux and Windows (macOS in manual runs); on Linux also next to the official `kappy` and the pure wheel |
| `rust-release.yml` | a pushed tag `v*`, or a manual run | the release (below) |
| `ci.yml` | upstream's workflow for the OCaml tree | unchanged apart from guarded deploy steps and `webapp-macos` (upstream only) |

No workflow needs OCaml or the golden set. Details:
[rust/README.md](../../rust/README.md#continuous-integration-and-releases).

macOS runs only in manual runs (`gh workflow run rust.yml`, likewise
`gui.yml` and `pykars.yml`), where a macOS failure does not fail the run:
GitHub often gives this repository's macOS jobs no runner, and a job
cancelled that way fails the whole run, even with `continue-on-error`.
Upstream's `ci.yml` skips its `webapp-macos` job outside Kappa-Dev.

## Releases

A release is made by pushing a tag `vX.Y.Z`. `rust-release.yml` then:

1. builds the tools with the `dist` profile and `KAPPA_VERSION` set to the
   tag, for Linux x86_64 and aarch64 (Ubuntu 22.04) and Windows x86_64,
   plus macOS aarch64 and x86_64 when the repository variable
   `RELEASE_MACOS` is `true` (job `plan`; GitHub has not given this
   repository's macOS jobs a hosted runner: they wait about 50 minutes and
   are cancelled, and with them in the run the release job of v0.1.0's
   first attempt was skipped), and packs `kars-TAG-TARGET.tar.gz` (`.zip`
   on Windows) with the top-level `README.md` and `LGPL-LICENSE`;
2. builds a pyKaRS platform wheel per target from the same binaries (on
   Linux rebuilt against glibc 2.17 for a `manylinux2014` wheel) and tests
   it where the runner can run it, and the pure wheel once;
3. builds the GUI packages per platform and the browser site
   (`rust/gui/packaging/package.sh`);
4. job `release`: creates the GitHub release named `KaRS TAG` with every
   archive, wheel and package, their `.sha256` files and `SHA256SUMS`. It
   publishes even when some platform jobs failed, and the notes name the
   missing platforms (macOS, unless `RELEASE_MACOS` is `true`);
5. job `pypi`: uploads the wheels to PyPI (project `pykars`) by trusted
   publishing (no token is stored; PyPI accepts uploads from
   `rust-release.yml` in the GitHub environment `pypi`), only when the
   repository variable `PYPI_PUBLISH` is `true`. A platform without a
   wheel (macOS without a runner) falls back to the pure wheel on PyPI.

A manual run (`workflow_dispatch`) with the input `add_macos` empty runs
every build job as a trial, with the version `v0.0.0.dev0` and without a
release or upload.

macOS is added to a release afterwards: a manual run with `add_macos` set
to the tag (e.g. `v0.1.0`) builds only the macOS jobs, from the tag's
sources, and job `release-add` adds their archives, GUI packages and
wheels to the existing release (replacing files already there), extends
`SHA256SUMS` and updates the notes' list of missing platforms; job `pypi`
then uploads the macOS wheels to the existing PyPI version (files already
there are skipped). x86_64 macOS runs on an Intel runner
(`macos-15-intel`), a separate pool from the arm64 runners that GitHub
often has no capacity for; aarch64 runs on the input `arm_runner`
(`macos-15`, or `macos-15-intel` to cross-compile it without testing).
When a macOS job gets no runner, run it again (or re-run its failed jobs).
From the command line:
`gh workflow run rust-release.yml -f add_macos=v0.1.0 [-f arm_runner=macos-15-intel]`. Before a
release, add its entry to [CHANGELOG.md](CHANGELOG.md).

## Following upstream

The OCaml tree is merged from upstream KappaTools, and the changes are
ported to Rust with the differential tests as the guide: survey, merge on a
branch, rebuild the oracles and rebase the known-diff patches, port until
the gates pass, record a new golden set, carry kappy changes into `kars`.
The procedure and the record of each sync:
[docs/rust-rewrite/UPSTREAM_SYNC.md](../rust-rewrite/UPSTREAM_SYNC.md).
README.md is KaRS's own; upstream's README is kept in
[docs/upstream/KappaTools-README.md](../upstream/KappaTools-README.md).

## Rules of the rewrite

- Every Rust tool writes the same bytes as the OCaml tool; a difference
  is a bug, a documented deviation
  ([DEVIATIONS.md](../rust-rewrite/DEVIATIONS.md)) or a fixed upstream bug
  ([UPSTREAM_BUGS.md](../rust-rewrite/UPSTREAM_BUGS.md)).
- Upstream bugs are recorded in UPSTREAM_BUGS.md and fixed through the
  known-diff mechanism, so that the gates still compare strictly.
- The binary names and the `kappa-*` crate names stay as they are.
