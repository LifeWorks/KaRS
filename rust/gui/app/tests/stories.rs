//! The stories tab (step 15d), headless (`egui_kittest`), driven through
//! the accessibility tree as the old UI's stories tab: a simulation
//! started with "Store trace", "Launch" with the compression levels, the
//! list of stories with their counts, a story drawn layered by depth (its
//! events' names in the accessibility tree), its hits, the log, the
//! exports (KaStor's .dot/.json files, SVG). (The stories themselves are
//! compared with the KaStor CLI in core/tests/stories.rs.)

use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use kappa_gui_api::{StoryMode, StoryNodeKind};
use kappa_gui_app::{graph, KappaApp, Sim, Tab};
use kappa_gui_core::EngineHandle;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

type R<T> = Result<T, String>;

/// abc.ka tracking the formation of Cpu and Cpp (as core/tests/stories.rs)
const ABC_STORIES: &str = "%agent: A(x,c)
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

fn harness() -> R<Harness<'static, KappaApp>> {
    let engine = EngineHandle::spawn().map_err(|e| e.to_string())?;
    let app = KappaApp::new(engine, None);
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
            return Err(format!("timeout waiting for {what}: messages {:?} log {:?}", h.state().messages, h.state().views.stories.state.log));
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

fn disabled(h: &Harness<'_, KappaApp>, label: &str) -> bool {
    h.get_by_label(label).accesskit_node().is_disabled()
}

fn has_text(h: &Harness<'_, KappaApp>, part: &str) -> bool {
    h.query_all_by_label_contains(part).next().is_some()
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

fn wait_file(h: &mut Harness<'_, KappaApp>, p: &Path) -> R<String> {
    wait(h, &format!("{}", p.display()), |a| !a.is_busy() && p.exists())?;
    std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))
}

fn done(a: &KappaApp) -> bool {
    let v = &a.views.stories;
    !v.launched && !v.state.running && v.state.options.is_some() && !a.is_busy()
}

