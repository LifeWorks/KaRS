//! The stories of step 15d (GUI.md §5): KaStor on the simulation's trace,
//! in this process, as the old UI's KaStor worker computed them.
//!
//! A computation runs on a thread of its own (it can take long; the
//! engine thread goes on answering): the story engine of KaStor's agent
//! mode (`kappa_cflow::compression_main::compress_and_print` with a
//! server-mode parameter, as `Kastor_mpi`'s `CONFIG` then `RUN`), whose
//! JSON messages (phases, progress bar, stories with their graphs) are
//! read as the old UI's `Kastor_client` read them. The story files KaStor
//! writes (`-format json`: `cflow_<mode>_<n>.dot` and `.json`, the
//! summary, the environment) are written into a scratch directory, kept
//! in memory for the exports, and the directory is removed. Each story
//! of the messages is matched with its files by the ids of the
//! observable hits it explains (the list in the `.dot` file's header).

use kappa_cflow::causal::FormatCflow;
use kappa_cflow::cflow_handler::{Parameter, SendMessage};
use kappa_cflow::compression_main as cm;
use kappa_cflow::story_json::{self, Message, Phase, Story as JStory};
use kappa_gui_api::{
    ApiError, Stories, Story, StoryEdge, StoryFormat, StoryHit, StoryMode, StoryNode, StoryNodeKind, StoryOptions,
};
use kappa_logging::channel::OutChannel;
use kappa_logging::graph_loggers_sig::{Color, Linestyle, Options, Shape};
use kappa_logging::loggers::{self, Encoding};
use kappa_params::kappa_files;
use kappa_params::remanent_parameters_sig::CalledFrom;
use kappa_trace::read::{fold_trace, TraceError};
use kappa_trace::yojson::Lb;
use kappa_trace::Step;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Shared {
    state: Stories,
    /// the stories of the weak or strong pass have started: the stories
    /// of mode Causal are then those of its trivial compression table
    /// (not KaStor's causal flows, which are all found before)
    reshaking: bool,
    /// the files KaStor wrote, by name
    files: BTreeMap<String, String>,
}

/// A story computation (running or done)
pub struct StoryJob {
    shared: Arc<Mutex<Shared>>,
}

fn lock(s: &Mutex<Shared>) -> std::sync::MutexGuard<'_, Shared> {
    match s.lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    }
}

impl StoryJob {
    /// Start computing the stories of `trace` (a trace file's text, as
    /// `Request::Trace` answers it)
    pub fn launch(trace: String, options: StoryOptions) -> Result<StoryJob, ApiError> {
        let shared = Arc::new(Mutex::new(Shared {
            state: Stories { running: true, options: Some(options), ..Stories::default() },
            reshaking: false,
            files: BTreeMap::new(),
        }));
        let s = shared.clone();
        // the browser build (wasm32) has no threads: the stories are
        // computed at once, on the engine's Web Worker (the UI goes on)
        #[cfg(target_arch = "wasm32")]
        compute(trace, options, s);
        #[cfg(not(target_arch = "wasm32"))]
        std::thread::Builder::new()
            .name("kappa-stories".into())
            .stack_size(crate::ENGINE_STACK)
            .spawn(move || compute(trace, options, s))
            .map_err(|e| ApiError::msg(format!("stories: {e}")))?;
        Ok(StoryJob { shared })
    }

    pub fn is_running(&self) -> bool {
        lock(&self.shared).state.running
    }

    pub fn state(&self) -> Stories {
        lock(&self.shared).state.clone()
    }

    /// The text of the story file `file` (without extension) in `format`
    pub fn file(&self, file: &str, format: StoryFormat) -> Option<String> {
        let ext = match format {
            StoryFormat::Dot => "dot",
            StoryFormat::Json => "json",
        };
        lock(&self.shared).files.get(&format!("{file}.{ext}")).cloned()
    }

    /// All the files KaStor wrote (name, text)
    pub fn files(&self) -> BTreeMap<String, String> {
        lock(&self.shared).files.clone()
    }
}

/// A fresh scratch directory for KaStor's files (`wasm32`: in
/// `ocaml_compat::memfs`, the browser having no files)
#[cfg(target_arch = "wasm32")]
fn scratch() -> std::io::Result<PathBuf> {
    static N: AtomicU64 = AtomicU64::new(0);
    let d = format!("/kappa-gui-stories-{}", N.fetch_add(1, Ordering::Relaxed));
    ocaml_compat::memfs::mkdir_p(&d);
    Ok(PathBuf::from(d))
}

