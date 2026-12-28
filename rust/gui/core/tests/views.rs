//! The views of step 15c against the command line tools and the agents:
//! - the contact map == KaSa's `contact.dot` (the DOT text byte for byte
//!   after its comment header, and the graph the app draws: agents,
//!   sites, kinds, bonds), Low and High accuracy;
//! - the influence map == KaSa's `influence.dot` (text, nodes, kinds,
//!   activations and inhibitions with their labels), Low, Medium, High;
//! - the local influence map == the KaSa agent's `INFLUENCE_MAP` answer
//!   for the same origin and radii (the old UI's navigation);
//! - the polymers == KaSa's "Potential polymerization" output;
//! - the constraints: one panel per abstract domain, as many refinement
//!   lemmas as KaSa's `--backdoor-dump-nbr-constraints`, the old UI's
//!   texts;
//! - snapshots and flux maps == the files the KaSim CLI writes for the
//!   same model and seed.

use kappa_gui_api::{
    Accuracy, ApiResult, ContactMap, DinFormat, ImNodeKind, InfluenceMap, LocalInfluence, ProjectFile, ProjectStatus,
    Request, Response, SimulationParameter, SiteKind, SnapshotFormat, TextPanel,
};
use kappa_gui_core::{Engine, ENGINE_STACK};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

type R<T> = Result<T, String>;

fn model_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/models").join(name)
}

fn read(p: &Path) -> R<String> {
    std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))
}

fn abc() -> R<String> {
    read(&model_path("abc.ka"))
}

/// A model with a site that has internal states and bonds, an agent
/// without sites, a reversible labelled rule, unlabelled rules, a
/// polymer (A's l and r), observables and variables
const POLY: &str = "%agent: A(l, r, s{u p})
%agent: B(x)
%agent: D()
%var: 'k' 2
'chain' A(r[.]),A(l[.]) -> A(r[1]),A(l[1]) @ 1
'flip' A(s{u}) <-> A(s{p}) @ 'k', 1
A(s{p}[.]),B(x[.]) -> A(s{p}[1]),B(x[1]) @ 0.5
B(x[_]) -> B(x[.]) @ 0.1
%init: 10 A(l[.],r[.],s{u}[.])
%init: 5 B(x[.])
%init: 1 D()
%obs: 'Ap' |A(s{p})|
%obs: 'AB' |A(s[1]),B(x[1])|
";

/// Run `f` on a thread with the engine's stack (KaSa's and KaSim's
/// recursions are deep; their state is thread-local)
fn big<T: Send + 'static>(f: impl FnOnce() -> R<T> + Send + 'static) -> R<T> {
    std::thread::Builder::new()
        .stack_size(ENGINE_STACK)
        .spawn(f)
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|_| "panicked".to_string())?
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

/// KaSa (the CLI, in this process on a thread of its own as its `main`
/// runs) on the model text with `args`, in a fresh directory (`{dir}` in
/// an argument: the directory): the directory and what it printed
fn kasa_cli(model: &str, args: &[&str], tag: &str) -> R<(PathBuf, String)> {
    let dir = scratch(tag)?;
    let m = dir.join("model.ka");
    std::fs::write(&m, model).map_err(|e| e.to_string())?;
    let mut argv: Vec<String> = vec!["KaSa".into(), m.display().to_string()];
    argv.extend(args.iter().map(|s| s.replace("{dir}", &dir.display().to_string())));
    argv.extend(["--output-directory".into(), dir.display().to_string()]);
    let (code, out) = big(move || {
        ocaml_compat::stdio::capture(true);
        let code = kasa::run(&argv);
        let out = ocaml_compat::stdio::capture(false).unwrap_or_default();
        Ok((code, ocaml_compat::ostr::of_bytes(&out.0)))
    })?;
    if code != 0 {
        return Err(format!("KaSa exit {code}: {out}"));
    }
    Ok((dir, out))
}

