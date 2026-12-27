//! The tabs of step 15c, headless (`egui_kittest`), driven through the
//! accessibility tree: the KaSa views (contact map, influences,
//! constraints, polymers) and the snapshots and flux maps of a
//! simulation. The graphs are drawn on a canvas: the tests check the
//! data and layout the app draws, that the names of the nodes are in the
//! accessibility tree, the exports, pan/zoom and the influence map's
//! navigation. (The data themselves are compared with the CLI tools in
//! core/tests/views.rs.)

use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use kappa_gui_api::{Accuracy, ImNodeKind};
use kappa_gui_app::{graph, KappaApp, Sim, Tab};
use kappa_gui_core::EngineHandle;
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
            return Err(format!("timeout waiting for {what}: messages {:?} kasa {:?}", h.state().messages, h.state().views.kasa_error));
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

/// How many nodes of the accessibility tree have this label
fn count(h: &Harness<'_, KappaApp>, label: &str) -> usize {
    h.query_all_by_label(label).count()
}

fn has_text(h: &Harness<'_, KappaApp>, part: &str) -> bool {
    h.query_by_label_contains(part).is_some()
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

fn save_into(h: &mut Harness<'_, KappaApp>, dir: &Path) {
    let dir = dir.to_path_buf();
    h.state_mut().save_dialog = Box::new(move |name: &str| Some(dir.join(name)));
}

fn wait_file(h: &mut Harness<'_, KappaApp>, p: &Path) -> R<String> {
    wait(h, &format!("{}", p.display()), |a| !a.is_busy() && p.exists())?;
    std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))
}

