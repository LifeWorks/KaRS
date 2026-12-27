//! The stories tab (the old UI's `tab_stories`): the compression levels
//! (Causal, Weakly, Strongly), "Launch" (KaStor on the simulation's
//! stored trace, in the engine's process), the list of stories with how
//! many observable hits each explains, the story chosen drawn as a graph
//! layered by depth, its hits, the computation's log, and the exports of
//! KaStor's files (.dot, .json) and of the graph (SVG).

use super::*;
use crate::graph::{self, View};
use kappa_gui_api::{Stories, StoryFormat, StoryOptions};

/// The state of the stories tab
#[derive(Default)]
pub struct StoriesView {
    pub options: StoryOptions,
    pub state: Stories,
    /// the story shown (an index of `state.stories`)
    pub selected: Option<usize>,
    /// its layout
    pub layout: Vec<egui::Pos2>,
    pub layout_of: Option<usize>,
    pub view: View,
    /// `LaunchStories` was sent, not answered yet
    pub launched: bool,
    /// the state was asked for once (after a start or a project switch)
    pub asked: bool,
    last_poll: Option<Instant>,
}

impl StoriesView {
    /// Forget the stories of the last simulation (the options stay)
    pub fn clear(&mut self) {
        *self = StoriesView { options: self.options, ..StoriesView::default() };
    }
}

impl KappaApp {
    /// Ask for the state of the computation while it runs and the tab is
    /// shown (the old UI polls every second)
    pub(super) fn request_stories(&mut self) {
        let v = &self.views.stories;
        let want = self.tab == Tab::Stories && (v.state.running || !v.asked) && self.sim != Sim::None;
        if want && !self.waiting(|t| *t == Tag::Stories) && v.last_poll.is_none_or(|t| t.elapsed() >= POLL) {
            self.views.stories.last_poll = Some(Instant::now());
            self.views.stories.asked = true;
            self.send(Tag::Stories, Request::Stories);
        }
    }

    pub(super) fn on_stories(&mut self, s: Stories) {
        let v = &mut self.views.stories;
        // an answer to a poll sent before the launch
        if v.launched {
            return;
        }
        // the stories are final (and ordered as KaStor's files) once done
        if !s.running && v.state.running {
            v.layout_of = None;
        }
        if v.selected.map_or(!s.stories.is_empty(), |i| i >= s.stories.len()) {
            v.selected = (!s.stories.is_empty()).then_some(0);
            v.layout_of = None;
        }
        v.state = s;
    }

    /// The answer to `LaunchStories`
    pub(super) fn on_launched(&mut self, ok: bool) {
        let v = &mut self.views.stories;
        v.launched = false;
        if ok {
            v.state = Stories { running: true, options: Some(v.options), ..Stories::default() };
            v.last_poll = None;
        }
    }

    /// Compute the stories of the simulation's trace
    pub fn launch_stories(&mut self) {
        self.messages.clear();
        let o = self.views.stories.options;
        self.views.stories.launched = true;
        self.views.stories.selected = None;
        self.views.stories.layout_of = None;
        self.send(Tag::LaunchStories, Request::LaunchStories(o));
    }

    /// Whether "Launch" can be clicked
    pub fn can_launch_stories(&self) -> bool {
        let v = &self.views.stories;
        let o = v.options;
        matches!(self.sim, Sim::Running | Sim::Paused)
            && self.store_trace
            && !v.state.running
            && !v.launched
            && (o.causal || o.weak || o.strong)
    }

