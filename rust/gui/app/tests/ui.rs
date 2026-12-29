//! The egui app, headless (`egui_kittest`), driven through its
//! accessibility tree as a user (or a screen reader) would: the old UI's
//! Playwright scenarios "editor" and "Simulation, plot"
//! (tests/playwright/procedure.spec.ts of the repository; 15a's
//! rust/gui/tests/playwright/slice.spec.ts), then the 15b features: plot
//! exports, log, interventions, `$PRINT` outputs, KaSa warnings.
//!
//! The engine runs on its own thread as in the app; the tests step the UI
//! and wait (real time) for its answers.

use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use kappa_ds::nbr::Nbr;
use kappa_gui_api::{Plot, Severity};
use kappa_gui_app::{editor, KappaApp, Sim, Tab};
use kappa_gui_core::{EngineHandle, ENGINE_STACK};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

type R<T> = Result<T, String>;

fn harness() -> R<Harness<'static, KappaApp>> {
    let engine = EngineHandle::spawn().map_err(|e| e.to_string())?;
    let app = KappaApp::new(engine, None);
    Ok(Harness::builder()
        .with_size(egui::vec2(1400.0, 900.0))
        .build_ui_state(|ui: &mut egui::Ui, app: &mut KappaApp| app.show(ui), app))
}

/// Run frames until the UI settles or for at most `max_steps` frames: a
/// UI waiting for the engine (or showing a running simulation) asks for
/// frames all the time, so `Harness::run` would never settle
fn frames(h: &mut Harness<'_, KappaApp>) {
    let _ = h.run_ok();
}

