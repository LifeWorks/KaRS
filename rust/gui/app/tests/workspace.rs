//! Several projects and the preferences (step 15d), headless
//! (`egui_kittest`), driven through the accessibility tree: the old UI's
//! projects panel (create, switch, rename, close; each project with its
//! own files and engine: a simulation stays with its project) and
//! preferences window (defaults of new projects, the editor's KaSa
//! warnings, zoom); the workspace kept in its file across a restart.

use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use kappa_gui_api::Severity;
use kappa_gui_app::app::{Theme, Workspace, DEFAULT_MODEL};
use kappa_gui_app::{KappaApp, Sim};
use kappa_gui_core::EngineHandle;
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

const SMALL: &str = "%agent: A(x)\n%agent: B(x)\n%init: 100 A(),B()\n'ab' A(x[.]),B(x[.]) -> A(x[1]),B(x[1]) @ 0.001\n%obs: 'a' |A(x[.])|\n";
/// B is never created: rule 'b' is dead, and B a dead agent
const DEAD: &str = "%agent: A(x)\n%agent: B(x)\n%init: 10 A()\n'b' A(x[.]),B(x[.]) -> A(x[1]),B(x[1]) @ 1\n";

#[test]
fn projects_preferences_and_restart() -> R<()> {
    let dir = scratch("ws")?;
    let file = dir.join("kappa-gui/workspace.json");
    let mut h = harness_with(&file)?;
    wait(&mut h, "abc.ka loaded", loaded)?;
    assert_eq!(h.state().projects, ["default"]);
    assert_eq!(h.state().text(), DEFAULT_MODEL);
    // a second project: its own (empty) file and engine
    click(&mut h, "New project");
    assert_eq!(h.state().projects, ["default", "project-2"]);
    assert_eq!(h.state().active, 1);
    assert_eq!(h.state().text(), "");
    fill(&mut h, "Model", SMALL);
    wait(&mut h, "the small model", |a| loaded(a) && a.project_ok == Some(true))?;
    assert_eq!(h.state().observables, ["a"]);
    fill(&mut h, "Seed", "1");
    fill(&mut h, "Pause condition", "[T] > 5");
    click(&mut h, "Start");
    wait(&mut h, "the pause", |a| a.sim == Sim::Paused && !a.is_busy())?;
    let plot = h.state().plot.clone();
    assert!(plot.series.len() > 5);
    // back to the first project: abc.ka, no simulation, its observables
    click(&mut h, "default");
    assert_eq!(h.state().active, 0);
    assert_eq!(h.state().text(), DEFAULT_MODEL);
    assert_eq!(h.state().sim, Sim::None);
    assert!(h.state().plot.series.is_empty());
    wait(&mut h, "abc.ka", loaded)?;
    assert_eq!(h.state().observables, ["AB", "Cuu", "Cpu", "Cpp"]);
    // its simulation runs while the other project is shown
    fill(&mut h, "Seed", "1");
    fill(&mut h, "Pause condition", "[T] > 1000000");
    click(&mut h, "Start");
    wait(&mut h, "running", |a| a.sim == Sim::Running)?;
    click(&mut h, "project-2");
    assert_eq!(h.state().sim, Sim::Paused);
    assert_eq!(h.state().plot, plot);
    assert_eq!(h.state().text(), SMALL);
    assert_eq!(h.state().pause_condition, "[T] > 5");
    click(&mut h, "default");
    wait(&mut h, "the running simulation followed", |a| a.progress.as_ref().is_some_and(|p| p.is_running && p.event > 0))?;
    click(&mut h, "Stop");
    wait(&mut h, "stopped", |a| a.sim == Sim::None && !a.is_busy())?;
    // rename the project shown (Project > Rename project…)
    click(&mut h, "Project");
    click(&mut h, "Rename project…");
    fill(&mut h, "Project name", "project-2");
    click(&mut h, "Rename");
    // a name taken is refused
    assert_eq!(h.state().projects, ["default", "project-2"]);
    assert!(h.state().messages.iter().any(|(s, m)| *s == Severity::Error && m.contains("already a project named project-2")));
    fill(&mut h, "Project name", "abc");
    click(&mut h, "Rename");
    assert_eq!(h.state().projects, ["abc", "project-2"]);
    assert!(!h.state().show_rename);
    // preferences: the defaults of new projects, the editor's warnings
    click(&mut h, "Project");
    click(&mut h, "Preferences…");
    assert!(h.state().show_prefs);
    fill(&mut h, "Default plot period", "0.5");
    fill(&mut h, "Default pause condition", "[E] > 10");
    click(&mut h, "Store trace by default");
    assert_eq!(h.state().prefs.plot_period, "0.5");
    assert!(h.state().prefs.store_trace);
    // (the window over the projects bar is closed first)
    h.state_mut().show_prefs = false;
    frames(&mut h);
    click(&mut h, "New project");
    assert_eq!(h.state().projects, ["abc", "project-2", "project-3"]);
    assert_eq!((h.state().plot_period.as_str(), h.state().pause_condition.as_str(), h.state().store_trace), ("0.5", "[E] > 10", true));
    fill(&mut h, "Model", DEAD);
    wait(&mut h, "the dead rule", |a| loaded(a) && !a.diagnostics.is_empty())?;
    let texts = |a: &KappaApp| a.diagnostics.iter().map(|d| d.text.clone()).collect::<Vec<_>>();
    assert!(texts(h.state()).iter().any(|t| t.starts_with("Dead rule")), "{:?}", texts(h.state()));
    assert!(texts(h.state()).iter().any(|t| t.starts_with("Dead agent")), "{:?}", texts(h.state()));
    click(&mut h, "Project");
    click(&mut h, "Preferences…");
    click(&mut h, "Show dead rules");
    wait(&mut h, "no dead rule", |a| loaded(a) && !texts(a).iter().any(|t| t.starts_with("Dead rule")))?;
    assert!(texts(h.state()).iter().any(|t| t.starts_with("Dead agent")));
    // the zoom (the old UI's font size) and the theme
    h.state_mut().prefs.zoom = 1.25;
    h.state_mut().prefs.theme = Theme::Dark;
    frames(&mut h);
    assert!((h.ctx.zoom_factor() - 1.25).abs() < 1e-6);
    assert!(h.ctx.global_style().visuals.dark_mode);
    h.state_mut().prefs.zoom = 1.0;
    h.state_mut().prefs.theme = Theme::Light;
    frames(&mut h);
    assert!(!h.ctx.global_style().visuals.dark_mode);
    // close the project shown: the one before it is shown
    h.state_mut().show_prefs = false;
    frames(&mut h);
    click(&mut h, "Project");
    click(&mut h, "Close project");
    assert_eq!(h.state().projects, ["abc", "project-2"]);
    assert_eq!(h.state().active, 1);
    assert_eq!(h.state().text(), SMALL);
    // the workspace file: written when it changes (at most once a second)
    wait(&mut h, "the workspace file", |a| {
        std::fs::read_to_string(&file).ok().and_then(|s| serde_json::from_str::<Workspace>(&s).ok()).is_some_and(|w| w == a.workspace())
    })?;
    let w: Workspace = serde_json::from_str(&std::fs::read_to_string(&file).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    assert_eq!(w.projects.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["abc", "project-2"]);
    assert_eq!(w.active, 1);
    assert_eq!(w.projects[0].files[0].text, DEFAULT_MODEL);
    assert_eq!(w.projects[1].files[0].text, SMALL);
    assert_eq!(w.projects[1].pause_condition, "[T] > 5");
    assert_eq!(w.preferences.plot_period, "0.5");
    assert!(!w.preferences.show_dead_rules);
    drop(h);
    // a restart: the same projects, files, parameters and preferences
    let mut h = harness_with(&file)?;
    wait(&mut h, "the restored project", loaded)?;
    assert_eq!(h.state().projects, ["abc", "project-2"]);
    assert_eq!(h.state().active, 1);
    assert_eq!(h.state().text(), SMALL);
    assert_eq!(h.state().pause_condition, "[T] > 5");
    assert_eq!(h.state().seed, "1");
    assert_eq!(h.state().prefs.plot_period, "0.5");
    assert!(!h.state().prefs.show_dead_rules);
    assert_eq!(h.state().observables, ["a"]);
    click(&mut h, "abc");
    wait(&mut h, "abc.ka restored", loaded)?;
    assert_eq!(h.state().text(), DEFAULT_MODEL);
    assert_eq!(h.state().project_ok, Some(true));
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

/// A workspace file that does not parse: an error, the app as new; a
/// missing one: nothing
#[test]
fn bad_workspace_file() -> R<()> {
    let dir = scratch("ws-bad")?;
    let file = dir.join("workspace.json");
    std::fs::write(&file, "{ not json").map_err(|e| e.to_string())?;
    let mut h = harness_with(&file)?;
    wait(&mut h, "loaded", loaded)?;
    assert_eq!(h.state().projects, ["default"]);
    assert!(h.state().messages.iter().any(|(s, m)| *s == Severity::Error && m.contains("workspace.json")));
    let h2 = harness_with(&dir.join("none.json"))?;
    assert!(h2.state().messages.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}
