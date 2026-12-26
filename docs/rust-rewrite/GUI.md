# The GUI in Rust (Phase 15): Tauri 2 + Leptos

Status: **step 15a (15a, uncommitted)**: feasibility checked, architecture
below, first vertical slice built and tested (editor with highlighting
and located errors, simulation with pause/continue, SVG plot; engine,
HTTP backend, Leptos front end, Tauri shell). Later steps: §5 and §8.

This page is the design of the replacement for the OCaml/js_of_ocaml UI
(`gui/`, the "Kappapp" web app and its Electron shell). The plan entry is
PLAN.md §12, Phase 15. No Electron: the desktop app is a Tauri 2 shell
(the system web view: WebKitGTK on Linux, WKWebView on macOS, WebView2 on
Windows).

## 1. Feasibility on the PBS cluster (15a)

Checked with jobs 375204 (probe), 375215 (probe 2), 375231 and 375349
(images, node, Playwright), 375247 (wasm32 check):

| need | finding | decision |
|---|---|---|
| crates.io, GitHub, npm, conda-forge from compute nodes | all reachable (HTTP 200) | the GUI workspace has its own `Cargo.lock`, fetched online once; later builds use the cargo cache |
| `wasm32-unknown-unknown` | `rustup target add` into the user's rustup home works (toolchain 1.100.0, the default, unchanged) | front end built for wasm32 here |
| trunk | the release binary needs glibc 2.35+ (host: Rocky 9.9, glibc 2.34) | runs inside the container below (trunk 0.22.3; it downloads the matching `wasm-bindgen` CLI and `wasm-opt` itself) |
| Tauri Linux libraries | host has gtk3 3.24.31 (with headers), no webkit2gtk-4.1, no libsoup3, no librsvg headers; no root | **apptainer 1.6.1 with `--fakeroot` works**: image `runs/11/p15/apptainer/tauri2.sif` (Ubuntu 24.04 + the apt list of `gui.yml`: webkit2gtk-4.1 2.52.6, libsoup 3.4.4, gtk 3.24.41, and the headless Chromium libraries for Playwright); the host's rustup/cargo homes are used from inside (`-B /data`, `$HOME` bound) with an own target directory (the image's glibc is newer than the host's) |
| conda-forge | has `webkit2gtk4.1` 2.48.5, `libsoup` 3.8.2, `gtk3` (linux-64) | not needed (the container is simpler and matches CI's apt list) |
| node, Playwright | no node on the nodes; node v24 LTS tarball + `@playwright/test` 1.66.1 + its Chromium headless shell installed under `runs/11/p15/` | Playwright runs in the container |
| the engine crates on wasm32 | every crate depends on `ocaml-compat`, which does not compile for wasm32: 8 errors, all in `ocaml-compat/src/sys.rs` (`libc::time`, `time_t`, `tm`, `strerror`, and 4 type mismatches of `libc` calls); `mimalloc`'s C build fails for wasm32 (kamoha, kasim, ...) | the browser build runs the engine natively behind HTTP for now (kappa-gui-server); an in-browser engine needs a wasm shim in `ocaml-compat::sys` and `mimalloc` made a non-wasm dependency (main-workspace change, step 15e) |

So everything builds on the cluster: the backend on the host, the front end
and the Tauri shell in the container. CI (`.github/workflows/gui.yml`)
builds the same on `ubuntu-24.04` with `apt-get`.

## 2. Crate layout

`rust/gui/` is a cargo workspace of its own, not a member of `rust/`
(whose `members = ["crates/*"]` does not include it):

```
rust/gui/
  Cargo.toml        workspace; default-members = api, core, server
  Cargo.lock        its own (tauri, leptos, wasm-bindgen, tiny_http, ...)
  api/              kappa-gui-api: Request/Response/ApiError (serde only; also wasm32)
  core/             kappa-gui-core: Engine + EngineHandle (path deps on rust/crates)
  server/           kappa-gui-server: HTTP backend (tiny_http): POST /api + the front end's files
  frontend/         kappa-gui-frontend: Leptos 0.8 CSR, built by trunk (Trunk.toml, index.html, style.css)
  tauri/            kappa-gui-tauri: Tauri 2 shell, binary `kappa-gui` (tauri.conf.json, capabilities/, icons/)
  playwright.config.ts, package.json, tests/playwright/
```

Why a separate workspace: the main workspace's `cargo build`, its lock
file, its CI (`rust.yml`, which now ignores `rust/gui/**`) and its
1.100.0 pin stay as they were; the GUI's dependencies (475 packages in
`rust/gui/Cargo.lock`, against 96 in `rust/Cargo.lock`: tauri, wry, the
gtk bindings, leptos) never enter the main build. The GUI pins the same
toolchain in `gui.yml`. `cargo build` / `cargo test` in `rust/gui` build
the default members only (no system libraries needed); the front end is
built by trunk, the shell with `-p kappa-gui-tauri` once `frontend/dist`
exists (it is embedded at compile time).