/// KaSim (the CLI) on the model text with `args` in a fresh directory
fn kasim_cli(model: &str, args: &[&str], tag: &str) -> R<PathBuf> {
    let dir = scratch(tag)?;
    let m = dir.join("model.ka");
    std::fs::write(&m, model).map_err(|e| e.to_string())?;
    let mut argv: Vec<String> = vec!["KaSim".into(), "-i".into(), m.display().to_string()];
    argv.extend(args.iter().map(|s| s.to_string()));
    argv.extend(["-d".into(), dir.display().to_string(), "-o".into(), "data.csv".into(), "-mode".into(), "batch".into()]);
    let code = big(move || {
        ocaml_compat::stdio::capture(true);
        let code = kasim::run(&argv);
        let _ = ocaml_compat::stdio::capture(false);
        Ok(code)
    })?;
    if code != 0 {
        return Err(format!("KaSim exit {code}"));
    }
    Ok(dir)
}

fn ask(e: &mut Engine, r: Request) -> ApiResult {
    e.handle(r)
}

fn load(e: &mut Engine, content: &str) -> R<ProjectStatus> {
    match e.handle(Request::LoadProject { files: vec![ProjectFile { name: "model.ka".into(), content: content.into() }] }) {
        Ok(Response::Project(p)) if p.ok => Ok(p),
        r => Err(format!("{r:?}")),
    }
}

fn contact_map(e: &mut Engine, accuracy: Accuracy) -> R<ContactMap> {
    match ask(e, Request::ContactMap { accuracy }) {
        Ok(Response::ContactMap(m)) => Ok(m),
        r => Err(format!("{r:?}")),
    }
}

fn influence_map(e: &mut Engine, accuracy: Accuracy, local: Option<LocalInfluence>) -> R<InfluenceMap> {
    match ask(e, Request::InfluenceMap { accuracy, local }) {
        Ok(Response::InfluenceMap(m)) => Ok(m),
        r => Err(format!("{r:?}")),
    }
}

fn panels(r: ApiResult) -> R<Vec<TextPanel>> {
    match r {
        Ok(Response::Panels(p)) => Ok(p),
        r => Err(format!("{r:?}")),
    }
}

fn text(r: ApiResult) -> R<String> {
    match r {
        Ok(Response::Text(t)) => Ok(t),
        r => Err(format!("{r:?}")),
    }
}

fn names(r: ApiResult) -> R<Vec<String>> {
    match r {
        Ok(Response::Names(l)) => Ok(l),
        r => Err(format!("{r:?}")),
    }
}

/// A DOT file without its comment header
fn body(dot: &str) -> String {
    dot.lines().filter(|l| !l.starts_with('#')).collect::<Vec<_>>().join("\n")
}

/// The text between `"label = \""`-like markers: the value of `key = "..."`
fn quoted_after<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let i = line.find(key)? + key.len();
    let rest = &line[i..];
    let a = rest.find('"')? + 1;
    let b = rest[a..].find('"')? + a;
    Some(&rest[a..b])
}

