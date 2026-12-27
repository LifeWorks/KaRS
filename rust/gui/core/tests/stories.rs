//! The stories of step 15d against the KaStor CLI: the GUI computes them
//! in process from the simulation's stored trace (`LaunchStories`, then
//! `Stories` until done); the same trace, written to a file, is given to
//! `KaStor -format json` (in this process); then
//! - each story of the GUI has its files, and they are the CLI's, byte
//!   for byte (`.dot` and `.json`, every story of every mode asked for);
//! - the GUI has as many stories per mode as the CLI wrote story files;
//! - each story explains the observable hits the CLI's file lists, and
//!   its count is theirs;
//! - each story's graph (KaStor's agent-mode messages) is well formed:
//!   its edges join its nodes, it has an observable, init and rule events.

use kappa_gui_api::{
    ApiResult, ProjectFile, Request, Response, SimulationParameter, Stories, StoryFormat, StoryMode, StoryNodeKind,
    StoryOptions,
};
use kappa_gui_core::{stories::dot_ids, Engine, ENGINE_STACK};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

type R<T> = Result<T, String>;

/// abc.ka (tests/integration/cflows/abc), tracking the formation of the
/// three observables of C
pub const ABC_STORIES: &str = "%agent: A(x,c)
%agent: B(x)
%agent: C(x1{u p},x2{u p})
'a.b' A(x[.]),B(x[.]) <-> A(x[1]),B(x[1]) @ 'on_rate','off_rate'
'ab.c' A(x[_],c[.]),C(x1{u}[.]) -> A(x[_],c[2]),C(x1{u}[2]) @ 'on_rate'
'mod x1' C(x1{u}[1]),A(c[1]) -> C(x1{p}[.]),A(c[.]) @ 'mod_rate'
'a.c' A(x[.],c[.]),C(x1{p}[.],x2{u}[.]) -> A(x[.],c[1]),C(x1{p}[.],x2{u}[1]) @ 'on_rate'
'mod x2' A(x[.],c[1]),C(x1{p}[.],x2{u}[1]) -> A(x[.],c[.]),C(x1{p}[.],x2{p}[.]) @ 'mod_rate'
%var: 'on_rate' 1.0E-3
%var: 'off_rate' 0.1
%var: 'mod_rate' 1
%obs: 'AB' |A(x[x.B])|
%obs: 'Cuu' |C(x1{u},x2{u})|
%obs: 'Cpu' |C(x1{p},x2{u})|
%obs: 'Cpp' |C(x1{p},x2{p})|
%init: 100 (A(x[.]),B(x[.]))
%init: 1000 C(x1{u}[.],x2{u}[.])
%mod: [true] do $TRACK 'Cpu' [true];
%mod: [true] do $TRACK 'Cpp' [true];
";

fn big<T: Send + 'static>(f: impl FnOnce() -> R<T> + Send + 'static) -> R<T> {
    std::thread::Builder::new()
        .stack_size(ENGINE_STACK)
        .spawn(f)
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|_| "panicked".to_string())?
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

fn text(r: ApiResult) -> R<String> {
    match r {
        Ok(Response::Text(t)) => Ok(t),
        r => Err(format!("{r:?}")),
    }
}

/// The engine after a simulation of [`ABC_STORIES`] with its trace
fn simulated(store_trace: bool) -> R<Engine> {
    let mut e = Engine::new();
    match e.handle(Request::LoadProject { files: vec![ProjectFile { name: "abc.ka".into(), content: ABC_STORIES.into() }] }) {
        Ok(Response::Project(p)) if p.ok => {}
        r => return Err(format!("{r:?}")),
    }
    let p = SimulationParameter { plot_period: 1.0, pause_condition: "[E] > 3000".into(), seed: Some(1), store_trace };
    match e.handle(Request::RunToPause(p)) {
        Ok(Response::Ran { .. }) => Ok(e),
        r => Err(format!("{r:?}")),
    }
}