Versions resolved in 15a: tauri 2.13.1 (tauri-build 2.8.1, wry 0.58.2,
webkit2gtk-rs 3.1.0), leptos 0.8.23, wasm-bindgen 0.2.131, tiny_http
0.12.0.

## 3. Backend API

One request enum, one response enum, JSON (`kappa-gui-api`); the same
messages on every transport. 15a has:

| request | answer | old UI / agent equivalent |
|---|---|---|
| `LoadProject { files }` | `Project { ok, diagnostics, observables }` | KaMoHa `file_create`… + `project_parse`, then KaSim agent `SimulationLoad` |
| `Start(SimulationParameter)` | `Started { seed }` | `SimulationStart` |
| `RunToPause(SimulationParameter)` | `Ran { seed, progress }` | (start and wait; for tests and scripting) |
| `Continue { pause_condition }`, `Pause`, `Stop` | `Done` | `SimulationContinue`, `SimulationPause`, `SimulationDelete` |
| `Progress` | `Progress { time, event, …, is_running }` | `SimulationInfo` |
| `Plot(PlotLimit)` | `Plot { legend, series }` | `SimulationDetailPlot` |
| `Log` | `Log(text)` | `SimulationDetailLogMessage` |
| `Version` | `Version(text)` | |

Errors are `ApiError { messages: [Diagnostic] }`; a `Diagnostic` has a
severity, a text and an optional `Range` (`Loc.t`: file, lines from 1,
characters from 0).

`kappa-gui-core::Engine` implements them on the ported agents' code, not
on new code: the project is `kamoha::kfiles::Catalog` (all syntax errors of
all files, the parser restarting after each, as KaMoHa), the model and its
simulation are the KaSim agent's `kasim::agent::facade::Facade`
(`Kappa_facade`: `parse` = compile, `start` with seed and pause condition,
CPU-time slices of 0.1 s, `pause`, `continue_`, `stop`), with the old UI's
`Compatible_patterns` sharing. So the GUI's simulation is the agent's,
which is the CLI's: same seed, same plot (test `plot_equals_kasim_cli`).

`EngineHandle` runs an `Engine` on its own thread (1 GiB stack, as `KaSim`;
the port is single-threaded: `Rc`, thread-local state): a channel of
requests, and between requests the running simulation's next slice (the
agent's `Lwt` loop). `EngineHandle::call_json` is the **command layer**:
JSON request in, JSON `ApiResult` out; both transports call it. A panic
escaping the engine resets it and answers an error.