/// KaSa's `contact.dot` as sets: the sites (`Agent.site:kind`, the kind
/// from the node's colour) and the bonds (`A.x-B.y`, sorted)
fn dot_contact_map(dot: &str) -> (BTreeSet<String>, BTreeSet<String>) {
    let mut nodes: Vec<(String, String, String)> = Vec::new();
    let mut agents = std::collections::BTreeMap::new();
    let mut cluster = Vec::new();
    let mut bonds = Vec::new();
    for l in dot.lines() {
        let t = l.trim();
        if t.starts_with("subgraph cluster") {
            cluster.clear();
        } else if t.contains('[') && t.contains("label = \"") && !t.contains("plaintext") {
            let id = t.split_whitespace().next().unwrap_or("").to_string();
            let name = quoted_after(t, "label =").unwrap_or("").to_string();
            let kind = if t.contains("color = yellow") {
                "Binding"
            } else if t.contains("color = green") {
                "Internal"
            } else {
                "Counter"
            };
            cluster.push(id.clone());
            nodes.push((id, name, kind.to_string()));
        } else if t.starts_with("label =") {
            let a = quoted_after(t, "label =").unwrap_or("").to_string();
            for id in &cluster {
                agents.insert(id.clone(), a.clone());
            }
        } else if t.contains(" -- ") {
            let mut it = t.split(" -- ");
            let a = it.next().unwrap_or("").to_string();
            let b = it.next().unwrap_or("").split_whitespace().next().unwrap_or("").to_string();
            bonds.push((a, b));
        }
    }
    let site = |id: &str| -> String {
        let n = nodes.iter().find(|(i, _, _)| i == id).map(|(_, n, _)| n.clone()).unwrap_or_default();
        format!("{}.{n}", agents.get(id).cloned().unwrap_or_default())
    };
    let sites = nodes.iter().map(|(id, _, k)| format!("{}:{k}", site(id))).collect();
    let bonds = bonds
        .iter()
        .map(|(a, b)| {
            let (x, y) = (site(a), site(b));
            if x <= y {
                format!("{x}-{y}")
            } else {
                format!("{y}-{x}")
            }
        })
        .collect();
    (sites, bonds)
}

/// The engine's contact map as the same sets
fn gui_contact_map(m: &ContactMap) -> (BTreeSet<String>, BTreeSet<String>) {
    let mut sites = BTreeSet::new();
    for a in &m.agents {
        for s in &a.sites {
            let k = match s.kind {
                SiteKind::Binding => "Binding",
                SiteKind::Internal => "Internal",
                SiteKind::Counter => "Counter",
            };
            sites.insert(format!("{}.{}:{k}", a.name, s.name));
        }
    }
    let name = |(i, j): (usize, usize)| format!("{}.{}", m.agents[i].name, m.agents[i].sites[j].name);
    let bonds = m
        .bonds
        .iter()
        .map(|&(a, b)| {
            let (x, y) = (name(a), name(b));
            if x <= y {
                format!("{x}-{y}")
            } else {
                format!("{y}-{x}")
            }
        })
        .collect();
    (sites, bonds)
}

#[test]
fn contact_map_equals_kasa_cli() -> R<()> {
    big(|| {
        for (name, model) in [("abc", abc()?), ("poly", POLY.to_string())] {
            let mut e = Engine::new();
            load(&mut e, &model)?;
            for (accuracy, args) in [
                (Accuracy::Low, vec!["--no-compute-influence-map"]),
                (Accuracy::High, vec!["--no-compute-influence-map", "--contact-map-accuracy-level", "High"]),
            ] {
                let m = contact_map(&mut e, accuracy)?;
                let (dir, _) = kasa_cli(&model, &args, &format!("cm-{name}"))?;
                let cli = read(&dir.join("contact.dot"))?;
                assert_eq!(body(&m.dot), body(&cli), "{name} {accuracy:?}: the DOT text");
                let (cs, cb) = dot_contact_map(&cli);
                let (gs, gb) = gui_contact_map(&m);
                assert_eq!(gs, cs, "{name} {accuracy:?}: the sites");
                assert_eq!(gb, cb, "{name} {accuracy:?}: the bonds");
                assert!(!gs.is_empty() && !gb.is_empty());
                eprintln!("{name} {accuracy:?}: {} sites, {} bonds == KaSa's contact.dot", gs.len(), gb.len());
                let _ = std::fs::remove_dir_all(&dir);
            }
        }
        // what the contact maps are: abc's C has x1 internal and binding
        let mut e = Engine::new();
        load(&mut e, &abc()?)?;
        let m = contact_map(&mut e, Accuracy::Low)?;
        let c = m.agents.iter().find(|a| a.name == "C").ok_or("no C")?;
        let x1: Vec<SiteKind> = c.sites.iter().filter(|s| s.name == "x1").map(|s| s.kind).collect();
        assert_eq!(x1, [SiteKind::Internal, SiteKind::Binding]);
        let mut states: Vec<_> = c.sites.iter().filter(|s| s.name == "x1").flat_map(|s| s.states.clone()).collect();
        states.sort();
        assert_eq!(states, ["p", "u"], "{:?}", c.sites);
        // High: the reachability analysis drops C(x2) -- A(c)? (it does not
        // in abc: same bonds); POLY's D has no site
        let mut e = Engine::new();
        load(&mut e, POLY)?;
        let m = contact_map(&mut e, Accuracy::Low)?;
        assert!(m.agents.iter().any(|a| a.name == "D" && a.sites.is_empty()));
        Ok(())
    })
}