/// The contact map of abc.ka (the default model): the graph drawn is
/// the core's, its layout the deterministic one, the names of agents and
/// sites are labels; DOT (KaSa's text) and SVG exports; zoom; High
/// accuracy
#[test]
fn contact_map_view() -> R<()> {
    let mut h = harness()?;
    let dir = scratch("cm")?;
    save_into(&mut h, &dir);
    wait(&mut h, "abc.ka loaded", loaded)?;
    click(&mut h, "Contact map");
    assert_eq!(h.state().tab, Tab::ContactMap);
    wait(&mut h, "the contact map", |a| a.views.contact_map.is_some())?;
    let m = h.state().views.contact_map.clone().ok_or("no map")?;
    assert_eq!(m.accuracy, Accuracy::Low);
    let names: Vec<&str> = m.agents.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(names, ["A", "B", "C"]);
    assert_eq!(m.bonds.len(), 3);
    assert_eq!(h.state().views.cm_layout.as_ref(), Some(&graph::contact_layout(&m)));
    // the names on the canvas, as labels
    for a in ["A", "B", "C"] {
        assert_eq!(count(&h, a), 1, "agent {a}");
    }
    // A(x, c), B(x), C(x1, x2): binding sites; C's internal x1, x2 with states
    assert!(count(&h, "x") >= 2 && count(&h, "c") >= 1);
    assert_eq!(count(&h, "x1"), 1);
    assert!(has_text(&h, "x1{") && has_text(&h, "x2{"));
    assert!(has_text(&h, "3 agents, 7 sites, 3 bonds"));
    // exports
    click(&mut h, "Export DOT…");
    assert_eq!(wait_file(&mut h, &dir.join("contact_map.dot"))?, m.dot);
    click(&mut h, "Export SVG…");
    let svg = wait_file(&mut h, &dir.join("contact_map.svg"))?;
    assert!(svg.starts_with("<svg") && svg.trim_end().ends_with("</svg>"));
    assert_eq!(svg.matches("class=\"agent\"").count(), 3);
    assert_eq!(svg.matches("class=\"bond\"").count(), 3);
    // zoom
    click(&mut h, "Zoom in");
    assert!((h.state().views.cm_view.zoom - 1.25).abs() < 1e-6);
    click(&mut h, "Reset view");
    assert_eq!(h.state().views.cm_view, graph::View::default());
    // High accuracy: asked again (the same map for abc)
    h.state_mut().views.cm_accuracy = Accuracy::High;
    wait(&mut h, "the High contact map", |a| a.views.contact_map.as_ref().is_some_and(|m| m.accuracy == Accuracy::High))?;
    assert_eq!(h.state().views.contact_map.as_ref().map(|m| m.bonds.len()), Some(3));
    // an edit: the map of the new project
    let text = format!("{}\n%agent: D(z)\n%init: 10 D()\n'd' A(c[.]), D(z[.]) -> A(c[1]), D(z[1]) @ 1\n", kappa_gui_app::app::DEFAULT_MODEL);
    fill(&mut h, "Model", &text);
    wait(&mut h, "the new contact map", |a| a.views.contact_map.as_ref().is_some_and(|m| m.agents.len() == 4))?;
    assert_eq!(h.state().views.contact_map.as_ref().map(|m| m.bonds.len()), Some(4));
    assert_eq!(count(&h, "D"), 1);
    assert_eq!(count(&h, "z"), 1);
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

/// The influence map: rules and variables as labels, activations and
/// inhibitions, a click on a node selects it and shows the rule in the
/// editor; "Around a node" with Next / Previous / First node and the
/// radius (the old UI's navigation); exports; accuracy
#[test]
fn influence_map_view() -> R<()> {
    let mut h = harness()?;
    let dir = scratch("im")?;
    save_into(&mut h, &dir);
    wait(&mut h, "abc.ka loaded", loaded)?;
    click(&mut h, "Influences");
    wait(&mut h, "the influence map", |a| a.views.influence_map.is_some() && !a.views.im_nodes.is_empty())?;
    let m = h.state().views.influence_map.clone().ok_or("no map")?;
    assert_eq!(m.origin, None);
    let rules: Vec<&str> = m.nodes.iter().filter(|n| n.kind == ImNodeKind::Rule).map(|n| n.label.as_str()).collect();
    assert_eq!(rules, ["a.b", "a..b", "ab.c", "mod x1", "a.c", "mod x2"]);
    assert!(m.nodes.iter().any(|n| n.kind == ImNodeKind::Var && n.label == "Cpp"));
    assert!(m.edges.iter().any(|e| e.positive) && m.edges.iter().any(|e| !e.positive));
    assert_eq!(h.state().views.im_layout, graph::influence_layout(&m));
    for n in &m.nodes {
        assert_eq!(count(&h, &n.label), 1, "node {}", n.label);
    }
    // a click on a rule: selected, the editor shows it
    click(&mut h, "ab.c");
    let abc = m.nodes.iter().find(|n| n.label == "ab.c").ok_or("no ab.c")?;
    assert_eq!(h.state().views.im_origin, abc.flat);
    frames(&mut h);
    let range = abc.range.clone().ok_or("no range")?;
    let text = h.state().text().to_string();
    let (x, y) = kappa_gui_app::editor::byte_range(&text, &range);
    assert!(text[x..y].contains("ab.c"), "{:?}", &text[x..y]);
    let want = (kappa_gui_app::editor::char_offset(&text, x), kappa_gui_app::editor::char_offset(&text, y));
    assert_eq!(h.state().selection, Some(want));
    // exports
    click(&mut h, "Export DOT…");
    assert_eq!(wait_file(&mut h, &dir.join("influence_map.dot"))?, m.dot);
    click(&mut h, "Export SVG…");
    let svg = wait_file(&mut h, &dir.join("influence_map.svg"))?;
    assert_eq!(svg.matches("class=\"node\"").count(), m.nodes.len());
    assert_eq!(svg.matches("class=\"activation\"").count(), m.edges.iter().filter(|e| e.positive).count());
    // around a node: the part of the map within radius 1 of ab.c
    click(&mut h, "Around a node");
    let local = |a: &KappaApp, o: i64, r: i64| a.views.influence_map.as_ref().is_some_and(|m| m.origin.is_some() && a.views.im_key.as_ref().is_some_and(|k| k.2.is_some_and(|l| l.origin == o && l.total == r)) && !a.is_busy());
    wait(&mut h, "the map around ab.c", |a| local(a, abc.flat, 1))?;
    let lm = h.state().views.influence_map.clone().ok_or("no map")?;
    assert!(lm.nodes.len() < m.nodes.len() && lm.nodes.iter().any(|n| n.label == "ab.c"));
    // each node shown is a neighbour of ab.c (or ab.c)
    let i = m.nodes.iter().position(|n| n.label == "ab.c").ok_or("ab.c")?;
    for n in &lm.nodes {
        let j = m.nodes.iter().position(|x| x.label == n.label).ok_or("node")?;
        assert!(j == i || m.edges.iter().any(|e| (e.from, e.to) == (i, j) || (e.from, e.to) == (j, i)), "{} not next to ab.c", n.label);
    }
    click(&mut h, "Next");
    wait(&mut h, "the next node", |a| local(a, abc.flat + 1, 1))?;
    click(&mut h, "Previous");
    click(&mut h, "Previous");
    wait(&mut h, "the previous node", |a| local(a, abc.flat - 1, 1))?;
    click(&mut h, "First node");
    wait(&mut h, "the first node", |a| local(a, 0, 1))?;
    // radius 0: the node alone
    h.state_mut().views.im_total = 0;
    wait(&mut h, "radius 0", |a| local(a, 0, 0))?;
    assert_eq!(h.state().views.influence_map.as_ref().map(|m| m.nodes.len()), Some(1));
    // the whole map again, Medium accuracy: fewer influences
    click(&mut h, "Around a node");
    h.state_mut().views.im_accuracy = Accuracy::Medium;
    wait(&mut h, "the Medium map", |a| a.views.influence_map.as_ref().is_some_and(|m| m.accuracy == Accuracy::Medium && m.origin.is_none()) && !a.is_busy())?;
    let mm = h.state().views.influence_map.clone().ok_or("no map")?;
    assert_eq!(mm.nodes.len(), m.nodes.len());
    assert!(mm.edges.len() < m.edges.len());
    // the filter: rules only, then activations only (the map drawn and
    // its SVG; the DOT export stays KaSa's whole map)
    click(&mut h, "Variables");
    frames(&mut h);
    let (fm, fl) = h.state().views.shown_map().map(|(m, l)| (m.clone(), l.to_vec())).ok_or("no map")?;
    assert!(fm.nodes.iter().all(|n| n.kind == ImNodeKind::Rule));
    assert_eq!(fm.nodes.len(), mm.nodes.iter().filter(|n| n.kind == ImNodeKind::Rule).count());
    assert_eq!(fl, graph::influence_layout(&fm));
    assert_eq!(count(&h, "Cpp"), 0);
    assert_eq!(count(&h, "ab.c"), 1);
    let rule_edges = |m: &kappa_gui_api::InfluenceMap, pos: Option<bool>| {
        m.edges
            .iter()
            .filter(|e| m.nodes[e.from].kind == ImNodeKind::Rule && m.nodes[e.to].kind == ImNodeKind::Rule && pos.is_none_or(|p| e.positive == p))
            .count()
    };
    assert_eq!(fm.edges.len(), rule_edges(&mm, None));
    click(&mut h, "Inhibitions");
    frames(&mut h);
    let fm2 = h.state().views.shown_map().map(|(m, _)| m.clone()).ok_or("no map")?;
    assert!(fm2.edges.iter().all(|e| e.positive));
    assert_eq!(fm2.edges.len(), rule_edges(&mm, Some(true)));
    let _ = std::fs::remove_file(dir.join("influence_map.svg"));
    click(&mut h, "Export SVG…");
    let svg = wait_file(&mut h, &dir.join("influence_map.svg"))?;
    assert_eq!(svg.matches("class=\"node\"").count(), fm2.nodes.len());
    assert_eq!(svg.matches("class=\"inhibition\"").count(), 0);
    click(&mut h, "Variables");
    click(&mut h, "Inhibitions");
    frames(&mut h);
    assert_eq!(h.state().views.shown_map().map(|(m, _)| m.nodes.len()), Some(mm.nodes.len()));
    assert_eq!(count(&h, "Cpp"), 1);
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

/// Constraints and polymers: text panels (the old UI's subtabs)
#[test]
fn constraints_and_polymers() -> R<()> {
    let mut h = harness()?;
    wait(&mut h, "abc.ka loaded", loaded)?;
    click(&mut h, "Constraints");
    wait(&mut h, "the constraints", |a| a.views.constraints.is_some())?;
    let panels = h.state().views.constraints.clone().ok_or("none")?;
    assert!(!panels.is_empty());
    for p in &panels {
        assert!(has_text(&h, &p.title), "{}", p.title);
    }
    // abc's C: x1 and x2 phosphorylated in order (a relational lemma)
    assert!(panels.iter().flat_map(|p| &p.lines).any(|l| l.contains("=>")), "{panels:?}");
    click(&mut h, "Polymers");
    wait(&mut h, "the polymers", |a| a.views.polymers.is_some())?;
    assert!(has_text(&h, "The size of biomolecular compounds is uniformly bounded."));
    // a chain: A(l) -- A(r)
    let text = "%agent: A(l, r)\n%init: 10 A()\n'p' A(r[.]), A(l[.]) -> A(r[1]), A(l[1]) @ 1\n";
    fill(&mut h, "Model", text);
    wait(&mut h, "the new polymers", |a| a.views.polymers.as_ref().is_some_and(|p| p.iter().any(|p| p.lines.iter().any(|l| l.contains("A(")))))?;
    assert!(has_text(&h, "The following bonds may form arbitrary long chains of agents:"));
    assert!(has_text(&h, "A(l[1]),A(r[1])") || has_text(&h, "A(r[1]),A(l[1])"));
    // a model with errors: no view
    fill(&mut h, "Model", "%agent: A(");
    wait(&mut h, "the errors", |a| a.project_ok == Some(false) && !a.is_busy())?;
    assert!(has_text(&h, "the project has errors"));
    Ok(())
}

/// abc.ka with snapshots and flux maps, seed 1, paused at T > 20: the
/// lists, a snapshot as Kappa text and as graphs of its species, the
/// exports; a flux map's table and exports
#[test]
fn snapshots_and_flux_maps() -> R<()> {
    let mut h = harness()?;
    let dir = scratch("snap")?;
    save_into(&mut h, &dir);
    wait(&mut h, "abc.ka loaded", loaded)?;
    let text = format!(
        "{}\n%mod: [T] > 10 do $SNAPSHOT \"snap.ka\";\n\
         %mod: [T] > 5 do $DIN \"flux.json\" [true];\n%mod: [T] > 15 do $DIN \"flux.json\" [false];\n",
        kappa_gui_app::app::DEFAULT_MODEL
    );
    fill(&mut h, "Model", &text);
    wait(&mut h, "the model", loaded)?;
    click(&mut h, "Snapshots");
    assert!(has_text(&h, "no snapshot"));
    fill(&mut h, "Seed", "1");
    fill(&mut h, "Pause condition", "[T] > 20");
    click(&mut h, "Start");
    wait(&mut h, "the pause", |a| a.sim == Sim::Paused && !a.is_busy())?;
    wait(&mut h, "the snapshots", |a| !a.views.snapshots.is_empty())?;
    let name = h.state().views.snapshots[0].clone();
    assert!(name.starts_with("snap") && name.ends_with(".ka"), "{name}");
    click(&mut h, &name);
    wait(&mut h, "the snapshot", |a| a.views.snapshot.is_some())?;
    let s = h.state().views.snapshot.clone().ok_or("none")?;
    assert!(s.time > 10.0 && s.event > 0);
    let agents: i64 = s.species.iter().map(|x| x.count * x.agents.len() as i64).sum();
    assert_eq!(agents, 12000);
    assert!(has_text(&h, "// Snapshot"));
    click(&mut h, "Graph");
    // the species list (most frequent first) and the first species' graph
    let top = s.species.iter().max_by_key(|x| x.count).ok_or("no species")?;
    assert!(has_text(&h, &format!("{} × {}", top.count, top.kappa)));
    let first = &s.species[0];
    for a in &first.agents {
        assert!(count(&h, &a.name) >= 1, "agent {}", a.name);
    }
    // choose the most frequent species
    click(&mut h, &format!("{} × {}", top.count, top.kappa));
    let chosen = s.species.iter().position(|x| x.kappa == top.kappa && x.count == top.count).ok_or("species")?;
    assert_eq!(h.state().views.species_selected, chosen);
    click(&mut h, "Export .ka…");
    let ka = wait_file(&mut h, &dir.join(&name))?;
    assert!(ka.starts_with("// Snapshot") && ka.contains("%init:"));
    click(&mut h, "Export .json…");
    let json = wait_file(&mut h, &dir.join(name.replace(".ka", ".json")))?;
    assert!(json.contains("snapshot_event"), "{}", &json[..json.len().min(200)]);
    click(&mut h, "Export .dot…");
    assert!(wait_file(&mut h, &dir.join(name.replace(".ka", ".dot")))?.contains("digraph"));
    // the flux map
    click(&mut h, "DIN");
    wait(&mut h, "the flux maps", |a| !a.views.dins.is_empty())?;
    // (the engine's list, as the KaSim agent's catalog)
    assert!(h.state().views.dins.iter().any(|n| n == "flux.json"), "{:?}", h.state().views.dins);
    click(&mut h, "flux.json");
    wait(&mut h, "the flux map", |a| a.views.din.is_some())?;
    let d = h.state().views.din.clone().ok_or("none")?;
    assert!(d.rules.iter().any(|r| r == "ab.c"));
    assert!(d.start >= 5.0 && d.end >= 15.0);
    // the chord diagram (the old UI's): a checkbox per rule with its hits
    // (all but the first checked), the rules' names around the circle
    assert!(h.state().views.din_chord);
    for (i, r) in d.rules.iter().enumerate() {
        let label = format!("{r} ({} occurences)", d.hits[i]);
        assert!(has_text(&h, &label), "{label}");
        assert_eq!(h.state().views.din_rules[i], i != 0);
    }
    let shown = |a: &KappaApp| {
        let v = &a.views;
        let d = v.din.as_ref().map(|d| kappa_gui_app::app::chord_matrix(d, &v.din_rules, v.din_self, v.din_correction));
        d.map(|(rules, _)| rules).unwrap_or_default()
    };
    let rules = shown(h.state());
    assert_eq!(rules, (1..d.rules.len()).collect::<Vec<_>>());
    for &i in &rules {
        assert!(count(&h, &d.rules[i]) >= 1, "{}", d.rules[i]);
    }
    let (_, m) = kappa_gui_app::app::chord_matrix(&d, &h.state().views.din_rules, false, kappa_gui_app::app::Correction::None);
    let layout = graph::chord_layout(&m);
    assert_eq!(layout.groups.len(), rules.len());
    // no flux of a rule on itself unless asked; |flux| otherwise
    for (a, &i) in rules.iter().enumerate() {
        assert_eq!(m[a][a], 0.0);
        for (b, &j) in rules.iter().enumerate() {
            if a != b {
                assert_eq!(m[a][b], d.fluxs[i][j].abs());
            }
        }
    }
    click(&mut h, "Toggle rules");
    assert_eq!(shown(h.state()), vec![0]);
    click(&mut h, "Toggle rules");
    click(&mut h, "Self influence");
    assert!(h.state().views.din_self);
    // the table: a row and a column per rule, the hits
    click(&mut h, "Table");
    assert!(!h.state().views.din_chord);
    assert!(count(&h, "ab.c") >= 2);
    for hits in &d.hits {
        assert!(count(&h, &hits.to_string()) >= 1);
    }
    click(&mut h, "Export .html…");
    assert!(wait_file(&mut h, &dir.join("flux.html"))?.contains("Dynamic influence map"));
    click(&mut h, "Export .json…");
    assert!(wait_file(&mut h, &dir.join("flux.json"))?.contains("din_fluxs"));
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

/// A chain of 20 agents: beyond 15 agents the contact map is laid out in
/// layers (deterministic, agents apart, each bond between agents of
/// neighbouring layers), and so is the influence map of its 19 rules
#[test]
fn big_maps_layered() -> R<()> {
    let mut h = harness()?;
    wait(&mut h, "abc.ka loaded", loaded)?;
    let n = 20;
    let mut text = String::new();
    for i in 0..n {
        text.push_str(&format!("%agent: A{i}(l, r)\n%init: 10 A{i}()\n"));
    }
    for i in 0..n - 1 {
        text.push_str(&format!("'b{i}' A{i}(r[.]), A{}(l[.]) -> A{i}(r[1]), A{}(l[1]) @ 1\n", i + 1, i + 1));
    }
    fill(&mut h, "Model", &text);
    wait(&mut h, "the chain", |a| loaded(a) && a.project_ok == Some(true))?;
    click(&mut h, "Contact map");
    wait(&mut h, "the contact map", |a| a.views.contact_map.as_ref().is_some_and(|m| m.agents.len() == n))?;
    let m = h.state().views.contact_map.clone().ok_or("no map")?;
    let l = h.state().views.cm_layout.clone().ok_or("no layout")?;
    assert_eq!(l, graph::contact_layout_layered(&m));
    assert_eq!(l, graph::contact_layout(&m));
    for i in 0..n {
        for j in i + 1..n {
            assert!(l.agents[i].0.distance(l.agents[j].0) > 2.0 * (graph::AGENT_RADIUS + graph::SITE_RADIUS), "A{i} and A{j} overlap");
        }
    }
    // the chain: a path, so every layer is one row apart
    let mut ys: Vec<f32> = l.agents.iter().map(|(c, _)| c.y).collect();
    ys.sort_by(f32::total_cmp);
    ys.dedup_by(|a, b| (*a - *b).abs() < 0.5);
    assert!(ys.len() >= 5, "{ys:?}");
    for &((i, _), (j, _)) in &m.bonds {
        let (yi, yj) = (l.agents[i].0.y, l.agents[j].0.y);
        let gap = |y: f32| ys.iter().position(|x| (x - y).abs() < 0.5).unwrap_or(0) as i64;
        assert!((gap(yi) - gap(yj)).abs() <= 1, "bond A{i}-A{j} spans layers");
    }
    for i in 0..n {
        assert_eq!(count(&h, &format!("A{i}")), 1);
    }
    click(&mut h, "Influences");
    wait(&mut h, "the influence map", |a| a.views.influence_map.as_ref().is_some_and(|m| m.nodes.len() > graph::LAYERED_ABOVE))?;
    let im = h.state().views.influence_map.clone().ok_or("no map")?;
    let half: Vec<egui::Vec2> = im.nodes.iter().map(|x| graph::node_half_size(&graph::node_text(&x.label))).collect();
    let edges: Vec<(usize, usize)> = im.edges.iter().map(|e| (e.from, e.to)).collect();
    assert_eq!(h.state().views.im_layout, graph::layered(&half, &edges));
    Ok(())
}
