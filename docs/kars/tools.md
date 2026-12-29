# The tools

Every KaRS tool has the same name, command line and output as its OCaml
original in KappaTools, so the Kappa documentation and existing scripts
apply unchanged. `KaSim --help` (and the same for each tool) lists the
options.

## Binaries

| Binary | Crate | OCaml original | What it does |
|---|---|---|---|
| `KaSim` | `kasim` | `core/main/KaSim.ml` | The stochastic simulator: batch, interactive (`-mode interactive`) and the default mode with Ctrl-C pause. Writes plots, snapshots, flux maps, `$PRINT` files and traces. Starts `KaStor` for `$TRACK` stories. |
| `KaStor` | `kastor` | `core/agents/KaStor.ml` | Computes causal stories from a KaSim trace, with weak, strong and no compression. |
| `KaSa` | `kasa` | `core/KaSa_rep/main/KaSa.ml` | The static analyser: contact map, influence map, reachability analysis, flow of information, symmetries, and dead rules and agents. |
| `KaSaIncremental` | `kasa` | `core/KaSa_rep/main/KaSaIncremental.ml` | The incremental static analyser: the KaSa analysis of a model, then commands read on stdin that enable, disable or patch the rules of the working set. |
| `KaDE` | `kade` | `core/odes/KaDE.ml` | Generates ODEs, with the Octave, Matlab, Mathematica, Maple, SBML and DOTNET backends, symmetry reduction and truncation. |
| `KaSimAgent` | `kasim` | `core/agents/KaSimAgent.ml` | The simulation agent of `KappaSwitchman`: JSON messages on stdin and stdout. |
| `KaSaAgent` | `kasa` | `core/agents/KaSaAgent.ml` | The static-analysis agent of `KappaSwitchman`. |
| `KaMoHa` | `kamoha` | `core/agents/KaMoHa.ml` | The model-handler agent: file catalog, parsing, AST output. |
| `KappaSwitchman` | `switchman` | `core/agents/KappaSwitchman.ml` | The front agent of pyKaRS (and kappy). Starts the other agents and routes requests to them. |
| `kars` | `kars` | (none) | The entry point of KaRS (below). |
| `kappa-gui`, `kappa-gui-server` | `kappa-gui-app`, `kappa-gui-server` (in `rust/gui`) | (none; replaces the OCaml/JavaScript UI) | The GUI and its engine over HTTP ([gui.md](gui.md)). |

A tool that starts another tool looks for it in the directory of its own
executable, as OCaml does: `KaSim` looks for `KaStor`, and
`KappaSwitchman` for `KaMoHa`, `KaSimAgent` and `KaSaAgent`. Keep the
binaries together, as `rust/target/release/` and the release archives do.

Not ported from KappaTools: the JavaScript web app and its Electron shell
(replaced by the new GUI), the js_of_ocaml builds, and the Tk argument GUI
(`superargTk`).

The agents speak the OCaml protocol byte for byte, so mixed stacks work
too (for example the OCaml switchman with the Rust `KaSimAgent`). The
protocols, the scheduling of a running simulation and KaSim's interactive
mode are described in [docs/rust-rewrite/AGENT.md](../rust-rewrite/AGENT.md).

## `kars`, the entry point

`kars` is a small program that is installed next to the tools:

```text
kars                     the version and the tools, with where each is
kars --help | -h         the same
kars --version | -V      the version
kars TOOL [ARGS...]      runs TOOL ARGS... (TOOL: KaSim, KaSa, ...)
```

`kars TOOL` runs the TOOL found in the directory of `kars` (symbolic
links resolved), so `kars KaSim` always runs the KaSim of the same build.
TOOL is one of `KaSim`, `KaSa`, `KaStor`, `KaDE`, `KaSaIncremental`,
`KaMoHa`, `KaSimAgent`, `KaSaAgent` and `KappaSwitchman`, in any case
(`kars kasim`). The tool gets ARGS unchanged and its exit status is
`kars`'s; on Unix the tool replaces the `kars` process. `kars` exits with
2 for a name that is not a tool and 127 when the tool is missing from its
directory.

## Platforms