/// Step the UI until `cond` holds (at most 5 minutes)
fn wait(h: &mut Harness<'_, KappaApp>, what: &str, cond: impl Fn(&KappaApp) -> bool) -> R<()> {
    let t0 = Instant::now();
    loop {
        frames(h);
        if cond(h.state()) {
            return Ok(());
        }
        if t0.elapsed() > Duration::from_secs(300) {
            return Err(format!("timeout waiting for {what}: sim {:?} messages {:?}", h.state().sim, h.state().messages));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn loaded(a: &KappaApp) -> bool {
    a.project_ok.is_some() && !a.is_busy()
}

fn paused(a: &KappaApp) -> bool {
    a.sim == Sim::Paused && !a.is_busy()
}

/// Type `text` into the field named `label` (replacing its content)
fn fill(h: &mut Harness<'_, KappaApp>, label: &str, text: &str) {
    h.get_by_label(label).set_text_value_accesskit(text);
    frames(h);
}

fn set_model(h: &mut Harness<'_, KappaApp>, text: &str) -> R<()> {
    fill(h, "Model", text);
    if h.state().text() != text {
        return Err(format!("the editor has {:?}", h.state().text()));
    }
    wait(h, "the project reloaded", loaded)
}

fn click(h: &mut Harness<'_, KappaApp>, label: &str) {
    h.get_by_label(label).click();
    frames(h);
}

fn disabled(h: &Harness<'_, KappaApp>, label: &str) -> bool {
    h.get_by_label(label).accesskit_node().is_disabled()
}

fn has_text(h: &Harness<'_, KappaApp>, part: &str) -> bool {
    h.query_by_label_contains(part).is_some()
}

fn abc() -> &'static str {
    kappa_gui_app::app::DEFAULT_MODEL
}

// ---------------------------------------------------------------------
// the old "editor" scenario
// ---------------------------------------------------------------------

#[test]
fn editor_errors() -> R<()> {
    let mut h = harness()?;
    // the default model (abc.ka) parses and compiles
    wait(&mut h, "abc.ka loaded", loaded)?;
    h.run();
    assert_eq!(h.state().project_ok, Some(true));
    h.get_by_label("no error");
    assert!(!disabled(&h, "Start"));
    // a syntax error, located and underlined
    set_model(&mut h, "%agent: A(x{u p)\n%init: 10 A()\n")?;
    assert_eq!(h.state().project_ok, Some(false));
    let d = h.state().diagnostics.first().cloned().ok_or("no diagnostic")?;
    assert_eq!(d.severity, Severity::Error);
    let text = kappa_gui_app::app::describe(&d);
    assert!(text.starts_with("[model.ka:1:") && text.contains("missing '}'"), "{text}");
    assert!(has_text(&h, "[model.ka:1:"));
    assert!(disabled(&h, "Start"));
    // the underline: the editor's layout marks the range
    let m = editor::marks(h.state().text(), "model.ka", &h.state().diagnostics);
    assert_eq!(m.len(), 1);
    // a compilation error, located; a click on it selects its range in the editor
    let model = "%agent: A(x)\n%init: 10 B()\n";
    set_model(&mut h, model)?;
    let d = h.state().diagnostics.first().cloned().ok_or("no diagnostic")?;
    let r = d.range.clone().ok_or("no range")?;
    assert_eq!(r.from_line, 2);
    click(&mut h, &kappa_gui_app::app::describe(&d));
    let (a, b) = editor::byte_range(model, &r);
    let want = (editor::char_offset(model, a), editor::char_offset(model, b));
    assert_eq!(h.state().selection, Some(want));
    assert_eq!(&model[a..b], "B");
    // fixed: no error, Start enabled
    set_model(&mut h, "%agent: A(x{u p})\n%init: 10 A()\n%obs: 'a' |A(x{u})|\n")?;
    h.get_by_label("no error");
    assert!(!disabled(&h, "Start"));
    Ok(())
}

// ---------------------------------------------------------------------
// the old "Simulation, plot" scenario, and the plot against the CLI
// ---------------------------------------------------------------------

/// A fresh scratch directory under the target directory
fn scratch(tag: &str) -> R<PathBuf> {
    let base = Path::new(env!("CARGO_TARGET_TMPDIR"));
    for i in 0.. {
        let d = base.join(format!("{tag}-{}-{i}", std::process::id()));
        if !d.exists() {
            std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
            return Ok(d);
        }
    }
    Err("no scratch dir".into())
}

/// The KaSim CLI (in this process, on a big-stack thread as its `main`)
/// on `model` with `args`: its plot file's lines (legend and values)
fn kasim_cli(model: &str, args: &[&str], tag: &str) -> R<Vec<Vec<String>>> {
    let dir = scratch(tag)?;
    let m = dir.join("model.ka");
    std::fs::write(&m, model).map_err(|e| e.to_string())?;
    let mut argv: Vec<String> = vec!["KaSim".into(), "-i".into(), m.display().to_string()];
    argv.extend(args.iter().map(|s| s.to_string()));
    argv.extend(["-d".into(), dir.display().to_string(), "-o".into(), "data.csv".into(), "-mode".into(), "batch".into()]);
    let code = std::thread::Builder::new()
        .stack_size(ENGINE_STACK)
        .spawn(move || kasim::run(&argv))
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|_| "KaSim panicked".to_string())?;
    if code != 0 {
        return Err(format!("KaSim exit {code}"));
    }
    let text = std::fs::read_to_string(dir.join("data.csv")).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_dir_all(&dir);
    Ok(text
        .lines()
        .filter(|l| !l.starts_with('#'))
        .map(|l| l.split(',').map(|c| c.trim().trim_matches('"').to_string()).collect())
        .collect())
}

/// The CLI's text of a value of the plot (an integer observable is
/// printed without a dot)
fn same_value(cli: &str, v: Option<f64>) -> bool {
    match (cli.parse::<i64>(), v) {
        (Ok(i), Some(x)) => x == i as f64,
        (Err(_), Some(x)) => Nbr::F(x).print_option() == cli,
        (_, None) => cli.is_empty(),
    }
}

/// Every plot line equals the CLI's; the number of lines
fn compare(cli: &[Vec<String>], p: &Plot) -> R<usize> {
    let (head, rows) = cli.split_first().ok_or("empty CLI plot")?;
    if *head != p.legend {
        return Err(format!("legend: CLI {head:?} app {:?}", p.legend));
    }
    if rows.len() != p.series.len() {
        return Err(format!("CLI {} lines, app {}", rows.len(), p.series.len()));
    }
    for (i, (c, line)) in rows.iter().zip(&p.series).enumerate() {
        if c.len() != line.len() || !c.iter().zip(line).all(|(a, b)| same_value(a, *b)) {
            return Err(format!("line {i}: CLI {c:?} app {line:?}"));
        }
    }
    Ok(rows.len())
}

/// Start abc.ka with seed 1 until `[T] > 30` and wait for the pause
fn start_abc(h: &mut Harness<'_, KappaApp>) -> R<()> {
    wait(h, "abc.ka loaded", loaded)?;
    fill(h, "Seed", "1");
    fill(h, "Pause condition", "[T] > 30");
    click(h, "Start");
    wait(h, "the pause at T > 30", paused)
}

#[test]
fn simulation_and_plot() -> R<()> {
    let mut h = harness()?;
    start_abc(&mut h)?;
    assert!(!disabled(&h, "Continue"));
    assert!(disabled(&h, "Start"));
    assert!(has_text(&h, "time 30."), "{:?}", h.state().progress);
    assert_eq!(h.state().plot_lines().len(), 4);
    fill(&mut h, "Pause condition", "[T] > 100");
    click(&mut h, "Continue");
    wait(&mut h, "the pause at T > 100", paused)?;
    assert!(has_text(&h, "time 100."), "{:?}", h.state().progress);
    // 101 plot lines (T = 0..100): a point per line in each series
    let lines = h.state().plot_lines();
    assert_eq!(lines.len(), 4);
    assert!(lines.iter().all(|(_, p)| p.len() == 101));
    assert!(has_text(&h, "101 lines, 4 series shown"));
    // the plot is the KaSim CLI's for the same seed
    let cli = kasim_cli(abc(), &["-seed", "1", "-l", "100", "-p", "1"], "ui-cli")?;
    assert_eq!(compare(&cli, &h.state().plot)?, 101);
    // and not seed 42's
    let other = kasim_cli(abc(), &["-seed", "42", "-l", "100", "-p", "1"], "ui-cli42")?;
    assert!(compare(&other, &h.state().plot).is_err());
    // log axes: the same series, log10 of the values (zeros left out)
    click(&mut h, "Log Y");
    assert!(h.state().log_y);
    let log = h.state().plot_lines();
    assert_eq!(log.len(), 4);
    let (c, pts) = &log[0];
    let first_positive = h.state().plot.series.iter().filter_map(|l| l[*c]).find(|v| *v > 0.0).ok_or("no value")?;
    assert!(pts.first().is_some_and(|p| (p[1] - first_positive.log10()).abs() < 1e-12));
    // hide an observable
    click(&mut h, "Cpp");
    assert_eq!(h.state().plot_lines().len(), 3);
    assert!(has_text(&h, "101 lines, 3 series shown"));
    click(&mut h, "Stop");
    wait(&mut h, "the stop", |a| a.sim == Sim::None && !a.is_busy())?;
    // idle: the UI settles (and passes kittest's accessibility check:
    // every input widget has a name)
    h.run();
    assert_eq!(h.state().plot_lines().len(), 0);
    assert!(!disabled(&h, "Start"));
    Ok(())
}

/// Pause while running (a pause condition that never holds), then stop;
/// the UI answers while the simulation runs
#[test]
fn pause_running_simulation() -> R<()> {
    let mut h = harness()?;
    wait(&mut h, "abc.ka loaded", loaded)?;
    fill(&mut h, "Pause condition", "[false]");
    fill(&mut h, "Seed", "3");
    click(&mut h, "Start");
    wait(&mut h, "running", |a| a.sim == Sim::Running && a.progress.is_some())?;
    // frames go on while it runs
    let t0 = Instant::now();
    h.run_steps(10);
    assert!(t0.elapsed() < Duration::from_secs(2));
    assert!(!disabled(&h, "Pause"));
    click(&mut h, "Pause");
    wait(&mut h, "paused", paused)?;
    let t = h.state().progress.as_ref().map(|p| p.time).ok_or("no progress")?;
    assert!(t > 0.0);
    assert!(has_text(&h, "seed 3"));
    click(&mut h, "Stop");
    wait(&mut h, "stopped", |a| a.sim == Sim::None && !a.is_busy())?;
    Ok(())
}

// ---------------------------------------------------------------------
// 15b: exports, log, interventions, outputs, KaSa warnings
// ---------------------------------------------------------------------

fn refs(name: &str) -> R<String> {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/tests/refs").join(name);
    std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))
}

