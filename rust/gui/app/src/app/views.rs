//! The tabs of step 15c: snapshots and flux maps (DIN) of the simulation,
//! and KaSa's views of the project (contact map, influences, constraints,
//! polymers). The KaSa views are asked for when their tab is shown and the
//! project (or a setting of the view) changed; the snapshots and flux
//! maps when their tab is shown, as the other outputs.

use super::*;
use crate::graph::{self, View};
use kappa_gui_api::{
    Accuracy, ContactMap, DinFormat, DinView, ImNode, InfluenceMap, LocalInfluence, SnapshotFormat, SnapshotView, TextPanel,
};

/// The influence map asked for: project generation, accuracy, the part
/// around a node
pub type ImKey = (u64, Accuracy, Option<LocalInfluence>);

/// The state of the views of step 15c
#[derive(Default)]
pub struct Views {
    pub cm_accuracy: Accuracy,
    pub contact_map: Option<ContactMap>,
    pub cm_key: Option<(u64, Accuracy)>,
    pub cm_layout: Option<graph::CmLayout>,
    pub cm_view: View,

    pub im_accuracy: Accuracy,
    /// only the part of the map around a node (the old UI's navigation)
    pub im_local: bool,
    /// the node (flattened id) and the radii of the local map
    pub im_origin: i64,
    pub im_total: i64,
    pub im_fwd: String,
    pub im_bwd: String,
    pub influence_map: Option<InfluenceMap>,
    pub im_key: Option<ImKey>,
    pub im_layout: Vec<egui::Pos2>,
    /// the map as filtered and its layout (`None`: to compute, or no
    /// filter)
    pub im_shown: Option<(InfluenceMap, Vec<egui::Pos2>)>,
    pub im_view: View,
    /// the nodes of the whole map (for the navigation)
    pub im_nodes: Vec<ImNode>,
    pub im_nodes_key: Option<(u64, Accuracy)>,
    /// a node was clicked (it is shown selected)
    pub im_clicked: bool,

    pub constraints: Option<Vec<TextPanel>>,
    pub constraints_key: Option<u64>,
    pub polymers: Option<Vec<TextPanel>>,
    pub polymers_key: Option<u64>,
    /// why the last KaSa view failed
    pub kasa_error: Option<String>,

    /// incremental analysis (17f): the rules of the working set, and the
    /// current chapter of the last `UpdateProject` (`None`: no working set)
    pub working_set: Vec<kappa_gui_api::WorkingSetRule>,
    pub chapter: Option<String>,

    pub snapshots: Vec<String>,
    pub snapshot_selected: Option<String>,
    pub snapshot: Option<SnapshotView>,
    /// the species list and a species' graph (else the Kappa text)
    pub snapshot_graph: bool,
    pub species_selected: usize,
    pub species_view: View,

    pub dins: Vec<String>,
    pub din_selected: Option<String>,
    pub din: Option<DinView>,
    /// the flux map as a chord diagram (else a table)
    pub din_chord: bool,
    /// the rules drawn in the chord diagram (the old UI's checkboxes: all
    /// but the first at first)
    pub din_rules: Vec<bool>,
    /// draw the flux of a rule on itself
    pub din_self: bool,
    pub din_correction: Correction,
    pub din_view: View,

    /// the influence map's filter (the kinds of nodes and influences shown)
    pub im_show_rules: bool,
    pub im_show_vars: bool,
    pub im_show_act: bool,
    pub im_show_inh: bool,

    /// the stories tab (step 15d)
    pub stories: super::StoriesView,
}

/// What the chord diagram's widths are (the old UI's `flux.js`
/// "correction"): the flux, the flux per hit of the rule, the flux per
/// time unit (absolute flux maps)
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Correction {
    #[default]
    None,
    Hits,
    Time,
}