| Platform | Tools | Release archive |
|---|---|---|
| Linux x86_64 | all | yes |
| Linux aarch64 | all | yes |
| macOS arm64 and x86_64 | all | only when the release workflow got a macOS runner ([install.md](install.md#release-archives)) |
| Windows x86_64 | all but `KappaSwitchman` | yes |

The differential tests against the OCaml tools run on Linux x86_64. CI
builds and tests every platform above (`KAPPA_ORACLE=none`, no OCaml; the
macOS jobs when GitHub gives them a runner).

**Windows.** `KappaSwitchman` does not exist on Windows: it starts its
agents with `fork`/`execvp` and polls their pipes. Its Windows binary only
says it is not available and exits with code 2, and the Windows archive and
wheel leave it out. `kars.KappaStd` and the GUI's KappaSwitchman engine
therefore need Linux or macOS; the agents themselves can be run directly.
Other differences on Windows:

- file and directory permission bits are not set;
- Ctrl-C does not interrupt a read of the standard input that is waiting
  (interactive mode, `KaStor` as an agent): the pause or break takes effect
  at the next event or input line;
- command-line arguments, file names and paths are UTF-16 on Windows; the
  tools see them as UTF-8;
- the temporary directory is `%TEMP%`, the host name `%COMPUTERNAME%`.

Clone with `git config core.autocrlf false` on Windows if you run the
tests: they compare outputs byte for byte with files of the repository. The
details: [rust/README.md](../../rust/README.md#platforms).

## Version strings

`--version`, KaSim's usage header and the `Kappa Static Analyzer (V)`
header lines of KaSa print the version of the Rust build (deviation DV-2,
[compatibility.md](compatibility.md)). It is computed when cargo builds the
tool:

- release archives and wheels: the release tag (for example `v0.1.0`),
  through `KAPPA_VERSION`;
- a build from a git checkout: the output of `git describe --always --dirty`,
  as dune does for the OCaml tools;
- a build without git (an unpacked source archive, or no `git` program):
  `unkown`, spelled as OCaml spells it.

Set `KAPPA_VERSION` when you build to choose the string:

```sh
KAPPA_VERSION=v0.1.0 cargo build --release
```

`kars --version` prints `kars ` followed by the same string. The pyKaRS
version is the tag without its `v` ([python.md](python.md)).

## Environment variables

For users:

| Variable | Read by | Effect |
|---|---|---|
| `KAPPA_VERSION` | the build (`cargo build`, `dev/pykars/build-wheel.sh`, `rust/gui/packaging/package.sh`) | the version string of the tools, the wheel version (`v` stripped) and the GUI package names |
| `KARS_DIR` | pyKaRS | a directory whose `bin/` holds the agents; kappy's `KAPPY_DIR` is read when it is unset ([python.md](python.md)) |
| `KAPPA_GUI_CONFIG_DIR` | `kappa-gui` | the directory of the GUI's `kappa-gui/workspace.json` ([gui.md](gui.md#workspaces-and-preferences)) |
| `TMPDIR` (`TEMP` on Windows) | `KaSim` | the directory of its temporary files, as OCaml's `Filename.temp_dir_name` |
| `KAPPA_CHECK_INVARIANTS` | `KaSim` | as `--check-invariants` (Rust only): recompute the incremental state from scratch after every loop iteration and stop with exit code 4 on a mismatch; slow, for debugging |

For the tests and the developers (see [developing.md](developing.md)):
`KAPPA_ORACLE`, `KAPPA_SKIP_ORACLE`, `KAPPA_GOLDEN` and the other
`KAPPA_GOLDEN_*` variables, `KNOWN_DIFFS_PATCHED_BIN`, `KAPPA_LOCKSTEP` and
`KAPPA_LOCKSTEP_EVERY` (lockstep traces), `KAPPA_GUI_SNAPSHOTS`,
`KAPPA_AGENTS_DIR`, `KAPPA_GUI_NO_AGENTS`, and the pyKaRS build variables
`KARS_BIN_DIR`, `KARS_TARGET`, `KARS_WHEEL_PLAT` and `KARS_VERSION`.
