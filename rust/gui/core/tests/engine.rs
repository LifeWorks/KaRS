//! The GUI engine (kappa-gui-core): project errors with their locations,
//! simulations, and the plot compared with the KaSim command line's for
//! the same model and seed (Phase 15a).

use kappa_ds::nbr::Nbr;
use kappa_gui_api::{ApiResult, Plot, PlotLimit, ProjectFile, ProjectStatus, Request, Response, SimulationParameter};
use kappa_gui_core::{Engine, EngineHandle, ENGINE_STACK};
use std::path::{Path, PathBuf};

type R<T> = Result<T, String>;

fn model_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/models").join(name)
}

fn abc() -> R<String> {
    std::fs::read_to_string(model_path("abc.ka")).map_err(|e| e.to_string())
}

fn ask(e: &mut Engine, r: Request) -> R<Response> {
    e.handle(r).map_err(|e| e.to_string())
}

fn askh(h: &EngineHandle, r: Request) -> R<Response> {
    h.call(r).map_err(|e| e.to_string())
}

fn files(name: &str, content: &str) -> Vec<ProjectFile> {
    vec![ProjectFile { name: name.into(), content: content.into() }]
}

fn load(e: &mut Engine, name: &str, content: &str) -> R<ProjectStatus> {
    match e.handle(Request::LoadProject { files: files(name, content) }) {
        Ok(Response::Project(p)) => Ok(p),
        r => Err(format!("{r:?}")),
    }
}

fn plot(r: ApiResult) -> R<Plot> {
    match r {
        Ok(Response::Plot(p)) => Ok(p),
        r => Err(format!("{r:?}")),
    }
}

fn param(seed: i64, pause: &str) -> SimulationParameter {
    SimulationParameter { plot_period: 1.0, pause_condition: pause.into(), seed: Some(seed), store_trace: false }
}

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