#[test]
fn stories_tab() -> R<()> {
    let mut h = harness()?;
    let dir = scratch("stories")?;
    let d2 = dir.clone();
    h.state_mut().save_dialog = Box::new(move |name: &str| Some(d2.join(name)));
    wait(&mut h, "abc.ka loaded", loaded)?;
    fill(&mut h, "Model", ABC_STORIES);
    wait(&mut h, "the model", |a| loaded(a) && a.project_ok == Some(true))?;
    click(&mut h, "Stories");
    assert_eq!(h.state().tab, Tab::Stories);
    // no simulation: Launch is disabled, the hint says why
    assert!(disabled(&h, "Launch"));
    assert!(has_text(&h, "stories need a simulation started with \"Store trace\""));
    fill(&mut h, "Seed", "1");
    fill(&mut h, "Pause condition", "[E] > 3000");
    click(&mut h, "Store trace");
    assert!(h.state().store_trace);
    click(&mut h, "Start");
    wait(&mut h, "the pause", |a| a.sim == Sim::Paused && !a.is_busy())?;
    // the old UI's default: weakly compressed stories
    assert_eq!(h.state().views.stories.options, kappa_gui_api::StoryOptions::default());
    assert!(!disabled(&h, "Launch"));
    click(&mut h, "Launch");
    wait(&mut h, "the stories", done)?;
    let st = h.state().views.stories.state.clone();
    assert!(st.log.iter().any(|l| l == "Compression completed"), "{:?}", st.log);
    assert_eq!(st.log.last().map(String::as_str), Some(format!("{} stories", st.stories.len()).as_str()));
    assert!(!st.stories.is_empty());
    assert!(st.stories.iter().all(|s| s.mode == StoryMode::Weak && s.file.is_some()));
    // the list: a line per story with its count
    for s in &st.stories {
        let n = s.count();
        let label = format!("WEAK {} ({n} hit{})", s.id, if n == 1 { "" } else { "s" });
        assert!(has_text(&h, &label), "{label}");
    }
    assert!(has_text(&h, &format!("{} stories", st.stories.len())));
    // the first story shown: its layout, its events' names, its hits
    assert_eq!(h.state().views.stories.selected, Some(0));
    let s0 = &st.stories[0];
    assert_eq!(h.state().views.stories.layout, graph::story_layout(s0));
    for n in s0.nodes.iter().filter(|n| n.kind != StoryNodeKind::Hidden) {
        assert!(h.query_all_by_label(&graph::node_text(&n.label)).count() >= 1, "event {}", n.label);
    }
    let first_hit = s0.hits.iter().flatten().next().ok_or("no hit")?;
    assert!(has_text(&h, &format!("ids: {}", first_hit.id)));
    // layered by depth: each causal edge goes down
    let l = &h.state().views.stories.layout;
    for e in s0.edges.iter().filter(|e| !e.conflict) {
        assert!(l[e.from].y < l[e.to].y, "edge {} -> {}", s0.nodes[e.from].label, s0.nodes[e.to].label);
    }
    // the observable at the bottom
    let obs = s0.nodes.iter().position(|n| n.kind == StoryNodeKind::Obs).ok_or("no observable")?;
    assert!(l.iter().all(|p| p.y <= l[obs].y + 0.01));
    // exports: KaStor's files of the story, and the graph as SVG
    let f0 = s0.file.clone().ok_or("no file")?;
    click(&mut h, "Export .dot…");
    let dot = wait_file(&mut h, &dir.join(format!("{f0}.dot")))?;
    assert!(dot.contains("digraph"));
    let mut ids = kappa_gui_core::stories::dot_ids(&dot);
    ids.sort_unstable();
    let mut mine: Vec<i64> = s0.hits.iter().flatten().map(|x| x.id).collect();
    mine.sort_unstable();
    assert_eq!(ids, mine);
    click(&mut h, "Export .json…");
    assert!(wait_file(&mut h, &dir.join(format!("{f0}.json")))?.starts_with("{\"nodes\""));
    click(&mut h, "Export SVG…");
    let svg = wait_file(&mut h, &dir.join(format!("{f0}.svg")))?;
    assert_eq!(svg.matches("class=\"event\"").count(), s0.nodes.iter().filter(|n| n.kind != StoryNodeKind::Hidden).count());
    // another story
    if st.stories.len() > 1 {
        let s1 = &st.stories[1];
        let n = s1.count();
        click(&mut h, &format!("WEAK {} ({n} hit{})", s1.id, if n == 1 { "" } else { "s" }));
        assert_eq!(h.state().views.stories.selected, Some(1));
        frames(&mut h);
        assert_eq!(h.state().views.stories.layout, graph::story_layout(s1));
    }
    // strongly compressed stories only
    click(&mut h, "Weakly");
    click(&mut h, "Strongly");
    click(&mut h, "Launch");
    wait(&mut h, "the strong stories", |a| done(a) && a.views.stories.state.options.is_some_and(|o| o.strong && !o.weak))?;
    let st = h.state().views.stories.state.clone();
    assert!(!st.stories.is_empty() && st.stories.iter().all(|s| s.mode == StoryMode::Strong));
    assert!(has_text(&h, &format!("STRONG {}", st.stories[0].id)));
    // a new simulation forgets the stories; without "Store trace" no launch
    click(&mut h, "Stop");
    wait(&mut h, "stopped", |a| a.sim == Sim::None && !a.is_busy())?;
    click(&mut h, "Store trace");
    click(&mut h, "Start");
    wait(&mut h, "the pause", |a| a.sim == Sim::Paused && !a.is_busy())?;
    assert!(h.state().views.stories.state.stories.is_empty());
    assert!(disabled(&h, "Launch"));
    assert!(has_text(&h, "stories need a simulation started with \"Store trace\""));
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}