/// The save dialog answers `dir/<default name>`
fn save_into(h: &mut Harness<'_, KappaApp>, dir: &Path) {
    let dir = dir.to_path_buf();
    h.state_mut().save_dialog = Box::new(move |name: &str| Some(dir.join(name)));
}

fn wait_file(h: &mut Harness<'_, KappaApp>, p: &Path) -> R<Vec<u8>> {
    wait(h, &format!("{}", p.display()), |a| !a.is_busy())?;
    std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))
}

/// abc.ka, seed 1, paused at T > 100: the csv, tsv and json exports are
/// the old UI's exports of the same run (core/tests/refs, recorded with
/// the old Playwright "Simulation, plot" scenario); the svg is the plot
/// shown
/// New data with wider tick labels: the frames the app asks for are enough
/// to give the axes their final size (egui_plot applies it one frame late)
#[test]
fn plot_layout_settles() -> R<()> {
    let mut h = harness()?;
    wait(&mut h, "abc.ka loaded", loaded)?;
    let plot = |y: f64| Plot { legend: vec!["[T]".into(), "a".into()], series: vec![vec![Some(0.), Some(0.)], vec![Some(1.), Some(y)]] };
    let mut left = Vec::new();
    for y in [1., 1e6] {
        h.state_mut().plot = plot(y);
        assert!(h.run_ok().is_some(), "the plot asks for frames for ever");
        let settled = h.state().plot_rect().ok_or("no plot")?;
        for _ in 0..3 {
            h.step();
        }
        assert_eq!(h.state().plot_rect(), Some(settled), "y up to {y}");
        left.push(settled.left());
    }
    // the wider labels did need more room
    assert!(left[1] > left[0], "{left:?}");
    Ok(())
}