/// KaSim (the CLI, run in this process on its own big-stack thread as its
/// `main` does) on `model` with `args`, writing `data.csv` into a fresh
/// directory: the plot file's lines (legend and values)
fn kasim_cli(model: &Path, args: &[&str], tag: &str) -> R<Vec<Vec<String>>> {
    let dir = scratch(tag)?;
    let mut argv: Vec<String> = vec!["KaSim".into(), "-i".into(), model.display().to_string()];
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

/// The CLI's text of a value of the engine's plot: the CLI prints the
/// `Nbr` (an integer observable without a dot), the engine has its float
fn same_value(cli: &str, v: Option<f64>) -> bool {
    match (cli.parse::<i64>(), v) {
        (Ok(i), Some(x)) => x == i as f64,
        (Err(_), Some(x)) => Nbr::F(x).print_option() == cli,
        (_, None) => cli.is_empty(),
    }
}

/// Every engine plot line of time < `until` equals the CLI's line; returns
/// how many lines were compared
fn compare(cli: &[Vec<String>], p: &Plot, until: f64) -> R<usize> {
    let (head, rows) = cli.split_first().ok_or("empty CLI plot")?;
    if *head != p.legend {
        return Err(format!("legend: CLI {head:?} engine {:?}", p.legend));
    }
    let mut n = 0;
    for (i, line) in p.series.iter().enumerate() {
        let t = line.first().copied().flatten().ok_or("no time")?;
        if t >= until {
            break;
        }
        let c = rows.get(i).ok_or_else(|| format!("CLI plot has no line {i}"))?;
        if c.len() != line.len() || !c.iter().zip(line).all(|(a, b)| same_value(a, *b)) {
            return Err(format!("line {i}: CLI {c:?} engine {line:?}"));
        }
        n += 1;
    }
    Ok(n)
}

#[test]
fn syntax_errors_have_locations() -> R<()> {
    let mut e = Engine::new();
    let p = load(&mut e, "model.ka", "%agent: A(x{u p)\n%init: 10 A()\n")?;
    assert!(!p.ok);
    let d = p.diagnostics.first().ok_or("no diagnostic")?;
    let r = d.range.as_ref().ok_or("no range")?;
    assert_eq!((r.file.as_str(), r.from_line), ("model.ka", 1), "{d:?}");
    assert!(d.text.contains("missing '}'"), "{d:?}");
    // the parser restarts after an error: one per bad line
    let p = load(&mut e, "model.ka", "%agent: A(x)\n%init: 10 A(\n%obs: 'a' |A()|\n%agent B(\n")?;
    assert!(p.diagnostics.len() >= 2, "{p:?}");
    assert!(p.diagnostics.iter().all(|d| d.range.is_some()), "{p:?}");
    // and a fixed model loads
    let p = load(&mut e, "model.ka", "%agent: A(x{u p})\n%init: 10 A()\n%obs: 'a' |A(x{u})|\n")?;
    assert!(p.ok, "{p:?}");
    assert_eq!(p.observables, vec!["a".to_string()]);
    Ok(())
}

#[test]
fn compile_errors_have_locations() -> R<()> {
    let mut e = Engine::new();
    let p = load(&mut e, "m.ka", "%agent: A(x)\n%init: 10 B()\n")?;
    assert!(!p.ok);
    let d = p.diagnostics.first().ok_or("no diagnostic")?;
    assert!(d.text.contains('B'), "{d:?}");
    assert_eq!(d.range.as_ref().map(|r| r.from_line), Some(2), "{d:?}");
    // no simulation on a model with errors
    assert!(e.handle(Request::Start(param(1, "[T] > 1"))).is_err());
    Ok(())
}

#[test]
fn several_files_in_order() -> R<()> {
    let mut e = Engine::new();
    let fs = vec![
        ProjectFile { name: "sig.ka".into(), content: "%agent: A(x)\n".into() },
        ProjectFile { name: "rules.ka".into(), content: "%init: 10 A()\n%obs: 'A' |A()|\n'r' A(x) -> A(x) @ 1\n".into() },
    ];
    match ask(&mut e, Request::LoadProject { files: fs })? {
        Response::Project(p) => assert!(p.ok, "{p:?}"),
        r => return Err(format!("{r:?}")),
    }
    let fs = vec![ProjectFile { name: "rules.ka".into(), content: "%init: 10 A(\n".into() }];
    match ask(&mut e, Request::LoadProject { files: fs })? {
        Response::Project(p) => {
            assert_eq!(p.diagnostics.first().and_then(|d| d.range.as_ref()).map(|r| r.file.as_str()), Some("rules.ka"))
        }
        r => return Err(format!("{r:?}")),
    }
    Ok(())
}

/// The plot of a GUI simulation is the KaSim CLI's for the same seed
#[test]
fn plot_equals_kasim_cli() -> R<()> {
    let model = model_path("abc.ka");
    let mut cli_plots = Vec::new();
    for seed in [1, 42] {
        let cli = kasim_cli(&model, &["-seed", &seed.to_string(), "-l", "100", "-p", "1"], "cli")?;
        let mut e = Engine::new();
        let p = load(&mut e, "abc.ka", &abc()?)?;
        assert!(p.ok, "{p:?}");
        assert_eq!(p.observables, ["AB", "Cuu", "Cpu", "Cpp"]);
        match ask(&mut e, Request::RunToPause(param(seed, "[T] > 100")))? {
            Response::Ran { seed: s, progress } => {
                assert_eq!(s, seed);
                assert!(progress.time > 100.0 && !progress.is_running, "{progress:?}");
            }
            r => return Err(format!("{r:?}")),
        }
        let p = plot(e.handle(Request::Plot(PlotLimit::default())))?;
        // lines at T = 0, 1, ..., 100
        assert_eq!(compare(&cli, &p, 100.5)?, 101, "seed {seed}");
        cli_plots.push((cli, p));
    }
    // the comparison sees a different seed
    assert!(compare(&cli_plots[0].0, &cli_plots[1].1, 100.5).is_err());
    Ok(())
}

/// Pause at T > 30, continue to T > 100: the same plot as one run, the
/// CLI's (the scenario of the old UI's Playwright "Simulation, plot")
#[test]
fn continue_equals_one_run() -> R<()> {
    let model = model_path("abc.ka");
    let cli = kasim_cli(&model, &["-seed", "1", "-l", "100", "-p", "1"], "cli-cont")?;
    let mut e = Engine::new();
    load(&mut e, "abc.ka", &abc()?)?;
    ask(&mut e, Request::RunToPause(param(1, "[T] > 30")))?;
    let p30 = plot(e.handle(Request::Plot(PlotLimit::default())))?;
    assert_eq!(compare(&cli, &p30, 30.5)?, 31);
    ask(&mut e, Request::Continue { pause_condition: "[T] > 100".into() })?;
    e.run_until_paused();
    let p = plot(e.handle(Request::Plot(PlotLimit::default())))?;
    assert_eq!(compare(&cli, &p, 100.5)?, 101);
    // plot limits: the last 10 lines, lines 5..8
    let last = plot(e.handle(Request::Plot(PlotLimit { offset: None, points: Some(10) })))?;
    assert_eq!(last.series[..], p.series[p.series.len() - 10..]);
    let mid = plot(e.handle(Request::Plot(PlotLimit { offset: Some(5), points: Some(3) })))?;
    assert_eq!(mid.series[..], p.series[5..8]);
    // stop, then a new simulation with the same seed: the same plot
    ask(&mut e, Request::Stop)?;
    assert!(e.handle(Request::Plot(PlotLimit::default())).is_err());
    ask(&mut e, Request::RunToPause(param(1, "[T] > 100")))?;
    assert_eq!(plot(e.handle(Request::Plot(PlotLimit::default())))?, p);
    Ok(())
}

#[test]
fn bad_pause_condition() -> R<()> {
    let mut e = Engine::new();
    load(&mut e, "abc.ka", &abc()?)?;
    let r = e.handle(Request::Start(param(1, "[T] >")));
    let err = r.err().ok_or("accepted a bad pause condition")?;
    assert!(!err.messages.is_empty());
    Ok(())
}

/// Through the engine thread: a background run, progress, pause,
/// continue; the plot is the one-shot run's
#[test]
fn engine_thread_background_run() -> R<()> {
    let h = EngineHandle::spawn().map_err(|e| e.to_string())?;
    askh(&h, Request::LoadProject { files: files("abc.ka", &abc()?) })?;
    match askh(&h, Request::Start(param(1, "[T] > 100")))? {
        Response::Started { seed } => assert_eq!(seed, 1),
        r => return Err(format!("{r:?}")),
    }
    let t0 = std::time::Instant::now();
    loop {
        match askh(&h, Request::Progress)? {
            Response::Progress(p) if !p.is_running => {
                assert!(p.time > 100.0, "{p:?}");
                break;
            }
            Response::Progress(_) => std::thread::sleep(std::time::Duration::from_millis(20)),
            r => return Err(format!("{r:?}")),
        }
        if t0.elapsed().as_secs() > 300 {
            return Err("the simulation did not pause".into());
        }
    }
    let p = plot(h.call(Request::Plot(PlotLimit::default())))?;
    let mut e = Engine::new();
    load(&mut e, "abc.ka", &abc()?)?;
    ask(&mut e, Request::RunToPause(param(1, "[T] > 100")))?;
    assert_eq!(plot(e.handle(Request::Plot(PlotLimit::default())))?, p);
    match askh(&h, Request::Log)? {
        Response::Log(s) => assert!(s.contains("User-set seed used for simulation: 1"), "{s}"),
        r => return Err(format!("{r:?}")),
    }
    // a handle is usable from other threads
    let h2 = h.clone();
    let v = std::thread::spawn(move || askh(&h2, Request::Version)).join().map_err(|_| "join")??;
    assert!(matches!(v, Response::Version(s) if s.starts_with("kappa-gui-core")));
    Ok(())
}
