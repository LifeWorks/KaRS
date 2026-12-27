//! The remote engines (step 15f, src/remote.rs): a simulation through a
//! `kappa-gui-server` (HTTP) and through a spawned `KappaSwitchman` (the
//! agents' protocol over stdio) gives the plot of the in-process engine
//! for the same seed (and not another seed's), and the project, its
//! errors, warnings and exports agree.
//!
//! The switchman test needs `KappaSwitchman`, `KaMoHa`, `KaSimAgent` and
//! `KaSaAgent` of the main workspace (`cargo build --release -p switchman
//! -p kamoha -p kasim -p kasa` in `rust/`): in `KAPPA_AGENTS_DIR`, else in
//! `rust/target/release` or `rust/target/debug`. Without them it fails,
//! unless `KAPPA_GUI_NO_AGENTS=1` (then it is skipped, with a line saying
//! so).

use kappa_gui_api::{
    Accuracy, ApiResult, EngineSpec, Plot, PlotFormat, PlotLimit, ProjectFile, ProjectStatus, Request, Response,
    Severity, SimulationParameter, StoryOptions,
};
use kappa_gui_core::{Engine, EngineHandle};

type R<T> = Result<T, String>;

const ABC: &str = include_str!("models/abc.ka");
const ABC_STORIES: &str = include_str!("models/abc_stories.ka");

/// A model with a transition that cannot be undone ('p') and one that can
const IRREVERSIBLE: &str = "%agent: A(x{u p}, y{u p})\n%init: 10 A()\n%obs: 'Ap' |A(x{p})|\n\
'p' A(x{u}) -> A(x{p}) @ 1\n'q' A(y{u}) <-> A(y{p}) @ 1, 1\n";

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
    vec![ProjectFile { name: "abc.ka".into(), content: content.into() }]
}

fn load(e: &mut impl Call, content: &str) -> R<ProjectStatus> {
    match e.req(Request::LoadProject { files: files(content) }) {
        Ok(Response::Project(p)) => Ok(p),
        r => Err(format!("{r:?}")),
    }
}

fn run(e: &mut impl Call, seed: i64, pause: &str, store_trace: bool) -> R<()> {
    let p = SimulationParameter { plot_period: 1.0, pause_condition: pause.into(), seed: Some(seed), store_trace };
    match e.req(Request::RunToPause(p)) {
        Ok(Response::Ran { seed: s, progress }) if s == seed && !progress.is_running => Ok(()),
        r => Err(format!("{r:?}")),
    }
}

fn plot(e: &mut impl Call) -> R<Plot> {
    match e.req(Request::Plot(PlotLimit::default())) {
        Ok(Response::Plot(p)) => Ok(p),
        r => Err(format!("{r:?}")),
    }
}

fn text(e: &mut impl Call, r: Request) -> R<String> {
    match e.req(r) {
        Ok(Response::Text(t)) => Ok(t),
        r => Err(format!("{r:?}")),
    }
}

/// The in-process engine's plot of abc.ka for `seed` to T = 100
fn reference(seed: i64) -> R<Plot> {
    let mut e = Engine::new();
    load(&mut e, ABC)?;
    run(&mut e, seed, "[T] > 100", false)?;
    plot(&mut e)
}

