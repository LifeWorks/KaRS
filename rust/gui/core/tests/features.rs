//! The GUI engine's Phase 15b features against the agents, the KaSim
//! command line and the old UI's recorded outputs (tests/playwright/refs
//! of the repository, copied into tests/refs; the old Playwright
//! "outputs" scenario's texts):
//! - KaSa warnings in the error list == the KaSa agent's dead rules and
//!   dead agents (and the old "editor" scenario's messages);
//! - a simulation goes on across edits (the KaSim agent's `SimulationLoad`
//!   keeps the simulation);
//! - plot exports csv/tsv/json == the old UI's exports of the same run;
//! - an intervention == the KaSim CLI run of the model with the logged
//!   `%mod: [E] = n do ...` line; the outputs zip's `inputs.ka` replays;
//! - `$PRINT` files and the log == the old UI's "outputs" scenario;
//! - the outputs zip == the KaSim agent's (`SimulationOutputsZip`);
//! - the stored trace == the KaSim CLI's `-trace` file.

use kamoha::kfiles::{Catalog, Parsed, ParserEnv};
use kappa_ds::nbr::Nbr;
use kappa_gui_api::{
    ApiResult, Plot, PlotFormat, PlotLimit, ProjectFile, ProjectStatus, Request, Response, Severity, SimulationParameter,
};
use kappa_gui_core::{range_of_loc, Engine, EngineHandle, ENGINE_STACK};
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