#[test]
fn plot_exports() -> R<()> {
    let mut h = harness()?;
    let dir = scratch("exports")?;
    save_into(&mut h, &dir);
    wait(&mut h, "abc.ka loaded", loaded)?;
    fill(&mut h, "Seed", "1");
    fill(&mut h, "Pause condition", "[T] > 100");
    click(&mut h, "Start");
    wait(&mut h, "the pause", paused)?;
    for ext in ["csv", "tsv", "json"] {
        click(&mut h, &format!("Export {}…", ext.to_uppercase()));
        let got = wait_file(&mut h, &dir.join(format!("plot.{ext}")))?;
        assert!(got == refs(&format!("plot.{ext}"))?.as_bytes(), "plot.{ext}");
    }
    click(&mut h, "Cpu");
    click(&mut h, "Export SVG…");
    let svg = String::from_utf8(wait_file(&mut h, &dir.join("plot.svg"))?).map_err(|e| e.to_string())?;
    assert!(svg.starts_with("<svg") && svg.trim_end().ends_with("</svg>"));
    assert_eq!(svg.matches("<polyline").count(), 3);
    assert!(!svg.contains("<title>Cpu</title>") && svg.contains("<title>Cpp</title>"));
    assert!(h.state().messages.iter().any(|(_, m)| m.contains("plot.svg")));
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

/// The old "outputs" scenario: pause at T > 30, `$PRINT` interventions,
/// continue to T > 60, the same again; the outputs tab shows the files
/// and their lines, the log tab the logged `%mod` lines
#[test]
fn interventions_outputs_log() -> R<()> {
    let mut h = harness()?;
    start_abc(&mut h)?;
    let print_time = "$PRINT \"time: \".[T] > \"time.txt\"";
    let print_ab = "$PRINT 'AB' > \"ab.txt\"";
    let apply = |h: &mut Harness<'_, KappaApp>, text: &str| -> R<()> {
        fill(h, "Intervention", text);
        click(h, "Apply");
        wait(h, "the intervention", |a| !a.is_busy())?;
        match h.state().messages.first() {
            Some(m) => Err(format!("{m:?}")),
            None => Ok(()),
        }
    };
    apply(&mut h, print_time)?;
    apply(&mut h, print_ab)?;
    fill(&mut h, "Pause condition", "[T] > 60");
    click(&mut h, "Continue");
    wait(&mut h, "the pause at T > 60", paused)?;
    apply(&mut h, print_time)?;
    apply(&mut h, print_ab)?;
    // refused while running: the button is disabled; a bad one is an error
    fill(&mut h, "Intervention", "$ADD 1 Z()");
    click(&mut h, "Apply");
    wait(&mut h, "the bad intervention", |a| !a.is_busy())?;
    assert!(h.state().messages.iter().any(|(s, _)| *s == Severity::Error), "{:?}", h.state().messages);

    click(&mut h, "Outputs");
    wait(&mut h, "the files", |a| a.outputs.len() == 2 && !a.is_busy())?;
    assert_eq!(h.state().outputs, ["ab.txt", "time.txt"]);
    click(&mut h, "time.txt");
    wait(&mut h, "time.txt", |a| !a.file_lines.is_empty() && !a.is_busy())?;
    assert_eq!(h.state().file_lines, ["time: 30.0032078729", "time: 60.0017502316"]);
    assert!(has_text(&h, "time: 60.0017502316"));
    click(&mut h, "ab.txt");
    wait(&mut h, "ab.txt", |a| !a.file_lines.is_empty() && !a.is_busy())?;
    assert_eq!(h.state().file_lines, ["394", "393"]);

    // the outputs zip has the files, the log, the plot
    let dir = scratch("zip")?;
    save_into(&mut h, &dir);
    click(&mut h, "Save outputs zip…");
    let z = wait_file(&mut h, &dir.join("simulation_outputs.zip"))?;
    for name in ["simulation_outputs/inputs.ka", "simulation_outputs/log.txt", "simulation_outputs/data.csv", "simulation_outputs/ab.txt"] {
        assert!(z.windows(name.len()).any(|w| w == name.as_bytes()), "{name} not in the zip");
    }
    let _ = std::fs::remove_dir_all(&dir);

    click(&mut h, "Log");
    wait(&mut h, "the log", |a| !a.log.is_empty() && !a.is_busy())?;
    assert_eq!(h.state().tab, Tab::Log);
    assert!(has_text(&h, "User-set seed used for simulation: 1"));
    assert_eq!(h.state().log.matches("%mod: [E] = ").count(), 4, "{}", h.state().log);
    assert!(h.state().log.contains("%mod: [E] = 14599 do $PRINTF (AB) > \"ab.txt\";"));
    Ok(())
}