/// A fresh scratch directory for KaStor's files
#[cfg(not(target_arch = "wasm32"))]
fn scratch() -> std::io::Result<PathBuf> {
    static N: AtomicU64 = AtomicU64::new(0);
    loop {
        let d = std::env::temp_dir().join(format!(
            "kappa-gui-stories-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        if !d.exists() {
            std::fs::create_dir_all(&d)?;
            return Ok(d);
        }
    }
}

fn mode_of(m: story_json::CurrentCompressionMode) -> StoryMode {
    match m {
        story_json::CurrentCompressionMode::Causal => StoryMode::Causal,
        story_json::CurrentCompressionMode::Weak => StoryMode::Weak,
        story_json::CurrentCompressionMode::Strong => StoryMode::Strong,
    }
}

/// A story graph of KaStor's messages (`Dag.print_graph`): the nodes'
/// labels and kinds (by their colours and shapes), the edges
fn graph_of(g: &kappa_logging::graph_loggers_sig::Graph) -> (Vec<StoryNode>, Vec<StoryEdge>) {
    let (nodes, edges) = g;
    let mut index: BTreeMap<&str, usize> = BTreeMap::new();
    let mut out = Vec::new();
    for (id, opts) in nodes {
        let mut label = String::new();
        let (mut red, mut green, mut house, mut invhouse, mut hidden) = (false, false, false, false, false);
        for o in opts {
            match o {
                Options::Label(l) => label = l.clone(),
                Options::Color(Color::Red) => red = true,
                Options::Color(Color::Green) => green = true,
                Options::Shape(Shape::House) => house = true,
                Options::Shape(Shape::Invhouse) => invhouse = true,
                Options::Shape(Shape::Invisible) => hidden = true,
                _ => {}
            }
        }
        let kind = if hidden {
            StoryNodeKind::Hidden
        } else if red {
            StoryNodeKind::Obs
        } else if house {
            StoryNodeKind::Init
        } else if green && invhouse {
            StoryNodeKind::Pert
        } else {
            StoryNodeKind::Rule
        };
        index.insert(id.as_str(), out.len());
        out.push(StoryNode { label, kind });
    }
    let mut es = Vec::new();
    for (a, b, opts) in edges {
        if let (Some(&from), Some(&to)) = (index.get(a.as_str()), index.get(b.as_str())) {
            let conflict = opts.iter().any(|o| matches!(o, Options::LineStyle(Linestyle::Dotted)));
            es.push(StoryEdge { from, to, conflict });
        }
    }
    (out, es)
}

/// The phase of each causal past of the weak and strong passes
/// (`Compression_main`'s `reshake`)
const RESHAKE: &str = "Start collecting one new trace";

/// One message of the story engine (`Kastor_client.controller`)
fn on_message(shared: &Mutex<Shared>, text: &str) {
    let bytes = ocaml_compat::ostr::to_bytes(text);
    let mut lb = Lb::new(&bytes, None);
    let Ok(json) = lb.read_json() else { return };
    let Ok(m) = story_json::message_of_json(&json) else { return };
    let mut s = lock(shared);
    let reshaking = s.reshaking;
    let st = &mut s.state;
    match m {
        Message::Progress(p) => st.progress = Some((p.current, p.total)),
        Message::Phase(Phase::Start, m) => {
            st.progress = None;
            st.log = vec![m];
            st.stories.clear();
        }
        Message::Phase(_, m) => {
            let r = m == RESHAKE;
            st.log.push(m);
            s.reshaking |= r;
        }
        Message::Story(c) => {
            let mode = mode_of(c.story_mode);
            if mode == StoryMode::Causal && reshaking {
                return;
            }
            let hits: Vec<StoryHit> =
                c.log_info.iter().map(|i| StoryHit { id: i.story_id, time: i.story_time, event: i.story_event }).collect();
            match c.story {
                JStory::New(n) => {
                    let (nodes, edges) = graph_of(&n.graph);
                    st.stories.push(Story { mode, id: n.id, hits: vec![hits], nodes, edges, file: None });
                }
                JStory::SameAs(i) => {
                    if let Some(x) = st.stories.iter_mut().find(|x| x.mode == mode && x.id == i) {
                        x.hits.insert(0, hits);
                    }
                }
            }
        }
    }
}

/// The ids of the observable hits a `.dot` story file explains (its
/// header: `/* Compressed causal flows were: [1;2] */`)
pub fn dot_ids(dot: &str) -> Vec<i64> {
    let Some(i) = dot.find("Compressed causal flows were:") else { return Vec::new() };
    let rest = &dot[i..];
    let (Some(a), Some(b)) = (rest.find('['), rest.find(']')) else { return Vec::new() };
    if b < a {
        return Vec::new();
    }
    rest[a + 1..b].split(|c: char| c == ';' || c.is_whitespace()).filter_map(|x| x.trim().parse().ok()).collect()
}

/// `cflow_<tag>_<n>.dot` -> (mode, n)
fn story_file(name: &str) -> Option<(StoryMode, usize)> {
    let stem = name.strip_prefix("cflow_")?.strip_suffix(".dot")?;
    let (tag, n) = stem.rsplit_once('_')?;
    let mode = [StoryMode::Causal, StoryMode::Weak, StoryMode::Strong].into_iter().find(|m| m.file_tag() == tag)?;
    Some((mode, n.parse().ok()?))
}

/// Match the stories of the messages with KaStor's files (by the ids of
/// their hits); stories with the same file are one (their hits joined).
/// The result is ordered by mode, then as KaStor numbers its files.
pub fn match_files(stories: Vec<Story>, files: &BTreeMap<String, String>) -> Vec<Story> {
    let mut by_file: BTreeMap<(StoryMode, usize), Vec<i64>> = BTreeMap::new();
    for (name, text) in files {
        if let Some(k) = story_file(name) {
            by_file.insert(k, dot_ids(text));
        }
    }
    let mut out: Vec<((StoryMode, usize), Story)> = Vec::new();
    let mut unmatched = Vec::new();
    for mut s in stories {
        let first = s.hits.iter().flatten().next().map(|h| h.id);
        let key = by_file.iter().find(|((m, _), ids)| *m == s.mode && first.is_some_and(|f| ids.contains(&f))).map(|(k, _)| *k);
        match key {
            Some(k) => {
                if let Some((_, t)) = out.iter_mut().find(|(k2, _)| *k2 == k) {
                    t.hits.append(&mut s.hits);
                } else {
                    s.file = Some(format!("cflow_{}_{}", k.0.file_tag(), k.1));
                    out.push((k, s));
                }
            }
            None => unmatched.push(s),
        }
    }
    out.sort_by_key(|(k, _)| *k);
    let mut l: Vec<Story> = out.into_iter().map(|(_, s)| s).collect();
    unmatched.sort_by_key(|s| (s.mode, s.id));
    l.extend(unmatched);
    l
}

#[cfg(target_arch = "wasm32")]
fn read_dir(dir: &Path) -> BTreeMap<String, String> {
    let d = dir.display().to_string();
    let files = ocaml_compat::memfs::read_dir(&d).into_iter().map(|(n, b)| (n, crate::views::text_of(&b))).collect();
    ocaml_compat::memfs::remove_dir_all(&d);
    files
}

#[cfg(not(target_arch = "wasm32"))]
fn read_dir(dir: &Path) -> BTreeMap<String, String> {
    let mut files = BTreeMap::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            if let Ok(b) = std::fs::read(e.path()) {
                files.insert(e.file_name().to_string_lossy().into_owned(), crate::views::text_of(&b));
            }
        }
    }
    files
}