/// KaSa's `influence.dot` as lists: the nodes (rule or variable, label)
/// in order, the edges (activation or inhibition, from, to, label) in
/// order
type DotIm = (Vec<(bool, String)>, Vec<(bool, String, String, String)>);

fn dot_influence_map(dot: &str) -> DotIm {
    let (mut nodes, mut edges) = (Vec::new(), Vec::new());
    let (mut rule, mut positive) = (true, true);
    for l in dot.lines() {
        let t = l.trim();
        if t.starts_with("node [") {
            rule = t.contains("shape=box");
        } else if t.starts_with("edge [") {
            positive = t.contains("color=green");
        } else if t.starts_with('"') && t.contains("\" -> \"") {
            let (a, rest) = t[1..].split_once("\" -> \"").unwrap_or(("", ""));
            let (b, rest) = rest.split_once('"').unwrap_or(("", ""));
            // ` [label="...", color="green", ...];`
            let label = quoted_after(rest, "label=").or_else(|| quoted_after(rest, "label =")).unwrap_or("").to_string();
            let positive = if rest.contains("color=") { rest.contains("green") } else { positive };
            edges.push((positive, a.to_string(), b.to_string(), label));
        } else if t.starts_with('"') && t.ends_with(';') {
            // `"label" [shape=box ...];` (or `"label";` under `node [...]`)
            let (n, attrs) = t[1..].split_once('"').unwrap_or(("", ""));
            let rule = if attrs.contains("shape=") { attrs.contains("shape=box") } else { rule };
            nodes.push((rule, n.to_string()));
        }
    }
    (nodes, edges)
}

/// The app's influence map as [`DotIm`]. An unlabelled rule is shown as
/// `id:` and its text as the KaSa agent's JSON has it (`A(x[.]), B(x[.])
/// -> ...`); KaSa's DOT prints the same text without the blanks: the
/// labels are compared without them
fn gui_influence_map(m: &InfluenceMap) -> DotIm {
    let label = |i: usize| -> String {
        let n = &m.nodes[i];
        if n.kind == ImNodeKind::Rule && n.label.starts_with(&format!("{}:", n.id)) {
            n.label.chars().filter(|c| *c != ' ').collect()
        } else {
            n.label.clone()
        }
    };
    let nodes = (0..m.nodes.len()).map(|i| (m.nodes[i].kind == ImNodeKind::Rule, label(i))).collect();
    let edges = m.edges.iter().map(|e| (e.positive, label(e.from), label(e.to), e.label.clone())).collect();
    (nodes, edges)
}

#[test]
fn influence_map_equals_kasa_cli() -> R<()> {
    big(|| {
        for (name, model) in [("abc", abc()?), ("poly", POLY.to_string())] {
            let mut e = Engine::new();
            load(&mut e, &model)?;
            for (accuracy, level) in [(Accuracy::Low, "Low"), (Accuracy::Medium, "Medium"), (Accuracy::High, "High")] {
                let m = influence_map(&mut e, accuracy, None)?;
                let args = ["--no-compute-contact-map", "--influence-map-accuracy-level", level];
                let (dir, _) = kasa_cli(&model, &args, &format!("im-{name}"))?;
                let cli = read(&dir.join("influence.dot"))?;
                assert_eq!(body(&m.dot), body(&cli), "{name} {accuracy:?}: the DOT text");
                let (cn, ce) = dot_influence_map(&cli);
                let (gn, ge) = gui_influence_map(&m);
                assert_eq!(gn, cn, "{name} {accuracy:?}: the nodes");
                assert_eq!(ge, ce, "{name} {accuracy:?}: the edges");
                assert!(!ge.is_empty());
                eprintln!("{name} {accuracy:?}: {} nodes, {} influences == KaSa's influence.dot", gn.len(), ge.len());
                // the flattened ids: the nodes in order
                assert!(m.nodes.iter().enumerate().all(|(i, n)| n.flat == i as i64));
                let _ = std::fs::remove_dir_all(&dir);
            }
        }
        Ok(())
    })
}