/// The chord diagram's matrix of a flux map: `|flux|` of the rules kept,
/// corrected, without the flux of a rule on itself unless `self_flux`
pub fn chord_matrix(d: &DinView, keep: &[bool], self_flux: bool, c: Correction) -> (Vec<usize>, Vec<Vec<f64>>) {
    let rules: Vec<usize> = (0..d.rules.len()).filter(|&i| keep.get(i).copied().unwrap_or(true)).collect();
    let span = d.end - d.start;
    let m = rules
        .iter()
        .map(|&i| {
            rules
                .iter()
                .map(|&j| {
                    let e = d.fluxs.get(i).and_then(|l| l.get(j)).copied().unwrap_or(0.0);
                    if i == j && !self_flux {
                        return 0.0;
                    }
                    match c {
                        Correction::None => e.abs(),
                        Correction::Hits => match d.hits.get(i) {
                            Some(&h) if h != 0 => e.abs() / h as f64,
                            _ => 0.0,
                        },
                        Correction::Time if span > 0.0 => e.abs() / span,
                        Correction::Time => 0.0,
                    }
                })
                .collect()
        })
        .collect();
    (rules, m)
}

impl Views {
    pub fn new() -> Views {
        Views::with(&super::Preferences::default())
    }

    /// The views of a new project, with the preferences' accuracies and
    /// story options
    pub fn with(p: &super::Preferences) -> Views {
        let mut v = Views {
            im_total: 1,
            cm_accuracy: p.cm_accuracy,
            im_accuracy: p.im_accuracy,
            din_chord: true,
            im_show_rules: true,
            im_show_vars: true,
            im_show_act: true,
            im_show_inh: true,
            ..Views::default()
        };
        v.stories.options = p.stories;
        v
    }

    /// The influence map as filtered (the kinds of nodes and influences
    /// shown; `None`: all of it)
    pub fn im_filtered(&self) -> Option<InfluenceMap> {
        let m = self.influence_map.as_ref()?;
        if self.im_show_rules && self.im_show_vars && self.im_show_act && self.im_show_inh {
            return None;
        }
        let keep: Vec<bool> = m
            .nodes
            .iter()
            .map(|n| match n.kind {
                kappa_gui_api::ImNodeKind::Rule => self.im_show_rules,
                kappa_gui_api::ImNodeKind::Var => self.im_show_vars,
            })
            .collect();
        let mut index = vec![usize::MAX; m.nodes.len()];
        let mut nodes = Vec::new();
        for (i, n) in m.nodes.iter().enumerate() {
            if keep[i] {
                index[i] = nodes.len();
                nodes.push(n.clone());
            }
        }
        let edges = m
            .edges
            .iter()
            .filter(|e| keep[e.from] && keep[e.to] && if e.positive { self.im_show_act } else { self.im_show_inh })
            .map(|e| kappa_gui_api::ImEdge { from: index[e.from], to: index[e.to], ..e.clone() })
            .collect();
        let origin = m.origin.and_then(|o| (index[o] != usize::MAX).then_some(index[o]));
        Some(InfluenceMap { nodes, edges, origin, ..m.clone() })
    }

    /// The influence map shown (filtered or not) and its layout
    pub fn shown_map(&self) -> Option<(&InfluenceMap, &[egui::Pos2])> {
        match &self.im_shown {
            Some((m, l)) => Some((m, l.as_slice())),
            None => self.influence_map.as_ref().map(|m| (m, self.im_layout.as_slice())),
        }
    }

    /// The local map asked for, if any (`None` for a bad radius)
    pub fn local(&self) -> Option<LocalInfluence> {
        if !self.im_local {
            return None;
        }
        let radius = |s: &str| -> Option<i64> { s.trim().parse::<i64>().ok().filter(|x| *x >= 0) };
        Some(LocalInfluence {
            origin: self.im_origin,
            fwd: radius(&self.im_fwd),
            bwd: radius(&self.im_bwd),
            total: self.im_total.max(0),
        })
    }
}

