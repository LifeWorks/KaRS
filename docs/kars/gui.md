# The KaRS GUI

`kappa-gui` is the graphical interface of KaRS: an editor for Kappa
models with simulations, plots, static analyses and stories. It replaces
the OCaml/JavaScript web app and its Electron shell of KappaTools. It is a
native Rust app (egui, rendered with wgpu: Vulkan, Metal, DX12 or OpenGL),
and the same app also runs in a web browser. The tools run inside the app,
on the same Rust code as the command-line tools: the plot of a GUI
simulation is the `KaSim` plot for the same seed.

The window title is `KaRS`; the binaries are `kappa-gui` and
`kappa-gui-server`.

## Install

- **Release packages** (each release on
  [GitHub Releases](https://github.com/LifeWorks/KaRS/releases)):
  - Linux: `kars-gui-TAG-linux-ARCH.tar.gz` (x86_64, aarch64): unpack and
    run `./kappa-gui` in place, or `./install.sh` to install it for the
    current user (`~/.local/bin`, a menu entry and its icon;
    `./install.sh --uninstall` removes them). Or the AppImage
    `KaRS-TAG-ARCH.AppImage`: `chmod +x` it and run it. Both need X11 or
    Wayland and Vulkan or OpenGL (Mesa is enough), and glibc 2.35 or newer;
    the file dialogs use the XDG desktop portal (`xdg-desktop-portal`).
  - Windows: `kars-gui-TAG-windows-x86_64.zip`: unzip and run
    `kappa-gui.exe`. It is not signed: SmartScreen may ask for
    confirmation ("More info" > "Run anyway").
  - macOS: `kars-gui-TAG-macos-ARCH.zip` with `KaRS.app`, when the release
    has macOS packages ([install.md](install.md#release-archives)). It is
    not signed or notarised: open it the first time with right click >
    Open, or run `xattr -dr com.apple.quarantine KaRS.app`.
  - Browser: `kars-gui-web-TAG.zip`, a static site (see
    [Browser build](#browser-build)).
- **From source**, on any platform:
  ```sh
  cd rust/gui && cargo install --path app --locked     # kappa-gui in ~/.cargo/bin
  cargo run --release -p kappa-gui-app -- path/to/model.ka   # or run it from the checkout
  ```
  `rust/gui` is a cargo workspace of its own (not built by `cargo build` in
  `rust/`). On Linux the build needs the X11, Wayland and xkbcommon
  development packages ([install.md](install.md#gui)); macOS and Windows
  need nothing more.

## Running

```sh
kappa-gui                  # the workspace of the last session
kappa-gui model.ka         # a model, in a new project
kappa-gui https://...ka    # a model from an http(s) URL
```

The window has a menu bar (File, Project, Help), a bar with the projects,
the editor on the left with its diagnostics, and tabs in the centre:

- **Editor.** Kappa syntax highlighting, line numbers, several files per
  project (file tabs; New file, Add file…, Close, Move left/right). Parse
  and compile errors are underlined in red, KaSa's warnings (dead rules
  and agents) in orange; a click on a diagnostic selects its range. The
  project is reloaded 300 ms after the last key stroke; a running
  simulation goes on with its model. File > Open URL… opens a model from
  the web.
- **Simulation controls** (bottom): pause condition, plot period, seed,
  "Store trace"; Start, Pause, Continue, Stop; progress. While paused, the
  intervention field applies effects such as `$ADD 10 A()`, `$SNAPSHOT
  ...`, `$PRINT ...` or `$UPDATE 'k' 1`.
- **Plot.** Log axes, the X axis (time or an observable), observables on
  and off, a window over the last points while running and an offset
  slider once paused; exports CSV, TSV, JSON, SVG and PNG.
- **Log** and **Outputs**: the simulation's log, the `$PRINT` files, "Save
  outputs zip…" and "Save trace…" (needs "Store trace").
- **Static analyses** (KaSa): Contact map (Low/High accuracy), Influences
  (Low/Medium/High, navigation around a node, a filter for rules,
  variables, activations and inhibitions), Constraints, Polymers. Large
  maps are laid out in layers; graphs can be panned and zoomed and
  exported (DOT, SVG).
- **Snapshots** and **DIN** (flux maps): the list, each snapshot's species
  with their graphs, flux tables and a chord diagram; exports as the KaSim
  command line writes them (`.ka`, `.json`, `.dot`, `.html`).
- **Stories** (KaStor): levels Causal, Weakly (default) and Strongly
  compressed, on the trace of a simulation started with "Store trace"; the
  list of stories with their counts, each story drawn layered by depth, and
  KaStor's `.dot` and `.json` files.

Help > About shows the engine version.

## Projects

The projects bar has one button per project and "New project"; the
Project menu has New project, Rename project…, Close project, Engine… and
Preferences…. Each project has its own files, parameters, results and
engine: a simulation goes on while another project is shown.

## Workspaces and preferences

The workspace (the projects, their files and parameters, the project shown,
the preferences) is saved as JSON when it changes (at most once a second)
and on exit, and opened at start. A model given on the command line opens
in a new project. The file is `kappa-gui/workspace.json` in the platform's
configuration directory:

| Platform | Directory |
|---|---|
| Linux | `$XDG_CONFIG_HOME`, or `~/.config` |
| macOS | `~/Library/Application Support` |
| Windows | `%APPDATA%` |
| browser | the `localStorage` key `kappa-gui/workspace.json` |

`KAPPA_GUI_CONFIG_DIR` overrides the directory. A file that does not parse
is kept as `workspace.json.bad`.

Preferences… has the zoom and the theme; the defaults of new projects
(pause condition, plot period, seed, store trace, KaSa accuracies, story
levels; "Apply to this project"); which KaSa warnings the editor shows
(dead rules, dead agents, non weakly reversible transitions); and
"Enable incremental analysis".

## Engines: local and remote

Project > Engine… chooses where a project's tools run:

- **In process** (the default): in the app, one engine thread per project.
- **Remote server (kappa-gui-server)**: give its URL, for example
  `http://127.0.0.1:8080` (`/api` is added). Everything works as in
  process. Start the server with
  ```sh
  kappa-gui-server --port 8080          # POST http://127.0.0.1:8080/api
  kappa-gui-server --port 0             # a free port; the address is printed
  kappa-gui-server --bind 0.0.0.0 --port 8080   # other machines too
  ```
  It listens on 127.0.0.1 unless `--bind ADDRESS` is given. It has **no
  authentication** (it prints a warning when bound elsewhere). It answers
  the same requests as JSON (`POST /api`), so scripts can use it too, and
  sends CORS headers, so the browser build can use it from another origin.
- **KappaSwitchman agent (a local process)**: a `KappaSwitchman` with
  `KaMoHa`, `KaSimAgent` and `KaSaAgent` next to it, as the Electron app of
  KappaTools used. Give its command, or leave it empty to use the
  `KappaSwitchman` next to `kappa-gui`, else the one on `PATH` (from a
  KaRS release archive or `cargo build --release` in `rust/`). Unix only.
  The snapshot and flux-map views are not available with this engine (an
  error says so; their JSON export is), and the static-analysis views and
  stories are computed in the app's process.

"Use this engine" starts the new engine, drops the old one with its
simulation and results, and loads the project on it. A command that does
not start, or a URL that is not http(s), is refused and the project keeps
its engine. The choice is saved with the project. The projects bar shows a
project's engine when it is not in process.

## Incremental analysis

KappaTools added an incremental static analysis (KaMoHa's working set and
KaSa's model patches); the GUI has it too. Turn it on with Preferences >
Static analyses > "Enable incremental analysis" (**off by default**). Then:

- the file shown in the editor is the current chapter, and an edit of it
  updates KaSa's analysis by a patch instead of starting it again;
- above the editor, "Working set (N rules)" lists the rules of the current
  chapter, each with a checkbox (unchecked: disabled in the analysis) and a
  "remove" button (out of the analysis for good; not available with the
  KappaSwitchman engine); "Restart analysis" starts a new analysis with
  every rule enabled again;
- the editor's KaSa warnings and the static-analysis views follow each
  change.

With the KappaSwitchman engine, the static-analysis views are computed in
the app and do not show a rule disabled through the switchman. The next
simulation after an incremental parse runs the whole patched project
(KappaTools runs the current chapter alone: upstream bug UB-168, fixed in
KaRS).

## Browser build

The same app runs in a web browser (WebGPU, or WebGL 2 where there is no
WebGPU), with each project's engine in a Web Worker. The site is static:
unzip `kars-gui-web-TAG.zip` (or build it, below) and serve it over HTTP
with any server (module workers do not load from `file://`); it needs no
cross-origin isolation headers:

```sh
python3 -m http.server -d kars-gui-web-TAG 8080   # then http://127.0.0.1:8080/
```

`?model=URL` in the page's address opens a model (the server of the model
must allow the page's origin). In the browser, saved files are downloads,
Open… uses the browser's file chooser, the workspace is kept in
`localStorage`, there is no Quit, and the KappaSwitchman engine is not
offered (a `kappa-gui-server` is). A model whose compilation recurses very
deeply can fail in a browser and not on the desktop.

To build the site from source (in `rust/gui`):

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.131 --locked   # the wasm-bindgen version of Cargo.lock
web/build.sh                     # web/dist: index.html, worker.js, two wasm modules + glue
python3 -m http.server -d web/dist 8080
```

## More

The design, the feature-parity checklist against the old UI, the tests and
the build commands for developers:
[docs/rust-rewrite/GUI.md](../rust-rewrite/GUI.md) (§7 building and
running, §13 remote engines, §14 packaging, §16 incremental analysis).