/// The KaSa agent (`KaSaAgent`'s `kasa_mpi`): `INIT` with the project,
/// then the requests: their `data`
fn kasa_agent(model: &str, requests: &[String]) -> R<Vec<kappa_ds::json::Json>> {
    use kamoha::kfiles::{Catalog, Parsed, ParserEnv};
    use kappa_ds::json::Json;
    let mut c = Catalog::create();
    c.file_create(0, "model.ka", model.to_string())?;
    let ast = match c.parse(&mut ParserEnv::new(), false) {
        Parsed::Ok(ast, _) => (*ast).clone(),
        Parsed::Errors(l) => return Err(format!("{l:?}")),
        Parsed::Exn(e) => return Err(e),
    };
    let mut agent = kasa::kasa_mpi::Agent::new();
    let mut ask = |id: usize, data: &str| -> R<Json> {
        let msg = format!("{{\"id\":{id},\"data\":{data}}}");
        match agent.on_message(msg.as_bytes()) {
            kasa::kasa_mpi::Outcome::Response(Json::Assoc(l)) => {
                let code = l.iter().find(|(k, _)| k == "code").map(|(_, v)| v.clone());
                if code != Some(Json::str("SUCCESS")) {
                    return Err(format!("KaSa agent: {}", Json::Assoc(l).to_compact_string()));
                }
                l.into_iter().find(|(k, _)| k == "data").map(|(_, v)| v).ok_or_else(|| "no data".to_string())
            }
            kasa::kasa_mpi::Outcome::Response(j) => Err(j.to_compact_string()),
            kasa::kasa_mpi::Outcome::Fatal(f) => Err(f),
        }
    };
    ask(0, &format!("[\"INIT\",{}]", kappa_grammar::ast::compil_to_json(&ast).to_compact_string()))?;
    requests.iter().enumerate().map(|(i, r)| ask(i + 1, r)).collect()
}