/// The name of a snapshot's or flux map's file in another format
fn with_ext(name: &str, ext: &str) -> String {
    let stem = match name.rfind('.') {
        Some(i) if i > 0 => &name[..i],
        _ => name,
    };
    format!("{stem}.{ext}")
}

impl KappaApp {
    /// Whether the project is loaded and compiled, with no reload waiting
    fn project_ready(&self) -> bool {
        self.project_ok == Some(true) && self.edited_at.is_none() && !self.waiting(|t| matches!(t, Tag::Load(_)))
    }

    /// Ask for the KaSa view of the tab shown, when it is not the
    /// project's current one
    pub(super) fn request_views(&mut self) {
        if !self.project_ready() {
            return;
        }
        let g = self.load_gen;
        match self.tab {
            Tab::ContactMap => {
                let key = (g, self.views.cm_accuracy);
                if self.views.cm_key != Some(key) {
                    self.views.cm_key = Some(key);
                    self.send(Tag::ContactMap(key), Request::ContactMap { accuracy: key.1 });
                }
            }
            Tab::Influences => {
                let acc = self.views.im_accuracy;
                if self.views.im_nodes_key != Some((g, acc)) {
                    self.views.im_nodes_key = Some((g, acc));
                    self.send(Tag::ImNodes((g, acc)), Request::InfluenceMap { accuracy: acc, local: None });
                }
                let key = (g, acc, self.views.local());
                if self.views.im_key != Some(key) {
                    self.views.im_key = Some(key);
                    self.send(Tag::InfluenceMap(key), Request::InfluenceMap { accuracy: acc, local: key.2 });
                }
            }
            Tab::Constraints if self.views.constraints_key != Some(g) => {
                self.views.constraints_key = Some(g);
                self.send(Tag::Constraints(g), Request::Constraints);
            }
            // the old UI asks with High, High
            Tab::Polymers if self.views.polymers_key != Some(g) => {
                self.views.polymers_key = Some(g);
                self.send(Tag::Polymers(g), Request::Polymers { accuracy_cm: Accuracy::High, accuracy_scc: Accuracy::High });
            }
            _ => {}
        }
    }

    /// The answers to the requests of the views (`false`: not one of them)
    pub(super) fn on_view_answer(&mut self, tag: &Tag, a: &ApiResult) -> bool {
        let fail = |v: &mut Views, e: &kappa_gui_api::ApiError| v.kasa_error = Some(e.to_string());
        match (tag, a) {
            (Tag::ContactMap(k), r) => {
                if self.views.cm_key == Some(*k) {
                    match r {
                        Ok(Response::ContactMap(m)) => {
                            self.views.cm_layout = Some(graph::contact_layout(m));
                            self.views.contact_map = Some(m.clone());
                            self.views.kasa_error = None;
                        }
                        Err(e) => fail(&mut self.views, e),
                        Ok(_) => {}
                    }
                }
            }
            (Tag::ImNodes(k), r) => {
                if self.views.im_nodes_key == Some(*k) {
                    match r {
                        Ok(Response::InfluenceMap(m)) => self.views.im_nodes = m.nodes.clone(),
                        Err(e) => fail(&mut self.views, e),
                        Ok(_) => {}
                    }
                }
            }
            (Tag::InfluenceMap(k), r) => {
                if self.views.im_key == Some(*k) {
                    match r {
                        Ok(Response::InfluenceMap(m)) => {
                            self.views.im_layout = graph::influence_layout(m);
                            self.views.influence_map = Some(m.clone());
                            self.views.im_shown = None;
                            self.views.kasa_error = None;
                        }
                        Err(e) => fail(&mut self.views, e),
                        Ok(_) => {}
                    }
                }
            }
            (Tag::Constraints(g), r) => {
                if self.views.constraints_key == Some(*g) {
                    match r {
                        Ok(Response::Panels(p)) => self.views.constraints = Some(p.clone()),
                        Err(e) => fail(&mut self.views, e),
                        Ok(_) => {}
                    }
                }
            }
            (Tag::Polymers(g), r) => {
                if self.views.polymers_key == Some(*g) {
                    match r {
                        Ok(Response::Panels(p)) => self.views.polymers = Some(p.clone()),
                        Err(e) => fail(&mut self.views, e),
                        Ok(_) => {}
                    }
                }
            }
            (Tag::Snapshots, Ok(Response::Names(l))) => self.views.snapshots = l.clone(),
            (Tag::Snapshot(n), Ok(Response::Snapshot(s))) => {
                if self.views.snapshot_selected.as_ref() == Some(n) {
                    self.views.snapshot = Some(s.clone());
                    self.views.species_selected = 0;
                }
            }
            (Tag::Dins, Ok(Response::Names(l))) => self.views.dins = l.clone(),
            (Tag::Din(n), Ok(Response::Din(d))) => {
                if self.views.din_selected.as_ref() == Some(n) {
                    self.views.din = Some(d.clone());
                }
            }
            (Tag::Snapshots | Tag::Dins, Err(_)) => {}
            _ => return false,
        }
        true
    }

