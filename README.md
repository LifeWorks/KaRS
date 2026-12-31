# KaRS: the Kappa tools in Rust

[![rust](https://github.com/LifeWorks/KaRS/actions/workflows/rust.yml/badge.svg)](https://github.com/LifeWorks/KaRS/actions/workflows/rust.yml)

KaRS is a rewrite in Rust of [KappaTools](https://github.com/Kappa-Dev/KappaTools),
the tools for [Kappa](https://kappalanguage.org), a language for rule-based
models of biological systems. The tools keep their names, command lines and
outputs: for the same model, options and `-seed`, each KaRS tool writes the
same bytes as the OCaml tool, down to the random draws of a simulation. This
is checked by differential testing against the OCaml tools. The few
intended differences, and the upstream bugs fixed in KaRS, are listed in
[Compatibility](docs/kars/compatibility.md). Every tool is also faster than
its OCaml original on every benchmark case ([Performance](docs/kars/performance.md)).

| Tool | What it does |
|---|---|
| `KaSim` | the stochastic simulator (plots, snapshots, flux maps, traces, stories through `KaStor`) |
| `KaSa` | the static analyser (contact map, influence map, reachability, symmetries, dead rules) |
| `KaSaIncremental` | the incremental static analyser (enable, disable and patch rules) |
| `KaStor` | causal stories from a KaSim trace |
| `KaDE` | ODE generation (Octave, Matlab, Mathematica, Maple, SBML, DOTNET) |
| `KaMoHa`, `KaSimAgent`, `KaSaAgent`, `KappaSwitchman` | the agents behind the Python client and the GUI |
| `kars` | an entry point that lists the tools and runs them (`kars KaSim ...`) |
| `kappa-gui`, `kappa-gui-server` | a desktop and browser GUI (egui), and its engine over HTTP |

pyKaRS (`pip install pykars`, `import kars`) is the Python client: the API
of Kappa's `kappy`, with the Rust agents bundled.

## Install

- **Release archives.** Each [GitHub release](https://github.com/LifeWorks/KaRS/releases)
  has `kars-TAG-TARGET.tar.gz` (`.zip` on Windows) with the command-line
  tools, `kars` and the agents, for Linux x86_64 and aarch64 and Windows
  x86_64 (macOS: see [Status](#status)). Unpack it and keep the binaries
  together.
- **From source.** With a Rust toolchain ([rustup](https://rustup.rs)) and a
  C compiler:
  ```sh
  cd rust && cargo build --release     # binaries in rust/target/release/
  ```
- **Python.** `pip install pykars`.
- **GUI.** The releases have GUI packages (Linux tar.gz and AppImage,
  Windows zip, a static web site); from source:
  `cd rust/gui && cargo install --path app --locked`.

Details, `cargo install` and the requirements: [docs/kars/install.md](docs/kars/install.md).

## Quick start

With the tools on `PATH` (or `./` in front of them, in the unpacked
archive), simulate a model for 100 time units, a plot point every 0.5:

```sh
KaSim examples/abc.ka -l 100 -p 0.5 -o abc.csv
kars KaSim examples/abc.ka -l 100 -p 0.5 -o abc.csv   # the same, through kars
kars                                                  # the version and the tools
```

Open the GUI on a model: `kappa-gui examples/abc.ka`.

From Python:

```python
import kars

client = kars.KappaStd()
client.add_model_string("%agent: A(x)\n%init: 100 A()\n"
                        "'r' A(x[.]), A(x[.]) -> A(x[1]), A(x[1]) @ 0.01\n"
                        "%obs: 'AA' |A(x[_])|\n")
client.project_parse()
client.simulation_start(kars.SimulationParameter(0.1, "[T] > 10"))
client.wait_for_simulation_stop()
plot = client.simulation_plot()
client.shutdown()
```

For the Kappa language itself, see the
[documentation on kappalanguage.org](https://kappalanguage.org/documentation).

## Documentation

User documentation is in [docs/kars/](docs/kars/README.md):

- [Installing](docs/kars/install.md)
- [The tools](docs/kars/tools.md): binaries, `kars`, platforms, version strings, environment variables
- [The GUI](docs/kars/gui.md)
- [pyKaRS, the Python client](docs/kars/python.md) (and [python/README.md](python/README.md), its PyPI page)
- [Compatibility with the OCaml tools](docs/kars/compatibility.md)
- [Performance and memory](docs/kars/performance.md)
- [Developing KaRS](docs/kars/developing.md): building, tests, CI, releases, upstream syncs
- [Changelog](docs/kars/CHANGELOG.md)

For developers: [rust/README.md](rust/README.md), the developer reference,
and [docs/rust-rewrite/](docs/rust-rewrite/README.md), the records of the
rewrite (plan, test gates, deviations, upstream bugs).

## Relation to KappaTools

KaRS is a fork of [Kappa-Dev/KappaTools](https://github.com/Kappa-Dev/KappaTools)
(formerly KaSim), the work of the Kappa developers (see [AUTHORS](AUTHORS)).
The Kappa language, its documentation and the original tools are at
[kappalanguage.org](https://kappalanguage.org). KaRS is distributed under
the same licence, the GNU Lesser General Public License version 3
([LGPL-LICENSE](LGPL-LICENSE)).

- **The OCaml tree stays.** The OCaml sources (`core/`, `gui/`, `kappy/`,
  the dune and opam files) are kept as the reference implementation: the
  differential tests compare the Rust tools with them, and upstream work is
  merged into them and then ported to Rust. KaRS follows upstream
  KappaTools `master` at commit `9eab3046a` (2026-12-23). How a sync is
  done: [docs/rust-rewrite/UPSTREAM_SYNC.md](docs/rust-rewrite/UPSTREAM_SYNC.md).
  Upstream's README, with the instructions for building and using the OCaml
  tools: [docs/upstream/KappaTools-README.md](docs/upstream/KappaTools-README.md).
- **`kappy` and `pykars`.** `kappy` is the official Python client, with the
  OCaml tools. `pykars` is its copy for KaRS, with the module `kars` and
  the Rust agents. They share no module or file, so both can be installed
  in the same environment ([docs/kars/python.md](docs/kars/python.md)).

## Status

Version 0.2.0 is the current release (0.1.0 was the first; changes in
[docs/kars/CHANGELOG.md](docs/kars/CHANGELOG.md)). Every OCaml command-line tool and agent
is ported, and a new GUI replaces the OCaml/JavaScript one. The full
differential test suite passes against the OCaml tools of upstream
`9eab3046a`, with the fixed upstream bugs patched into them ([docs/rust-rewrite/TESTING.md](docs/rust-rewrite/TESTING.md)).

- **macOS.** The code supports macOS (arm64 and x86_64) and the CI
  workflows have macOS jobs, but GitHub often gives this repository's macOS
  arm64 jobs no runner. The macOS builds are therefore added to a release
  after it is published, by a separate run; until then the release notes
  name the missing platforms, PyPI has only the pure pyKaRS wheel for
  macOS, and macOS users can build from source
  ([docs/kars/install.md](docs/kars/install.md)).
- **Windows.** Every tool but `KappaSwitchman` works; `kars.KappaStd` and
  the GUI's KappaSwitchman engine therefore need Linux or macOS
  ([docs/kars/tools.md](docs/kars/tools.md#platforms)).