/// KaStor's agent mode on `trace` (`CONFIG` with `options`, then `RUN`)
fn run(trace: &str, options: StoryOptions, shared: &Arc<Mutex<Shared>>) -> Result<(), String> {
    let s = shared.clone();
    let send: SendMessage = Rc::new(move |x: &str| on_message(&s, x));
    // the command line's parameter (its loggers write the story files and
    // the log), with the agent mode's messages on: what both modes
    // compute is the same, the server mode only sends the messages and
    // writes no file
    let parameter = cm::build_parameter(CalledFrom::KaSim, Some(send), options.causal, options.weak, options.strong)
        .map_err(|e| e.to_printexc())?;
    let parameter = Parameter {
        server: true,
        is_server_channel_on: true,
        logger_server: loggers::open_logger_from_channel(Some(Encoding::Json), &OutChannel::stdout()),
        ..parameter
    };
    let bytes = ocaml_compat::ostr::to_bytes(trace);
    let mut lb = Lb::new(&bytes, None);
    let (env, steps) = fold_trace::<Vec<Step>, TraceError>(
        &mut lb,
        |_env, mut steps, step| {
            steps.push(step);
            Ok(steps)
        },
        |_| Ok(Vec::new()),
    )
    .map_err(|e| e.to_ocaml())?;
    cm::compress_and_print(&parameter, FormatCflow::Json, None, Rc::new(env), cm::init_secret_log_info(), steps)
        .map_err(|e| e.to_printexc())
}

