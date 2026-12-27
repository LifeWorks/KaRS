// The browser test of the Kappa GUI's web build (docs/rust-rewrite/GUI.md,
// step 15e), in headless Chromium (Playwright):
//
//   npm install && node browser.mjs DIST_DIR [OUT_DIR]
//
// DIST_DIR is web/build.sh's output, served here over HTTP.
// 1. The engine's Web Worker (worker.js + the kappa_gui_worker module),
//    driven with the app's protocol (kappa_gui_core::web: JSON requests
//    over postMessage): abc.ka loads; a long simulation answers Progress
//    while it runs and pauses on Pause (the worker yields between
//    slices); the plot of seed 1, T <= 100, equals the KaSim CLI's
//    (core/tests/refs/web/abc_seed1_cli.csv), and seed 42's does not.
// 2. The app (index.html): eframe starts on the canvas (WebGPU, or WebGL
//    through SwiftShader here), the first project's engine worker is
//    loaded, no error on the page; a screenshot goes to OUT_DIR.
// 3. A remote engine (step 15f), when KAPPA_GUI_SERVER is the path of a
//    kappa-gui-server binary: the server started on another port (another
//    origin), the app module's kappa_remote_probe runs a project on it
//    through the app's EngineHandle (fetch, so the server's CORS headers):
//    the plot of seed 1 is the KaSim CLI's.
import { spawn } from "node:child_process";
import { createServer } from "node:http";
import { readFile, mkdir } from "node:fs/promises";
import { extname, join, resolve, dirname } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

// `npm install` here (package.json), or KAPPA_PLAYWRIGHT: the directory
// of an installed playwright package
const pw = process.env.KAPPA_PLAYWRIGHT ? pathToFileURL(join(process.env.KAPPA_PLAYWRIGHT, "index.mjs")).href : "playwright";
const { chromium } = await import(pw);

const here = dirname(fileURLToPath(import.meta.url));
const dist = resolve(process.argv[2] ?? join(here, "..", "dist"));
const out = resolve(process.argv[3] ?? join(here, "results"));
const core = join(here, "..", "..", "core", "tests");
const model = await readFile(join(core, "models", "abc.ka"), "utf8");
const cliPlot = await readFile(join(core, "refs", "web", "abc_seed1_cli.csv"), "utf8");

const types = { ".html": "text/html", ".js": "text/javascript", ".wasm": "application/wasm", ".json": "application/json" };
const server = createServer(async (req, res) => {
  const path = decodeURIComponent(new URL(req.url, "http://x").pathname);
  const file = path === "/" ? "index.html" : path.slice(1);
  try {
    const body = await readFile(join(dist, file));
    res.writeHead(200, { "content-type": types[extname(file)] ?? "application/octet-stream" });
    res.end(body);
  } catch {
    res.writeHead(404);
    res.end();
  }
});
await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
const base = `http://127.0.0.1:${server.address().port}/`;

let failures = 0;
const check = (ok, what) => {
  console.log(`${ok ? "ok" : "FAILED"}: ${what}`);
  if (!ok) failures++;
};

// the CLI's plot (the cells of data.csv) against the engine's (numbers):
// the CLI prints integers without a dot (core/tests/common/web.rs)
function compare(cliText, plot, until) {
  const rows = cliText.split("\n").filter((l) => l && !l.startsWith("#")).map((l) => l.split(",").map((c) => c.trim().replace(/^"|"$/g, "")));
  const [head, ...cells] = rows;
  if (JSON.stringify(head) !== JSON.stringify(plot.legend)) return `legend ${head} vs ${plot.legend}`;
  let n = 0;
  for (const [i, line] of plot.series.entries()) {
    if (line[0] >= until) break;
    const c = cells[i];
    if (!c || c.length !== line.length) return `line ${i}: CLI ${c} engine ${line}`;
    for (const [j, v] of line.entries()) {
      const same = /^-?[0-9]+$/.test(c[j]) ? v === Number(c[j]) : v !== null && Number(c[j]) === v;
      if (!same) return `line ${i}: CLI ${c} engine ${line}`;
    }
    n++;
  }
  return n;
}