/// Launch the stories and wait for them
fn stories(e: &mut Engine, o: StoryOptions) -> R<Stories> {
    match e.handle(Request::LaunchStories(o)) {
        Ok(Response::Done) => {}
        r => return Err(format!("{r:?}")),
    }
    let t0 = Instant::now();
    loop {
        match e.handle(Request::Stories) {
            Ok(Response::Stories(s)) if !s.running => return Ok(s),
            Ok(Response::Stories(_)) => {}
            r => return Err(format!("{r:?}")),
        }
        if t0.elapsed() > Duration::from_secs(600) {
            return Err("timeout".into());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// KaStor (the CLI) on the trace file with `flags`: the story files it
/// wrote (`cflow_<mode>_<n>.dot/.json`)
fn kastor_cli(trace: &Path, flags: &[&str], tag: &str) -> R<BTreeMap<String, String>> {
    let dir = scratch(tag)?;
    let mut argv: Vec<String> = vec!["KaStor".into()];
    argv.extend(flags.iter().map(|s| s.to_string()));
    argv.extend(["-format".into(), "json".into(), "-d".into(), dir.display().to_string(), trace.display().to_string()]);
    let code = big(move || {
        ocaml_compat::stdio::capture(true);
        let code = kastor::run(&argv);
        let _ = ocaml_compat::stdio::capture(false);
        Ok(code)
    })?;
    if code != 0 {
        return Err(format!("KaStor exit {code}"));
    }
    let mut files = BTreeMap::new();
    for e in std::fs::read_dir(&dir).map_err(|e| e.to_string())?.flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        let is_story = n.starts_with("cflow_")
            && (n.ends_with(".dot") || n.ends_with(".json"))
            && !n.contains("_env.")
            && n.rsplit_once('_').is_some_and(|(_, k)| k.split('.').next().is_some_and(|k| k.parse::<usize>().is_ok()));
        if is_story {
            files.insert(n, std::fs::read_to_string(e.path()).map_err(|e| e.to_string())?);
        }
    }
    Ok(files)
}

fn check(o: StoryOptions, flags: &'static [&'static str], tag: &'static str) -> R<()> {
    big(move || {
        let mut e = simulated(true)?;
        let trace = text(e.handle(Request::Trace))?;
        let dir = scratch(tag)?;
        let trace_file = dir.join("trace.json");
        std::fs::write(&trace_file, ocaml_compat::ostr::to_bytes(&trace)).map_err(|e| e.to_string())?;
        let s = stories(&mut e, o)?;
        assert_eq!(s.options, Some(o));
        assert!(s.log.iter().any(|l| l == "Starting Compression"), "{:?}", s.log);
        assert!(s.log.iter().any(|l| l == "Compression completed"), "{:?}", s.log);
        assert!(!s.log.iter().any(|l| l.starts_with("error")), "{:?}", s.log);
        assert_eq!(s.log.last().map(String::as_str), Some(format!("{} stories", s.stories.len()).as_str()));
        let cli = kastor_cli(&trace_file, flags, tag)?;
        assert!(!cli.is_empty(), "KaStor wrote no story");
        // the GUI's story files == the CLI's, each story once
        let mut gui = BTreeMap::new();
        for st in &s.stories {
            let f = st.file.clone().ok_or_else(|| format!("story {:?} {} without file", st.mode, st.id))?;
            for (fmt, ext) in [(StoryFormat::Dot, "dot"), (StoryFormat::Json, "json")] {
                let t = text(e.handle(Request::ExportStory { file: f.clone(), format: fmt }))?;
                assert!(gui.insert(format!("{f}.{ext}"), t).is_none(), "{f} twice");
            }
            // the hits it explains are those of the CLI's file
            let dot = cli.get(&format!("{f}.dot")).ok_or_else(|| format!("no {f}.dot from the CLI"))?;
            let mut ids: Vec<i64> = st.hits.iter().flatten().map(|h| h.id).collect();
            ids.sort_unstable();
            let mut want = dot_ids(dot);
            want.sort_unstable();
            assert_eq!(ids, want, "{f}");
            assert_eq!(st.count(), want.len());
            // the graph
            assert!(!st.nodes.is_empty(), "{f}");
            assert!(st.edges.iter().all(|x| x.from < st.nodes.len() && x.to < st.nodes.len()), "{f}");
            assert!(st.nodes.iter().any(|n| n.kind == StoryNodeKind::Obs), "{f}: {:?}", st.nodes);
            assert!(st.nodes.iter().any(|n| n.kind == StoryNodeKind::Init), "{f}: {:?}", st.nodes);
            assert!(st.nodes.iter().any(|n| n.kind == StoryNodeKind::Rule), "{f}: {:?}", st.nodes);
            assert!(st.nodes.iter().filter(|n| n.kind == StoryNodeKind::Obs).all(|n| n.label == "Cpu" || n.label == "Cpp"), "{f}");
        }
        assert_eq!(gui.keys().collect::<Vec<_>>(), cli.keys().collect::<Vec<_>>());
        // the lines of the time KaStor took aside
        let timeless = |t: &str| t.lines().filter(|l| !l.contains("generation time")).collect::<Vec<_>>().join("\n");
        let mut timed = 0;
        for (k, v) in &cli {
            let g = gui.get(k).map(String::as_str).unwrap_or("");
            timed += v.lines().filter(|l| l.contains("generation time")).count();
            let (g, v) = (&timeless(g), &timeless(v));
            if g != v {
                let line = g.lines().zip(v.lines()).position(|(a, b)| a != b).unwrap_or(0);
                let show = |t: &str| t.lines().nth(line).unwrap_or("").chars().take(300).collect::<String>();
                return Err(format!("{k} differs from the CLI's at line {}:\n gui {}\n cli {}", line + 1, show(g), show(v)));
            }
        }
        for (mode, on) in [(StoryMode::Causal, o.causal), (StoryMode::Weak, o.weak), (StoryMode::Strong, o.strong)] {
            let n = s.stories.iter().filter(|x| x.mode == mode).count();
            let files = cli.keys().filter(|k| k.starts_with(&format!("cflow_{}_", mode.file_tag())) && k.ends_with(".dot")).count();
            assert_eq!(n, files, "{mode:?}");
            assert_eq!(n > 0, on, "{mode:?}");
        }
        eprintln!("{tag}: {} stories, {} CLI files equal ({timed} lines of times aside)", s.stories.len(), cli.len());
        Ok(())
    })
}

#[test]
fn weak_stories_equal_kastor_cli() -> R<()> {
    check(StoryOptions::default(), &["--weak"], "stories-weak")
}

#[test]
fn all_modes_equal_kastor_cli() -> R<()> {
    check(StoryOptions { causal: true, weak: true, strong: true }, &["--none", "--weak", "--strong"], "stories-all")
}

#[test]
fn stories_need_a_stored_trace() -> R<()> {
    big(|| {
        let mut e = Engine::new();
        assert!(e.handle(Request::LaunchStories(StoryOptions::default())).is_err());
        match e.handle(Request::Stories) {
            Ok(Response::Stories(s)) => assert_eq!(s, Stories::default()),
            r => return Err(format!("{r:?}")),
        }
        let mut e = simulated(false)?;
        let r = e.handle(Request::LaunchStories(StoryOptions::default()));
        assert!(format!("{r:?}").contains("Store trace"), "{r:?}");
        assert!(e.handle(Request::ExportStory { file: "cflow_Weakly_0".into(), format: StoryFormat::Dot }).is_err());
        Ok(())
    })
}