fn compute(trace: String, options: StoryOptions, shared: Arc<Mutex<Shared>>) {
    let dir = match scratch() {
        Ok(d) => d,
        Err(e) => {
            let mut s = lock(&shared);
            s.state.log.push(format!("error: {e}"));
            s.state.running = false;
            return;
        }
    };
    kappa_files::reset();
    kappa_files::set_dir(&dir.display().to_string());
    ocaml_compat::stdio::capture(true);
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&trace, options, &shared)));
    let printed = ocaml_compat::stdio::capture(false).unwrap_or_default();
    let files = read_dir(&dir);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = std::fs::remove_dir_all(&dir);
    // wasm32: this was the engine's thread, whose `Kappa_files` state
    // KaSa's views share: back to the defaults
    #[cfg(target_arch = "wasm32")]
    kappa_files::reset();
    let mut s = lock(&shared);
    for b in [&printed.0, &printed.1] {
        let t = crate::views::text_of(b);
        // without KaStor's text progress bars (lines of `_` and `#`, drawn
        // as time passes, so their number depends on the machine's speed):
        // the Stories tab shows the progress with its own bar
        s.state.log.extend(t.lines().filter(|l| !l.trim().is_empty() && !is_progress_bar(l)).map(str::to_string));
    }
    match r {
        Ok(Ok(())) => {}
        Ok(Err(e)) => s.state.log.push(format!("error: {e}")),
        Err(_) => s.state.log.push("error: the story computation failed".into()),
    }
    let stories = std::mem::take(&mut s.state.stories);
    s.state.stories = match_files(stories, &files);
    let n = s.state.stories.len();
    s.state.log.push(format!("{n} stories"));
    s.files = files;
    s.state.running = false;
}

/// Whether `l` is a line of KaStor's text progress bar (only `_` and `#`)
fn is_progress_bar(l: &str) -> bool {
    l.trim().chars().all(|c| c == '_' || c == '#')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_and_names() {
        assert_eq!(dot_ids("digraph G{\n/* Compression of 3 causal flows obtained in average at 1.0E+00 t.u */\n/* Compressed causal flows were: [1;\n4;7] */\n"), [1, 4, 7]);
        assert_eq!(dot_ids("no header"), Vec::<i64>::new());
        assert_eq!(story_file("cflow_Weakly_12.dot"), Some((StoryMode::Weak, 12)));
        assert_eq!(story_file("cflow_none_0.dot"), Some((StoryMode::Causal, 0)));
        assert_eq!(story_file("cflow_Weakly_Summary.dat"), None);
        assert_eq!(story_file("cflow_Weakly_env.json"), None);
    }

    #[test]
    fn matching() {
        let story = |mode, id, ids: &[i64]| Story {
            mode,
            id,
            hits: vec![ids.iter().map(|&i| StoryHit { id: i, time: 0.0, event: i }).collect()],
            nodes: vec![],
            edges: vec![],
            file: None,
        };
        let mut files = BTreeMap::new();
        files.insert("cflow_Weakly_0.dot".to_string(), "/* Compressed causal flows were: [2;5] */".to_string());
        files.insert("cflow_Weakly_1.dot".to_string(), "/* Compressed causal flows were: [3] */".to_string());
        let l = match_files(
            vec![story(StoryMode::Weak, 0, &[3]), story(StoryMode::Weak, 1, &[2]), story(StoryMode::Weak, 2, &[5]), story(StoryMode::Strong, 0, &[9])],
            &files,
        );
        assert_eq!(l.len(), 3);
        assert_eq!(l[0].file.as_deref(), Some("cflow_Weakly_0"));
        assert_eq!(l[0].count(), 2);
        assert_eq!(l[1].file.as_deref(), Some("cflow_Weakly_1"));
        assert_eq!(l[2].file, None);
    }
}