/// The old "editor" scenario's warnings: KaSa's dead agents and rules,
/// located (orange in the list, underlined in the editor)
#[test]
fn kasa_warnings() -> R<()> {
    let mut h = harness()?;
    wait(&mut h, "abc.ka loaded", loaded)?;
    set_model(&mut h, &format!("{}\n%agent: D(a{{u p}})\n", abc()))?;
    assert_eq!(h.state().project_ok, Some(true));
    let w: Vec<String> = h.state().diagnostics.iter().map(kappa_gui_app::app::describe).collect();
    assert_eq!(h.state().diagnostics.len(), 1, "{w:?}");
    assert!(w[0].contains("Dead agent D") && w[0].starts_with("[model.ka:"), "{w:?}");
    assert_eq!(h.state().diagnostics[0].severity, Severity::Warning);
    assert!(has_text(&h, "Dead agent D"));
    // a warning does not stop a simulation from starting
    assert!(!disabled(&h, "Start"));
    set_model(&mut h, &format!("{}\n%agent: D(a{{u p}})\n%init: 10 D()\n'd' D(a{{p}}) -> D(a{{u}}) @ 1\n", abc()))?;
    assert!(has_text(&h, "Dead rule  'd'"), "{:?}", h.state().diagnostics);
    Ok(())
}

