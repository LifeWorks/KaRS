//! Incremental analysis (17f, upstream's working sets and KaSa patches):
//! `UpdateProject` with a current chapter, the working set's rules,
//! enabling and disabling them, removing one, restarting the analysis,
//! and a patched analysis that agrees with a new analysis of the same
//! project (the KaSa CLI's results: `LoadProject` is the KaSa agent's
//! `INIT`, checked against the CLI by core/tests/views.rs). The same
//! steps through a spawned `KappaSwitchman` give the same answers (the
//! agents as in tests/remote.rs: `KAPPA_AGENTS_DIR`, else
//! `rust/target/release` or `debug`; `KAPPA_GUI_NO_AGENTS=1` skips).

#[cfg(unix)]
use kappa_gui_api::EngineSpec;
use kappa_gui_api::{ApiResult, Diagnostic, ProjectFile, Request, Response, WorkingSetRule};
use kappa_gui_core::{Engine, EngineHandle};

type R<T> = Result<T, String>;

/// upstream's use case (examples/incremental_analysis/use_case): a model
/// with a wrong rule, then the corrected model
const WRONG: &str = include_str!("../../../../examples/incremental_analysis/use_case/wrong_model.ka");
const CORRECT: &str = include_str!("../../../../examples/incremental_analysis/use_case/correct_model.ka");

trait Call {
    fn req(&mut self, r: Request) -> ApiResult;
}

impl Call for Engine {
    fn req(&mut self, r: Request) -> ApiResult {
        self.handle(r)
    }
}

impl Call for EngineHandle {
    fn req(&mut self, r: Request) -> ApiResult {
        self.call(r)
    }
}

fn files(content: &str) -> Vec<ProjectFile> {
    vec![
        ProjectFile { name: "init.ka".into(), content: "%init: 3 EGF()\n".into() },
        ProjectFile { name: "model.ka".into(), content: content.into() },
    ]
}

fn update(e: &mut impl Call, content: &str, chapter: Option<&str>, force: bool) -> R<Vec<Diagnostic>> {
    match e.req(Request::UpdateProject { files: files(content), chapter: chapter.map(String::from), force }) {
        Ok(Response::Project(p)) if p.ok => Ok(p.diagnostics),
        r => Err(format!("{r:?}")),
    }
}

fn diagnostics(e: &mut impl Call, r: Request) -> R<Vec<Diagnostic>> {
    match e.req(r) {
        Ok(Response::Diagnostics(d)) => Ok(d),
        r => Err(format!("{r:?}")),
    }
}

fn working_set(e: &mut impl Call) -> R<Vec<WorkingSetRule>> {
    match e.req(Request::WorkingSet) {
        Ok(Response::WorkingSet(l)) => Ok(l),
        r => Err(format!("{r:?}")),
    }
}

fn dead_rules(d: &[Diagnostic]) -> usize {
    d.iter().filter(|d| d.text.starts_with("Dead rule")).count()
}

