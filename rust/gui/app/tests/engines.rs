//! A project's engine (step 15f), headless (`egui_kittest`), driven
//! through the accessibility tree: Project > Engine… chooses where the
//! project's engine runs (in process, a `kappa-gui-server`, a spawned
//! `KappaSwitchman`); the simulation's plot is the in-process engine's
//! for the same seed; an engine that does not start or answer is an
//! error; the choice is kept in the workspace file. And the old UI's
//! preference "Show non weakly reversible transitions".

use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use kappa_gui_api::{EngineSpec, Plot, PlotLimit, ProjectFile, Request, Response, Severity, SimulationParameter};
use kappa_gui_app::app::{Workspace, DEFAULT_MODEL};
use kappa_gui_app::{KappaApp, Sim};
use kappa_gui_core::{Engine, EngineHandle};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

type R<T> = Result<T, String>;

fn harness_with(workspace: &Path) -> R<Harness<'static, KappaApp>> {
    let engine = EngineHandle::spawn().map_err(|e| e.to_string())?;
    let mut app = KappaApp::new(engine, None);
    app.open_workspace(workspace.to_path_buf());
    Ok(Harness::builder()
        .with_size(egui::vec2(1400.0, 900.0))
        .build_ui_state(|ui: &mut egui::Ui, app: &mut KappaApp| app.show(ui), app))
}

fn frames(h: &mut Harness<'_, KappaApp>) {
    let _ = h.run_ok();
}