    /// Show the editor at `range` (a node of the influence map)
    fn show_range(&mut self, range: &kappa_gui_api::Range) {
        if let Some(i) = self.files.iter().position(|f| f.name == range.file) {
            self.current = i;
            let text = &self.files[i].text;
            let (a, b) = editor::byte_range(text, range);
            self.jump_next = Some((editor::char_offset(text, a), editor::char_offset(text, b)));
        }
    }

    fn kasa_state(&self, ui: &mut egui::Ui) -> bool {
        match self.project_ok {
            Some(true) => {
                if let Some(e) = &self.views.kasa_error {
                    ui.colored_label(editor::ERROR_COLOR, e);
                }
                true
            }
            Some(false) => {
                ui.colored_label(editor::ERROR_COLOR, "the project has errors");
                false
            }
            None => {
                ui.weak("loading…");
                false
            }
        }
    }

    pub(super) fn zoom_buttons(ui: &mut egui::Ui, v: &mut View) {
        if ui.button("Zoom in").clicked() {
            v.zoom_by(1.25);
        }
        if ui.button("Zoom out").clicked() {
            v.zoom_by(0.8);
        }
        if ui.button("Reset view").clicked() {
            *v = View::default();
        }
    }

    pub(super) fn accuracy_choice(ui: &mut egui::Ui, id: &str, label: &str, a: &mut Accuracy, levels: &[Accuracy]) {
        egui::ComboBox::new(id, label).selected_text(a.name()).show_ui(ui, |ui| {
            for l in levels {
                ui.selectable_value(a, *l, l.name());
            }
        });
    }

    pub(super) fn contact_map_ui(&mut self, ui: &mut egui::Ui) {
        let mut export = None;
        ui.horizontal_wrapped(|ui| {
            Self::accuracy_choice(ui, "cm-accuracy", "Accuracy", &mut self.views.cm_accuracy, &[Accuracy::Low, Accuracy::High]);
            let has = self.views.contact_map.is_some();
            if ui.add_enabled(has, egui::Button::new("Export DOT…")).clicked() {
                export = Some("dot");
            }
            if ui.add_enabled(has, egui::Button::new("Export SVG…")).clicked() {
                export = Some("svg");
            }
            Self::zoom_buttons(ui, &mut self.views.cm_view);
            if let Some(m) = &self.views.contact_map {
                let sites: usize = m.agents.iter().map(|a| a.sites.len()).sum();
                ui.weak(format!("{} agents, {sites} sites, {} bonds", m.agents.len(), m.bonds.len()));
            }
        });
        if let (Some(ext), Some(m), Some(l)) = (export, &self.views.contact_map, &self.views.cm_layout) {
            let body = if ext == "dot" { m.dot.clone() } else { graph::contact_map_svg(m, l) };
            if let Some(p) = (self.save_dialog)(&format!("contact_map.{ext}")) {
                self.write_file(&p, body.as_bytes());
            }
        }
        if !self.kasa_state(ui) {
            return;
        }
        match (&self.views.contact_map, &self.views.cm_layout) {
            (Some(m), Some(l)) => graph::contact_map_ui(ui, m, l, &mut self.views.cm_view),
            _ => {
                ui.weak("computing the contact map…");
            }
        }
    }