/// The steps both engines take; their answers, in order
fn steps(e: &mut impl Call) -> R<Vec<String>> {
    let mut out = Vec::new();
    // no current chapter: an empty working set
    let d = update(e, WRONG, None, false)?;
    assert_eq!(dead_rules(&d), 0, "{d:?}");
    assert!(working_set(e)?.is_empty());
    // the model is the current chapter: its 9 rules, enabled
    let d = update(e, WRONG, Some("model.ka"), true)?;
    out.push(format!("{d:?}"));
    let ws = working_set(e)?;
    assert_eq!(ws.len(), 9, "{ws:?}");
    assert!(ws.iter().all(|r| r.enabled == Some(true) && r.range.as_ref().is_some_and(|r| r.file == "model.ka")), "{ws:?}");
    out.push(format!("{ws:?}"));
    // the corrected model, patched into the analysis: one dead rule, as a
    // new analysis of it finds
    let d = update(e, CORRECT, Some("model.ka"), false)?;
    assert_eq!(dead_rules(&d), 1, "{d:?}");
    let mut fresh = Engine::new();
    assert_eq!(update(&mut fresh, CORRECT, Some("model.ka"), true)?, d);
    out.push(format!("{d:?}"));
    out.push(format!("{:?}", working_set(e)?));
    // the old editor's checkboxes
    let d = diagnostics(e, Request::SetRuleEnabled { id: 1, enabled: false })?;
    assert_eq!(dead_rules(&d), 7, "{d:?}");
    assert_eq!(working_set(e)?.iter().find(|r| r.id == 1).and_then(|r| r.enabled), Some(false));
    out.push(format!("{d:?}"));
    let d = diagnostics(e, Request::SetRuleEnabled { id: 1, enabled: true })?;
    assert_eq!(dead_rules(&d), 1, "{d:?}");
    out.push(format!("{d:?}"));
    let d = diagnostics(e, Request::SetRuleEnabled { id: 1, enabled: false })?;
    assert_eq!(dead_rules(&d), 7, "{d:?}");
    // "restart KaSa": every rule enabled again
    let d = diagnostics(e, Request::RestartAnalysis)?;
    assert_eq!(dead_rules(&d), 1, "{d:?}");
    assert!(working_set(e)?.iter().all(|r| r.enabled == Some(true)));
    out.push(format!("{d:?}"));
    // no change: the same analysis without force
    let d = update(e, CORRECT, Some("model.ka"), false)?;
    assert_eq!(dead_rules(&d), 1, "{d:?}");
    out.push(format!("{d:?}"));
    Ok(out)
}

#[test]
fn in_process() -> R<()> {
    let mut e = Engine::new();
    steps(&mut e)?;
    // removed for good: no longer in the working set's checkboxes
    let d = diagnostics(&mut e, Request::RemoveRule { id: 1 })?;
    assert_eq!(dead_rules(&d), 7, "{d:?}");
    let ws = working_set(&mut e)?;
    assert!(ws.iter().all(|r| r.id != 1 || r.enabled.is_none()), "{ws:?}");
    // a chapter that is not in the project is refused
    assert!(e.req(Request::UpdateProject { files: files(CORRECT), chapter: Some("nope.ka".into()), force: false }).is_ok_and(
        |r| matches!(r, Response::Project(p) if !p.ok && p.diagnostics.iter().any(|d| d.text.contains("nope.ka")))
    ));
    Ok(())
}

/// The constraints view has the views domain's non relational properties
/// (upstream's KaSa lists them with the other refinement lemmas)
#[test]
fn non_relational_properties() -> R<()> {
    let mut e = Engine::new();
    update(&mut e, CORRECT, Some("model.ka"), true)?;
    match e.req(Request::Constraints) {
        Ok(Response::Panels(p)) => {
            let t: Vec<&str> = p.iter().map(|p| p.title.as_str()).collect();
            assert!(t.iter().any(|t| t.contains("non relational")), "{t:?}");
            Ok(())
        }
        r => Err(format!("{r:?}")),
    }
}

#[cfg(unix)]
fn agents_dir() -> Option<std::path::PathBuf> {
    let exe = |d: &std::path::Path| d.join(if cfg!(windows) { "KappaSwitchman.exe" } else { "KappaSwitchman" }).is_file();
    if let Some(d) = std::env::var_os("KAPPA_AGENTS_DIR").map(std::path::PathBuf::from) {
        return exe(&d).then_some(d);
    }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
    ["release", "debug"].iter().map(|p| root.join(p)).find(|d| exe(d))
}

#[cfg(unix)]
#[test]
fn agent_agrees() -> R<()> {
    let Some(dir) = agents_dir() else {
        if std::env::var_os("KAPPA_GUI_NO_AGENTS").is_some_and(|v| v == "1") {
            println!("SKIP agent_agrees: no KappaSwitchman (KAPPA_GUI_NO_AGENTS=1)");
            return Ok(());
        }
        return Err("no KappaSwitchman (see tests/remote.rs)".into());
    };
    let command = dir.join("KappaSwitchman").display().to_string();
    let mut remote = EngineHandle::spawn_spec(&EngineSpec::Agent { command }, None).map_err(|e| e.to_string())?;
    let theirs = steps(&mut remote)?;
    let ours = steps(&mut Engine::new())?;
    assert_eq!(theirs, ours);
    // the agents have no permanent removal
    assert!(remote.req(Request::RemoveRule { id: 1 }).is_err());
    Ok(())
}