fn reference(name: &str) -> R<String> {
    read(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/refs").join(name))
}

fn ask(e: &mut Engine, r: Request) -> R<Response> {
    e.handle(r).map_err(|e| e.to_string())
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

fn text(r: ApiResult) -> R<String> {
    match r {
        Ok(Response::Text(s) | Response::Log(s) | Response::Intervention(s)) => Ok(s),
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

/// KaSim (the CLI, in this process on a big-stack thread as its `main`
/// runs) on the model text `model` with `args` in a fresh directory: the
/// directory
fn kasim_cli_dir(model: &str, args: &[&str], tag: &str) -> R<PathBuf> {
    let dir = scratch(tag)?;
    let m = dir.join("model.ka");
    std::fs::write(&m, model).map_err(|e| e.to_string())?;
    let mut argv: Vec<String> = vec!["KaSim".into(), "-i".into(), m.display().to_string()];
    // `{dir}` in an argument: the directory
    argv.extend(args.iter().map(|s| s.replace("{dir}", &dir.display().to_string())));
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
    Ok(dir)
}

/// The CLI's plot file's lines (legend and values)
fn kasim_cli(model: &str, args: &[&str], tag: &str) -> R<Vec<Vec<String>>> {
    let dir = kasim_cli_dir(model, args, tag)?;
    let text = read(&dir.join("data.csv"))?;
    let _ = std::fs::remove_dir_all(&dir);
    Ok(text
        .lines()
        .filter(|l| !l.starts_with('#'))
        .map(|l| l.split(',').map(|c| c.trim().trim_matches('"').to_string()).collect())
        .collect())
}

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

/// The project's AST, as the engine parses it (KaMoHa)
fn compil(name: &str, text: &str) -> R<kappa_grammar::ast::ParsingCompil> {
    let mut c = Catalog::create();
    c.file_create(0, name, text.to_string())?;
    match c.parse(&mut ParserEnv::new(), false) {
        Parsed::Ok(ast, _) => Ok((*ast).clone()),
        Parsed::Errors(l) => Err(format!("{l:?}")),
        Parsed::Exn(e) => Err(e),
    }
}

// ---------------------------------------------------------------------
// KaSa warnings
// ---------------------------------------------------------------------

/// The KaSa agent (`KaSaAgent`'s `kasa_mpi`): `INIT` with the AST, then
/// `DEAD_RULES` and `DEAD_AGENTS`; the warnings the old UI's editor makes
/// of the answers: (text, line)
fn kasa_agent_warnings(name: &str, text: &str) -> R<Vec<(String, Option<i64>)>> {
    use kappa_ds::json::Json;
    let ast = compil(name, text)?;
    let mut agent = kasa::kasa_mpi::Agent::new();
    let mut ask = |id: i64, data: String| -> R<Json> {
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
    ask(1, format!("[\"INIT\",{}]", kappa_grammar::ast::compil_to_json(&ast).to_compact_string()))?;
    let rules = kappa_kasa::public_data_json::dead_rules_of_json(&ask(2, "\"DEAD_RULES\"".into())?)
        .map_err(|e| format!("{e:?}"))?;
    let agents = kappa_kasa::public_data_json::json_to_dead_agents(&ask(3, "\"DEAD_AGENTS\"".into())?)
        .map_err(|e| format!("{e:?}"))?;
    let mut out = Vec::new();
    for r in rules.iter().filter(|r| !r.rule_hidden) {
        let s = if !r.rule_label.is_empty() {
            format!(" '{}'", r.rule_label)
        } else if !r.rule_ast.is_empty() {
            r.rule_ast.clone()
        } else {
            r.rule_id.to_string()
        };
        out.push((format!("Dead rule {s}"), range_of_loc(&r.rule_position).map(|r| r.from_line)));
    }
    for a in &agents {
        let s = if a.agent_ast.is_empty() { a.agent_id.to_string() } else { a.agent_ast.clone() };
        for (p, _) in &a.agent_position {
            out.push((format!("Dead agent {s}"), range_of_loc(p).map(|r| r.from_line)));
        }
    }
    Ok(out)
}

fn engine_warnings(p: &ProjectStatus) -> Vec<(String, Option<i64>)> {
    p.diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Warning)
        .map(|d| (d.text.clone(), d.range.as_ref().map(|r| r.from_line)))
        .collect()
}

/// The old UI's Playwright "editor" scenario: abc.ka plus a dead agent,
/// then its initial state, then a dead rule; each step's warnings are the
/// KaSa agent's
#[test]
fn kasa_warnings_equal_agent() -> R<()> {
    let abc = abc()?;
    let steps: [(&str, &[&str]); 4] = [
        ("", &[]),
        ("\n%agent: D(a{u p})", &["Dead agent D"]),
        ("\n%agent: D(a{u p})\n%init: 10 D()", &[]),
        ("\n%agent: D(a{u p})\n%init: 10 D()\n'd' D(a{p}) -> D(a{u}) @ 1", &["Dead rule  'd'"]),
    ];
    let mut e = Engine::new();
    for (extra, expected) in steps {
        let text = format!("{abc}{extra}\n");
        let p = load(&mut e, "model.ka", &text)?;
        assert!(p.ok, "{p:?}");
        let mine = engine_warnings(&p);
        assert_eq!(mine.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>(), expected, "{extra:?}");
        assert!(mine.iter().all(|(_, l)| l.is_some()), "{mine:?}");
        assert_eq!(mine, kasa_agent_warnings("model.ka", &text)?, "{extra:?}");
    }
    // a model with several dead rules and agents, unlabelled rules included
    let text = "%agent: A(x{u p})\n%agent: B(y)\n%agent: C()\n%init: 10 A(x{u})\n\
                'r1' A(x{p}) -> A(x{u}) @ 1\nA(x{u}), B(y[.]) -> A(x{p}), B(y[.]) @ 1\n'r3' C() -> . @ 0.1\n";
    let p = load(&mut e, "m.ka", text)?;
    assert!(p.ok, "{p:?}");
    let agent = kasa_agent_warnings("m.ka", text)?;
    assert!(agent.len() >= 3, "{agent:?}");
    assert_eq!(engine_warnings(&p), agent);
    // no warning on a model that does not compile: the compile error only
    let p = load(&mut e, "m.ka", "%agent: A(x)\n%init: 10 B()\n")?;
    assert!(!p.ok && p.diagnostics.iter().all(|d| d.severity == Severity::Error), "{p:?}");
    Ok(())
}

// ---------------------------------------------------------------------
// The simulation across edits
// ---------------------------------------------------------------------

/// Edit the model while a simulation is paused or running: the simulation
/// goes on with its model (its plot is the CLI's run of the original
/// model); the next simulation after stop is the new model's
#[test]
fn simulation_kept_across_edits() -> R<()> {
    let abc = abc()?;
    let cli = kasim_cli(&abc, &["-seed", "1", "-l", "100", "-p", "1"], "edit-cli")?;
    let mut e = Engine::new();
    load(&mut e, "abc.ka", &abc)?;
    ask(&mut e, Request::RunToPause(param(1, "[T] > 30")))?;
    // a syntax error, then another model with one more observable
    let p = load(&mut e, "abc.ka", &format!("{abc}\n%obs: 'A' |A(\n"))?;
    assert!(!p.ok);
    match ask(&mut e, Request::Progress)? {
        Response::Progress(p) => assert!(p.time > 30. && !p.is_running && p.outputs.plot == 31, "{p:?}"),
        r => return Err(format!("{r:?}")),
    }
    let p = load(&mut e, "abc.ka", &format!("{abc}\n%obs: 'A' |A()|\n"))?;
    assert!(p.ok && p.observables.len() == 5, "{p:?}");
    // a new simulation cannot start while one exists
    assert!(e.handle(Request::Start(param(1, "[T] > 1"))).is_err());
    ask(&mut e, Request::Continue { pause_condition: "[T] > 100".into() })?;
    e.run_until_paused();
    let p = plot(e.handle(Request::Plot(PlotLimit::default())))?;
    assert_eq!(compare(&cli, &p, 100.5)?, 101);
    // stop: the next simulation is the new model's
    ask(&mut e, Request::Stop)?;
    ask(&mut e, Request::RunToPause(param(1, "[T] > 10")))?;
    let p = plot(e.handle(Request::Plot(PlotLimit::default())))?;
    assert_eq!(p.legend, ["[T]", "AB", "Cuu", "Cpu", "Cpp", "A"]);
    Ok(())
}

/// The same through the engine thread, the edit made while the
/// simulation runs in the background
#[test]
fn simulation_kept_across_edits_while_running() -> R<()> {
    let abc = abc()?;
    let h = EngineHandle::spawn().map_err(|e| e.to_string())?;
    let askh = |r: Request| h.call(r).map_err(|e| e.to_string());
    askh(Request::LoadProject { files: files("abc.ka", &abc) })?;
    askh(Request::Start(param(1, "[T] > 100")))?;
    match askh(Request::LoadProject { files: files("abc.ka", "%agent: A()\n%init: 1 A()\n") })? {
        Response::Project(p) => assert!(p.ok, "{p:?}"),
        r => return Err(format!("{r:?}")),
    }
    let t0 = std::time::Instant::now();
    loop {
        match askh(Request::Progress)? {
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
    let cli = kasim_cli(&abc, &["-seed", "1", "-l", "100", "-p", "1"], "edit-run-cli")?;
    assert_eq!(compare(&cli, &p, 100.5)?, 101);
    Ok(())
}

// ---------------------------------------------------------------------
// Plot exports
// ---------------------------------------------------------------------

/// abc.ka, seed 1, paused at T > 100: the csv, tsv and json exports are
/// byte for byte the old UI's (tests/playwright/refs/plot.*, made by the
/// old Playwright "Simulation, plot" scenario on the same run)
#[test]
fn plot_exports_equal_old_ui() -> R<()> {
    let mut e = Engine::new();
    load(&mut e, "abc.ka", &abc()?)?;
    ask(&mut e, Request::RunToPause(param(1, "[T] > 100")))?;
    for (format, name) in [(PlotFormat::Csv, "plot.csv"), (PlotFormat::Tsv, "plot.tsv"), (PlotFormat::Json, "plot.json")] {
        let mine = text(e.handle(Request::ExportPlot { format }))?;
        assert!(mine == reference(name)?, "{name}: {}", mine.chars().take(400).collect::<String>());
    }
    // the json export is the plot (newest line first)
    let p = plot(e.handle(Request::Plot(PlotLimit::default())))?;
    let j: serde_json::Value = serde_json::from_str(&text(e.handle(Request::ExportPlot { format: PlotFormat::Json }))?)
        .map_err(|e| e.to_string())?;
    let series = j["series"].as_array().ok_or("no series")?;
    assert_eq!(series.len(), p.series.len());
    assert_eq!(series[0][0].as_f64(), p.series.last().and_then(|l| l[0]));
    Ok(())
}

// ---------------------------------------------------------------------
// Interventions
// ---------------------------------------------------------------------

/// The `%mod` lines the agent logged for the interventions
fn logged_mods(log: &str) -> Vec<String> {
    log.lines().filter(|l| l.starts_with("%mod: [E] = ")).map(str::to_string).collect()
}

/// Pause at T > 30, intervene (`$ADD`, a variable change), continue to
/// T > 100: the plot is the KaSim CLI's on the model with the `%mod: [E]
/// = n do ...;` lines the agent logged (and differs from the run without
/// them after the intervention)
#[test]
fn intervention_equals_cli_mod() -> R<()> {
    let abc = abc()?;
    let mut e = Engine::new();
    load(&mut e, "abc.ka", &abc)?;
    ask(&mut e, Request::RunToPause(param(1, "[T] > 30")))?;
    // refused while running is checked in intervention_refused_while_running
    let out = text(e.handle(Request::Intervention { text: "$ADD 500 B()".into() }))?;
    assert_eq!(out, "");
    text(e.handle(Request::Intervention { text: "$UPDATE 'off_rate' 0.5".into() }))?;
    ask(&mut e, Request::Continue { pause_condition: "[T] > 100".into() })?;
    e.run_until_paused();
    let p = plot(e.handle(Request::Plot(PlotLimit::default())))?;
    let mods = logged_mods(&text(e.handle(Request::Log))?);
    assert_eq!(mods.len(), 2, "{mods:?}");
    let model = format!("{abc}\n{}\n", mods.join("\n"));
    let cli = kasim_cli(&model, &["-seed", "1", "-l", "100", "-p", "1"], "mod-cli")?;
    assert_eq!(compare(&cli, &p, 100.5)?, 101);
    // without the interventions: the same until T = 30, not after
    let plain = kasim_cli(&abc, &["-seed", "1", "-l", "100", "-p", "1"], "mod-plain")?;
    assert_eq!(compare(&plain, &p, 30.5)?, 31);
    assert!(compare(&plain, &p, 100.5).is_err());
    // a bad intervention is an error with a message, the simulation goes on
    let err = e.handle(Request::Intervention { text: "$ADD 1 Z()".into() }).err().ok_or("accepted $ADD of Z")?;
    assert!(!err.messages.is_empty());
    let err = e.handle(Request::Intervention { text: "$ADD".into() }).err().ok_or("accepted a syntax error")?;
    assert!(!err.messages.is_empty());
    match ask(&mut e, Request::Progress)? {
        Response::Progress(p) => assert!(p.time > 100.),
        r => return Err(format!("{r:?}")),
    }
    Ok(())
}

/// The outputs zip's `inputs.ka` (the model as compiled, then the logged
/// interventions) replays the run with the KaSim CLI
#[test]
fn outputs_zip_inputs_replay() -> R<()> {
    let abc = abc()?;
    let mut e = Engine::new();
    load(&mut e, "abc.ka", &abc)?;
    ask(&mut e, Request::RunToPause(param(1, "[T] > 30")))?;
    text(e.handle(Request::Intervention { text: "$ADD 500 B()".into() }))?;
    ask(&mut e, Request::Continue { pause_condition: "[T] > 100".into() })?;
    e.run_until_paused();
    let p = plot(e.handle(Request::Plot(PlotLimit::default())))?;
    let entries = unzip(&zip_of(&mut e)?)?;
    let inputs = entries.iter().find(|(n, _)| n == "simulation_outputs/inputs.ka").ok_or("no inputs.ka")?;
    let inputs = String::from_utf8(inputs.1.clone()).map_err(|e| e.to_string())?;
    assert!(inputs.contains("%mod: [E] = "), "{inputs}");
    let cli = kasim_cli(&inputs, &["-seed", "1", "-l", "100", "-p", "1"], "inputs-cli")?;
    assert_eq!(compare(&cli, &p, 100.5)?, 101);
    Ok(())
}

#[test]
fn intervention_refused_while_running() -> R<()> {
    let h = EngineHandle::spawn().map_err(|e| e.to_string())?;
    h.call(Request::LoadProject { files: files("abc.ka", &abc()?) }).map_err(|e| e.to_string())?;
    // no simulation
    assert!(h.call(Request::Intervention { text: "$ADD 1 A()".into() }).is_err());
    h.call(Request::Start(param(1, "[false]"))).map_err(|e| e.to_string())?;
    std::thread::sleep(std::time::Duration::from_millis(50));
    let err = h.call(Request::Intervention { text: "$ADD 1 A()".into() }).err().ok_or("accepted while running")?;
    assert!(err.to_string().contains("process not paused"), "{err}");
    h.call(Request::Pause).map_err(|e| e.to_string())?;
    assert!(text(h.call(Request::Intervention { text: "$ADD 1 A()".into() })).is_ok());
    h.call(Request::Stop).map_err(|e| e.to_string())?;
    Ok(())
}

// ---------------------------------------------------------------------
// $PRINT files, log, outputs zip
// ---------------------------------------------------------------------

const PRINT_TIME: &str = "$PRINT \"time: \".[T] > \"time.txt\"";
const PRINT_AB: &str = "$PRINT 'AB' > \"ab.txt\"";

/// The old Playwright "outputs" scenario: abc.ka, seed 1, pause at
/// T > 30, two `$PRINT` interventions, continue to T > 60, the same two
fn outputs_scenario(e: &mut Engine) -> R<()> {
    load(e, "abc.ka", &abc()?)?;
    ask(e, Request::RunToPause(param(1, "[T] > 30")))?;
    text(e.handle(Request::Intervention { text: PRINT_TIME.into() }))?;
    text(e.handle(Request::Intervention { text: PRINT_AB.into() }))?;
    ask(e, Request::Continue { pause_condition: "[T] > 60".into() })?;
    e.run_until_paused();
    text(e.handle(Request::Intervention { text: PRINT_TIME.into() }))?;
    text(e.handle(Request::Intervention { text: PRINT_AB.into() }))?;
    Ok(())
}

/// The files and the log the old UI shows for that scenario
/// (procedure.spec.ts, "outputs": the `#log div` and outputs texts)
#[test]
fn outputs_and_log_equal_old_ui() -> R<()> {
    let mut e = Engine::new();
    outputs_scenario(&mut e)?;
    match ask(&mut e, Request::FileCatalog)? {
        Response::Files(l) => assert_eq!(l, ["ab.txt", "time.txt"]),
        r => return Err(format!("{r:?}")),
    }
    let lines = |e: &mut Engine, name: &str| match e.handle(Request::FileLines { name: name.into() }) {
        Ok(Response::Lines(l)) => Ok(l),
        r => Err(format!("{r:?}")),
    };
    assert_eq!(lines(&mut e, "time.txt")?, ["time: 30.0032078729", "time: 60.0017502316"]);
    assert_eq!(lines(&mut e, "ab.txt")?, ["394", "393"]);
    assert!(e.handle(Request::FileLines { name: "nope.txt".into() }).is_err());
    // the log as the old page shows it: its text without the line breaks,
    // white space collapsed (Playwright's toHaveText)
    let old = " + Building initial simulation conditions...\t -variable declarations\t -rules\t -interventions\t -observables\t -update_domain construction\t 21 (sub)observables 37 navigation steps\t -initial conditionsUser-set seed used for simulation: 1%mod: [E] = 14599 do $PRINTF (\"time: \".[T]) > \"time.txt\";%mod: [E] = 14599 do $PRINTF (AB) > \"ab.txt\";%mod: [E] = 28929 do $PRINTF (\"time: \".[T]) > \"time.txt\";%mod: [E] = 28929 do $PRINTF (AB) > \"ab.txt\";";
    let squash = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let log = text(e.handle(Request::Log))?;
    assert_eq!(squash(&log.replace('\n', "")), squash(old), "{log}");
    Ok(())
}

/// The entries of an uncompressed zip (`Fakezip`): (name, data), from its
/// central directory
fn unzip(z: &[u8]) -> R<Vec<(String, Vec<u8>)>> {
    let u16_at = |i: usize| -> R<usize> {
        z.get(i..i + 2).map(|b| usize::from(u16::from_le_bytes([b[0], b[1]]))).ok_or_else(|| "truncated zip".to_string())
    };
    let u32_at = |i: usize| -> R<usize> {
        z.get(i..i + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize).ok_or_else(|| "truncated zip".to_string())
    };
    let eocd = z.len().checked_sub(22).ok_or("short zip")?;
    if u32_at(eocd)? != 0x0605_4b50 {
        return Err("no end of central directory".into());
    }
    let n = u16_at(eocd + 10)?;
    let mut at = u32_at(eocd + 16)?;
    let mut out = Vec::new();
    for _ in 0..n {
        if u32_at(at)? != 0x0201_4b50 {
            return Err("bad central directory".into());
        }
        let size = u32_at(at + 20)?;
        let name_len = u16_at(at + 28)?;
        let offset = u32_at(at + 42)?;
        let name = String::from_utf8_lossy(z.get(at + 46..at + 46 + name_len).ok_or("truncated")?).into_owned();
        let local_name_len = u16_at(offset + 26)?;
        let start = offset + 30 + local_name_len;
        out.push((name, z.get(start..start + size).ok_or("truncated entry")?.to_vec()));
        at += 46 + name_len;
    }
    Ok(out)
}

fn base64_decode(s: &str) -> R<Vec<u8>> {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = Vec::new();
    let mut acc = 0u32;
    let mut bits = 0;
    for c in s.bytes().filter(|c| *c != b'=') {
        let v = A.iter().position(|x| *x == c).ok_or("bad base64")? as u32;
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Ok(out)
}

fn zip_of(e: &mut Engine) -> R<Vec<u8>> {
    match e.handle(Request::OutputsZip) {
        Ok(Response::Zip { base64 }) => base64_decode(&base64),
        r => Err(format!("{r:?}")),
    }
}

/// The KaSim agent (`KaSimAgent`'s `Kasim_mpi.on_message`): the answer's
/// `data` (`["Ok", value, code]`): the value
fn agent_ask(m: &mut kasim::agent::Manager, id: i64, data: &str) -> R<serde_json::Value> {
    let msg = format!("{{\"id\":{id},\"data\":{data}}}");
    match m.on_message(msg.as_bytes()) {
        kasim::agent::Outcome::Response(s) => {
            let v: serde_json::Value = serde_json::from_str(&s).map_err(|e| format!("{e}: {s}"))?;
            if v["data"][0] != "Ok" {
                return Err(s);
            }
            Ok(v["data"][1].clone())
        }
        kasim::agent::Outcome::Fatal(f) => Err(f),
    }
}

fn agent_run(m: &mut kasim::agent::Manager) {
    while m.has_tasks() {
        m.run_tasks();
    }
}

fn jstring(s: &str) -> String {
    serde_json::Value::String(s.to_string()).to_string()
}

/// The outputs zip of the "outputs" scenario plus snapshots (the three
/// formats; `s.ka` is stored as `s`, as the agent stores it) is the KaSim
/// agent's for the same messages, entry by entry
/// (the zip's dates aside): inputs.ka, log.txt, data.csv, the `$PRINT`
/// files, abc.ka's flux maps (html and json), the snapshots
#[test]
fn outputs_zip_equals_agent() -> R<()> {
    let snaps = ["$SNAPSHOT \"s.ka\"", "$SNAPSHOT \"s.json\"", "$SNAPSHOT \"s.dot\""];
    let mut e = Engine::new();
    outputs_scenario(&mut e)?;
    for s in snaps {
        text(e.handle(Request::Intervention { text: s.into() }))?;
    }
    let mine = unzip(&zip_of(&mut e)?)?;

    let abc = abc()?;
    let mut m = kasim::agent::Manager::new();
    let ast = kappa_grammar::ast::compil_to_json(&compil("abc.ka", &abc)?).to_compact_string();
    let sharing = kappa_terms::pattern::SharingLevel::CompatiblePatterns.to_json().to_compact_string();
    agent_ask(
        &mut m,
        1,
        &format!("[\"SimulationLoad\",{{\"pattern_sharing\":{sharing},\"ast\":{ast},\"variable_overwritten\":[]}}]"),
    )?;
    agent_ask(
        &mut m,
        2,
        "[\"SimulationStart\",{\"plot_period\":1,\"pause_condition\":\"[T] > 30\",\"seed\":1,\"store_trace\":false}]",
    )?;
    agent_run(&mut m);
    let mut id = 3;
    let mut intervene = |m: &mut kasim::agent::Manager, s: &str| -> R<()> {
        id += 1;
        agent_ask(m, id, &format!("[\"SimulationIntervention\",{}]", jstring(s))).map(|_| ())
    };
    intervene(&mut m, PRINT_TIME)?;
    intervene(&mut m, PRINT_AB)?;
    agent_ask(&mut m, 100, "[\"SimulationContinue\",\"[T] > 60\"]")?;
    agent_run(&mut m);
    intervene(&mut m, PRINT_TIME)?;
    intervene(&mut m, PRINT_AB)?;
    for s in snaps {
        intervene(&mut m, s)?;
    }
    let z = agent_ask(&mut m, 200, "\"SimulationOutputsZip\"")?;
    let b64 = z[1].as_str().or_else(|| z.as_str()).ok_or_else(|| format!("zip answer {z}"))?;
    let theirs = unzip(&base64_decode(b64)?)?;

    let names = |l: &[(String, Vec<u8>)]| l.iter().map(|(n, _)| n.clone()).collect::<Vec<_>>();
    assert_eq!(names(&mine), names(&theirs));
    for n in ["inputs.ka", "log.txt", "data.csv", "ab.txt", "time.txt", "flux.html", "flux.json", "s", "s.json", "s.dot"] {
        let n = format!("simulation_outputs/{n}");
        assert!(names(&mine).contains(&n), "{n} not in {:?}", names(&mine));
    }
    for ((n, a), (_, b)) in mine.iter().zip(&theirs) {
        assert!(a == b, "{n} differs:\n{}\n---\n{}", String::from_utf8_lossy(a), String::from_utf8_lossy(b));
    }
    // data.csv is the csv export
    let csv = &mine.iter().find(|(n, _)| n == "simulation_outputs/data.csv").ok_or("no data.csv")?.1;
    assert_eq!(String::from_utf8_lossy(csv), text(e.handle(Request::ExportPlot { format: PlotFormat::Csv }))?);
    Ok(())
}

// ---------------------------------------------------------------------
// Trace
// ---------------------------------------------------------------------

/// A simulation with `store_trace`: its trace is the KaSim CLI's `-trace`
/// file's for the same seed: the same dictionary and the CLI's steps (the
/// engine's run goes one event further: it pauses after the first event
/// past T = 10, the CLI stops before it). The `model` differs on purpose:
/// the agent compiles without inlining the variables (`%var` stays a
/// `["VAR", i]` reference, so that an intervention can `$UPDATE` it), the
/// CLI inlines the constant ones (`0.0001`); the contact map and the
/// numbers of files, rules and variables are the same
#[test]
fn trace_equals_cli() -> R<()> {
    let abc = abc()?;
    let mut e = Engine::new();
    load(&mut e, "abc.ka", &abc)?;
    // no trace stored: an empty one
    ask(&mut e, Request::RunToPause(param(1, "[T] > 1")))?;
    let t: serde_json::Value = serde_json::from_str(&text(e.handle(Request::Trace))?).map_err(|e| e.to_string())?;
    assert_eq!(t["trace"].as_array().map(Vec::len), Some(0));
    ask(&mut e, Request::Stop)?;
    ask(&mut e, Request::RunToPause(SimulationParameter { store_trace: true, ..param(1, "[T] > 10") }))?;
    let mine: serde_json::Value = serde_json::from_str(&text(e.handle(Request::Trace))?).map_err(|e| e.to_string())?;
    let dir = kasim_cli_dir(&abc, &["-seed", "1", "-l", "10", "-p", "1", "-trace", "{dir}/t.json"], "trace-cli")?;
    let cli: serde_json::Value = serde_json::from_str(&read(&dir.join("t.json"))?).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(mine["dict"], cli["dict"]);
    assert_eq!(mine["model"]["contact_map"], cli["model"]["contact_map"]);
    // the file names: the project's ("abc.ka"), the CLI's paths (".../model.ka")
    let names = |m: &serde_json::Value| -> Vec<String> {
        m["model"]["filenames"].as_array().into_iter().flatten().filter_map(|f| f.as_str().map(str::to_string)).collect()
    };
    assert_eq!(names(&mine), ["", "abc.ka"]);
    let theirs = names(&cli);
    let base = theirs.get(1).and_then(|f| Path::new(f).file_name()).and_then(|f| f.to_str());
    assert!(theirs.len() == 2 && theirs[0].is_empty() && base == Some("model.ka"), "{theirs:?}");
    for k in ["ast_rules", "elementary_rules", "algs"] {
        let n = |m: &serde_json::Value| m["model"][k].as_array().map(Vec::len);
        assert!(n(&mine).is_some_and(|n| n > 0) && n(&mine) == n(&cli), "{k}");
    }
    let (a, b) = (mine["trace"].as_array().ok_or("no trace")?, cli["trace"].as_array().ok_or("no CLI trace")?);
    assert!(b.len() > 100 && a.len() >= b.len(), "engine {} CLI {}", a.len(), b.len());
    assert_eq!(a[..b.len()], b[..]);
    Ok(())
}
