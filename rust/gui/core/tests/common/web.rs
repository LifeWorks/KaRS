//! What the browser build's engine is checked on (step 15e): the same
//! requests on a native engine (`tests/web_refs.rs`, against the KaSim
//! CLI and the files of `refs/web/`) and on the engine compiled to wasm32
//! (`tests/wasm.rs`, against the same files).

#![allow(dead_code)]

use kappa_ds::nbr::Nbr;
use kappa_gui_api::{
    Accuracy, ApiResult, Plot, PlotLimit, ProjectFile, Request, Response, SimulationParameter, StoryFormat, StoryOptions,
};
use kappa_gui_core::Engine;
use std::collections::BTreeMap;

pub type R<T> = Result<T, String>;

pub const ABC: &str = include_str!("../models/abc.ka");
pub const ABC_STORIES: &str = include_str!("../models/abc_stories.ka");
/// The KaSim CLI's plot of abc.ka, `-seed 1 -l 100 -p 1` (`data.csv`
/// without its comment lines)
pub const CLI_PLOT: &str = include_str!("../refs/web/abc_seed1_cli.csv");
/// The weak stories of abc_stories.ka, seed 1, 3000 events: the files of
/// KaStor (name, text without the "Dot generation time" line), as JSON
pub const STORIES: &str = include_str!("../refs/web/stories_weak.json");
/// KaSa's DOT texts of abc.ka (without their comment lines)
pub const CONTACT_LOW: &str = include_str!("../refs/web/contact_low.dot");
pub const INFLUENCE_LOW: &str = include_str!("../refs/web/influence_low.dot");

pub fn load(e: &mut Engine, content: &str) -> R<()> {
    match e.handle(Request::LoadProject { files: vec![ProjectFile { name: "abc.ka".into(), content: content.into() }] }) {
        Ok(Response::Project(p)) if p.ok => Ok(()),
        r => Err(format!("{r:?}")),
    }
}

pub fn run(e: &mut Engine, pause: &str, store_trace: bool) -> R<()> {
    let p = SimulationParameter { plot_period: 1.0, pause_condition: pause.into(), seed: Some(1), store_trace };
    match e.handle(Request::RunToPause(p)) {
        Ok(Response::Ran { seed: 1, progress }) if !progress.is_running => Ok(()),
        r => Err(format!("{r:?}")),
    }
}

pub fn plot(e: &mut Engine) -> R<Plot> {
    match e.handle(Request::Plot(PlotLimit::default())) {
        Ok(Response::Plot(p)) => Ok(p),
        r => Err(format!("{r:?}")),
    }
}

/// The cells of a CLI plot file's lines
pub fn cli_cells(text: &str) -> Vec<Vec<String>> {
    text.lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .map(|l| l.split(',').map(|c| c.trim().trim_matches('"').to_string()).collect())
        .collect()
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

/// Every engine plot line of time < `until` equals the CLI's line; how
/// many lines were compared
pub fn compare(cli: &[Vec<String>], p: &Plot, until: f64) -> R<usize> {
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

fn text(r: ApiResult) -> R<String> {
    match r {
        Ok(Response::Text(t)) => Ok(t),
        r => Err(format!("{r:?}")),
    }
}

/// The weak stories of a simulation of [`ABC_STORIES`] (seed 1, 3000
/// events, trace stored): KaStor's files, the "Dot generation time" line
/// left out
pub fn weak_stories(e: &mut Engine) -> R<BTreeMap<String, String>> {
    load(e, ABC_STORIES)?;
    run(e, "[E] > 3000", true)?;
    match e.handle(Request::LaunchStories(StoryOptions { causal: false, weak: true, strong: false })) {
        Ok(Response::Done) => {}
        r => return Err(format!("{r:?}")),
    }
    // native: a thread of its own; wasm32: done at once
    let stories = loop {
        match e.handle(Request::Stories) {
            Ok(Response::Stories(s)) if !s.running => break s,
            Ok(Response::Stories(_)) => wait(),
            r => return Err(format!("{r:?}")),
        }
    };
    let mut files = BTreeMap::new();
    for s in &stories.stories {
        let f = s.file.clone().ok_or_else(|| format!("a story without its file: {:?}", s.id))?;
        for (format, ext) in [(StoryFormat::Dot, "dot"), (StoryFormat::Json, "json")] {
            let t = text(e.handle(Request::ExportStory { file: f.clone(), format }))?;
            let t: Vec<&str> = t.lines().filter(|l| !l.contains("Dot generation time")).collect();
            files.insert(format!("{f}.{ext}"), t.join("\n"));
        }
    }
    Ok(files)
}

#[cfg(not(target_arch = "wasm32"))]
fn wait() {
    std::thread::sleep(std::time::Duration::from_millis(50));
}

#[cfg(target_arch = "wasm32")]
fn wait() {}

/// A DOT text without its comment lines
pub fn body(dot: &str) -> String {
    dot.lines().filter(|l| !l.starts_with('#')).collect::<Vec<_>>().join("\n")
}

/// KaSa's contact map and influence map of abc.ka (Low), their DOT texts
pub fn maps(e: &mut Engine) -> R<(String, String)> {
    load(e, ABC)?;
    let cm = match e.handle(Request::ContactMap { accuracy: Accuracy::Low }) {
        Ok(Response::ContactMap(m)) => body(&m.dot),
        r => return Err(format!("{r:?}")),
    };
    let im = match e.handle(Request::InfluenceMap { accuracy: Accuracy::Low, local: None }) {
        Ok(Response::InfluenceMap(m)) => body(&m.dot),
        r => return Err(format!("{r:?}")),
    };
    Ok((cm, im))
}