/// The old UI's navigation (origin, radius, fwd, bwd) == the KaSa agent's
/// local influence map for the same request
#[test]
fn local_influence_map_equals_agent() -> R<()> {
    use kappa_kasa::public_data::InfluenceNode;
    big(|| {
        let model = abc()?;
        let mut e = Engine::new();
        load(&mut e, &model)?;
        let full = influence_map(&mut e, Accuracy::Low, None)?;
        let mut checked = 0;
        for origin in [0_i64, 2, 5, 7] {
            for (fwd, bwd, total) in [(None, None, 1), (Some(1), Some(0), 2), (Some(2), Some(2), 3), (Some(0), Some(1), 1)] {
                let l = LocalInfluence { origin, fwd, bwd, total };
                let m = influence_map(&mut e, Accuracy::Low, Some(l))?;
                let node = &full.nodes[origin as usize];
                let short = match node.kind {
                    ImNodeKind::Rule => InfluenceNode::Rule(node.id),
                    ImNodeKind::Var => InfluenceNode::Var(node.id),
                };
                let j = |o: Option<i64>| o.map(|x| x.to_string()).unwrap_or_else(|| "null".into());
                let req = format!(
                    "[\"INFLUENCE_MAP\",\"low\",{},{},{total},{}]",
                    j(fwd),
                    j(bwd),
                    kappa_kasa::public_data_json::short_influence_node_to_json(&short).to_compact_string()
                );
                let answer = kasa_agent(&model, &[req])?;
                let (_, _, _, _, o, im) =
                    kappa_kasa::public_data_json::local_influence_map_of_json(&answer[0]).map_err(|e| format!("{e:?}"))?;
                let key = |n: &InfluenceNode<kappa_kasa::public_data::Rule, kappa_kasa::public_data::Var>| match n {
                    InfluenceNode::Rule(r) => (true, r.rule_id),
                    InfluenceNode::Var(v) => (false, v.var_id),
                };
                let agent_nodes: Vec<(bool, i64)> = im.nodes.iter().map(key).collect();
                let gui_nodes: Vec<(bool, i64)> = m.nodes.iter().map(|n| (n.kind == ImNodeKind::Rule, n.id)).collect();
                assert_eq!(gui_nodes, agent_nodes, "origin {origin} {fwd:?} {bwd:?} {total}: nodes");
                let mut agent_edges = Vec::new();
                for (positive, half) in [(true, &im.positive), (false, &im.negative)] {
                    for (s, t) in half.bindings() {
                        for (d, _) in t.bindings() {
                            let k = |x: &InfluenceNode<i64, i64>| match x {
                                InfluenceNode::Rule(i) => (true, *i),
                                InfluenceNode::Var(i) => (false, *i),
                            };
                            agent_edges.push((positive, k(&s), k(&d)));
                        }
                    }
                }
                let gui_edges: Vec<_> = m.edges.iter().map(|x| (x.positive, gui_nodes[x.from], gui_nodes[x.to])).collect();
                assert_eq!(gui_edges, agent_edges, "origin {origin} {fwd:?} {bwd:?} {total}: edges");
                assert_eq!(o.as_ref().map(key), Some((node.kind == ImNodeKind::Rule, node.id)));
                assert_eq!(m.origin.map(|i| m.nodes[i].flat), Some(origin));
                checked += 1;
            }
        }
        eprintln!("{checked} local influence maps == the KaSa agent's");
        Ok(())
    })
}

#[test]
fn polymers_equal_kasa_cli() -> R<()> {
    big(|| {
        for (name, model, bounded) in [("abc", abc()?, true), ("poly", POLY.to_string(), false)] {
            let mut e = Engine::new();
            load(&mut e, &model)?;
            let p = panels(ask(&mut e, Request::Polymers { accuracy_cm: Accuracy::High, accuracy_scc: Accuracy::High }))?;
            let lines = &p.first().ok_or("no panel")?.lines;
            let args = [
                "--no-compute-contact-map",
                "--no-compute-influence-map",
                "--compute-potential-cycles",
                "--contact-map-accuracy-level",
                "High",
                "--polymer-detection-accuracy-level",
                "High",
            ];
            let (dir, out) = kasa_cli(&model, &args, &format!("poly-{name}"))?;
            // the CLI's "   (A,r)--(A,l); " lines after "Potential polymerization:"
            let cli: Vec<String> = out
                .lines()
                .skip_while(|l| !l.contains("Potential polymerization:"))
                .skip(1)
                .filter_map(|l| {
                    let t = l.trim().trim_end_matches(';').trim();
                    let (a, b) = t.split_once("--")?;
                    let p = |x: &str| -> Option<(String, String)> {
                        let (ag, s) = x.trim_start_matches('(').trim_end_matches(')').split_once(',')?;
                        Some((ag.to_string(), s.to_string()))
                    };
                    let ((a1, s1), (a2, s2)) = (p(a)?, p(b)?);
                    Some(format!("{a1}({s1}[1]),{a2}({s2}[1])"))
                })
                .collect();
            let gui: Vec<String> = lines.iter().filter(|l| l.contains("[1]")).cloned().collect();
            assert!(out.contains("Potential polymerization:"), "{name}: {out}");
            assert_eq!(gui, cli, "{name}: the polymers");
            assert_eq!(gui.is_empty(), bounded, "{name}: {lines:?}");
            if bounded {
                assert_eq!(lines, &["The size of biomolecular compounds is uniformly bounded."]);
            } else {
                assert_eq!(lines[0], "The following bonds may form arbitrary long chains of agents:");
            }
            eprintln!("{name}: {} polymer bonds == KaSa's", gui.len());
            let _ = std::fs::remove_dir_all(&dir);
        }
        Ok(())
    })
}