fn wait(h: &mut Harness<'_, KappaApp>, what: &str, cond: impl Fn(&KappaApp) -> bool) -> R<()> {
    let t0 = Instant::now();
    loop {
        frames(h);
        if cond(h.state()) {
            return Ok(());
        }
        if t0.elapsed() > Duration::from_secs(300) {
            return Err(format!("timeout waiting for {what}: messages {:?} diagnostics {:?}", h.state().messages, h.state().diagnostics));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn loaded(a: &KappaApp) -> bool {
    a.project_ok.is_some() && !a.is_busy()
}

fn fill(h: &mut Harness<'_, KappaApp>, label: &str, text: &str) {
    h.get_by_label(label).set_text_value_accesskit(text);
    frames(h);
}

fn click(h: &mut Harness<'_, KappaApp>, label: &str) {
    h.get_by_label(label).click();
    frames(h);
}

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

/// The in-process engine's plot of abc.ka, seed 1, to T = 100
fn reference() -> R<Plot> {
    let mut e = Engine::new();
    let files = vec![ProjectFile { name: "model.ka".into(), content: DEFAULT_MODEL.into() }];
    e.handle(Request::LoadProject { files }).map_err(|e| e.to_string())?;
    let p = SimulationParameter { plot_period: 1.0, pause_condition: "[T] > 100".into(), seed: Some(1), store_trace: false };
    e.handle(Request::RunToPause(p)).map_err(|e| e.to_string())?;
    match e.handle(Request::Plot(PlotLimit::default())) {
        Ok(Response::Plot(p)) => Ok(p),
        r => Err(format!("{r:?}")),
    }
}

/// Choose an engine in Project > Engine…
fn choose(h: &mut Harness<'_, KappaApp>, kind: &str, field: Option<(&str, &str)>) {
    click(h, "Project");
    click(h, "Engine…");
    click(h, kind);
    if let Some((label, text)) = field {
        fill(h, label, text);
    }
    click(h, "Use this engine");
}

/// abc.ka, seed 1, to T = 100 on the engine chosen: the in-process plot
fn simulate(h: &mut Harness<'_, KappaApp>, what: &str) -> R<()> {
    wait(h, &format!("abc.ka loaded on {what}"), |a| loaded(a) && a.project_ok == Some(true))?;
    assert_eq!(h.state().observables, ["AB", "Cuu", "Cpu", "Cpp"], "{what}");
    fill(h, "Seed", "1");
    fill(h, "Pause condition", "[T] > 100");
    click(h, "Start");
    wait(h, &format!("the pause on {what}"), |a| a.sim == Sim::Paused && !a.is_busy())?;
    assert_eq!(h.state().plot, reference()?, "{what}: plot != the in-process engine's");
    click(h, "Stop");
    wait(h, "stopped", |a| a.sim == Sim::None && !a.is_busy())?;
    Ok(())
}

/// The agents of the main workspace, if built (see core/tests/remote.rs)
fn switchman() -> Option<PathBuf> {
    let exe = |d: &Path| Some(d.join("KappaSwitchman")).filter(|p| p.is_file());
    if let Some(d) = std::env::var_os("KAPPA_AGENTS_DIR") {
        return exe(Path::new(&d));
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
    ["release", "debug"].iter().find_map(|p| exe(&root.join(p)))
}

#[test]
fn choose_engine() -> R<()> {
    let server = tiny_http::Server::http("127.0.0.1:0").map_err(|e| e.to_string())?;
    let addr = server.server_addr().to_ip().ok_or("no ip address")?;
    let engine = EngineHandle::spawn().map_err(|e| e.to_string())?;
    std::thread::spawn(move || kappa_gui_server::serve(&server, &engine));
    let url = format!("http://{addr}");

    let dir = scratch("engines")?;
    let file = dir.join("kappa-gui/workspace.json");
    let mut h = harness_with(&file)?;
    wait(&mut h, "abc.ka loaded", loaded)?;
    assert_eq!(h.state().engine_spec, EngineSpec::InProcess);

    // a remote server
    choose(&mut h, "Remote server (kappa-gui-server)", Some(("Server URL", &url)));
    assert_eq!(h.state().engine_spec, EngineSpec::Http { url: url.clone() });
    assert!(!h.state().show_engine);
    h.get_by_label(&format!("engine: remote server {url}"));
    simulate(&mut h, "the server")?;

    // not a URL: refused, the engine kept
    choose(&mut h, "Remote server (kappa-gui-server)", Some(("Server URL", "nonsense")));
    assert!(h.state().show_engine);
    assert_eq!(h.state().engine_spec, EngineSpec::Http { url: url.clone() });
    assert!(h.state().messages.iter().any(|(s, m)| *s == Severity::Error && m.contains("not an http(s) URL")), "{:?}", h.state().messages);
    h.state_mut().show_engine = false;
    frames(&mut h);

    // a server that is not there: the project's load fails with the reason
    choose(&mut h, "Remote server (kappa-gui-server)", Some(("Server URL", "http://127.0.0.1:9")));
    wait(&mut h, "the failed load", loaded)?;
    assert_eq!(h.state().project_ok, Some(false));
    assert!(h.state().diagnostics.iter().any(|d| d.text.contains("127.0.0.1:9")), "{:?}", h.state().diagnostics);

    // a KappaSwitchman (the agents of the main workspace)
    if let Some(sw) = switchman() {
        let command = sw.display().to_string();
        choose(&mut h, "KappaSwitchman agent (a local process)", Some(("KappaSwitchman command", &command)));
        assert_eq!(h.state().engine_spec, EngineSpec::Agent { command: command.clone() });
        simulate(&mut h, "the KappaSwitchman agent")?;
    } else {
        println!("SKIP the KappaSwitchman part: no agents built (see core/tests/remote.rs)");
    }
    // a command that does not start: an error, the engine kept
    let before = h.state().engine_spec.clone();
    choose(&mut h, "KappaSwitchman agent (a local process)", Some(("KappaSwitchman command", "/nonexistent/KappaSwitchman")));
    assert_eq!(h.state().engine_spec, before);
    assert!(h.state().messages.iter().any(|(s, m)| *s == Severity::Error && m.contains("/nonexistent/KappaSwitchman")));
    h.state_mut().show_engine = false;
    frames(&mut h);

    // back to the server; kept in the workspace file across a restart
    choose(&mut h, "Remote server (kappa-gui-server)", Some(("Server URL", &url)));
    wait(&mut h, "reloaded on the server", |a| loaded(a) && a.project_ok == Some(true))?;
    wait(&mut h, "the workspace file", |a| {
        std::fs::read_to_string(&file).ok().and_then(|s| serde_json::from_str::<Workspace>(&s).ok()).is_some_and(|w| w == a.workspace())
    })?;
    let w: Workspace = serde_json::from_str(&std::fs::read_to_string(&file).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    assert_eq!(w.projects[0].engine, EngineSpec::Http { url: url.clone() });
    drop(h);
    let mut h = harness_with(&file)?;
    assert_eq!(h.state().engine_spec, EngineSpec::Http { url: url.clone() });
    simulate(&mut h, "the server after a restart")?;
    // and in process again
    choose(&mut h, "In process", None);
    assert_eq!(h.state().engine_spec, EngineSpec::InProcess);
    simulate(&mut h, "the in-process engine")?;
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

/// A transition that cannot be undone ('p')
const IRREVERSIBLE: &str = "%agent: A(x{u p}, y{u p})\n%init: 10 A()\n%obs: 'Ap' |A(x{p})|\n\
'p' A(x{u}) -> A(x{p}) @ 1\n'q' A(y{u}) <-> A(y{p}) @ 1, 1\n";

#[test]
fn non_weakly_reversible_preference() -> R<()> {
    let dir = scratch("nwr")?;
    let mut h = harness_with(&dir.join("workspace.json"))?;
    wait(&mut h, "abc.ka loaded", loaded)?;
    fill(&mut h, "Model", IRREVERSIBLE);
    wait(&mut h, "the model", |a| loaded(a) && a.project_ok == Some(true))?;
    let nwr = |a: &KappaApp| a.diagnostics.iter().filter(|d| d.text.contains("may induce non weakly reversible events")).count();
    // off by default, as in the old UI
    assert!(!h.state().prefs.show_non_weakly_reversible);
    assert_eq!(nwr(h.state()), 0);
    click(&mut h, "Project");
    click(&mut h, "Preferences…");
    click(&mut h, "Show non weakly reversible transitions");
    wait(&mut h, "the warning", |a| loaded(a) && nwr(a) > 0)?;
    let d = h.state().diagnostics.iter().find(|d| d.text.contains("may induce")).cloned().ok_or("no warning")?;
    assert_eq!(d.severity, Severity::Warning);
    assert!(d.text.starts_with("Rule  'p' may induce non weakly reversible events in the following context"), "{}", d.text);
    assert_eq!(d.range.as_ref().map(|r| r.from_line), Some(4));
    click(&mut h, "Show non weakly reversible transitions");
    wait(&mut h, "no warning", |a| loaded(a) && nwr(a) == 0)?;
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}