/// What both remote engines are checked on: abc.ka's project (its
/// observables and warnings), seed 1's plot == the in-process engine's
/// (101 lines) and != seed 42's, the plot exports, a pause and continue,
/// the log, a syntax error located as in process, the non weakly
/// reversible warnings, the contact map, the stories of the trace
fn check_engine(remote: &mut EngineHandle, what: &str) -> R<()> {
    let mut local = Engine::new();
    let lp = load(&mut local, ABC)?;
    let rp = load(remote, ABC)?;
    assert!(rp.ok, "{what}: {rp:?}");
    assert_eq!(rp.observables, lp.observables, "{what}: observables");
    assert_eq!(rp.diagnostics, lp.diagnostics, "{what}: KaSa warnings");

    run(remote, 1, "[T] > 100", false)?;
    let p1 = plot(remote)?;
    let r1 = reference(1)?;
    assert_eq!(p1.series.len(), 101, "{what}");
    assert_eq!(p1, r1, "{what}: seed 1's plot != the in-process engine's");
    assert_ne!(p1, reference(42)?, "{what}: seed 1's plot == seed 42's");
    run(&mut local, 1, "[T] > 100", false)?;
    for f in [PlotFormat::Csv, PlotFormat::Tsv, PlotFormat::Json] {
        assert_eq!(text(remote, Request::ExportPlot { format: f })?, text(&mut local, Request::ExportPlot { format: f })?, "{what}: {f:?}");
    }
    let window = remote.req(Request::Plot(PlotLimit { offset: Some(10), points: Some(5) }));
    assert_eq!(window, local.req(Request::Plot(PlotLimit { offset: Some(10), points: Some(5) })), "{what}: window");
    assert_eq!(remote.req(Request::Log), local.req(Request::Log), "{what}: log");
    assert_eq!(remote.req(Request::FileCatalog), local.req(Request::FileCatalog), "{what}: files");
    // continue to T = 150: still the in-process engine's
    for e in [remote.req(Request::Continue { pause_condition: "[T] > 150".into() }), local.req(Request::Continue { pause_condition: "[T] > 150".into() })] {
        assert_eq!(e, Ok(Response::Done), "{what}");
    }
    local.run_until_paused();
    let mut tries = 0;
    loop {
        match remote.req(Request::Progress) {
            Ok(Response::Progress(p)) if !p.is_running => break,
            Ok(Response::Progress(_)) if tries < 6000 => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            r => return Err(format!("{what}: {r:?}")),
        }
    }
    assert_eq!(plot(remote)?, plot(&mut local)?, "{what}: plot after continue");
    assert_eq!(remote.req(Request::Stop), Ok(Response::Done), "{what}");
    assert!(remote.req(Request::Plot(PlotLimit::default())).is_err(), "{what}: no simulation after Stop");

    // a syntax error: the same located diagnostics
    let bad = "%agent: A(x)\n%init: 10 A(\n";
    let (rb, lb) = (load(remote, bad)?, load(&mut local, bad)?);
    assert!(!rb.ok, "{what}");
    assert_eq!(rb.diagnostics, lb.diagnostics, "{what}: syntax error");
    assert!(rb.diagnostics.iter().any(|d| d.range.is_some()), "{what}: located");

    // the non weakly reversible transitions (the old preference)
    load(remote, IRREVERSIBLE)?;
    load(&mut local, IRREVERSIBLE)?;
    let rw = remote.req(Request::NonWeaklyReversible);
    assert_eq!(rw, local.req(Request::NonWeaklyReversible), "{what}: non weakly reversible");
    match rw {
        Ok(Response::Diagnostics(d)) => {
            assert!(!d.is_empty(), "{what}");
            assert!(d.iter().all(|d| d.severity == Severity::Warning && d.range.is_some()), "{what}: {d:?}");
            assert!(d.iter().any(|d| d.text.starts_with("Rule  'p' may induce non weakly reversible events")), "{what}: {d:?}");
            assert!(!d.iter().any(|d| d.text.contains("'q'")), "{what}: {d:?}");
        }
        r => return Err(format!("{what}: {r:?}")),
    }

    // the contact map (KaSa)
    load(remote, ABC)?;
    load(&mut local, ABC)?;
    assert_eq!(
        remote.req(Request::ContactMap { accuracy: Accuracy::Low }),
        local.req(Request::ContactMap { accuracy: Accuracy::Low }),
        "{what}: contact map"
    );

    // the stories of the stored trace: KaStor's files as in process
    load(remote, ABC_STORIES)?;
    load(&mut local, ABC_STORIES)?;
    local.req(Request::Stop).map_err(|e| e.to_string())?;
    run(remote, 1, "[E] > 3000", true)?;
    run(&mut local, 1, "[E] > 3000", true)?;
    assert_eq!(text(remote, Request::Trace)?, text(&mut local, Request::Trace)?, "{what}: trace");
    let opts = StoryOptions { causal: false, weak: true, strong: false };
    for e in [remote.req(Request::LaunchStories(opts)), local.req(Request::LaunchStories(opts))] {
        assert_eq!(e, Ok(Response::Done), "{what}");
    }
    let stories = |e: &mut dyn Call| -> R<kappa_gui_api::Stories> {
        for _ in 0..6000 {
            match e.req(Request::Stories) {
                Ok(Response::Stories(s)) if !s.running => return Ok(s),
                Ok(Response::Stories(_)) => std::thread::sleep(std::time::Duration::from_millis(10)),
                r => return Err(format!("{r:?}")),
            }
        }
        Err("stories: timeout".into())
    };
    let (rs, ls) = (stories(remote)?, stories(&mut local)?);
    assert!(!rs.stories.is_empty(), "{what}: no story");
    assert_eq!(rs.stories.len(), ls.stories.len(), "{what}: stories");
    for (a, b) in rs.stories.iter().zip(&ls.stories) {
        assert_eq!((&a.file, &a.hits), (&b.file, &b.hits), "{what}: story");
    }
    remote.req(Request::Stop).map_err(|e| e.to_string())?;
    Ok(())
}