#[test]
fn constraints_equal_kasa_cli() -> R<()> {
    big(|| {
        for (name, model) in [("abc", abc()?), ("poly", POLY.to_string())] {
            let mut e = Engine::new();
            load(&mut e, &model)?;
            let p = panels(ask(&mut e, Request::Constraints))?;
            let lemmas: usize = p
                .iter()
                .filter(|p| !p.title.starts_with("Conditions for"))
                .map(|p| p.lines.len())
                .sum();
            let args = [
                "--no-compute-contact-map",
                "--no-compute-influence-map",
                "--backdoor-dump-nbr-constraints",
                "--backdoor-directory",
                "{dir}",
                "--backdoor-file",
                "count",
            ];
            let (dir, _) = kasa_cli(&model, &args, &format!("cons-{name}"))?;
            // `open_append "count" ".tex"`
            let n = find(&dir, "count", "")?;
            assert_eq!(n.trim(), lemmas.to_string(), "{name}: the number of refinement lemmas ({p:?})");
            assert!(lemmas > 0);
            eprintln!("{name}: {} domains, {lemmas} lemmas == KaSa's count", p.len());
            let _ = std::fs::remove_dir_all(&dir);
        }
        // the old UI's texts: abc's A(x) bound to B whenever A(c) is free
        // or not, its views
        let mut e = Engine::new();
        load(&mut e, &abc()?)?;
        let p = panels(ask(&mut e, Request::Constraints))?;
        let all: Vec<&String> = p.iter().flat_map(|p| p.lines.iter()).collect();
        assert!(all.iter().all(|l| l.contains("  =>  ")), "{all:?}");
        assert!(all.iter().any(|l| l.starts_with("C(x1{p}") || l.starts_with("A(c[.]") || l.starts_with("A(")), "{all:?}");
        Ok(())
    })
}

/// abc.ka with a snapshot at T > 10 (kappa, json, dot) and a flux map
/// from T > 5 to T > 15 (json, html, dot)
fn abc_outputs() -> R<String> {
    Ok(format!(
        "{}\n%mod: [T] > 10 do $SNAPSHOT \"snap.ka\";\n%mod: [T] > 10 do $SNAPSHOT \"snap.json\";\n\
         %mod: [T] > 10 do $SNAPSHOT \"snap.dot\";\n\
         %mod: [T] > 5 do ($DIN \"flux.json\" [true]; $DIN \"flux.html\" [true]; $DIN \"flux.dot\" [true]);\n\
         %mod: [T] > 15 do ($DIN \"flux.json\" [false]; $DIN \"flux.html\" [false]; $DIN \"flux.dot\" [false]);\n",
        abc()?
    ))
}

/// The file of `dir` whose name starts with `prefix` and ends with `ext`
fn find(dir: &Path, prefix: &str, ext: &str) -> R<String> {
    let rd = std::fs::read_dir(dir).map_err(|e| e.to_string())?;
    for e in rd.flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        if n.starts_with(prefix) && n.ends_with(ext) {
            return read(&e.path());
        }
    }
    Err(format!("no {prefix}*{ext} in {}", dir.display()))
}

/// Lines without KaSim's run-specific `uuid`
fn no_uuid(s: &str) -> String {
    s.lines().filter(|l| !l.contains("uuid")).collect::<Vec<_>>().join("\n")
}