    pub(super) fn influences_ui(&mut self, ui: &mut egui::Ui) {
        let mut export = None;
        ui.horizontal_wrapped(|ui| {
            Self::accuracy_choice(ui, "im-accuracy", "Accuracy", &mut self.views.im_accuracy, &[Accuracy::Low, Accuracy::Medium, Accuracy::High]);
            ui.checkbox(&mut self.views.im_local, "Around a node");
            ui.separator();
            let before = (self.views.im_show_rules, self.views.im_show_vars, self.views.im_show_act, self.views.im_show_inh);
            ui.checkbox(&mut self.views.im_show_rules, "Rules");
            ui.checkbox(&mut self.views.im_show_vars, "Variables");
            ui.checkbox(&mut self.views.im_show_act, "Activations");
            ui.checkbox(&mut self.views.im_show_inh, "Inhibitions");
            if before != (self.views.im_show_rules, self.views.im_show_vars, self.views.im_show_act, self.views.im_show_inh) {
                self.views.im_shown = None;
            }
            ui.separator();
            let has = self.views.influence_map.is_some();
            if ui.add_enabled(has, egui::Button::new("Export DOT…")).clicked() {
                export = Some("dot");
            }
            if ui.add_enabled(has, egui::Button::new("Export SVG…")).clicked() {
                export = Some("svg");
            }
            Self::zoom_buttons(ui, &mut self.views.im_view);
            if self.views.im_shown.is_none() {
                self.views.im_shown = self.views.im_filtered().map(|m| {
                    let l = graph::influence_layout(&m);
                    (m, l)
                });
            }
            if let Some((m, _)) = self.views.shown_map() {
                let act = m.edges.iter().filter(|e| e.positive).count();
                ui.weak(format!("{} nodes, {act} activations, {} inhibitions", m.nodes.len(), m.edges.len() - act));
            }
        });
        if self.views.im_local {
            let n = self.views.im_nodes.len() as i64;
            ui.horizontal_wrapped(|ui| {
                let current = self
                    .views
                    .im_nodes
                    .get(self.views.im_origin as usize)
                    .map(|x| graph::node_text(&x.label))
                    .unwrap_or_default();
                egui::ComboBox::new("im-origin", "Node").selected_text(current).show_ui(ui, |ui| {
                    for x in &self.views.im_nodes {
                        ui.selectable_value(&mut self.views.im_origin, x.flat, graph::node_text(&x.label));
                    }
                });
                if ui.add_enabled(n > 0, egui::Button::new("Previous")).clicked() {
                    self.views.im_origin = (self.views.im_origin + n - 1) % n.max(1);
                }
                if ui.add_enabled(n > 0, egui::Button::new("Next")).clicked() {
                    self.views.im_origin = (self.views.im_origin + 1) % n.max(1);
                }
                if ui.add_enabled(n > 0, egui::Button::new("First node")).clicked() {
                    self.views.im_origin = 0;
                }
                let l = ui.label("Radius");
                ui.add(egui::DragValue::new(&mut self.views.im_total).range(0..=100)).labelled_by(l.id);
                let l = ui.label("fwd");
                ui.add(egui::TextEdit::singleline(&mut self.views.im_fwd).desired_width(40.0).hint_text("any")).labelled_by(l.id);
                let l = ui.label("bwd");
                ui.add(egui::TextEdit::singleline(&mut self.views.im_bwd).desired_width(40.0).hint_text("any")).labelled_by(l.id);
            });
        }
        if let (Some(ext), Some((m, l))) = (export, self.views.shown_map()) {
            // the DOT text is KaSa's (the whole map); the SVG the map shown
            let body = if ext == "dot" { m.dot.clone() } else { graph::influence_map_svg(m, l) };
            if let Some(p) = (self.save_dialog)(&format!("influence_map.{ext}")) {
                self.write_file(&p, body.as_bytes());
            }
        }
        if !self.kasa_state(ui) {
            return;
        }
        let mut view = self.views.im_view;
        let Some((m, l)) = self.views.shown_map() else {
            ui.weak("computing the influence map…");
            return;
        };
        // the origin of the local map, or the node last clicked
        let selected = m.nodes.iter().position(|x| x.flat == self.views.im_origin).filter(|_| self.views.im_local || self.views.im_clicked);
        let clicked = graph::influence_map_ui(ui, m, l, &mut view, selected).map(|i| m.nodes[i].clone());
        self.views.im_view = view;
        if let Some(node) = clicked {
            self.views.im_origin = node.flat;
            self.views.im_clicked = true;
            if let Some(r) = &node.range {
                self.show_range(r);
                ui.ctx().request_repaint();
            }
        }
    }

