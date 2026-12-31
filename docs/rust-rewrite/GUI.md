# The KaRS GUI (Phase 15): egui

The GUI of KaRS, the Kappa tools in Rust (named KaRS in Phase 18: the
window title and app id are `KaRS` and `kars-gui`, the packages
`kars-gui-*`; the binaries stay `kappa-gui` and `kappa-gui-server`, the
crates `kappa-gui-*`, the settings directory `kappa-gui/` and
`KAPPA_GUI_CONFIG_DIR`, so existing workspaces are kept). §14 lists the
packages with their Phase 18 names.

Status: **step 15a-egui (15a-egui, 1cfcbc401)**: the user chose egui
(2026-12-26) over the Tauri 2 + Leptos prototype of step 15a (commit
67f02b070, now removed). The 15a vertical slice is rebuilt as an
egui/eframe desktop app, and most of 15b is done on top of it (plot
options and exports, log, interventions, `$PRINT` outputs, outputs zip,
trace, KaSa warnings, model files). Later steps: §5 and §8.

Step **15c-egui (15c-egui, 21180c4f4)**: the rest of 15b (several
files per project, PNG export of the plot, opening a model from a URL)
and 15c (contact map, influence map with the old UI's navigation,
constraints, polymers, snapshots, flux maps), each view's data checked
against the KaSa/KaSim CLI or the KaSa agent (§6, §10).