#[test]
fn snapshots_and_flux_maps_equal_kasim_cli() -> R<()> {
    big(|| {
        let model = abc_outputs()?;
        let mut e = Engine::new();
        load(&mut e, &model)?;
        let p = SimulationParameter { plot_period: 1.0, pause_condition: "[T] > 20".into(), seed: Some(1), store_trace: false };
        match ask(&mut e, Request::RunToPause(p)) {
            Ok(Response::Ran { .. }) => {}
            r => return Err(format!("{r:?}")),
        }
        let dir = kasim_cli(&model, &["-seed", "1", "-l", "20"], "outputs")?;
        let snaps = names(ask(&mut e, Request::Snapshots))?;
        assert_eq!(snaps.len(), 3, "{snaps:?}");
        for (n, format, ext) in
            [("snap", SnapshotFormat::Kappa, ".ka"), ("snap", SnapshotFormat::Json, ".json"), ("snap", SnapshotFormat::Dot, ".dot")]
        {
            let name = snaps.iter().find(|s| s.ends_with(ext)).ok_or(format!("no {ext} snapshot in {snaps:?}"))?;
            let gui = text(ask(&mut e, Request::ExportSnapshot { name: name.clone(), format }))?;
            let cli = find(&dir, n, ext)?;
            if format == SnapshotFormat::Dot {
                // the colours of the agents come from KaSim's colour store
                // (the session's random state): compare the graph
                let strip = |s: &str| -> String {
                    no_uuid(s)
                        .lines()
                        .map(|l| match l.find("color") {
                            Some(i) => l[..i].to_string(),
                            None => l.to_string(),
                        })
                        .collect::<Vec<_>>()
                        .join("\n")
                };
                assert_eq!(strip(&gui), strip(&cli), "snapshot {name}");
            } else {
                assert_eq!(no_uuid(&gui).trim_end(), no_uuid(&cli).trim_end(), "snapshot {name}");
            }
            eprintln!("snapshot {name} ({format:?}) == KaSim's {n}*{ext}");
        }
        // the view: species, counts, the whole text
        let ka = snaps.iter().find(|s| s.ends_with(".ka")).ok_or("no .ka")?;
        let v = match ask(&mut e, Request::Snapshot { name: ka.clone() }) {
            Ok(Response::Snapshot(v)) => v,
            r => return Err(format!("{r:?}")),
        };
        let n_agents: i64 = v.species.iter().map(|s| s.count * s.agents.len() as i64).sum();
        // 1000 A, 1000 B, 10000 C
        assert_eq!(n_agents, 12000);
        for s in &v.species {
            assert!(v.kappa.contains(&s.kappa), "{} not in the snapshot", s.kappa);
            // each bond is written twice, `[n]`
            let ends = s.kappa.split('[').skip(1).filter(|t| t.split(']').next().is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))).count();
            assert_eq!(2 * s.bonds.len(), ends, "{}", s.kappa);
        }
        assert!(v.time > 10.0);
        let dins = names(ask(&mut e, Request::Dins))?;
        // three files, each written at T > 5 and at T > 15: a name once
        assert_eq!(dins.len(), 3, "{dins:?}");
        for (format, ext) in [(DinFormat::Json, ".json"), (DinFormat::Html, ".html"), (DinFormat::Dot, ".dot")] {
            let name = dins.iter().find(|s| s.ends_with(ext)).ok_or(format!("no {ext} flux map in {dins:?}"))?;
            let gui = text(ask(&mut e, Request::ExportDin { name: name.clone(), format }))?;
            let cli = read(&dir.join(format!("flux{ext}")))?;
            assert_eq!(no_uuid(&gui).trim_end(), no_uuid(&cli).trim_end(), "flux map {name}");
            eprintln!("flux map {name} ({format:?}) == KaSim's flux{ext}");
        }
        let d = match ask(&mut e, Request::Din { name: dins[0].clone() }) {
            Ok(Response::Din(d)) => d,
            r => return Err(format!("{r:?}")),
        };
        assert_eq!(d.rules.len(), d.fluxs.len());
        assert!(d.start > 5.0 && d.end > 15.0 && d.hits.iter().sum::<i64>() > 0, "{d:?}");
        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    })
}