    fn panels_ui(ui: &mut egui::Ui, id: &str, panels: &Option<Vec<TextPanel>>) {
        egui::ScrollArea::both().id_salt(id).auto_shrink([false, false]).show(ui, |ui| match panels {
            None => {
                ui.weak("computing…");
            }
            Some(p) => {
                for panel in p {
                    ui.strong(&panel.title);
                    let text = panel.lines.join("\n");
                    ui.add(egui::Label::new(RichText::new(text).monospace()).selectable(true).extend());
                    ui.separator();
                }
            }
        });
    }

    pub(super) fn constraints_ui(&mut self, ui: &mut egui::Ui) {
        if self.kasa_state(ui) {
            Self::panels_ui(ui, "constraints-scroll", &self.views.constraints);
        }
    }

    pub(super) fn polymers_ui(&mut self, ui: &mut egui::Ui) {
        if self.kasa_state(ui) {
            Self::panels_ui(ui, "polymers-scroll", &self.views.polymers);
        }
    }

    pub(super) fn snapshots_ui(&mut self, ui: &mut egui::Ui) {
        if self.views.snapshots.is_empty() {
            ui.weak("no snapshot ($SNAPSHOT \"file.ka\")");
            return;
        }
        let mut select = None;
        ui.horizontal_wrapped(|ui| {
            for n in &self.views.snapshots {
                if ui.selectable_label(self.views.snapshot_selected.as_ref() == Some(n), n).clicked() {
                    select = Some(n.clone());
                }
            }
        });
        if let Some(n) = select {
            self.views.snapshot_selected = Some(n.clone());
            self.views.snapshot = None;
            self.send(Tag::Snapshot(n.clone()), Request::Snapshot { name: n });
        }
        let Some(name) = self.views.snapshot_selected.clone() else { return };
        let mut export = None;
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.views.snapshot_graph, false, "Kappa");
            ui.selectable_value(&mut self.views.snapshot_graph, true, "Graph");
            ui.separator();
            for (f, label) in [(SnapshotFormat::Kappa, "Export .ka…"), (SnapshotFormat::Json, "Export .json…"), (SnapshotFormat::Dot, "Export .dot…")] {
                if ui.button(label).clicked() {
                    export = Some(f);
                }
            }
            if let Some(s) = &self.views.snapshot {
                let agents: i64 = s.species.iter().map(|x| x.count * x.agents.len() as i64).sum();
                ui.weak(format!("event {}, time {}: {} species, {agents} agents", s.event, s.time, s.species.len()));
            }
        });
        if let Some(f) = export {
            let ext = match f {
                SnapshotFormat::Kappa => "ka",
                SnapshotFormat::Json => "json",
                SnapshotFormat::Dot => "dot",
            };
            if let Some(p) = (self.save_dialog)(&with_ext(&name, ext)) {
                self.send(Tag::SaveText(p), Request::ExportSnapshot { name: name.clone(), format: f });
            }
        }
        ui.separator();
        let Some(s) = &self.views.snapshot else {
            ui.weak("loading…");
            return;
        };
        if !self.views.snapshot_graph {
            egui::ScrollArea::both().id_salt("snapshot-scroll").auto_shrink([false, false]).show(ui, |ui| {
                ui.add(egui::Label::new(RichText::new(&s.kappa).monospace()).selectable(true).extend());
            });
            return;
        }
        // the species (most frequent first), and the graph of the one chosen
        let mut order: Vec<usize> = (0..s.species.len()).collect();
        order.sort_by_key(|&i| std::cmp::Reverse(s.species[i].count));
        let mut chosen = self.views.species_selected;
        egui::Panel::left("species-list").resizable(true).default_size(320.0).show(ui, |ui| {
            egui::ScrollArea::both().id_salt("species-scroll").auto_shrink([false, false]).show(ui, |ui| {
                for &i in order.iter().take(500) {
                    let sp = &s.species[i];
                    let text = format!("{} × {}", sp.count, sp.kappa);
                    if ui.selectable_label(chosen == i, RichText::new(text).monospace()).clicked() {
                        chosen = i;
                    }
                }
                if order.len() > 500 {
                    ui.weak(format!("… {} more species", order.len() - 500));
                }
            });
        });
        if chosen != self.views.species_selected {
            self.views.species_selected = chosen;
            self.views.species_view = View::default();
        }
        if let Some(sp) = s.species.get(self.views.species_selected) {
            let l = graph::species_layout(sp);
            graph::species_ui(ui, sp, &l, &mut self.views.species_view);
        }
    }

    pub(super) fn din_ui(&mut self, ui: &mut egui::Ui) {
        if self.views.dins.is_empty() {
            ui.weak("no flux map ($DIN \"file.json\" [true])");
            return;
        }
        let mut select = None;
        ui.horizontal_wrapped(|ui| {
            for n in &self.views.dins {
                if ui.selectable_label(self.views.din_selected.as_ref() == Some(n), n).clicked() {
                    select = Some(n.clone());
                }
            }
        });
        if let Some(n) = select {
            self.views.din_selected = Some(n.clone());
            self.views.din = None;
            self.views.din_view = View::default();
            self.send(Tag::Din(n.clone()), Request::Din { name: n });
        }
        let Some(name) = self.views.din_selected.clone() else { return };
        let mut export = None;
        ui.horizontal_wrapped(|ui| {
            for (f, label) in [(DinFormat::Json, "Export .json…"), (DinFormat::Html, "Export .html…"), (DinFormat::Dot, "Export .dot…")] {
                if ui.button(label).clicked() {
                    export = Some(f);
                }
            }
            ui.separator();
            ui.selectable_value(&mut self.views.din_chord, true, "Chord");
            ui.selectable_value(&mut self.views.din_chord, false, "Table");
            if let Some(d) = &self.views.din {
                let hits: i64 = d.hits.iter().sum();
                ui.weak(format!("{} flux map, T = {} to {}, {hits} events", d.kind, d.start, d.end));
            }
        });
        if let Some(f) = export {
            let ext = match f {
                DinFormat::Json => "json",
                DinFormat::Html => "html",
                DinFormat::Dot => "dot",
            };
            if let Some(p) = (self.save_dialog)(&with_ext(&name, ext)) {
                self.send(Tag::SaveText(p), Request::ExportDin { name: name.clone(), format: f });
            }
        }
        ui.separator();
        let Some(d) = &self.views.din else {
            ui.weak("loading…");
            return;
        };
        if self.views.din_chord {
            let d = d.clone();
            return self.din_chord_ui(ui, &d);
        }
        // the flux of each rule (row) on each rule (column), and its hits
        egui::ScrollArea::both().id_salt("din-scroll").auto_shrink([false, false]).show(ui, |ui| {
            egui::Grid::new("din-grid").striped(true).show(ui, |ui| {
                ui.strong("rule");
                ui.strong("hits");
                for r in &d.rules {
                    ui.strong(r);
                }
                ui.end_row();
                for (i, r) in d.rules.iter().enumerate() {
                    ui.strong(r);
                    ui.label(d.hits.get(i).map(|h| h.to_string()).unwrap_or_default());
                    for j in 0..d.rules.len() {
                        let v = d.fluxs.get(i).and_then(|l| l.get(j)).copied().unwrap_or(0.0);
                        let text = if v == 0.0 { "·".to_string() } else { format!("{v:.3}") };
                        let c = if v > 0.0 {
                            graph::ACTIVATION
                        } else if v < 0.0 {
                            graph::INHIBITION
                        } else {
                            ui.visuals().weak_text_color()
                        };
                        ui.colored_label(c, text);
                    }
                    ui.end_row();
                }
            });
        });
    }
}