/// Files: Save as (the dialog), the title, Open (a model from disk)
#[test]
fn files_save_open() -> R<()> {
    let mut h = harness()?;
    wait(&mut h, "abc.ka loaded", loaded)?;
    let dir = scratch("files")?;
    let p = dir.join("mine.ka");
    let p2 = p.clone();
    h.state_mut().save_dialog = Box::new(move |_| Some(p2.clone()));
    h.state_mut().save_as();
    wait(&mut h, "reload", loaded)?;
    assert_eq!(std::fs::read_to_string(&p).map_err(|e| e.to_string())?, abc());
    assert_eq!(h.state().file_name(), "mine.ka");
    let other = dir.join("other.ka");
    std::fs::write(&other, "%agent: A(x)\n%init: 10 B()\n").map_err(|e| e.to_string())?;
    let o = other.clone();
    h.state_mut().open_dialog = Box::new(move || Some(o.clone()));
    click(&mut h, "File");
    click(&mut h, "Open…");
    wait(&mut h, "the opened model", loaded)?;
    assert_eq!(h.state().project_ok, Some(false));
    assert!(has_text(&h, "[other.ka:2:"), "{:?}", h.state().diagnostics);
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

/// The plot window (the old UI's "points" and offset slider) and the
/// stored trace
#[test]
fn plot_window_and_trace() -> R<()> {
    let mut h = harness()?;
    wait(&mut h, "abc.ka loaded", loaded)?;
    click(&mut h, "Store trace");
    assert!(h.state().store_trace);
    fill(&mut h, "Seed", "1");
    fill(&mut h, "Pause condition", "[T] > 10");
    h.get_by_label("Points").set_value_accesskit(5.0);
    frames(&mut h);
    assert_eq!(h.state().points, 5);
    click(&mut h, "Start");
    wait(&mut h, "the pause", paused)?;
    // 11 lines (T = 0..10): the last 5, then from the offset chosen
    let times = |a: &KappaApp| a.plot.series.iter().filter_map(|l| l[0]).collect::<Vec<f64>>();
    assert_eq!(times(h.state()), [6.0, 7.0, 8.0, 9.0, 10.0]);
    h.get_by_role_and_label(egui::accesskit::Role::Slider, "Offset").set_value_accesskit(2.0);
    wait(&mut h, "the window at 2", |a| !a.is_busy() && a.offset == Some(2))?;
    assert_eq!(times(h.state()), [2.0, 3.0, 4.0, 5.0, 6.0]);
    // the trace: the CLI's format (core's trace_equals_cli), with steps
    let dir = scratch("trace")?;
    save_into(&mut h, &dir);
    click(&mut h, "Outputs");
    click(&mut h, "Save trace…");
    let t = wait_file(&mut h, &dir.join("trace.json"))?;
    let v: serde_json::Value = serde_json::from_slice(&t).map_err(|e| e.to_string())?;
    assert!(v["trace"].as_array().is_some_and(|a| a.len() > 100), "{}", v["trace"]);
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

// ---------------------------------------------------------------------
// 15c-egui: the rest of 15b (several files, a model from a URL)
// ---------------------------------------------------------------------

/// Several files in a project: added from the File menu (the dialog),
/// shown as tabs, parsed in order (the observables' order), an error
/// located in its file (a click on it shows that file), moved, closed
#[test]
fn project_files() -> R<()> {
    let mut h = harness()?;
    wait(&mut h, "abc.ka loaded", loaded)?;
    let dir = scratch("project")?;
    let a = dir.join("a.ka");
    let b = dir.join("b.ka");
    std::fs::write(&a, "%agent: A(x{u p})\n%init: 10 A()\n%obs: 'a' |A(x{u})|\n").map_err(|e| e.to_string())?;
    std::fs::write(&b, "%obs: 'b' |A(x{p})|\n'r' A(x{u}) -> A(x{p}) @ 1\n").map_err(|e| e.to_string())?;
    let pa = a.clone();
    h.state_mut().open_dialog = Box::new(move || Some(pa.clone()));
    click(&mut h, "File");
    click(&mut h, "Open…");
    wait(&mut h, "a.ka", loaded)?;
    // b.ka needs a.ka's agent: alone it does not compile
    assert_eq!(h.state().project_ok, Some(true), "{:?}", h.state().diagnostics);
    let pb = b.clone();
    h.state_mut().open_dialog = Box::new(move || Some(pb.clone()));
    click(&mut h, "File");
    click(&mut h, "Add file…");
    wait(&mut h, "a.ka + b.ka", loaded)?;
    assert_eq!(h.state().files.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["a.ka", "b.ka"]);
    assert_eq!(h.state().file_name(), "b.ka");
    assert_eq!(h.state().project_ok, Some(true), "{:?}", h.state().diagnostics);
    assert_eq!(h.state().observables, ["a", "b"]);
    // the same file again: refused
    click(&mut h, "File");
    click(&mut h, "Add file…");
    assert!(h.state().messages.iter().any(|(_, m)| m.contains("already has a file named b.ka")), "{:?}", h.state().messages);
    // the order: b first
    click(&mut h, "File");
    click(&mut h, "Move file left");
    wait(&mut h, "b.ka + a.ka", loaded)?;
    assert_eq!(h.state().observables, ["b", "a"]);
    assert_eq!(h.state().current, 0);
    // an error in a.ka (shown: its tab), located there; from b.ka's tab a
    // click on it shows a.ka with the range selected
    click(&mut h, "a.ka");
    assert_eq!(h.state().file_name(), "a.ka");
    set_model(&mut h, "%agent: A(x{u p})\n%init: 10 B()\n%obs: 'a' |A(x{u})|\n")?;
    assert_eq!(h.state().project_ok, Some(false));
    let d = h.state().diagnostics.first().cloned().ok_or("no diagnostic")?;
    assert_eq!(d.range.as_ref().map(|r| r.file.as_str()), Some("a.ka"));
    click(&mut h, "b.ka");
    assert_eq!(h.state().file_name(), "b.ka");
    click(&mut h, &kappa_gui_app::app::describe(&d));
    frames(&mut h);
    assert_eq!(h.state().file_name(), "a.ka");
    let text = h.state().text().to_string();
    let r = d.range.clone().ok_or("no range")?;
    let (x, y) = editor::byte_range(&text, &r);
    assert_eq!(&text[x..y], "B");
    assert_eq!(h.state().selection, Some((editor::char_offset(&text, x), editor::char_offset(&text, y))));
    // a new empty file, then closed
    click(&mut h, "+");
    assert_eq!(h.state().file_name(), "untitled-1.ka");
    assert_eq!(h.state().files.len(), 3);
    click(&mut h, "File");
    click(&mut h, "Close file");
    assert_eq!(h.state().files.len(), 2);
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

/// A local HTTP server serving `body` at `/models/abc.ka` (404 elsewhere)
/// until the test ends: its address
fn http_server(body: String) -> R<String> {
    let server = tiny_http::Server::http("127.0.0.1:0").map_err(|e| e.to_string())?;
    let addr = server.server_addr().to_ip().ok_or("no address")?;
    std::thread::spawn(move || {
        for rq in server.incoming_requests() {
            let r = if rq.url() == "/models/abc.ka" {
                tiny_http::Response::from_string(body.clone())
            } else {
                tiny_http::Response::from_string("not found").with_status_code(404)
            };
            let _ = rq.respond(r);
        }
    });
    Ok(format!("http://{addr}"))
}

/// Open a model from a URL (the old UI's `?model=URL`): File, Open URL…,
/// the URL, Open; a URL that fails gives an error and keeps the project
#[test]
fn open_url() -> R<()> {
    let base = http_server(abc().to_string())?;
    let mut h = harness()?;
    wait(&mut h, "abc.ka loaded", loaded)?;
    set_model(&mut h, "%agent: A()\n")?;
    click(&mut h, "File");
    click(&mut h, "Open URL…");
    fill(&mut h, "URL", &format!("{base}/missing.ka"));
    click(&mut h, "Open");
    wait(&mut h, "the failed download", |a| !a.is_busy())?;
    assert!(h.state().messages.iter().any(|(s, m)| *s == Severity::Error && m.contains("missing.ka")), "{:?}", h.state().messages);
    assert_eq!(h.state().text(), "%agent: A()\n");
    fill(&mut h, "URL", &format!("{base}/models/abc.ka"));
    click(&mut h, "Open");
    wait(&mut h, "the downloaded model", |a| loaded(a) && a.text() == abc())?;
    assert_eq!(h.state().file_name(), "abc.ka");
    assert_eq!(h.state().project_ok, Some(true));
    assert!(!h.state().show_url);
    // the command line's URL
    let engine = EngineHandle::spawn().map_err(|e| e.to_string())?;
    let app = KappaApp::new(engine, Some(PathBuf::from(format!("{base}/models/abc.ka"))));
    let mut h2 = Harness::builder()
        .with_size(egui::vec2(1400.0, 900.0))
        .build_ui_state(|ui: &mut egui::Ui, app: &mut KappaApp| app.show(ui), app);
    wait(&mut h2, "the URL given at start", |a| loaded(a) && a.text() == abc())?;
    Ok(())
}
