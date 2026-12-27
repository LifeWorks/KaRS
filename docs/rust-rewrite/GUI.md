# The GUI in Rust (Phase 15): egui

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

Step **15d-egui (15d-egui, uncommitted)**: stories (KaStor in process on the
stored trace: causal, weak, strong; list, layered graph, log, KaStor's
.dot/.json files, equal to the KaStor CLI's), several projects with
their own files and engines, a workspace file kept across restarts,
preferences; the §8 gaps of 15c (layered layout of big contact and
influence maps, the influence map's filter, the flux map as a chord
diagram) (§6, §11).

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
| HTTP backend | `kappa-gui-server` kept, reduced to `POST /api` | the egui app does not need it; it stays as the engine API for scripts and other programs (JSON, the same requests as the app), as the base of the remote engines of 15f, and as what a browser build of the app could talk to until the engine itself compiles to wasm (15e); it no longer serves files (there is no web front end); 40 lines and one test |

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
| the engine crates on wasm32 | not yet (unchanged from 15a): every crate depends on `ocaml-compat`, whose `src/sys.rs` does not compile for wasm32 (8 errors: `libc::time`, `time_t`, `tm`, `strerror`, and 4 type mismatches of `libc` calls), and `mimalloc`'s C build fails for wasm32 (kamoha, kasim, ...): the browser build is step 15e (§4) |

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

- **Projects** (15d-egui, uncommitted): a bar under the menu (the old projects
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
- **Preferences** (15d-egui, uncommitted): zoom (the old font size) and theme;
  defaults of new projects (pause condition, plot period, seed, store
  trace, KaSa accuracies, stories' levels; "Apply to this project");
  the editor's KaSa warnings: dead rules, dead agents (the old UI's
  "show dead rules/agents").
- **Stories** (15d-egui, uncommitted): tab Stories (the old tab_stories):
  levels Causal/Weakly/Strongly (Weakly by default), Launch (needs a
  simulation started with "Store trace"; the trace so far), progress,
  the list ("WEAK 3 (12 hits)"), the hits of the story chosen (ids,
  times, events), KaStor's log; the story drawn layered by depth
  (initial events on top, the observable at the bottom; conflicts
  dashed red), exports .dot/.json (KaStor's files) and SVG.

Accessibility: every input widget has a name (kittest checks it whenever
the UI settles), so screen readers and the tests find them by label.

**Browser build (15e)**: eframe compiles to wasm32 (WebGPU/WebGL), but
the engine does not yet: `ocaml-compat::sys` (libc `time`/`tm`/`strerror`)
and `mimalloc` (C build) block every engine crate (§2). With them fixed
(wasm shims in `ocaml-compat::sys`: clock, `strerror`, `getrandom` for an
unset seed; `mimalloc` only on non-wasm targets; both in `rust/crates`,
so a full gate), the engine thread becomes a Web Worker behind the same
requests. Until then a browser build could use `kappa-gui-server` as its
engine (a transport in the app; not done).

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
| stories (KaStor: causal, weak, strong; list, graph) | tab_stories | 15d | done (15d-egui, uncommitted): KaStor in process on the stored trace, levels, progress, list with counts, hits, log, layered graph; .dot/.json == the KaStor CLI's files, SVG |
| projects (several, switch) | panel_projects | 15d | done (15d-egui, uncommitted): create, switch, rename, close; own files, parameters, results and engine each; the workspace saved and reopened across restarts |
| preferences (pattern sharing, ...) | panel_preferences | 15d | done (15d-egui, uncommitted): zoom, theme, defaults of new projects (pause, plot period, seed, store trace, accuracies, story levels), dead rules/agents shown; saved with the workspace. Not done: the old "non weakly reversible" KaSa option and pattern sharing (no setting in the ported KaSim agent) |
| layered layout of big contact/influence maps | (Cytoscape/d3 in the old UI) | 15d | done (15d-egui, uncommitted): beyond 15 nodes, a deterministic layered layout (cycle breaking, longest-path layers, barycentre sweeps) |
| influence map filter | subtab_influences | 15d | done (15d-egui, uncommitted): Rules, Variables, Activations, Inhibitions shown (the map drawn and its SVG; the DOT export stays KaSa's whole map) |
| flux map as a chord diagram | flux.js | 15d | done (15d-egui, uncommitted): the old d3 chord (rules checked, all but the first; self influence; correction none/hits/time; Toggle rules); the table stays (Table) |
| in-browser engine (wasm) | web workers | 15e | blocked on `ocaml-compat::sys` and `mimalloc` (§2, §4) |
| remote engines (KaMoHa/switchman protocol) | runtime_processes | 15f | |
| desktop packaging (deb/AppImage/dmg/msi), CI release | Electron | 15f | |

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

- **15d-egui (15d-egui, uncommitted)**: `core/tests/stories.rs` runs KaStor in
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

## 7. Building and running

On Linux the build needs the packages of `gui.yml` (X11/Wayland/xkbcommon
development files; the hosts of the cluster have them); macOS and Windows
need nothing.

```sh
cd rust/gui
cargo run --release -p kappa-gui-app -- path/to/model.ka   # the app
cargo test --release                                        # engine, app (headless), HTTP
KAPPA_GUI_SNAPSHOTS=1 cargo test --release -p kappa-gui-app --test snapshot
cargo run --release -p kappa-gui-server -- --port 8080      # POST http://127.0.0.1:8080/api
```

On the PBS cluster: the scripts of `runs/11/p15egui/` (`gui.sh`: clippy
and the tests; `snap.sh`: snapshots and the Xvfb smoke test of the
binary; `runs/11/p15d/` for 15d). Results: §9, §10, §11.

## 8. Plan for the next steps

Each step: API requests in `kappa-gui-api`, engine code in
`kappa-gui-core` on the ported agents' code (no new semantics), a Rust
test against the CLI/agent output, the app's view, a kittest scenario
from the old `procedure.spec.ts`.

- **15b, rest** and **15c**: done in 15c-egui (§10); their gaps (layered
  layout of big maps, chord diagram, influence filter) done
  (15d-egui, uncommitted).
- **15d, stories and workspace**: done in 15d-egui (15d-egui, uncommitted) (§11).
  Left: the "non weakly reversible" KaSa preference of the old UI
  (not an option of the ported KaSa agent requests).
- **15e, engine in the browser**: wasm shims in `ocaml-compat::sys`,
  `mimalloc` only on non-wasm targets (§4; main-workspace change, full
  gate), eframe's web runner with the engine in a Web Worker behind the
  same requests.
- **15f, desktop and remote**: bundles (deb/AppImage, dmg, msi, e.g.
  `cargo-packager`) in the release workflow; remote engines over the
  KaMoHa/switchman protocol (or `kappa-gui-server`). Then the old UI can
  go with Phase 16.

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

(15d-egui, uncommitted.) PBS jobs: 375714–375720 (n023: stories in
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