const browser = await chromium.launch({
  args: ["--enable-unsafe-swiftshader", "--use-angle=swiftshader", "--ignore-gpu-blocklist"],
});
try {
  const page = await browser.newPage({ viewport: { width: 1400, height: 900 } });
  const errors = [];
  page.on("pageerror", (e) => errors.push(`pageerror: ${e.message}`));
  page.on("console", (m) => {
    console.log(`[page ${m.type()}] ${m.text()}`);
    if (m.type() === "error") errors.push(m.text());
  });

  // 1. the engine worker, on a blank page of the site's origin
  await page.goto(base + "worker.js");
  const r = await page.evaluate(async (model) => {
    const w = new Worker("./worker.js", { type: "module" });
    let next = 0;
    const waiting = new Map();
    let ready;
    const isReady = new Promise((ok, ko) => {
      ready = ok;
      w.onerror = (e) => ko(new Error("worker error: " + e.message));
    });
    w.onmessage = (e) => {
      const m = JSON.parse(e.data);
      if (m.ready) ready();
      if (m.id !== undefined && waiting.has(m.id)) {
        waiting.get(m.id)(m.answer);
        waiting.delete(m.id);
      }
    };
    // kappa_gui_api::Request is adjacently tagged ({"request", "args"}),
    // the answers are Result<Response, ApiError> ({"Ok": {"response",
    // "value"}} or {"Err": ...})
    const ask = (request, args) =>
      new Promise((ok, ko) => {
        const id = next++;
        const timer = setTimeout(() => ko(new Error(`no answer to ${request} in 120 s`)), 120000);
        waiting.set(id, (a) => {
          clearTimeout(timer);
          ok(a);
        });
        w.postMessage(JSON.stringify({ id, request: args === undefined ? { request } : { request, args } }));
      });
    const value = (a, response) => (a.Ok && a.Ok.response === response ? a.Ok.value : null);
    const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
    const t0 = performance.now();
    await isReady;
    const readyMs = performance.now() - t0;
    const project = value(await ask("LoadProject", { files: [{ name: "abc.ka", content: model }] }), "Project");
    // a long run: answered while running, then paused
    const started = await ask("Start", { plot_period: 1, pause_condition: "[T] > 1000000", seed: 1, store_trace: false });
    await sleep(500);
    const t1 = performance.now();
    const running = value(await ask("Progress"), "Progress");
    const progressMs = performance.now() - t1;
    await ask("Pause");
    const paused = value(await ask("Progress"), "Progress");
    // seed 1 and 42 to T > 100
    const plots = {};
    for (const seed of [1, 42]) {
      // a new simulation replaces the one there (Stop, as the app does)
      await ask("Stop");
      const t2 = performance.now();
      const s = value(await ask("Start", { plot_period: 1, pause_condition: "[T] > 100", seed, store_trace: false }), "Started");
      for (;;) {
        const p = value(await ask("Progress"), "Progress");
        if (!p || !p.is_running) break;
        await sleep(20);
      }
      const a = await ask("Plot", { offset: null, points: null });
      plots[seed] = { started: s?.seed, plot: value(a, "Plot"), answer: JSON.stringify(a).slice(0, 300), ms: performance.now() - t2 };
    }
    w.terminate();
    return { readyMs, project, started: JSON.stringify(started), running, progressMs, paused, plots };
  }, model);
  console.log(`worker ready in ${r.readyMs.toFixed(0)} ms; Progress while running answered in ${r.progressMs.toFixed(0)} ms`);
  check(r.project?.ok === true, `abc.ka loads in the worker (${JSON.stringify(r.project).slice(0, 200)})`);
  check(r.running?.is_running === true && r.running.time > 0, `Progress answered while the simulation runs (${JSON.stringify(r.running)}; Start: ${r.started})`);
  check(r.paused?.is_running === false, `Pause pauses it (${JSON.stringify(r.paused)})`);
  for (const seed of ["1", "42"]) {
    check(r.plots[seed].started === Number(seed), `a simulation started with seed ${seed} (${r.plots[seed].started})`);
    console.log(`seed ${seed}: T > 100 in ${r.plots[seed].ms.toFixed(0)} ms`);
  }
  const p1 = r.plots["1"].plot;
  const n = p1 ? compare(cliPlot, p1, 100.5) : r.plots["1"].answer;
  check(n === 101, `the plot of seed 1 is the KaSim CLI's (101 lines): ${n}`);
  const p42 = r.plots["42"].plot;
  check(p42 && compare(cliPlot, p42, 100.5) !== 101, "the plot of seed 42 is not");

  // 2. the app; its messages to and from its engine workers are logged
  // on the console (Worker wrapped before the page runs)
  const workerLoads = [];
  page.on("request", (q) => {
    if (q.url().endsWith("kappa_gui_worker_bg.wasm")) workerLoads.push(q.url());
  });
  const traffic = [];
  page.on("console", (m) => {
    if (m.text().startsWith("kappa-test ")) traffic.push(m.text());
  });
  await page.addInitScript(() => {
    const W = window.Worker;
    window.Worker = function (url, opts) {
      const w = new W(url, opts);
      w.addEventListener("message", (e) => console.log("kappa-test from worker " + String(e.data).slice(0, 160)));
      const post = w.postMessage.bind(w);
      w.postMessage = (m) => {
        console.log("kappa-test to worker " + String(m).slice(0, 160));
        post(m);
      };
      return w;
    };
  });
  await page.goto(base);
  await page.waitForFunction(() => !document.getElementById("loading"), null, { timeout: 120000 });
  const failed = await page.evaluate(() => document.querySelector("p.error")?.textContent ?? null);
  check(failed === null, `the app starts (${failed ?? "no error"})`);
  const answered = () => traffic.some((t) => t.startsWith("kappa-test from worker") && t.includes('"response":"Project"'));
  for (let i = 0; i < 120 && !answered(); i++) await page.waitForTimeout(500);
  await page.waitForTimeout(2000);
  check(workerLoads.length >= 1, `the app's first project has its engine worker (${workerLoads.length} load(s))`);
  check(traffic.some((t) => t.includes('"request":"LoadProject"')), "the app sent its project to the worker");
  check(answered(), "the worker answered it");
  const canvas = await page.evaluate(() => {
    const c = document.getElementById("kappa_canvas");
    return { w: c.width, h: c.height };
  });
  check(canvas.w > 0 && canvas.h > 0, `the canvas is drawn on (${canvas.w}x${canvas.h})`);
  await mkdir(out, { recursive: true });
  const shot = await page.screenshot({ path: join(out, "app.png") });
  // a page of one colour compresses to a few kB; the UI's text does not
  check(shot.length > 20000, `a screenshot of the UI (${shot.length} bytes, ${join(out, "app.png")})`);
  // Start (bottom left of the 1400x900 page: egui's layout is fixed):
  // the simulation runs in the worker, the plot comes back
  await page.mouse.click(30, 858);
  const plotted = () => traffic.some((t) => t.startsWith("kappa-test from worker") && t.includes('"response":"Plot"') && t.includes('"legend":["[T]"'));
  for (let i = 0; i < 120 && !plotted(); i++) await page.waitForTimeout(500);
  await page.waitForTimeout(2000);
  check(traffic.some((t) => t.includes('"response":"Started"')), "Start in the UI starts a simulation in the worker");
  check(plotted(), "and its plot comes back to the app");
  await page.screenshot({ path: join(out, "app_plot.png") });

  // 3. a project engine on a kappa-gui-server, from the page's origin
  if (process.env.KAPPA_GUI_SERVER) {
    const srv = spawn(process.env.KAPPA_GUI_SERVER, ["--port", "0"], { stdio: ["ignore", "pipe", "inherit"] });
    try {
      const url = await new Promise((ok, ko) => {
        let text = "";
        srv.stdout.on("data", (d) => {
          text += d;
          const m = text.match(/(http:\/\/[0-9.:]+)\/api/);
          if (m) ok(m[1]);
        });
        srv.on("exit", (c) => ko(new Error(`kappa-gui-server exited (${c})`)));
        setTimeout(() => ko(new Error("kappa-gui-server: no address in 30 s")), 30000);
      });
      check(new URL(url).origin !== new URL(base).origin, `the server (${url}) is another origin than the page (${base})`);
      const probe = await page.evaluate(
        async ([url, model]) => {
          try {
            const m = await import("./kappa_gui_web.js");
            return { plot: JSON.parse(await m.kappa_remote_probe(url, model)) };
          } catch (e) {
            return { error: String(e) };
          }
        },
        [url, model],
      );
      const n = probe.plot ? compare(cliPlot, probe.plot, 100.5) : probe.error;
      check(n === 101, `a project on the kappa-gui-server through the app's engine handle (fetch, CORS): the plot of seed 1 is the KaSim CLI's: ${n}`);
    } finally {
      srv.kill();
    }
  } else {
    console.log("skipped: the remote engine check (KAPPA_GUI_SERVER not set)");
  }
  check(errors.length === 0, `no error on the page (${errors.join(" | ")})`);
} finally {
  await browser.close();
  server.close();
}
console.log(failures ? `${failures} check(s) failed` : "all checks passed");
process.exit(failures ? 1 : 0);