Step **15d-egui (15d-egui, 999c13108)**: stories (KaStor in process on the
stored trace: causal, weak, strong; list, layered graph, log, KaStor's
.dot/.json files, equal to the KaStor CLI's), several projects with
their own files and engines, a workspace file kept across restarts,
preferences; the §8 gaps of 15c (layered layout of big contact and
influence maps, the influence map's filter, the flux map as a chord
diagram) (§6, §11).

Step **15e-egui (15e-egui, 2508b2533)**: the browser build. The same
app compiled to `wasm32-unknown-unknown` runs in eframe's web runner
(wgpu: WebGPU, WebGL 2 where there is none), and the engine (KaSim,
KaSa, KaStor through `kappa-gui-core`) runs in the browser too, one Web
Worker per project; `web/build.sh` makes a static site. The engine
crates of the main workspace compile for wasm32 without any change on
native targets (§4, §12).

Step **15f-egui (15f-egui, ed7687af7)**, the last GUI step: remote
engines (a project's engine in process, in a `kappa-gui-server` over
HTTP, or in a spawned `KappaSwitchman` over stdio, as the old Electron
app), the old UI's "non weakly reversible transitions" preference, and
the packages (Linux tar.gz and AppImage, macOS `.app`, Windows zip, the
static site) built by the release workflow (§13, §14, §15). With it the
parity checklist (§5) is complete: every item is done or out of scope
with its reason.

This page is the design of the replacement for the OCaml/js_of_ocaml UI
(`gui/`, the "Kappapp" web app and its Electron shell). The plan entry is
PLAN.md §12, Phase 15. No Electron, no web view: the app is native Rust
(egui, immediate mode), and the simulation runs in the same process on
the ported crates.

## 1. Choices

| question | choice | why |
|---|---|---|
| framework | egui 0.38 / eframe 0.38 | the user's decision; one language and one process (no HTML/CSS/JS, no wasm front end, no IPC); no system web view (Tauri needed webkit2gtk-4.1 + libsoup3 on Linux, missing on the cluster and on many distributions); immediate mode suits a UI that mostly shows a changing simulation; headless UI tests through the accessibility tree (`egui_kittest`) replace Playwright |
| renderer | **wgpu** (eframe's default; not glow) | Vulkan, Metal, DX12, and GL as fallback, so one renderer on Linux, macOS and Windows; the same renderer as `egui_kittest`'s image snapshots, so what is tested is what ships; works without a GPU through Mesa (lavapipe for Vulkan, llvmpipe for GL; the cluster nodes and CI's Ubuntu have them); WebGPU/WebGL for the later browser build (15e). glow would be a smaller build, but its only gain here (old OpenGL-only machines) is covered by wgpu's GL backend |
| plot | egui_plot 0.39 | zoom/pan/hover for free; log axes are drawn as log10 of the values with `10^x` tick labels (egui_plot has no log scale); the SVG export is drawn by the app's own SVG writer (`app/src/plot.rs`, the 15a geometry) |
| file dialogs | rfd 0.18 (default features: the XDG desktop portal on Linux, no GTK) | native dialogs on the three systems; on Linux they need `xdg-desktop-portal` at run time (most desktops have it; without it the dialog does nothing) |
| engine access | in process, over channels | `EngineHandle::submit` returns a `Pending` answer that the UI polls each frame; the engine thread wakes the UI (`request_repaint`) when an answer is there; the UI thread never waits for the engine (§3) |
| HTTP backend | `kappa-gui-server` kept, reduced to `POST /api` | the engine API for scripts and other programs (JSON, the same requests as the app) and the app's "remote server" engine (15f, §13); it serves no files; CORS headers so that the browser build can use it from another origin (15f) |
| remote engines (15f) | a `Backend` behind the same `EngineHandle`: in process (default), `kappa-gui-server` (HTTP), spawned `KappaSwitchman` (stdio, the agents' protocol) | the old UI's runtimes (`state_runtime.ml`: web worker, `KappaSwitchman` spawned by Electron, a REST server it no longer supported); the app code does not change with the engine (§13) |
| packaging (15f) | `packaging/package.sh` (shell), AppImage with `appimagetool` | `cargo-packager` and `cargo-bundle` are not installed here and would be built from source for one tar.gz, one `.app` and one zip, which a short script makes as well and testably; the release workflow runs it on each platform (§14) |
| browser build (15e) | eframe's web runner + the engine in Web Workers; `wasm-bindgen-cli` (`web/build.sh`), not trunk | one app for desktop and browser; Web Workers because `wasm32-unknown-unknown` has no threads (§4); two wasm modules (app, engine) so that the page's module has no engine code and each worker none of egui/wgpu; `wasm-bindgen-cli` builds both modules with one `cargo build` and needs no extra tool (trunk 0.22 needs glibc 2.35+, which the cluster hosts lack, and its worker support builds one crate per worker anyway) |

## 2. Feasibility on the PBS cluster

Checked with jobs 375204/375215 (15a: network, wasm32), 375247 (15a: the
engine crates on wasm32) and 375673 (15a-egui):

| need | finding |
|---|---|
| crates.io, GitHub from compute nodes | reachable (HTTP 200): the GUI workspace has its own `Cargo.lock`, fetched online once (375675) |
| building eframe/wgpu/rfd | builds on the hosts (Rocky 9.9: libxkbcommon-devel, wayland-devel, Mesa present); no container needed any more (the 15a apptainer image for webkit2gtk is obsolete) |
| headless UI tests | `egui_kittest` runs the app without a window or GPU (accessibility tree only) |
| image snapshots | wgpu on Mesa's lavapipe (`/usr/share/vulkan/icd.d/lvp_icd.x86_64.json`, Mesa 26.1.1) renders on every node: `egui_kittest` snapshots work (375683) |
| the real binary | `xvfb-run` is installed: `kappa-gui abc.ka` opens its window on Xvfb (wgpu through X11), loads and compiles the model, and runs until killed (375683, 375686; screenshot taken with ImageMagick `import`) |
| the engine crates on wasm32 | 15a: every crate depended on `ocaml-compat`, whose `src/sys.rs` did not compile for wasm32 (libc `time`, `tm`, `strerror`), and `mimalloc`'s C build failed for wasm32; fixed in 15e-egui (15e-egui, 2508b2533) (§4): `cargo clippy --target wasm32-unknown-unknown --lib` of the 14 engine crates the GUI uses is clean |
| packaging (15f) | no `cargo-packager`/`cargo-bundle` installed; `appimagetool` (continuous build, downloaded from GitHub by the job) runs on the nodes with `APPIMAGE_EXTRACT_AND_RUN=1` (no FUSE), and the AppImage it makes starts on Xvfb; ImageMagick renders the icon (no `rsvg-convert` on the nodes); `desktop-file-validate` is installed |
| headless Chromium (15e) | Playwright 1.66.1's Chromium (runs/11/p15/pw-browsers) in the 15a apptainer image (the hosts lack Chromium's libraries); no WebGPU adapter there, so eframe falls back to WebGL 2 (SwiftShader) |

## 3. Crate layout and the engine

`rust/gui/` is a cargo workspace of its own, not a member of `rust/`
(whose `members = ["crates/*"]` does not include it):

```
rust/gui/
  Cargo.toml        workspace: api, core, server, app
  Cargo.lock        its own (476 packages: eframe, egui, wgpu, winit, rfd, tiny_http, ...)
  api/              kappa-gui-api: Request/Response/ApiError (serde only; also wasm32)
  core/             kappa-gui-core: Engine + EngineHandle (path deps on rust/crates)
  app/              kappa-gui-app: the egui app, binary `kappa-gui`; tests/ui.rs, tests/snapshot.rs
  server/           kappa-gui-server: POST /api over HTTP (tiny_http)
  web/              kappa-gui-web: the app in a browser (wasm32 only; cdylib), index.html,
                    worker.js, build.sh (the static site), tests/browser.mjs (headless Chromium)
  worker/           kappa-gui-worker: the engine in a Web Worker (wasm32 only; cdylib)
  packaging/        icon, .desktop file, Info.plist, package.sh (15f, §14)
  .cargo/config.toml  a 32 MiB stack for wasm32 modules
```

Why a separate workspace: the main workspace's `cargo build`, its lock
file, its CI (`rust.yml`, which ignores `rust/gui/**`) and its 1.100.0
pin stay as they were; the GUI's dependencies never enter the main build.
The GUI uses the same toolchain (`gui.yml`). `cargo build` / `cargo
test` in `rust/gui` build everything (the app included: no web front end
or shell to build separately any more).

Versions: eframe/egui/egui_kittest 0.38.1, egui_plot 0.39.0, egui-wgpu
0.38.1, wgpu 30.0.2, winit 0.30.13, accesskit 0.25.2, rfd 0.18.0,
tiny_http 0.12.0.

### Requests

One request enum, one response enum (`kappa-gui-api`); the app sends
them in process, the HTTP backend as JSON.

| request | answer | old UI / agent equivalent |
|---|---|---|
| `LoadProject { files }` | `Project { ok, diagnostics, observables }` | KaMoHa `file_create`… + `project_parse`, the KaSim agent's `SimulationLoad`, then the KaSa agent's dead rules / dead agents |
| `Start(SimulationParameter)` | `Started { seed }` | `SimulationStart` |
| `RunToPause(SimulationParameter)` | `Ran { seed, progress }` | (start and wait; tests and scripting) |
| `Continue { pause_condition }`, `Pause`, `Stop` | `Done` | `SimulationContinue`, `SimulationPause`, `SimulationDelete` |
| `Progress` | `Progress { time, event, …, is_running, outputs }` | `SimulationInfo` (with `simulation_info_output`) |
| `Plot(PlotLimit)` | `Plot { legend, series }` | `SimulationDetailPlot` |
| `Log` | `Log(text)` | `SimulationDetailLogMessage` |
| `Intervention { text }` | `Intervention(printed)` | `SimulationIntervention` ("Simulation Perturbation") |
| `ExportPlot { format: Csv \| Tsv \| Json }` | `Text` | the old UI's plot export (`Data.export_plot`, `Data.string_of_plot`) |
| `FileCatalog`, `FileLines { name }` | `Files`, `Lines` | `SimulationCatalogFileLine`, `SimulationDetailFileLine` |
| `OutputsZip` | `Zip { base64 }` | `SimulationOutputsZip` ("All outputs") |
| `Trace` | `Text` | `SimulationTrace` ("get trace") |
| `Version` | `Version(text)` | |
| `ContactMap { accuracy }` | `ContactMap { agents, bonds, dot }` | KaSa agent `CONTACT_MAP`, KaSa `contact.dot` (15c-egui, 21180c4f4) |
| `InfluenceMap { accuracy, local }` | `InfluenceMap { nodes, edges, origin, dot }` | KaSa agent `INFLUENCE_MAP` (local: origin, fwd, bwd, total), KaSa `influence.dot` |
| `Constraints`, `Polymers { accuracy_cm, accuracy_scc }` | `Panels([TextPanel])` | KaSa agent `CONSTRAINTS`, `POLYMERS` (the old subtabs' texts) |
| `Snapshots`, `Snapshot { name }`, `ExportSnapshot { name, format }` | `Names`, `Snapshot(SnapshotView)`, `Text` | `SimulationCatalogSnapshot`, `SimulationDetailSnapshot`; KaSim's snapshot files |
| `Dins`, `Din { name }`, `ExportDin { name, format }` | `Names`, `Din(DinView)`, `Text` | `SimulationCatalogDIN`, `SimulationDetailDIN`; KaSim's flux map files |

Errors are `ApiError { messages: [Diagnostic] }`; a `Diagnostic` has a
severity, a text and an optional `Range` (`Loc.t`: file, lines from 1,
characters from 0).

17f adds the incremental analysis (§16): `UpdateProject { files,
chapter, force }` → `Project`, `WorkingSet` → `WorkingSet([WorkingSetRule])`,
`SetRuleEnabled { id, enabled }`, `RemoveRule { id }`, `RestartAnalysis`
→ `Diagnostics` (KaMoHa `FileUpdateWS`/`FileUpdate` + `ProjectParse` with
`force`, KaSa `PATCH`, `WORKING_SET_ELEMENTS`, `RULE_ENABLE_OR_DISABLE`).

15f adds `NonWeaklyReversible` → `Diagnostics([Diagnostic])` (the KaSa
agent's `NON_WEAKLY_REVERSIBLE_TRANSITIONS`, worded as the old editor)
and `EngineSpec` (where a project's engine runs, §13).

`kappa-gui-core::Engine` implements them on the ported agents' code, not
on new code: the project is `kamoha::kfiles::Catalog` (all syntax errors of
all files, the parser restarting after each, as KaMoHa), the model and its
simulation are the KaSim agent's `kasim::agent::facade::Facade`
(`Kappa_facade`: `parse` = compile, `start` with seed and pause condition,
CPU-time slices of 0.1 s, `pause`, `continue_`, `perturbation`, `stop`),
with the old UI's `Compatible_patterns` sharing; the warnings are the KaSa
agent's (`kasa::export_api` dead rules and dead agents, worded as the old
editor words them). The project and the simulation are held as the agent
holds them (`parse_state` and `simulation`, two references to facades), so
an edit does not touch a running simulation; the next `Start` simulates
the new model. So the GUI's simulation is the agent's, which is the CLI's:
same seed, same plot (tests below).

`EngineHandle` runs an `Engine` on its own thread (1 GiB stack, as
`KaSim`; the port is single-threaded: `Rc`, thread-local state): a channel
of requests, and between requests the running simulation's next slice
(the agent's `Lwt` loop). `call` waits for the answer (HTTP, tests);
`submit` returns a `Pending` (polled with `poll`, never blocking); the
optional waker (`spawn_with_waker`) is called after each answer and when
a running simulation pauses or ends. `call_json` is the JSON layer of the
HTTP backend. A panic escaping the engine resets it and answers an error.

## 4. The app

`kappa-gui-app` (`app/src`): `app.rs` (the `KappaApp` state and its UI;
`eframe::App::ui` and the tests call `KappaApp::show`), `editor.rs`,
`highlight.rs` (the 15a tokenizer), `plot.rs` (plot window, X axis
choice, colours, SVG export), `main.rs` (`kappa-gui [MODEL.ka]`).

- **Layout**: menu bar (File: New, Open…, Save, Save as…, Quit; Help:
  About with the engine version); left: the editor, its diagnostics
  below; centre: tabs Plot, Log, Outputs; bottom: the simulation
  controls (pause condition, plot period, seed, store trace;
  Start/Pause/Continue/Stop; progress) and the intervention field.
- **Editor**: a code `TextEdit` whose layouter colours the tokenizer's
  spans and underlines the diagnostics' ranges (red: errors, orange:
  KaSa warnings), with line numbers, no wrapping. A click on a diagnostic
  selects its range in the editor and scrolls to it. The project is
  reloaded 300 ms after the last key stroke; a running simulation goes on
  with its model.
- **Simulation**: the UI only submits requests; while a simulation runs it
  asks for its progress and plot (and the log or files when their tab is
  shown) every 250 ms; when it pauses, the final plot.
- **Plot**: egui_plot lines; log X / log Y; X axis choice (an observable
  or the time, the old `#plot-axis-select` order); observables on/off
  (checkboxes with the colours); the old UI's window: the last *points*
  lines while running, an offset slider once paused; exports CSV, TSV,
  JSON (the engine's, equal to the old UI's) and SVG (the plot as
  shown).
- **Log**: the simulation's log (with the logged `%mod` lines of the
  interventions).
- **Outputs**: the `$PRINT` files and their lines; "Save outputs zip…",
  "Save trace…" (needs "Store trace" at start).
- **Interventions**: one line of effects (`$ADD 10 A()`, `$PRINT ...`,
  `$SNAPSHOT ...`, `$UPDATE 'k' 1`) applied while paused; what it printed
  is shown, errors go to the message list.

- **Projects** (15d-egui, 999c13108): a bar under the menu (the old projects
  panel): one button per project, "New project"; menu Project: New
  project, Rename project…, Close project, Preferences…. Each project
  has its own files, parameters, results and engine (`EngineHandle`):
  a simulation goes on while another project is shown; the fields of
  the hidden projects are parked (`app/workspace.rs`). The workspace
  (projects, their files and parameters, the one shown, the
  preferences) is saved as JSON (`kappa-gui/workspace.json` in the
  platform's config dir: `$XDG_CONFIG_HOME` or `~/.config`, `%APPDATA%`,
  `~/Library/Application Support`; `KAPPA_GUI_CONFIG_DIR` overrides)
  when it changes (at most once a second) and on exit, and opened at
  start (a model given on the command line opens in a new project). A
  file that does not parse is kept as `workspace.json.bad`.
- **Preferences** (15d-egui, 999c13108): zoom (the old font size) and theme;
  defaults of new projects (pause condition, plot period, seed, store
  trace, KaSa accuracies, stories' levels; "Apply to this project");
  the editor's KaSa warnings: dead rules, dead agents (the old UI's
  "show dead rules/agents").
- **Stories** (15d-egui, 999c13108): tab Stories (the old tab_stories):
  levels Causal/Weakly/Strongly (Weakly by default), Launch (needs a
  simulation started with "Store trace"; the trace so far), progress,
  the list ("WEAK 3 (12 hits)"), the hits of the story chosen (ids,
  times, events), KaStor's log; the story drawn layered by depth
  (initial events on top, the observable at the bottom; conflicts
  dashed red), exports .dot/.json (KaStor's files) and SVG.

Accessibility: every input widget has a name (kittest checks it whenever
the UI settles), so screen readers and the tests find them by label.

**Browser build (15e-egui, 2508b2533)**: `kappa-gui-app` compiles to
`wasm32-unknown-unknown`; `kappa-gui-web` (a cdylib) starts it with
eframe's `WebRunner` on the page's canvas (`index.html`), with the wgpu
renderer of the desktop app (WebGPU; WebGL 2 where the browser has no
WebGPU adapter: wgpu's `webgl` feature, on by default in egui-wgpu).

- **The engine in a Web Worker** (`core/src/web.rs`). The native engine
  is a thread; `wasm32-unknown-unknown` has none (`std::thread::spawn`
  fails; wasm threads need `SharedArrayBuffer`, cross-origin isolation
  headers on the server and a nightly `-Zbuild-std` with atomics). The
  alternative, the engine on the page's thread in time slices, would
  freeze the UI for each slice (0.1 s of simulation, and a KaSa analysis
  or a KaStor computation is one uninterruptible call of up to seconds)
  and makes the page's module carry the engine. So each project's
  engine is a dedicated module Web Worker (`worker.js`, which loads the
  `kappa-gui-worker` module, whose start runs `web::worker_main`: an
  `Engine` answering messages). `EngineHandle` and `Pending` keep their
  native API (`spawn_with_waker`, `submit`, `poll`; `call` and `wait`,
  which block, are native only), so the app is the same code: requests
  and answers travel as their JSON (`{"id", "request"}` and `{"id",
  "answer"}`, the same serde types as `kappa-gui-server`) with
  `postMessage`; the worker says `{"ready": true}` once it listens (the
  handle queues requests until then) and `{"wake": true}` when a running
  simulation pauses or ends (the waker: `request_repaint`). As on the
  engine thread, a running simulation runs by 0.1 s slices between
  requests: after each slice the worker yields to its event loop (a
  `MessageChannel` message to itself), so `Progress`, `Pause`, ... are
  answered between slices (measured: 2-3 ms while running).
- **Panics.** `wasm32-unknown-unknown`'s std is built with
  `panic=abort` (no unwinding without a nightly std), so
  `catch_unwind` catches nothing: a panic in the engine, or an OCaml
  exception that escapes KaSa (`kappa_params::exception::raise` unwinds
  natively, where `views::Kasa::run` catches it), kills the worker's
  wasm instance. The handle sees the worker's `error` event, answers the
  requests waiting with "engine failure (the project was reset)" and
  starts a fresh worker, as the native engine thread resets its `Engine`
  after a panic. A worker that fails before it is ready (it does not
  load) is not restarted; its requests get the error.
- **Stories** run on the worker at once (no thread: the worker is busy
  meanwhile, the page is not), and KaStor's story files go to an
  in-memory file system (`ocaml_compat::memfs`, used on wasm32 by
  `kappa-logging`'s output channels and `kappa-params`' `Kappa_files`).
- **The app in a browser** (`app/src/web.rs`, cfg'd): files saved
  (model, exports, outputs zip, trace, PNG) are downloads named as the
  file; Open… and Add file… use the browser's file chooser (`rfd`'s
  async web dialog); Open URL… and `?model=URL` (the old UI's
  parameter) use `fetch` (the server must allow the page's origin); the
  workspace (projects, preferences) is the `localStorage` key
  `kappa-gui/workspace.json`; there is no Quit. `Instant` is `web-time`'s
  (std's panics on wasm32; on native targets `web_time::Instant` is
  std's).
- **The engine crates on wasm32** (main workspace, no change on native
  targets: every change is a `cfg(target_arch = "wasm32")` branch or a
  wasm-only dependency): `ocaml-compat::sys` on wasm32: the clock and
  calendar of the browser (`web-time`, `js-sys` `Date`: `now`, `tm_of`
  local and UTC), `process_time` = time since the first call (a browser
  has no CPU time; it paces the 0.1 s slices), file descriptors at end
  of file and writes dropped, no `SIGINT`, no host name, glibc's
  `strerror` texts, `random_bytes` (`Math.random`) where the tools read
  `/dev/urandom` (an unset seed); `mimalloc` is a
  `cfg(not(target_arch = "wasm32"))` dependency of kasim, kasa and
  kamoha (and their `malloc` modules native only); `strerror` callers
  (`kappa-logging`, `kappa-sim`, `kasa`, `kasim`) use the wasm texts;
  `SystemTime::now` (which panics on wasm32) in the outputs zip's dates;
  `kappa_ds::renaming::SPECIAL_VAL` (OCaml's `max_int`, `1 << 62` does
  not fit a 32-bit `usize`) is `usize::MAX` on 32-bit targets. wasm32
  has a 32-bit `usize`: the port keeps OCaml's 63-bit integers in `i64`
  and uses `usize` for indices and sentinels only; the tests below check
  the simulation, KaStor and KaSa in wasm against the native results.
  `.cargo/config.toml` gives the wasm modules a 32 MiB stack (rustc's
  default is 1 MiB; the KaSim CLI runs on a 1 GiB stack); the browser's
  own limit on nested wasm calls also applies, so a model whose
  compilation recurses very deeply can fail in a browser and not on the
  desktop.
- **Sizes** (`wasm-release`, the default of `build.sh`: fat LTO and
  `-O3`, speed over size since the simulation runs there): the app
  module 9.6 MB, the engine module 8.3 MB, before compression (with
  `--profile release` and no LTO: 11.2 MB and 10.6 MB). In headless
  Chromium abc.ka to T = 100 takes about 0.27 s in the worker.

## 5. Feature parity checklist (old UI → new)

From `gui/ui` (tabs: editor, log, plot, DIN, snapshot, outputs, stories,
about; editor subtabs: contact map, influences, constraints, polymers;
panels: projects, preferences/simulation controls) and the old
Playwright tests (`tests/playwright/procedure.spec.ts`).

| feature | old UI | step | status |
|---|---|---|---|
| editor, syntax highlighting | CodeMirror | 15a | done (TextEdit layouter + tokenizer, line numbers) |
| parse errors with location, all of them | KaMoHa | 15a | done (underlined; list; click selects) |
| compile errors (KaSim) | KaSim agent | 15a | done |
| KaSa dead rules/agents warnings ("Dead rule 'd'") | KaSa agent | 15b | done (orange, located; == the KaSa agent's) |
| simulation start/pause/continue/stop, pause condition, plot period, seed | settings panel | 15a | done |
| keep the simulation across edits | KaSim agent | 15b | done |
| progress (time, events, %) | progress bar | 15a | done (text; bar when there is a limit, spinner otherwise) |
| plot, log axes, observables on/off | tab_plot | 15a | done |
| plot axis choice, offset/points slider | tab_plot | 15b | done |
| plot export csv/tsv/json/svg | widget_export | 15b | done (csv/tsv/json byte-equal to the old UI's) |
| plot export png | widget_export | 15b | done (15c-egui, 21180c4f4): a screenshot of the next frame cut to the plot, encoded with `png` |
| log tab | tab_log | 15b | done |
| interventions while paused (`$ADD`, `$SNAPSHOT`, ...) | "Simulation Perturbation" | 15b | done |
| outputs tab (`$PRINT` files), outputs zip | tab_outputs | 15b | done |
| trace download | button "get trace" | 15b | done |
| files: new/open/save | editor file menu | 15b | done |
| several files in a project | editor file menu | 15b | done (15c-egui, 21180c4f4): file tabs, New file, Add file, Close, Move left/right (the order of `LoadProject`); diagnostics open their file |
| open a model given at start | `?model=URL` | 15b | done (15c-egui, 21180c4f4): a path or an http(s) URL on the command line, File > Open URL… (`ureq`, 30 s timeout) |
| snapshots (list, graph/tabular render) | tab_snapshot | 15c | done (15c-egui, 21180c4f4): list, Kappa text, species list with each species' graph; exports .ka/.json/.dot == the KaSim CLI's files |
| flux maps (DIN) | tab_din | 15c | done (15c-egui, 21180c4f4): list, flux table with hits; exports .json/.html/.dot == the KaSim CLI's files |
| contact map (KaSa), accuracy | subtab_contact_map | 15c | done (15c-egui, 21180c4f4): canvas graph (agents, sites by kind and states, bonds; deterministic circular layout; pan/zoom), Low/High; DOT export == KaSa's `contact.dot`, SVG export |
| influence map, navigation | subtab_influences | 15c | done (15c-egui, 21180c4f4): canvas graph (rules, variables, activation/inhibition arcs), Low/Medium/High, "Around a node" with node choice, Previous/Next/First node, radius, fwd/bwd (== the KaSa agent's `INFLUENCE_MAP`); a click shows the rule in the editor; DOT export == KaSa's `influence.dot`, SVG export |
| constraints, polymers | subtabs | 15c | done (15c-egui, 21180c4f4): text panels with the old UI's texts; polymers == KaSa's "Potential polymerization" |
| stories (KaStor: causal, weak, strong; list, graph) | tab_stories | 15d | done (15d-egui, 999c13108): KaStor in process on the stored trace, levels, progress, list with counts, hits, log, layered graph; .dot/.json == the KaStor CLI's files, SVG |
| projects (several, switch) | panel_projects | 15d | done (15d-egui, 999c13108): create, switch, rename, close; own files, parameters, results and engine each; the workspace saved and reopened across restarts |
| preferences | panel_preferences | 15d | done (15d-egui, 999c13108): zoom, theme, defaults of new projects (pause, plot period, seed, store trace, accuracies, story levels), dead rules/agents shown; saved with the workspace; the non weakly reversible transitions (15f-egui, ed7687af7), see below |
| layered layout of big contact/influence maps | (Cytoscape/d3 in the old UI) | 15d | done (15d-egui, 999c13108): beyond 15 nodes, a deterministic layered layout (cycle breaking, longest-path layers, barycentre sweeps) |
| influence map filter | subtab_influences | 15d | done (15d-egui, 999c13108): Rules, Variables, Activations, Inhibitions shown (the map drawn and its SVG; the DOT export stays KaSa's whole map) |
| flux map as a chord diagram | flux.js | 15d | done (15d-egui, 999c13108): the old d3 chord (rules checked, all but the first; self influence; correction none/hits/time; Toggle rules); the table stays (Table) |
| in-browser engine (wasm) | web workers | 15e | done (15e-egui, 2508b2533): the app in eframe's web runner (WebGPU/WebGL), each project's engine (KaSim, KaSa, KaStor) in a Web Worker; downloads, file chooser, fetch, `?model=URL`, workspace in `localStorage` (§4, §12) |
| remote engines (KaMoHa/switchman protocol) | runtime_processes | 15f | done (15f-egui, ed7687af7): Project > Engine…: in process, a `kappa-gui-server` (`POST /api`; also from the browser build, with `fetch`), a spawned `KappaSwitchman` over stdio (native, Unix: the switchman is Unix only); the plot through each == the in-process engine's for the same seed (§13) |
| desktop packaging (deb/AppImage/dmg/msi), CI release | Electron | 15f | done (15f-egui, ed7687af7): Linux tar.gz (binaries, `.desktop`, icon, `install.sh`) and AppImage, macOS `Kappa.app` zipped (unsigned), Windows zip, the static site zip; release workflow for tags `v*`, Linux dry run in `gui.yml` (§14). Not done: `.deb`, `.dmg`, `.msi` (a zip/tar.gz/AppImage per platform covers the old Electron packages; signing needs certificates the project does not have) |
| non weakly reversible transitions (preference) | panel_preferences, tab_editor | 15f | done (15f-egui, ed7687af7): Preferences > "Show non weakly reversible transitions" (off by default, as in the old UI): KaSa's separating transitions as the old editor's warnings, at the rule (`Request::NonWeaklyReversible`, `kasa::export_api::get_separating_transitions`; through `KappaSwitchman` its `NON_WEAKLY_REVERSIBLE_TRANSITIONS`) |
| pattern sharing (preference) | (none) | 15f | not applicable: the old UI had no such setting; it always compiled with `Compatible_patterns` (`state_project.ml`), as the app does |

## 6. Tests

- **Engine** (`core/tests/engine.rs`, 15a): syntax and compile errors with
  locations, multi-file projects, bad pause condition, the plot equal to
  the KaSim CLI's (`kasim::run` in process, `-seed 1` and `42`, 101
  lines compared value by value with the CLI's printed numbers; seed 42's
  plot does not pass against seed 1's), pause/continue equal to one run,
  plot limits, stop and restart, the engine thread.
- **Engine, 15b** (`core/tests/features.rs`): KaSa warnings == the KaSa
  agent's (the old "editor" scenario, plus dead unlabelled rules and
  agents); the simulation kept across edits, paused and running, its
  plot still the CLI's; plot exports csv/tsv/json byte for byte the old
  UI's (`core/tests/refs`, recorded with the old Playwright "Simulation,
  plot" scenario); an intervention == the CLI run of the model with the
  logged `%mod: [E] = n do ...;` lines (and != the run without);
  the outputs zip's `inputs.ka` replays the run; interventions refused
  while running; `$PRINT` files and log == the old "outputs" scenario's
  texts; the outputs zip == the KaSim agent's (`SimulationOutputsZip`)
  entry by entry; the stored trace == the CLI's `-trace` file (same
  dictionary, contact map, numbers of rules/variables, the CLI's steps).
- **App** (`app/tests/ui.rs`, `egui_kittest`, headless, driven through
  the accessibility tree: fields filled by label, buttons clicked,
  enabled/disabled states read): `editor_errors` (the old "editor"
  scenario: no error, a located syntax error, Start disabled, a compile
  error and the click that selects its range, fixed again);
  `simulation_and_plot` (the old "Simulation, plot" scenario: seed 1,
  pause at T > 30, continue to T > 100, 101 lines in 4 series, **the
  app's plot equal to the KaSim CLI's for the same seed and not to seed
  42's**, log Y, an observable hidden, stop); `pause_running_simulation`
  (frames keep coming while it runs; Pause, Stop); `plot_exports` (CSV,
  TSV, JSON == the old UI's files; SVG of the plot shown);
  `interventions_outputs_log` (the old "outputs" scenario through the
  intervention field, the Outputs and Log tabs, a bad intervention, the
  outputs zip); `kasa_warnings`; `files_save_open`;
  `plot_window_and_trace` (points/offset window, Save trace). Unit
  tests: tokenizer, editor offsets/marks/layout, plot window/ticks/axis
  choice/SVG, base64.
- **Snapshots** (`app/tests/snapshot.rs`, `KAPPA_GUI_SNAPSHOTS=1`): two
  images (`app/tests/snapshots/`: the editor with an error; abc.ka's plot
  at T = 100, seed 1) rendered with wgpu on lavapipe and compared with
  kittest's default tolerance; `UPDATE_SNAPSHOTS=true` rewrites them. A
  changed UI fails it (checked: renamed tabs, 375686). CI compares them
  on Linux only (lavapipe there too; another Mesa version may differ by a
  few pixels: then take the new images from the job's artifact).
- **HTTP** (`server/tests/http.rs`): a project and a simulation through
  `POST /api`.
- **The binary**: started under Xvfb with abc.ka (CI's Linux job and
  375686), still running after 15 s.

- **15c-egui (15c-egui, 21180c4f4)**: `core/tests/views.rs` checks each
  view against the command-line tools in process: the contact map ==
  KaSa's `contact.dot` (DOT text after the comment lines, and the parsed
  sites, kinds and bonds == the app's graph), Low and High, abc.ka and a
  model with a polymer, a site with states and bonds, an agent without
  sites; the influence map == KaSa's `influence.dot` (text, nodes,
  activations and inhibitions with their labels), Low/Medium/High; the
  local map == the KaSa agent's `INFLUENCE_MAP` for several origins and
  radii; polymers == KaSa's output (`--compute-potential-cycles`);
  constraints: as many refinement lemmas as
  `--backdoor-dump-nbr-constraints`; snapshots (.ka/.json/.dot) and flux
  maps (.json/.html/.dot) == the files of `KaSim -seed 1 -l 20` for the
  same model (uuid lines and dot colours aside). `app/tests/views.rs`
  (kittest): `contact_map_view`, `influence_map_view` (labels of all
  nodes in the accessibility tree, the layout data, exports, zoom,
  click-to-editor, navigation), `constraints_and_polymers`,
  `snapshots_and_flux_maps`; `app/tests/ui.rs`: `project_files`,
  `open_url` (a local `tiny_http` server: 404 and a model); the PNG
  export (`snapshot.rs`, needs the renderer). Snapshot images of 15c:
  `*_15c.png` (editor, plot, contact map, influence map).

- **15d-egui (15d-egui, 999c13108)**: `core/tests/stories.rs` runs KaStor in
  process on a simulation's stored trace (abc.ka tracking Cpu and Cpp,
  seed 1, 3000 events) and the KaStor CLI (`kastor::run`, `-format
  json`) on the same trace: every story file the GUI keeps
  (`cflow_Weakly_0.dot`, `.json`, ...) is the CLI's byte for byte but
  the "Dot generation time" line, the hits of each story are the ids of
  its file's header, the graph has its observable, its initial events
  and rules; weak only (2 stories, 4 files) and all levels (963
  stories, 1926 files); no stored trace: an error. `app/tests/stories.rs`
  (kittest): `stories_tab` (no simulation: Launch disabled with the
  hint; Store trace, Start, Launch; the list's labels and counts, the
  graph's events in the accessibility tree, each causal edge going
  down, the observable at the bottom, the hits; exports .dot (hits ==
  header ids), .json, SVG; another story; strong only; a new simulation
  forgets them). `app/tests/workspace.rs`:
  `projects_preferences_and_restart` (two projects with their own
  files, observables, parameters and simulations, one running while the
  other is shown; rename, a taken name refused; preferences: defaults of
  a new project, dead rules hidden, zoom and theme; close; the workspace
  file == the app's workspace; a new app on the file: same projects,
  files, parameters, preferences), `bad_workspace_file`.
  `app/tests/views.rs`: the influence filter (rules only: nodes, edges,
  labels, layout; activations only: SVG), the chord diagram (checkboxes
  with the hits, the matrix == the flux map's |fluxes|, Toggle rules,
  self influence) then the table, `big_maps_layered` (a chain of 20
  agents: contact map and influence map layered, agents apart, bonds
  between neighbouring layers). Unit tests: layered layout (edges go
  down, rows apart, cycles, barycentre order), orientation of the
  contact map's bonds, story layout and SVG, chord geometry. Snapshot
  images of 15d: `*_15d.png` (the projects bar and Stories tab changed
  the UI) and `stories_15d.png`; the `*_15c.png` images are no longer
  used and were removed.

- **15e-egui (15e-egui, 2508b2533)**: `core/tests/wasm.rs` runs the
  engine compiled to wasm32 under Node.js (`wasm-bindgen-test-runner`):
  the plot of abc.ka for seed 1 (101 lines) is the KaSim CLI's
  (`refs/web/abc_seed1_cli.csv`) and seed 42's is not; KaStor's weak
  stories (in memory) are the native engine's files byte for byte (the
  "Dot generation time" line aside); KaSa's contact and influence maps
  (Low) are the native engine's DOT texts. `core/tests/web_refs.rs`
  (native) checks those references: the CSV is the KaSim CLI's output
  (`kasim::run` in process) and the native engine's plot equals it; the
  stories and maps are the native engine's (which `stories.rs` and
  `views.rs` check against the KaStor and KaSa CLIs);
  `KAPPA_GUI_UPDATE_REFS=1` rewrites them. `web/tests/browser.mjs`
  (headless Chromium, Playwright) serves `web/dist`: the engine's worker
  driven with the app's protocol (abc.ka loads; `Progress` answered
  while a long simulation runs, `Pause` pauses it; seed 1's plot == the
  CLI's, seed 42's not), then the app (eframe starts on the canvas, the
  first project's worker loads, the app sends its project and the worker
  answers, no error on the page, a screenshot). `ocaml_compat::memfs`
  has a unit test.

## 7. Building and running

On Linux the build needs the packages of `gui.yml` (X11/Wayland/xkbcommon
development files; the hosts of the cluster have them); macOS and Windows
need nothing.

```sh
cd rust/gui
cargo run --release -p kappa-gui-app -- path/to/model.ka   # the app
cargo test --release                                        # engine, app (headless), HTTP
KAPPA_GUI_SNAPSHOTS=1 cargo test --release -p kappa-gui-app --test snapshot
cargo run --release -p kappa-gui-server -- --port 8080      # POST http://127.0.0.1:8080/api (--bind ADDRESS)
packaging/package.sh linux target/release dist [--appimage] # packages (§14)
```

The remote engine tests (§13) need the agents of the main workspace:
`cargo build --release --bin KappaSwitchman --bin KaMoHa --bin
KaSimAgent --bin KaSaAgent` in `rust/` (or `KAPPA_AGENTS_DIR`;
`KAPPA_GUI_NO_AGENTS=1` skips the switchman test).

The browser build needs the wasm32 target and `wasm-bindgen-cli` of the
`wasm-bindgen` version of `Cargo.lock`:

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.131 --locked
web/build.sh                     # web/dist: index.html, worker.js, two wasm modules + glue
python3 -m http.server -d web/dist 8080   # then http://127.0.0.1:8080/ (?model=URL)
CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUNNER=wasm-bindgen-test-runner \
  cargo test --release --target wasm32-unknown-unknown -p kappa-gui-core --test wasm   # Node.js
(cd web/tests && npm install && npx playwright install chromium && node browser.mjs ../dist)
```

The site is static (any HTTP server; module workers do not load from
`file://`); it needs no cross-origin isolation headers. CI: the `web`
job of `gui.yml` (clippy for wasm32, the wasm test, the site, the
browser test; the site and the screenshot as an artifact); `rust.yml`
runs clippy of the engine crates for wasm32 on Linux x86_64.

On the PBS cluster: the scripts of `runs/11/p15egui/` (`gui.sh`: clippy
and the tests; `snap.sh`: snapshots and the Xvfb smoke test of the
binary; `runs/11/p15d/` for 15d; `runs/11/p15e/` for 15e: `web.sh`,
`browser.sh`, `main.sh`). Results: §9, §10, §11, §12.

## 8. Plan for the next steps

Each step: API requests in `kappa-gui-api`, engine code in
`kappa-gui-core` on the ported agents' code (no new semantics), a Rust
test against the CLI/agent output, the app's view, a kittest scenario
from the old `procedure.spec.ts`.

- **15b, rest** and **15c**: done in 15c-egui (§10); their gaps (layered
  layout of big maps, chord diagram, influence filter) done
  (15d-egui, 999c13108).
- **15d, stories and workspace**: done in 15d-egui (15d-egui, 999c13108) (§11).
  Left: the "non weakly reversible" KaSa preference of the old UI
  (not an option of the ported KaSa agent requests).
- **15e, engine in the browser**: done (15e-egui, 2508b2533) (§4, §12).
  Left: the browser's own limits (no CPU time: slices are wall-clock;
  memory and nested-call limits of the browser's wasm engine); KaSa's
  OCaml exceptions reset the worker instead of answering an error.
- **15f, desktop and remote**: done (15f-egui, ed7687af7) (§13, §14,
  §15). Phase 15 is complete; the old UI (`gui/`) can go with Phase 16.

## 9. Results of 15a-egui

Jobs (PBS, n023): crate probe 375673, fetch 375675, development runs
375678–375686. Final pass on the final tree (375687): actionlint +
shellcheck of `gui.yml` and `rust.yml` clean; `cargo build --release
--locked`; `cargo clippy --all-targets --locked -- -D warnings` clean;
`cargo test --release --locked` with `KAPPA_GUI_SNAPSHOTS=1`: api 1,
app 12 unit + 8 UI (kittest) + 1 snapshot test (2 images, rewritten for
the final UI, then verified), core engine 7 + features 10, server 1, all
pass; `kappa-gui abc.ka` on Xvfb still running after 15 s. Snapshots
checked to fail on a changed UI (375686).

## 10. Results of 15c-egui

(15c-egui, 21180c4f4.) PBS jobs on n023: 375692–375697 (15b rest:
files, URL, PNG; 375696 clippy and tests, 375697 the PNG export on
lavapipe), 375699–375711 (15c development runs; 375709–375711 the
snapshot images and the Xvfb start of the binary). Final pass 375713:
`cargo clippy --all-targets --locked -- -D warnings` clean; `cargo test
--release --locked`, without and with `KAPPA_GUI_SNAPSHOTS=1`: api 1, app
17 unit + 10 UI + 4 views (kittest) + 2 snapshot tests (4 images, PNG
export), core engine 7 + features 10 + views 6, server 1, all pass. Two
wgpu harnesses at once crash lavapipe (375709): the snapshot tests take
a lock.

- KaSa in process: `kasa::export`/`export_api` on a session kept per
  compiled project (the KaSa agent's `State`), its printers on buffer
  loggers for the DOT texts. KaSa's logged non-fatal errors do not stop
  a view (abc.ka's High influence map logs `join_mixture` errors, and the
  CLI writes its `influence.dot` with them; the old agent answered ERROR
  to every request once one was logged).
- Text outputs are UTF-8 (the flux map's HTML page has a `×`), as the
  files the CLI writes.
- The 15a-egui images `editor_error.png` and `plot_seed1.png` are no
  longer used (the UI has file tabs and new result tabs) and were removed; the 15c images
  are `editor_error_15c.png`, `plot_seed1_15c.png`, `contact_map_15c.png`,
  `influence_map_15c.png`.

## 11. Results of 15d-egui

(15d-egui, 999c13108.) PBS jobs: 375714–375720 (n023: stories in
the core, against the KaStor CLI; 375719 weak, 375720 all levels),
375748–375757 (n035: the app's clippy and kittest runs), 375758–375759
(the `*_15d` images and the Xvfb start of the binary). Final pass
375761: actionlint of `gui.yml`/`rust.yml` clean; `cargo clippy
--all-targets --locked -- -D warnings` clean; `cargo test --release
--locked` with `KAPPA_GUI_SNAPSHOTS=1` (375761) and without (375762):
api 1, app 22 unit + 10 UI + 5 views + 1 stories + 2 workspace (kittest)
+ 2 snapshot tests (5 images, PNG export), core 2 unit + engine 7 +
features 10 + stories 3 + views 6, server 1, all pass; `kappa-gui
abc.ka` on Xvfb still running after 15 s (with `KAPPA_GUI_CONFIG_DIR`
in the job's directory, so no workspace file in the user's config).

- KaStor in process: `kappa_cflow::compression_main::compress_and_print`
  on the stored trace, with the KaSim-mode parameter (the files are
  written) switched to server messages (progress, phases, stories as
  JSON), in a scratch directory (`kappa_files::set_dir`, thread-local)
  on its own thread; the files are read back, matched to the stories by
  the hit ids of their header (`cflow_Weakly_0.dot`, ...) and the
  directory removed. Agreement with the CLI on the same trace: weak 2
  stories, 4 files equal; all levels 963 stories, 1926 files equal (the
  "Dot generation time" line aside, one per `.dot`).
- With weak or strong levels KaStor also sends the trivially compressed
  stories as causal ones: they are dropped once the "Start collecting
  one new trace" phase is seen (the CLI keeps no file for them).
- The workspace is not eframe's storage but a JSON file of its own (the
  tests open one in a scratch directory; eframe's storage cannot be
  pointed elsewhere).
- Snapshot images: `editor_error_15d.png`, `plot_seed1_15d.png`,
  `contact_map_15d.png`, `influence_map_15d.png`, `stories_15d.png`
  (new); `editor_error_15c.png`, `plot_seed1_15c.png`,
  `contact_map_15c.png`, `influence_map_15c.png` are no longer used
  (removed in the 15d commit).

## 12. Results of 15e-egui

(15e-egui, 2508b2533) PBS jobs on n023: 375764–375768 (the engine
crates on wasm32: clippy errors fixed one crate at a time), 375769–375770
(`wasm-bindgen-cli` 0.2.131 installed in `runs/11/p15e/tools`, the GUI
on wasm32, the first site, `refs/web/` written), 375772–375775 (the
browser test; it found the app's first `LoadProject` never sent: a
browser's clock starts with the page, so `Instant::now() - 300 ms` did
not exist; fixed), 375780 (main gate + web), final passes 375781
(native GUI + site + browser) and 375783 (`wasm-release` site + browser).

- Main workspace (375780, under `hide13.sh`: no OCaml, Python or golden
  set; `KAPPA_ORACLE=none`; toolchain 1.100.0): `cargo clippy
  --workspace --all-targets --locked -- -D warnings` clean; `cargo
  clippy --target wasm32-unknown-unknown --lib --locked` of the 14
  engine crates `-D warnings` clean; `cargo test --release --workspace
  --locked`: 336 passed (335 before, plus the `memfs` unit test), 0
  failed, 2 ignored, 91 skipped lines. No change on native targets, so
  no oracle gate: every change is a wasm32-only branch or dependency, a
  type alias (`libc::c_int` = `std::os::raw::c_int`), a closure
  parameter's type written out (`print_handler.rs`) or the same
  expression behind a helper (`kappa_files::exists`).
- GUI, native (375781): actionlint + shellcheck of `gui.yml` and
  `rust.yml` clean; `cargo build --release --locked`; `cargo clippy
  --all-targets --locked -- -D warnings` clean; `cargo test --release
  --locked` with and without `KAPPA_GUI_SNAPSHOTS=1`: 74 passed, 0
  failed (api 1, app 22 unit + 10 UI + 5 views + 1 stories + 2 workspace
  + 2 snapshot tests, core 2 unit + engine 7 + features 10 + stories 3 +
  views 6 + web_refs 2, server 1); snapshots unchanged; `kappa-gui
  abc.ka` on Xvfb still running after 15 s.
- GUI, wasm32 (375783, `--locked`): clippy of api, core, app, web,
  worker `-D warnings` clean; `core/tests/wasm.rs` under Node.js 24: 3
  passed (plot == the CLI's, weak stories and KaSa maps == native);
  `web/build.sh` (`wasm-release`); `web/tests/browser.mjs` in headless
  Chromium (Playwright 1.66.1; no WebGPU adapter, WebGL 2 through
  SwiftShader): all checks pass, including Start clicked in the app and
  the simulation's plot drawn (screenshots `runs/11/p15e/b8/`).

## 13. Remote engines (15f-egui, ed7687af7)

The old UI had three runtimes (`gui/state/state_runtime.ml`): the
simulator in a web worker (the default), `KappaSwitchman` spawned by the
Electron shell and spoken to over its stdin/stdout
(`runtime_processes.ml`, with a separate `KaStor` process for the
stories), and a REST server it no longer supported ("REST server is not
supported anymore"). The app keeps the first as the default and offers
the two others, per project.

- **Choosing.** Project > Engine… (window "Project engine"): "In
  process", "Remote server (kappa-gui-server)" with its URL (e.g.
  `http://127.0.0.1:8080`; `/api` is added), "KappaSwitchman agent (a
  local process)" with its command (empty: `KappaSwitchman` next to
  `kappa-gui`, else on `PATH`). "Use this engine" starts the new engine
  (a command that does not start or a URL that is not http(s) is refused
  with a message, and the project keeps its engine), drops the old one
  with its simulation and results, and loads the project on the new one.
  The projects bar shows a project's engine when it is not in process.
  The choice is saved with the project in the workspace file
  (`SavedProject.engine`, `kappa_gui_api::EngineSpec`; older files: in
  process) and restored at start.
- **Design.** `EngineHandle::spawn_spec(spec, waker)`: the engine thread
  (`handle.rs`) runs a `Backend` (`handle`, and for the in-process
  `Engine` also `is_running`/`step`/`reset`); the app keeps its
  `submit`/`poll` code. A remote engine runs its simulation itself: the
  app follows it with its usual polling (`Progress` every 250 ms).
- **Remote server** (`core/src/remote.rs`, `Http`): each request is its
  JSON `POST`ed to the server (`ureq`, 10 s connect timeout, no read
  limit: outputs zips and traces can be big), the answer is the server's
  `ApiResult`: everything works as in process (the server is a full
  `Engine`). An unreachable server makes the request fail with the
  reason (the project shows it). `kappa-gui-server` answers with CORS
  headers (`Access-Control-Allow-Origin: *`, preflight `OPTIONS /api`
  answered 204), listens on 127.0.0.1 unless `--bind ADDRESS` (no
  authentication: a warning is printed), and prints its real address
  (`--port 0` picks a free port). In the **browser build** the same
  choice uses `fetch` from the page (`core/src/web.rs`: no worker for
  that project); a `KappaSwitchman` cannot be started in a browser (the
  option is not shown).
- **KappaSwitchman** (`Agent`): the process is started with piped
  stdin/stdout/stderr; requests are `[id,["Name",args...]]` and answers
  `[id,["Ok",value,200]]` or `[id,["Error",messages,400]]`, each ended
  by `\x1e` (`core/api/switchman_client.ml`); a reader thread splits its
  stdout; its stderr is kept (the last 8 kB) for the error shown when it
  ends. `LoadProject` = `FileDelete` of the previous files, `FileCreate`
  of each file (KaMoHa), `ProjectParse` (with `compatible_patterns`, as
  the old UI; it loads the model into the KaSim agent and KaSa), then
  `DEAD_RULES` and `DEAD_AGENTS` (KaSa agent) for the editor's warnings.
  The simulation requests are the KaSim agent's (`SimulationStart`,
  `…Info`, `…DetailPlot` with its series reversed to oldest first,
  `…Continue`, `…Pause`, `…Delete`, `…DetailLogMessage`,
  `…Intervention`, `…CatalogFileLine`, `…DetailFileLine`,
  `…OutputsZip`, `…Trace`, `…CatalogSnapshot`, `…CatalogDIN`);
  `RunToPause` = start, then `SimulationInfo` until it pauses.
  What the protocol does not carry is computed in the app's process on
  the same model, as the old app did for KaStor with a process of its
  own: the observables before a simulation (the model compiled with
  `Facade::parse`), the static-analysis views (they need KaSa's DOT
  files: a KaSa session on the parsed project, made at the first view),
  the stories (KaStor in process on the switchman's trace) and the plot
  exports (from its plot). Not available through the switchman (an error
  says so): the snapshot and flux map views and their Kappa/DOT/HTML
  exports (the agent sends them as JSON that the port has no reader for;
  their JSON export is passed on). The switchman is Unix only (Phase 13):
  on Windows this engine fails with the switchman's own message (the
  Windows package's README says so). Dropping the engine
  closes the switchman's stdin (it ends and kills its agents), then
  kills it after 1 s.
- **Tests.** `core/tests/remote.rs`: `server_transport` (a
  `kappa-gui-server` on a free port) and `agent_transport` (the
  `KappaSwitchman`, `KaMoHa`, `KaSimAgent`, `KaSaAgent` of the main
  workspace: `KAPPA_AGENTS_DIR`, else `rust/target/release` or
  `debug`; the test fails without them unless `KAPPA_GUI_NO_AGENTS=1`)
  run the same checks against an in-process `Engine`: abc.ka's
  observables and KaSa warnings equal; seed 1 to T = 100: 101 lines,
  **the plot equal to the in-process engine's, and not to seed 42's**;
  the CSV/TSV/JSON exports, a plot window, the log and the `$PRINT`
  files equal; continue to T = 150, the plot still equal; Stop; a
  syntax error with the same located diagnostics; the non weakly
  reversible warnings equal; the contact map equal; the stored trace
  equal and the weak stories of it (files and hits) equal; plus: a
  server that is not there answers an error, a bad URL and a command
  that does not exist are refused, the switchman's missing views say so.
  `server/tests/http.rs`: the CORS header on answers and the preflight.
  `app/tests/engines.rs` (kittest): `choose_engine` (Project > Engine…
  to the server: the app's plot of seed 1 == the in-process engine's;
  "nonsense" refused; an absent server: the load fails with the reason;
  the KappaSwitchman (when built): the same plot; a command that does
  not exist refused; the choice in the workspace file and restored after
  a restart; back to in process). `web/tests/browser.mjs` part 3 (with
  `KAPPA_GUI_SERVER`): a `kappa-gui-server` on another origin than the
  page, a project run on it through the app module's `EngineHandle`
  (`fetch`, so CORS): the plot of seed 1 is the KaSim CLI's.

## 14. Packaging and installing (15f-egui, ed7687af7)

`rust/gui/packaging/`: `icon.svg` (a site graph drawn as a K, made for
the project; `make-icons.sh` renders `icon-256.png` and `icon-512.png`,
which are kept in the repository), `kars-gui.desktop` (`kappa-gui.desktop`
before Phase 18), `Info.plist.in`,
and `package.sh`, which packs binaries already built (`cargo build
--release -p kappa-gui-app -p kappa-gui-server`):

| platform | output (`KAPPA_VERSION`, default the crates' version) | contents |
|---|---|---|
| Linux | `kars-gui-VERSION-linux-ARCH.tar.gz` | `kappa-gui`, `kappa-gui-server`, `kars-gui.desktop`, `kars-gui.png`, `install.sh` (to `~/.local/bin` and the XDG menu and icon directories; `--uninstall`), README, licence |
| Linux | `KaRS-VERSION-ARCH.AppImage` (`--appimage`, needs `appimagetool`) | the same binaries in an AppDir (`AppRun` starts `kappa-gui`); system libraries (X11/Wayland, Vulkan/GL) are the host's, as for the tar.gz |
| macOS | `kars-gui-VERSION-macos-ARCH.zip` | `KaRS.app` (`Info.plist`, the binary, an `.icns` made with `sips`/`iconutil`), `kappa-gui-server`, README, licence; **not signed or notarised**: first start with right click > Open, or `xattr -dr com.apple.quarantine KaRS.app` |
| Windows | `kars-gui-VERSION-windows-ARCH.zip` | `kappa-gui.exe` (no console window in release builds), `kappa-gui-server.exe`, README, licence; not signed (SmartScreen asks) |
| browser | `kars-gui-web-VERSION.zip` | the static site of `web/build.sh` (serve it over HTTP) |

Each archive has a `.sha256`. The window has the icon (embedded,
`kappa_gui_app::window_icon`), the title `KaRS` and the app id `kars-gui`
(the `.desktop` file's name, for Wayland; `Kappa` and `kappa-gui` before
Phase 18). Not made: `.deb`, `.dmg`, `.msi` (the
archives above install the app on each system; `cargo-packager` and
`cargo-bundle` are not installed here and would have to be built from
source for them; signing needs certificates the project does not have).

- **Release** (`.github/workflows/rust-release.yml`, tags `v*` only):
  job `gui` builds the app and server (release profile, fat LTO) for
  Linux x86_64 and aarch64 (Ubuntu 22.04 runners: glibc 2.35 or newer
  needed), macOS aarch64 and x86_64, Windows x86_64, and runs
  `package.sh` (AppImage on Linux); job `gui-web` builds the site
  (`wasm-release`) and zips it; the release job attaches them with the
  tools' archives and the wheels (`SHA256SUMS` covers all).
- **Dry run** (`.github/workflows/gui.yml`, job `package`, on pushes):
  the Linux tar.gz and AppImage built on Ubuntu 22.04, the tar.gz
  installed in a scratch home, the installed app and the AppImage
  started on Xvfb with abc.ka (still running after 15 s), uploaded as
  the artifact `kars-gui-linux-package` (7 days).

Installing:

```sh
# Linux: unpack, then install for the current user (or run ./kappa-gui in place)
tar -xzf kars-gui-VERSION-linux-x86_64.tar.gz && kars-gui-VERSION-linux-x86_64/install.sh
# or the AppImage
chmod +x KaRS-VERSION-x86_64.AppImage && ./KaRS-VERSION-x86_64.AppImage model.ka
# macOS: unzip, move KaRS.app to /Applications, first start with right click > Open
# Windows: unzip, run kappa-gui.exe
# from source (any platform; Linux needs the gui.yml packages)
cd rust/gui && cargo install --path app --locked     # kappa-gui in ~/.cargo/bin
```

The KappaSwitchman engine needs the Kappa tools (the `kappa-tools`
release archive, or `cargo build --release` in `rust/`) on `PATH`, next
to `kappa-gui`, or its path given in Project > Engine…; the remote
server engine needs `kappa-gui-server` running where its URL points.

## 15. Results of 15f-egui

Step (15f-egui, ed7687af7): PBS jobs on n023 (n066 for the lint):
375793–375795 (the agents of the main workspace built in a target
directory of the job, `runs/11/p15f/agents-target`; the icons; clippy),
375796 (the tests: all pass at the first run, including both
transports), 375797 (wasm clippy, the wasm test, the site, the browser
test with the remote engine check), 375799/375801 (the Linux package:
the first AppDir had mode 0700 from the node's umask and `appimagetool`
refused it: `package.sh` sets `umask 022`; binaries stripped), final
passes 375802 (native), 375803 (lint), 375804 (wasm, `--locked`).
The main workspace (`rust/`) is unchanged.

- Native (375802): `cargo build --release --locked`; `cargo clippy
  --all-targets --locked -- -D warnings` clean; `cargo test --release
  --locked` with and without `KAPPA_GUI_SNAPSHOTS=1`: 82 passed, 0
  failed (api 1, app 23 unit + 2 engines + 10 UI + 5 views + 1 stories +
  2 workspace + 2 snapshot tests, core 4 unit + engine 7 + features 10 +
  remote 2 + stories 3 + views 6 + web_refs 2, server 2), with
  `KAPPA_AGENTS_DIR` pointing at the agents (so `agent_transport` and the
  KappaSwitchman part of `choose_engine` ran); snapshots unchanged (the
  engine label is shown only for a remote engine); `kappa-gui abc.ka` on
  Xvfb still running after 15 s.
- Lint (375803): actionlint 1.7.7 + shellcheck 0.10.0 of `gui.yml`,
  `rust.yml`, `rust-release.yml`, `kappy.yml` clean; shellcheck of
  `package.sh`, `make-icons.sh`, `web/build.sh` clean.
- wasm (375804, `--locked`): clippy of api, core, app, web, worker for
  wasm32 `-D warnings` clean; `core/tests/wasm.rs` 3 passed; the site;
  `browser.mjs`: all checks pass, including a project run on a
  `kappa-gui-server` on another origin through the app module's
  `EngineHandle` (`fetch`, CORS): the plot of seed 1 is the KaSim CLI's.
- Package (375801): `kappa-gui-0.0.0-dev-linux-x86_64.tar.gz` (21 MB),
  `Kappa-0.0.0-dev-x86_64.AppImage` (20 MB), `kappa-gui-web-0.0.0-dev.zip`
  (6 MB; release profile without LTO) with their `.sha256`;
  `desktop-file-validate` clean; `install.sh` into a scratch home (binaries,
  menu entry with the absolute `Exec`, icon), the installed app and the
  AppImage started on Xvfb (still running after 15 and 25 s, screenshots
  `runs/11/p15f/p2/`), `install.sh --uninstall`. The macOS and Windows
  packages are made by the release workflow only (no such runners here):
  not run yet.

## 16. Incremental analysis (17f, 7057a2bb6)

Upstream 9eab3046a added an incremental static analysis to the old UI:
KaMoHa's working set (the current chapter: the file whose rules may be
enabled and disabled), KaSa's model patches (an edit of the current
chapter updates the analysis instead of starting it again), a checkbox
in the editor's gutter for each rule of the working set, a "restart KaSa"
button and the preference "Enable incremental analysis" (on by default
there). The egui app has the same features:

- **Preference.** Preferences > Static analyses > "Enable incremental
  analysis" (`Preferences.incremental`, saved with the workspace; **off
  by default**, so a project behaves as before unless asked). With it on,
  the file shown in the editor is the current chapter (another file
  shown: the project is updated at the next frame, as upstream's
  `State_file.update_ws_if_incremental`), and each reload is an
  `UpdateProject { files, chapter: Some(file shown), force: false }`
  instead of a `LoadProject`.
- **Working set.** Above the editor, "Working set (N rules)": the rules
  of the current chapter, in the order of their lines, each with a
  checkbox "line L: <its text>" (unchecked: disabled in KaSa's analysis,
  `SetRuleEnabled`) and a "remove" button (out of the analysis for good,
  KaSaIncremental's permanent removal, `RemoveRule`; a removed rule is
  shown "(removed)"); "Restart analysis" (`RestartAnalysis`: a new KaSa
  analysis of the parsed project, every rule enabled again, upstream's
  "restart KaSa"). Each answers the editor's KaSa warnings of the new
  analysis (dead rules and agents), shown at once; the static-analysis
  views (contact map, influences, constraints, polymers) are asked for
  again.
- **Model update by patch.** `Engine::update` (kappa-gui-core) keeps the
  KaMoHa catalog between updates (files deleted, moved, created, updated,
  then `file_set_working_set`) and parses with `force`: when only the
  current chapter changed, the catalog parses that file alone and the
  KaSa session patches its analysis with it (`views::Kasa::patch`, the
  KaSa agent's `PATCH`: `kasa::incremental::patch` with the session's
  summary), KaMoHa keeps KaSa's patched whole project
  (`Catalog::update_ast`, `ProjectOverwriteAst`); any other parse starts
  a new KaSa session (`INIT`). The simulation of the next `Start` is the
  patched whole project, in process and through the switchman (UB-168,
  fixed in batch ub20: upstream's switchman loaded the KaSim agent with the
  chapter alone).
- **Non relational properties.** Upstream's views domain also lists its
  non relational properties among the refinement lemmas (the patch adds
  their signatures for new agents and sites, 050cc2ea3): the constraints
  tab shows them as the panel "Views domain - non relational
  properties".
- **Backends.** In process and `kappa-gui-server` (the same `Engine`);
  `KappaSwitchman` (`Agent`): `UpdateProject` = `FileDelete` /
  `FileMove` / `FileCreate` / `FileUpdate` of what changed,
  `FileUpdateWS`, `ProjectParse` with `force`, then `DEAD_RULES` and
  `DEAD_AGENTS`; `WorkingSet` = `WORKING_SET_ELEMENTS`; `SetRuleEnabled`
  = `RULE_ENABLE_OR_DISABLE` then the dead rules and agents;
  `RestartAnalysis` = `ProjectParse` with `force`; `RemoveRule` is not
  available (the agents have no permanent removal: an error says so).
  The switchman's static-analysis views are still computed in the app's
  process (§13) on the parsed project, so they do not show a rule
  disabled through the switchman. `LoadProject` on the switchman now
  sends `ProjectParse` with `force` false (upstream's 4th argument) and
  clears a current chapter set by an earlier `UpdateProject`.
- **Non weakly reversible transitions.** Upstream 9eab3046a answers an
  error once the analysis has run (UB-169, fixed in KaRS in batch ub20);
  the engine (in process and
  for the `KappaSwitchman` engine) computes the warnings on a new KaSa
  session of the project (`views::Kasa::separating_transitions`), so the
  preference "Show non weakly reversible transitions" keeps working
  (core/tests/remote.rs, app/tests/engines.rs unchanged).
- **Tests.** `core/tests/incremental.rs`: upstream's use case
  (examples/incremental_analysis/use_case: wrong_model.ka, then
  correct_model.ka) through `UpdateProject`: no chapter, no working set;
  the chapter's 9 rules, enabled; the corrected model patched in: 1 dead
  rule, **the same diagnostics as a new analysis of it**; rule 1 disabled:
  7 dead rules, enabled again: 1; disabled then "restart": 1, all
  enabled; an update without change: 1; in process, `RemoveRule` and a
  chapter that is not a file of the project (refused); the constraints
  panels include the non relational properties; `agent_agrees`: the same
  steps through a spawned `KappaSwitchman` give the same answers
  (diagnostics and working sets, in order) as the in-process engine.
  `app/tests/incremental.rs` (kittest): the preference on, the use case
  typed in the editor: "Working set (9 rules)" and the rules'
  checkboxes; the corrected model: 1 dead rule; a checkbox clicked off
  and on (7, then 1 dead rules), "Restart analysis", "remove" (the rule
  "(removed)"), the preference off: no working set.