impl KappaApp {
    /// The flux map as a chord diagram (the old UI's `flux.js`): a
    /// checkbox per rule (with its hits), the flux of rules on themselves,
    /// the correction, "Toggle rules"
    fn din_chord_ui(&mut self, ui: &mut egui::Ui, d: &DinView) {
        let v = &mut self.views;
        if v.din_rules.len() != d.rules.len() {
            v.din_rules = (0..d.rules.len()).map(|i| i != 0).collect();
        }
        egui::Panel::left("din-rules").resizable(true).default_size(240.0).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut v.din_self, "Self influence");
                let absolute = d.kind.eq_ignore_ascii_case("absolute");
                if !absolute && v.din_correction == Correction::Time {
                    v.din_correction = Correction::None;
                }
                egui::ComboBox::new("din-correction", "Correction").selected_text(format!("{:?}", v.din_correction).to_lowercase()).show_ui(ui, |ui| {
                    ui.selectable_value(&mut v.din_correction, Correction::None, "none");
                    ui.selectable_value(&mut v.din_correction, Correction::Hits, "hits");
                    if absolute {
                        ui.selectable_value(&mut v.din_correction, Correction::Time, "time");
                    }
                });
                if ui.button("Toggle rules").clicked() {
                    for b in &mut v.din_rules {
                        *b = !*b;
                    }
                }
            });
            ui.separator();
            egui::ScrollArea::vertical().id_salt("din-rules-scroll").auto_shrink([false, false]).show(ui, |ui| {
                for (i, r) in d.rules.iter().enumerate() {
                    let hits = d.hits.get(i).copied().unwrap_or(0);
                    ui.checkbox(&mut v.din_rules[i], format!("{r} ({hits} occurences)"));
                }
            });
        });
        let (rules, m) = chord_matrix(d, &v.din_rules, v.din_self, v.din_correction);
        if m.iter().flatten().all(|x| *x == 0.0) {
            ui.weak("no flux between the rules shown");
            return;
        }
        let labels: Vec<String> = rules.iter().map(|&i| d.rules[i].clone()).collect();
        let layout = graph::chord_layout(&m);
        let positive = |i: usize, j: usize| d.fluxs.get(rules[i]).and_then(|l| l.get(rules[j])).is_none_or(|x| *x >= 0.0);
        graph::chord_ui(ui, &labels, &layout, &positive, &mut v.din_view);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_local() {
        assert_eq!(with_ext("snap.ka", "json"), "snap.json");
        assert_eq!(with_ext("flux", "dot"), "flux.dot");
        let mut v = Views::new();
        assert_eq!(v.local(), None);
        v.im_local = true;
        v.im_origin = 3;
        v.im_fwd = "2".into();
        v.im_bwd = "x".into();
        assert_eq!(v.local(), Some(LocalInfluence { origin: 3, fwd: Some(2), bwd: None, total: 1 }));
    }
}