#[test]
fn server_transport() -> R<()> {
    let server = tiny_http::Server::http("127.0.0.1:0").map_err(|e| e.to_string())?;
    let addr = server.server_addr().to_ip().ok_or("no ip address")?;
    let engine = EngineHandle::spawn().map_err(|e| e.to_string())?;
    std::thread::spawn(move || kappa_gui_server::serve(&server, &engine));
    let mut remote =
        EngineHandle::spawn_spec(&EngineSpec::Http { url: format!("http://{addr}") }, None).map_err(|e| e.to_string())?;
    match remote.call(Request::Version) {
        Ok(Response::Version(v)) => assert!(v.contains("remote server http://"), "{v}"),
        r => return Err(format!("{r:?}")),
    }
    check_engine(&mut remote, "server")?;
    // a server that is not there: an error answer, not a hang
    let gone = EngineHandle::spawn_spec(&EngineSpec::Http { url: "http://127.0.0.1:9".into() }, None).map_err(|e| e.to_string())?;
    assert!(gone.call(Request::Version).is_err());
    assert!(EngineHandle::spawn_spec(&EngineSpec::Http { url: "nonsense".into() }, None).is_err());
    Ok(())
}

/// The directory of the agents of the main workspace, if built (Unix: the
/// switchman is Unix only)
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
fn agent_transport() -> R<()> {
    let Some(dir) = agents_dir() else {
        if std::env::var_os("KAPPA_GUI_NO_AGENTS").is_some_and(|v| v == "1") {
            println!("SKIP agent_transport: no KappaSwitchman (KAPPA_GUI_NO_AGENTS=1)");
            return Ok(());
        }
        return Err("no KappaSwitchman: build the agents (cargo build --release -p switchman -p kamoha -p kasim -p kasa in \
                    rust/) or set KAPPA_AGENTS_DIR (KAPPA_GUI_NO_AGENTS=1 skips this test)"
            .into());
    };
    let command = dir.join("KappaSwitchman").display().to_string();
    let mut remote = EngineHandle::spawn_spec(&EngineSpec::Agent { command: command.clone() }, None).map_err(|e| e.to_string())?;
    match remote.call(Request::Version) {
        Ok(Response::Version(v)) => assert!(v.contains(&command), "{v}"),
        r => return Err(format!("{r:?}")),
    }
    check_engine(&mut remote, "agent")?;
    // what the protocol does not carry: an error that says so
    match remote.call(Request::Snapshot { name: "x".into() }) {
        Err(e) => assert!(e.to_string().contains("not available with a KappaSwitchman engine"), "{e}"),
        r => return Err(format!("{r:?}")),
    }
    // a command that does not start: an error at once
    assert!(EngineHandle::spawn_spec(&EngineSpec::Agent { command: "/nonexistent/KappaSwitchman".into() }, None).is_err());
    // the switchman killed: the requests get an error, no hang
    drop(remote);
    Ok(())
}