Planned additions (steps below): KaSa contact map / influence map /
constraints / polymers (`kappa-kasa` through the KaSa agent's code),
KaStor stories (from the stored trace), snapshots, flux maps (DIN),
outputs (`$PRINT` files), interventions (`$ADD` ... while paused,
`Facade::perturbation`), trace and outputs zip download, multi-file
project management, several projects, then remote engines (the
KaMoHa/switchman protocol).

## 4. Transports and builds

- **Tauri shell** (`kappa-gui`): one command, `kappa(request: String) ->
  String`, run off the main thread (`spawn_blocking`) on the shared
  `EngineHandle`. The front end calls it through
  `window.__TAURI__.core.invoke` (`withGlobalTauri`). Engine natively,
  full speed. CSP: `'self'`, `ipc:`, `'wasm-unsafe-eval'`.
- **Browser build, now**: `kappa-gui-server` serves `frontend/dist` and
  `POST /api` on 127.0.0.1 (one engine, no authentication: local use and
  tests only). The front end picks the transport at run time
  (`transport.rs`: Tauri if `__TAURI__` exists, else HTTP), so the same
  `dist` serves both.
- **Browser build, later (15e)**: the engine compiled to wasm32 and run
  in a Web Worker (the old UI's "web workers" runtime). Blockers listed
  in §1 (`ocaml-compat::sys`, `mimalloc`); more errors may show once
  these are fixed (cargo stops at the first crate that fails). `Engine`
  reads no files (the project is in memory) and starts no thread, but
  what the agent code it calls reaches (clock, `/dev/urandom` for an
  unset seed) needs wasm replacements. The API crate already builds for
  wasm32.

Front end (Leptos 0.8, client-side rendering, ~330 kB wasm after
`wasm-opt -Oz`): editor = a `<textarea>` over a highlighted `<pre>` (own
tokenizer, `highlight.rs`: directives, agents, strings, numbers,
primitives, operators, comments) with line numbers and error marks;
diagnostics list (click selects the range); toolbar with pause
condition, plot period, seed, start/pause/continue/stop and progress;
plot = SVG drawn by `plot.rs` (nice ticks, log X/Y, observables on/off),
no plotting library: the old UI's plot features (axis choice, offset
slider, exports) are planned on top of it. In 15a an edit reloads the
project (300 ms after the last key stroke) and drops the simulation; the
old UI keeps a running simulation until it is restarted (15b).

## 5. Feature parity checklist (old UI → new)

From `gui/ui` (tabs: editor, log, plot, DIN, snapshot, outputs, stories,
about; editor subtabs: contact map, influences, constraints, polymers;
panels: projects, preferences/simulation controls) and the old
Playwright tests (`tests/playwright/procedure.spec.ts`).

| feature | old UI | step | status |
|---|---|---|---|
| editor, syntax highlighting | CodeMirror | 15a | done (textarea + tokenizer) |
| parse errors with location, all of them | KaMoHa | 15a | done |
| compile errors (KaSim) | KaSim agent | 15a | done |
| KaSa dead rules/agents warnings ("Dead rule 'd'") | KaSa agent | 15b | |
| simulation start/pause/continue/stop, pause condition, plot period, seed | settings panel | 15a | done |
| progress (time, events, %) | progress bar | 15a | text only |
| plot, log axes, observables on/off | tab_plot | 15a | done |
| plot axis choice, offset/points slider, "Row to plot" | tab_plot | 15b | |
| plot export csv/tsv/json/svg/png | widget_export | 15b | |
| log tab | tab_log | 15b | API done (`Log`) |
| interventions while paused (`$ADD`, `$SNAPSHOT`, ...) | "Simulation Perturbation" | 15b | |
| outputs tab (`$PRINT` files), outputs zip | tab_outputs | 15b | |
| snapshots (list, graph/tabular render) | tab_snapshot | 15c | |
| flux maps (DIN) | tab_din | 15c | |
| contact map (KaSa), accuracy | subtab_contact_map | 15c | |
| influence map, navigation | subtab_influences | 15c | |
| constraints, polymers | subtabs | 15c | |
| stories (KaStor: causal, weak, strong; list, graph) | tab_stories | 15d | |
| trace download | button "get trace" | 15b | |
| files: new/open/save/close, several files in a project | editor file menu | 15b | engine done (`LoadProject` takes a list) |
| projects (several, switch) | panel_projects | 15d | |
| open a model from a URL (`?model=`) | entry point | 15b | |
| preferences (pattern sharing, ...) | panel_preferences | 15d | |
| remote engines (KaMoHa/switchman protocol) | runtime_processes | 15f | |
| in-browser engine (wasm) | web workers | 15e | blocked on `ocaml-compat` (§1) |
| desktop packaging (deb/AppImage/dmg/msi), CI release | Electron | 15f | shell builds (bundle off) |

## 6. Test plan

- **Rust tests of the engine API** (`rust/gui/core/tests/engine.rs`):
  syntax and compile errors with locations, multi-file projects, bad
  pause condition, the plot equal to the KaSim CLI's (`kasim::run` in
  process, `-seed 1` and `42`, 101 lines compared value by value with the
  CLI's printed numbers; seed 42's plot does not pass against seed 1's), pause/continue equal to one run, plot limits,
  stop and restart, the engine thread (background run, progress, log,
  handle used from another thread). Unit test of the JSON shape
  (`api`), HTTP round trip (`server/tests/http.rs`), tokenizer, plot
  geometry and editor offsets (`frontend`, native).
  Each new API request (15b–) gets a test against the corresponding CLI
  or agent output (KaSa `--output-contact-map`, KaStor, snapshots), as the
  plot test does.
- **Playwright** (`rust/gui/tests/playwright`, `playwright.config.ts`):
  headless Chromium against `kappa-gui-server` serving the built front
  end. 15a: "editor errors" and "simulation and plot", the old tests'
  "editor" and "Simulation, plot" scenarios. Next: port the old
  `procedure.spec.ts` scenarios one by one as features land (contact
  map, influences, constraints/polymers, DIN, snapshots, outputs,
  stories, projects, files), running the same scenario against the old
  UI (its Playwright setup is still in the repository root) where the
  old UI can be built, comparing what is shown (texts, counts), not
  screenshots (the rendering differs on purpose).
- **Tauri shell**: build and clippy in CI and in the container. Smoke
  test in the container (job 375358): `kappa-gui` started under Xvfb
  with `KAPPA_GUI_TRACE=1` (each request and the start of its answer on
  stderr): the front end loads in WebKitGTK and its first request
  (`LoadProject` of the default model) reaches the engine through Tauri's
  IPC and answers `ok`. An end-to-end test of the shell (tauri-driver +
  WebDriver, Linux only) in a later step.

## 7. Building and running

On a machine with the system libraries (Linux: the apt list of
`gui.yml`; macOS/Windows: none):

```sh
cd rust/gui
cargo test --release                 # engine + HTTP backend
(cd frontend && trunk build --release)
cargo run --release -p kappa-gui-server   # http://127.0.0.1:8080/
cargo run -p kappa-gui-tauri              # the desktop app
npm install && npx playwright install chromium && npx playwright test
```

On the PBS cluster: the scripts of `runs/11/p15/` (`gui1.sh`: host
backend + container front end and shell; `pw.sh`: Playwright in the
container; `tauri-smoke.sh`: shell rebuild and the Xvfb smoke test).
Results of 15a on the final tree: backend 9 tests pass, clippy clean
(375367); front end 5 unit tests, trunk build, wasm32 clippy, shell build
and clippy, Playwright 2 passed, shell smoke (375364).

## 8. Plan for the next steps

Each step: API requests in `kappa-gui-api`, engine code in
`kappa-gui-core` on the ported agents' code (no new semantics), a Rust
test against the CLI/agent output, the front end view, a Playwright
scenario from the old `procedure.spec.ts`.

- **15b, simulation features**: KaSa warnings in the error list (dead
  rules/agents: the KaSa agent's code, old test "editor"); keep the
  simulation across edits; plot axis choice, offset/points, exports
  (csv/tsv/json from the agent's `export_plot`, svg/png from the SVG);
  log tab; interventions while paused (`Facade::perturbation`); outputs
  (`$PRINT` files) and the outputs zip; trace download; files of a
  project (new/open/save/close, order); `?model=URL`.
- **15c, static analysis and states**: contact map and its accuracy,
  influence map with navigation, constraints, polymers (KaSa agent:
  `kappa-kasa`); snapshots (list; graph and table views); flux maps (DIN).
  Graph drawing in Rust/SVG (a layered layout for the contact map, as
  the old `render-contactmap.js` does), no JavaScript library.
- **15d, stories and workspace**: KaStor stories (causal, weak, strong;
  list and graph) from the stored trace; several projects; preferences
  (pattern sharing, ...) saved per user (Tauri's app config dir; local
  storage in a browser).
- **15e, engine in the browser**: wasm shims in `ocaml-compat::sys`
  (clock, `strerror`, `/dev/urandom` → `getrandom`), `mimalloc` only on
  non-wasm targets (both in rust/crates: full gate), the engine in a Web
  Worker behind the same `call_json`; the HTTP backend stays for tests.
- **15f, desktop and remote**: Tauri bundles (deb/AppImage, dmg, msi) in
  the release workflow, macOS/Windows builds in `gui.yml`; remote
  engines over the KaMoHa/switchman protocol; tauri-driver end-to-end
  test of the shell. Then the old UI can go with Phase 16.