    pub(super) fn stories_ui(&mut self, ui: &mut egui::Ui) {
        let mut launch = false;
        let mut export = None;
        egui::Panel::left("stories-side").resizable(true).default_size(340.0).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label("Compression level");
                let o = &mut self.views.stories.options;
                ui.checkbox(&mut o.causal, "Causal");
                ui.checkbox(&mut o.weak, "Weakly");
                ui.checkbox(&mut o.strong, "Strongly");
            });
            ui.horizontal(|ui| {
                launch = ui.add_enabled(self.can_launch_stories(), egui::Button::new("Launch")).clicked();
                let st = &self.views.stories.state;
                if st.running || self.views.stories.launched {
                    match st.progress {
                        Some((i, n)) if n > 0 => {
                            ui.add(egui::ProgressBar::new(i as f32 / n as f32).desired_width(120.0).text(format!("{i}/{n}")));
                        }
                        _ => {
                            ui.add(egui::Spinner::new());
                        }
                    }
                    ui.label("Computing stories…");
                }
            });
            if !self.store_trace || self.sim == Sim::None {
                ui.weak("stories need a simulation started with \"Store trace\"");
            }
            ui.separator();
            let v = &mut self.views.stories;
            let mut chosen = v.selected;
            egui::Panel::bottom("stories-log").resizable(true).default_size(160.0).show(ui, |ui| {
                ui.strong("Log");
                egui::ScrollArea::both().id_salt("stories-log-scroll").auto_shrink([false, false]).stick_to_bottom(true).show(ui, |ui| {
                    ui.add(egui::Label::new(RichText::new(v.state.log.join("\n")).monospace()).selectable(true).extend());
                });
            });
            ui.strong(format!("{} stories", v.state.stories.len()));
            egui::ScrollArea::vertical().id_salt("stories-list").auto_shrink([false, false]).max_height(ui.available_height() * 0.5).show(ui, |ui| {
                for (i, s) in v.state.stories.iter().enumerate() {
                    let n = s.count();
                    let text = format!("{} {} ({n} hit{})", s.mode.name(), s.id, if n == 1 { "" } else { "s" });
                    if ui.selectable_label(chosen == Some(i), text).clicked() {
                        chosen = Some(i);
                    }
                }
            });
            if chosen != v.selected {
                v.selected = chosen;
                v.layout_of = None;
                v.view = View::default();
            }
            if let Some(s) = v.selected.and_then(|i| v.state.stories.get(i)) {
                ui.separator();
                let hits: Vec<_> = s.hits.iter().flatten().collect();
                let list = |f: &dyn Fn(&kappa_gui_api::StoryHit) -> String| {
                    let mut t: Vec<String> = hits.iter().take(40).map(|h| f(h)).collect();
                    if hits.len() > 40 {
                        t.push("…".into());
                    }
                    t.join(", ")
                };
                // in what is left above the log
                egui::ScrollArea::vertical().id_salt("story-hits").auto_shrink([false, false]).show(ui, |ui| {
                    ui.add(egui::Label::new(format!("ids: {}", list(&|h| h.id.to_string()))).wrap());
                    ui.add(egui::Label::new(format!("t = {}", list(&|h| h.time.to_string()))).wrap());
                    ui.add(egui::Label::new(format!("event = {}", list(&|h| h.event.to_string()))).wrap());
                });
            }
        });
        if launch {
            self.launch_stories();
        }
        let v = &mut self.views.stories;
        let Some(i) = v.selected.filter(|&i| i < v.state.stories.len()) else {
            ui.weak(if v.state.running { "computing the stories…" } else { "no story" });
            return;
        };
        if v.layout_of != Some(i) {
            v.layout = graph::story_layout(&v.state.stories[i]);
            v.layout_of = Some(i);
        }
        let file = v.state.stories[i].file.clone();
        ui.horizontal_wrapped(|ui| {
            let done = !v.state.running;
            for (f, label) in [(Some(StoryFormat::Dot), "Export .dot…"), (Some(StoryFormat::Json), "Export .json…"), (None, "Export SVG…")] {
                let can = f.is_none() || (done && file.is_some());
                if ui.add_enabled(can, egui::Button::new(label)).clicked() {
                    export = Some(f);
                }
            }
            Self::zoom_buttons(ui, &mut v.view);
            let s = &v.state.stories[i];
            ui.weak(format!("{} events, {} edges", s.nodes.len(), s.edges.len()));
        });
        graph::story_ui(ui, &v.state.stories[i], &v.layout, &mut v.view);
        match export {
            Some(Some(f)) => {
                let Some(file) = file else { return };
                let ext = if f == StoryFormat::Dot { "dot" } else { "json" };
                if let Some(p) = (self.save_dialog)(&format!("{file}.{ext}")) {
                    self.send(Tag::SaveText(p), Request::ExportStory { file, format: f });
                }
            }
            Some(None) => {
                let s = &self.views.stories.state.stories[i];
                let svg = graph::story_svg(s, &self.views.stories.layout);
                let name = format!("{}.svg", file.unwrap_or_else(|| format!("story_{}", s.id)));
                if let Some(p) = (self.save_dialog)(&name) {
                    self.write_file(&p, svg.as_bytes());
                }
            }
            None => {}
        }
    }
}
