//! Graphs drawn on an egui canvas: the contact map, the influence map,
//! the species of a snapshot, the stories and the flux maps (a chord
//! diagram).
//!
//! Each graph has a deterministic layout (a function of the graph only,
//! in "model" units), drawn through a [`View`] (pan by dragging, zoom with
//! the wheel or the buttons). The names of the nodes are egui labels put
//! at their places, so a screen reader (and the tests) find them in the
//! accessibility tree. The same layouts are written as SVG.

use egui::{Color32, Pos2, Rect, Stroke, Vec2};
use kappa_gui_api::{ContactMap, ImNodeKind, InfluenceMap, SiteKind, Species, Story, StoryNodeKind};
use std::f32::consts::TAU;

/// Pan and zoom of a canvas
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub offset: Vec2,
    pub zoom: f32,
}

impl Default for View {
    fn default() -> Self {
        View { offset: Vec2::ZERO, zoom: 1.0 }
    }
}

impl View {
    /// A model point on the screen, for a canvas at `rect`
    pub fn to_screen(&self, rect: Rect, p: Pos2) -> Pos2 {
        rect.center() + self.offset + p.to_vec2() * self.zoom
    }

    pub fn zoom_by(&mut self, f: f32) {
        self.zoom = (self.zoom * f).clamp(0.1, 10.0);
    }
}

pub const AGENT_COLOR: Color32 = Color32::from_rgb(0xf2, 0xd7, 0xd5);
pub const BINDING_COLOR: Color32 = Color32::from_rgb(0xf5, 0xd0, 0x3b);
pub const INTERNAL_COLOR: Color32 = Color32::from_rgb(0x8c, 0xc8, 0x6c);
pub const COUNTER_COLOR: Color32 = Color32::from_rgb(0x7f, 0xb0, 0xe0);
pub const RULE_COLOR: Color32 = Color32::from_rgb(0x87, 0xce, 0xfa);
pub const VAR_COLOR: Color32 = Color32::from_rgb(0x8f, 0xd0, 0x8f);
pub const ACTIVATION: Color32 = Color32::from_rgb(0x2c, 0xa0, 0x2c);
pub const INHIBITION: Color32 = Color32::from_rgb(0xd6, 0x27, 0x28);

fn hex(c: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// `n` points on a circle of radius `r` (the first at the top, clockwise);
/// one point: the centre
fn circle(n: usize, r: f32) -> Vec<Pos2> {
    if n == 1 {
        return vec![Pos2::ZERO];
    }
    (0..n)
        .map(|i| {
            let a = TAU * i as f32 / n as f32 - TAU / 4.0;
            Pos2::new(r * a.cos(), r * a.sin())
        })
        .collect()
}

// ---------------------------------------------------------------------
// layered layout
// ---------------------------------------------------------------------

/// Graphs with more nodes than this are drawn layered, not on a circle
pub const LAYERED_ABOVE: usize = 15;

/// A deterministic layered layout (Sugiyama-like) of `half.len()` nodes
/// (`half`: each node's half size) and directed `edges`: the cycles are
/// broken by a depth-first search in node order (its back edges count
/// reversed), each node is put on the layer of its longest path from a
/// source, the order of each layer comes from barycentre sweeps (four
/// down and up passes, ties kept in the previous order), and the layers
/// are rows from the top, each centred. A function of the graph only.
pub fn layered(half: &[Vec2], edges: &[(usize, usize)]) -> Vec<Pos2> {
    let n = half.len();
    if n == 0 {
        return Vec::new();
    }
    let mut out: Vec<Vec<usize>> = vec![Vec::new(); n];
    for &(a, b) in edges {
        if a < n && b < n && a != b {
            out[a].push(b);
        }
    }
    for l in &mut out {
        l.sort_unstable();
        l.dedup();
    }
    // depth-first search in node order: back edges are reversed
    let mut state = vec![0u8; n];
    let mut dag: Vec<(usize, usize)> = Vec::new();
    for root in 0..n {
        if state[root] != 0 {
            continue;
        }
        let mut stack: Vec<(usize, usize)> = vec![(root, 0)];
        state[root] = 1;
        while let Some(&mut (v, ref mut k)) = stack.last_mut() {
            if *k < out[v].len() {
                let w = out[v][*k];
                *k += 1;
                match state[w] {
                    0 => {
                        dag.push((v, w));
                        state[w] = 1;
                        stack.push((w, 0));
                    }
                    1 => dag.push((w, v)),
                    _ => dag.push((v, w)),
                }
            } else {
                state[v] = 2;
                stack.pop();
            }
        }
    }
    dag.sort_unstable();
    dag.dedup();
    // longest path layering (Kahn, smallest node first)
    let mut preds: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut succs: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut indeg = vec![0usize; n];
    for &(a, b) in &dag {
        succs[a].push(b);
        preds[b].push(a);
        indeg[b] += 1;
    }
    let mut layer = vec![0usize; n];
    let mut ready: std::collections::BTreeSet<usize> = (0..n).filter(|&v| indeg[v] == 0).collect();
    while let Some(v) = ready.pop_first() {
        for &w in &succs[v] {
            layer[w] = layer[w].max(layer[v] + 1);
            indeg[w] -= 1;
            if indeg[w] == 0 {
                ready.insert(w);
            }
        }
    }
    let depth = layer.iter().copied().max().unwrap_or(0) + 1;
    let mut rows: Vec<Vec<usize>> = vec![Vec::new(); depth];
    for v in 0..n {
        rows[layer[v]].push(v);
    }
    // barycentre sweeps
    let mut pos = vec![0.0f32; n];
    let place = |rows: &Vec<Vec<usize>>, pos: &mut Vec<f32>| {
        for r in rows {
            let k = r.len().max(1) as f32;
            for (i, &v) in r.iter().enumerate() {
                pos[v] = (i as f32 + 0.5) / k;
            }
        }
    };
    place(&rows, &mut pos);
    for pass in 0..8 {
        let down = pass % 2 == 0;
        let order: Vec<usize> = if down { (1..depth).collect() } else { (0..depth.saturating_sub(1)).rev().collect() };
        for l in order {
            let nb = if down { &preds } else { &succs };
            let mut keyed: Vec<(f32, f32, usize)> = rows[l]
                .iter()
                .map(|&v| {
                    let ns = &nb[v];
                    let key = if ns.is_empty() { pos[v] } else { ns.iter().map(|&w| pos[w]).sum::<f32>() / ns.len() as f32 };
                    (key, pos[v], v)
                })
                .collect();
            keyed.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2)));
            rows[l] = keyed.into_iter().map(|(_, _, v)| v).collect();
            let k = rows[l].len().max(1) as f32;
            for (i, &v) in rows[l].iter().enumerate() {
                pos[v] = (i as f32 + 0.5) / k;
            }
        }
    }
    // coordinates: rows from the top, each centred on x = 0
    const GAP_X: f32 = 28.0;
    const GAP_Y: f32 = 56.0;
    let mut at = vec![Pos2::ZERO; n];
    let mut y = 0.0;
    for r in &rows {
        let h = r.iter().map(|&v| half[v].y).fold(0.0f32, f32::max);
        let width: f32 = r.iter().map(|&v| 2.0 * half[v].x).sum::<f32>() + GAP_X * r.len().saturating_sub(1) as f32;
        let mut x = -width / 2.0;
        for &v in r {
            at[v] = Pos2::new(x + half[v].x, y + h);
            x += 2.0 * half[v].x + GAP_X;
        }
        y += 2.0 * h + GAP_Y;
    }
    // centred on the origin
    let cy = y.max(GAP_Y) / 2.0 - GAP_Y / 2.0;
    at.into_iter().map(|p| Pos2::new(p.x, p.y - cy)).collect()
}

/// The edges of an undirected graph oriented for [`layered`]: away from
/// a root of each connected component (its node of most edges, the first
/// one on ties), by breadth-first search; edges within a level are left
/// out
pub fn orient_undirected(n: usize, edges: &[(usize, usize)]) -> Vec<(usize, usize)> {
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
    for &(a, b) in edges {
        if a < n && b < n && a != b {
            adj[a].push(b);
            adj[b].push(a);
        }
    }
    for l in &mut adj {
        l.sort_unstable();
        l.dedup();
    }
    let mut level = vec![usize::MAX; n];
    // roots: by decreasing degree, then index
    let mut by_degree: Vec<usize> = (0..n).collect();
    by_degree.sort_by_key(|&v| (std::cmp::Reverse(adj[v].len()), v));
    for root in by_degree {
        if level[root] != usize::MAX {
            continue;
        }
        level[root] = 0;
        let mut q = std::collections::VecDeque::from([root]);
        while let Some(v) = q.pop_front() {
            for &w in &adj[v] {
                if level[w] == usize::MAX {
                    level[w] = level[v] + 1;
                    q.push_back(w);
                }
            }
        }
    }
    let mut out = Vec::new();
    for (a, l) in adj.iter().enumerate() {
        for &b in l {
            if level[a] < level[b] {
                out.push((a, b));
            }
        }
    }
    out
}

// ---------------------------------------------------------------------
// contact map
// ---------------------------------------------------------------------

/// The contact map's layout: the agents on a circle (in KaSa's order),
/// each agent's sites around it; layered beyond [`LAYERED_ABOVE`] agents
/// ([`contact_layout_layered`])
#[derive(Debug, Clone, PartialEq)]
pub struct CmLayout {
    /// centre and radius of each agent
    pub agents: Vec<(Pos2, f32)>,
    /// each site's position
    pub sites: Vec<Vec<Pos2>>,
}

pub const AGENT_RADIUS: f32 = 30.0;
pub const SITE_RADIUS: f32 = 9.0;

pub fn contact_layout(m: &ContactMap) -> CmLayout {
    let n = m.agents.len();
    if n > LAYERED_ABOVE {
        return contact_layout_layered(m);
    }
    // room for the agents and their sites on the circle
    let r = if n <= 1 { 0.0 } else { (n as f32 * 2.6 * (AGENT_RADIUS + 3.0 * SITE_RADIUS) / TAU).max(110.0) };
    let centres = circle(n, r);
    let mut agents = Vec::new();
    let mut sites = Vec::new();
    for (a, c) in m.agents.iter().zip(centres) {
        agents.push((c, AGENT_RADIUS));
        let k = a.sites.len();
        let ring = AGENT_RADIUS + SITE_RADIUS + 2.0;
        // the sites start away from the centre of the map
        let base = if c == Pos2::ZERO { -TAU / 4.0 } else { c.y.atan2(c.x) - TAU / 2.0 + TAU / (2.0 * k.max(1) as f32) };
        sites.push(
            (0..k)
                .map(|j| {
                    let t = base + TAU * j as f32 / k as f32;
                    c + Vec2::new(ring * t.cos(), ring * t.sin())
                })
                .collect(),
        );
    }
    CmLayout { agents, sites }
}

/// The contact map's layered layout (more than [`LAYERED_ABOVE`] agents):
/// the agents by [`layered`] on the bonds between agents
/// ([`orient_undirected`]); each agent's sites around it, in their order,
/// turned so that the bound sites face their partners on average
pub fn contact_layout_layered(m: &ContactMap) -> CmLayout {
    let n = m.agents.len();
    let pairs: Vec<(usize, usize)> = m.bonds.iter().map(|&((i, _), (j, _))| (i, j)).collect();
    let max_label = |a: &kappa_gui_api::CmAgent| {
        a.sites.iter().map(|s| site_label(&s.name, s.kind, &s.states).chars().count()).max().unwrap_or(0) as f32
    };
    let half: Vec<Vec2> = m
        .agents
        .iter()
        .map(|a| {
            let r = AGENT_RADIUS + 2.0 * SITE_RADIUS + 2.0;
            Vec2::new(r + 4.0 * max_label(a).min(16.0) + 6.0, r + 14.0)
        })
        .collect();
    let centres = layered(&half, &orient_undirected(n, &pairs));
    let ring = AGENT_RADIUS + SITE_RADIUS + 2.0;
    let mut sites = Vec::new();
    for (i, a) in m.agents.iter().enumerate() {
        let c = centres[i];
        let k = a.sites.len();
        // the mean direction of the partners of the agent's bound sites
        let mut d = Vec2::ZERO;
        for &((x, _), (y, _)) in &m.bonds {
            if x == i && y != i {
                d += (centres[y] - c).normalized();
            } else if y == i && x != i {
                d += (centres[x] - c).normalized();
            }
        }
        let base = if d.length() > 1e-3 { d.y.atan2(d.x) } else { -TAU / 4.0 };
        sites.push(
            (0..k)
                .map(|j| {
                    let t = base + TAU * j as f32 / k.max(1) as f32;
                    c + Vec2::new(ring * t.cos(), ring * t.sin())
                })
                .collect(),
        );
    }
    CmLayout { agents: centres.into_iter().map(|c| (c, AGENT_RADIUS)).collect(), sites }
}

fn site_color(k: SiteKind) -> Color32 {
    match k {
        SiteKind::Binding => BINDING_COLOR,
        SiteKind::Internal => INTERNAL_COLOR,
        SiteKind::Counter => COUNTER_COLOR,
    }
}

/// A site's label: its name, and its states for an internal site
pub fn site_label(name: &str, kind: SiteKind, states: &[String]) -> String {
    if kind == SiteKind::Internal && !states.is_empty() {
        format!("{name}{{{}}}", states.join(" "))
    } else {
        name.to_string()
    }
}

/// A bond between two sites of the same place (a site bound to itself):
/// a small loop; else a line, bent when both sites are on one agent
fn bond_points(a: Pos2, b: Pos2, centre_a: Pos2, same_agent: bool) -> Vec<Pos2> {
    if a == b {
        let out = (a - centre_a).normalized() * 22.0;
        let side = Vec2::new(-out.y, out.x) * 0.5;
        return vec![a, a + out + side, a + out - side, a];
    }
    if same_agent {
        let mid = a + (b - a) * 0.5;
        let out = (mid - centre_a).normalized() * 30.0;
        return vec![a, mid + out, b];
    }
    vec![a, b]
}

/// Draw the contact map in `ui` (a canvas filling the space left) with
/// the view `v`; pan and zoom with the mouse
pub fn contact_map_ui(ui: &mut egui::Ui, m: &ContactMap, l: &CmLayout, v: &mut View) {
    let (rect, painter) = canvas(ui, v);
    let p = |x: Pos2| v.to_screen(rect, x);
    let z = v.zoom;
    for &((i, j), (i2, j2)) in &m.bonds {
        let pts = bond_points(l.sites[i][j], l.sites[i2][j2], l.agents[i].0, i == i2);
        let pts: Vec<Pos2> = pts.into_iter().map(p).collect();
        painter.add(egui::Shape::line(pts, Stroke::new(1.5, ui.visuals().text_color())));
    }
    for (i, a) in m.agents.iter().enumerate() {
        let (c, r) = l.agents[i];
        painter.circle(p(c), r * z, AGENT_COLOR, Stroke::new(1.0, Color32::DARK_RED));
        for (j, s) in a.sites.iter().enumerate() {
            painter.circle(p(l.sites[i][j]), SITE_RADIUS * z, site_color(s.kind), Stroke::new(1.0, Color32::GRAY));
        }
    }
    // the names, as labels (accessibility)
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    child.set_clip_rect(rect);
    let size = (13.0 * z).clamp(6.0, 40.0);
    for (i, a) in m.agents.iter().enumerate() {
        let (c, _) = l.agents[i];
        put_label(&mut child, p(c), size, egui::RichText::new(&a.name).strong().color(Color32::BLACK));
        for (j, s) in a.sites.iter().enumerate() {
            let at = l.sites[i][j];
            let text = site_label(&s.name, s.kind, &s.states);
            let out = label_offset((at - c).normalized(), text.chars().count(), size * 0.85, SITE_RADIUS * z);
            put_label(&mut child, p(at) + out, size * 0.85, egui::RichText::new(text));
        }
    }
}

/// The contact map as SVG (the layout drawn)
pub fn contact_map_svg(m: &ContactMap, l: &CmLayout) -> String {
    let (min, max) = bounds(l.agents.iter().map(|(c, r)| (*c, r + 2.0 * SITE_RADIUS + 40.0)));
    let mut s = svg_head(min, max);
    for &((i, j), (i2, j2)) in &m.bonds {
        let pts = bond_points(l.sites[i][j], l.sites[i2][j2], l.agents[i].0, i == i2);
        let d: Vec<String> = pts.iter().map(|q| format!("{:.1},{:.1}", q.x, q.y)).collect();
        s.push_str(&format!("<polyline class=\"bond\" points=\"{}\" fill=\"none\" stroke=\"#333\"/>\n", d.join(" ")));
    }
    for (i, a) in m.agents.iter().enumerate() {
        let (c, r) = l.agents[i];
        s.push_str(&format!(
            "<g class=\"agent\"><circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"{r}\" fill=\"{}\" stroke=\"#8b0000\"/>\
             <text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-weight=\"bold\">{}</text>\n",
            c.x,
            c.y,
            hex(AGENT_COLOR),
            c.x,
            c.y + 4.0,
            esc(&a.name)
        ));
        for (j, st) in a.sites.iter().enumerate() {
            let q = l.sites[i][j];
            let text = site_label(&st.name, st.kind, &st.states);
            let out = label_offset((q - c).normalized(), text.chars().count(), 11.0, SITE_RADIUS);
            s.push_str(&format!(
                "<circle class=\"site\" cx=\"{:.1}\" cy=\"{:.1}\" r=\"{SITE_RADIUS}\" fill=\"{}\" stroke=\"#888\"/>\
                 <text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-size=\"11\">{}</text>\n",
                q.x,
                q.y,
                hex(site_color(st.kind)),
                q.x + out.x,
                q.y + out.y + 4.0,
                esc(&text)
            ));
        }
        s.push_str("</g>\n");
    }
    s.push_str("</svg>\n");
    s
}

// ---------------------------------------------------------------------
// influence map
// ---------------------------------------------------------------------

/// The influence map's layout: the nodes on a circle in KaSa's order
/// (rules, then variables); layered ([`layered`], on the influences)
/// beyond [`LAYERED_ABOVE`] nodes
pub fn influence_layout(m: &InfluenceMap) -> Vec<Pos2> {
    let n = m.nodes.len();
    if n > LAYERED_ABOVE {
        let half: Vec<Vec2> = m.nodes.iter().map(|x| node_half_size(&node_text(&x.label))).collect();
        let edges: Vec<(usize, usize)> = m.edges.iter().map(|e| (e.from, e.to)).collect();
        return layered(&half, &edges);
    }
    // the circle holds the boxes side by side, with room between them
    let perimeter: f32 = m.nodes.iter().map(|x| 2.0 * node_half_size(&node_text(&x.label)).x + 24.0).sum();
    let r = if n <= 1 { 0.0 } else { (perimeter / TAU).max(120.0) };
    circle(n, r)
}

/// The half size of a node's box (its label, at most 30 characters)
pub fn node_half_size(label: &str) -> Vec2 {
    Vec2::new(4.0 * label.chars().count().min(30) as f32 + 8.0, 11.0)
}

/// The label drawn for a node (long rule texts cut)
pub fn node_text(label: &str) -> String {
    if label.chars().count() > 30 {
        format!("{}…", label.chars().take(29).collect::<String>())
    } else {
        label.to_string()
    }
}

/// Where an arc from `a` to `b` leaves `a` and reaches `b`'s box
fn arc_ends(a: Pos2, ha: Vec2, b: Pos2, hb: Vec2) -> (Pos2, Pos2) {
    let clip = |c: Pos2, h: Vec2, d: Vec2| -> Pos2 {
        let tx = if d.x.abs() > 1e-6 { h.x / d.x.abs() } else { f32::INFINITY };
        let ty = if d.y.abs() > 1e-6 { h.y / d.y.abs() } else { f32::INFINITY };
        c + d * tx.min(ty)
    };
    let d = b - a;
    (clip(a, ha, d), clip(b, hb, -d))
}

/// Draw the influence map; `selected`: the node to highlight. A click on
/// a node's name returns it.
pub fn influence_map_ui(ui: &mut egui::Ui, m: &InfluenceMap, l: &[Pos2], v: &mut View, selected: Option<usize>) -> Option<usize> {
    let (rect, painter) = canvas(ui, v);
    let p = |x: Pos2| v.to_screen(rect, x);
    let z = v.zoom;
    let half: Vec<Vec2> = m.nodes.iter().map(|n| node_half_size(&node_text(&n.label)) * z).collect();
    for e in &m.edges {
        let color = if e.positive { ACTIVATION } else { INHIBITION };
        let stroke = Stroke::new(1.4, color);
        let (a, b) = (p(l[e.from]), p(l[e.to]));
        if e.from == e.to {
            let c = a + Vec2::new(0.0, -half[e.from].y - 10.0 * z);
            painter.circle_stroke(c, 10.0 * z, stroke);
            continue;
        }
        let (s, t) = arc_ends(a, half[e.from], b, half[e.to]);
        painter.line_segment([s, t], stroke);
        let dir = (t - s).normalized();
        let side = Vec2::new(-dir.y, dir.x);
        if e.positive {
            let h = 8.0 * z;
            painter.add(egui::Shape::convex_polygon(vec![t, t - dir * h + side * h * 0.5, t - dir * h - side * h * 0.5], color, Stroke::NONE));
        } else {
            let h = 6.0 * z;
            painter.line_segment([t + side * h, t - side * h], Stroke::new(2.0, color));
        }
    }
    for (i, n) in m.nodes.iter().enumerate() {
        let r = Rect::from_center_size(p(l[i]), half[i] * 2.0);
        let fill = if n.kind == ImNodeKind::Rule { RULE_COLOR } else { VAR_COLOR };
        let stroke = if selected == Some(i) { Stroke::new(3.0, Color32::from_rgb(0x20, 0x40, 0xa0)) } else { Stroke::new(1.0, Color32::GRAY) };
        if n.kind == ImNodeKind::Rule {
            painter.rect(r, 3.0, fill, stroke, egui::StrokeKind::Middle);
        } else {
            painter.add(egui::Shape::ellipse_filled(r.center(), half[i], fill));
            painter.add(egui::Shape::ellipse_stroke(r.center(), half[i], stroke));
        }
    }
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    child.set_clip_rect(rect);
    let size = (12.0 * z).clamp(6.0, 36.0);
    let mut clicked = None;
    for (i, n) in m.nodes.iter().enumerate() {
        let b = egui::Button::new(egui::RichText::new(node_text(&n.label)).size(size).color(Color32::BLACK)).frame(false);
        let r = child.put(Rect::from_center_size(p(l[i]), half[i] * 2.0), b);
        let r = r.on_hover_text(&n.label);
        if r.clicked() {
            clicked = Some(i);
        }
    }
    clicked
}

/// The influence map as SVG (the layout drawn)
pub fn influence_map_svg(m: &InfluenceMap, l: &[Pos2]) -> String {
    let half: Vec<Vec2> = m.nodes.iter().map(|n| node_half_size(&node_text(&n.label))).collect();
    let (min, max) = bounds(l.iter().zip(&half).map(|(c, h)| (*c, h.x + 20.0)));
    let mut s = svg_head(min, max);
    s.push_str(
        "<defs><marker id=\"act\" viewBox=\"0 0 10 10\" refX=\"10\" refY=\"5\" markerWidth=\"8\" markerHeight=\"8\" orient=\"auto\">\
         <path d=\"M0,0 L10,5 L0,10 z\" fill=\"#2ca02c\"/></marker>\
         <marker id=\"inh\" viewBox=\"0 0 4 10\" refX=\"2\" refY=\"5\" markerWidth=\"4\" markerHeight=\"10\" orient=\"auto\">\
         <path d=\"M2,0 L2,10\" stroke=\"#d62728\" stroke-width=\"2\"/></marker></defs>\n",
    );
    for e in &m.edges {
        let (color, marker, class) = if e.positive { (ACTIVATION, "act", "activation") } else { (INHIBITION, "inh", "inhibition") };
        let (a, b) = arc_ends(l[e.from], half[e.from], l[e.to], half[e.to]);
        s.push_str(&format!(
            "<line class=\"{class}\" x1=\"{:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" stroke=\"{}\" marker-end=\"url(#{marker})\"><title>{}</title></line>\n",
            a.x,
            a.y,
            b.x,
            b.y,
            hex(color),
            esc(&e.label)
        ));
    }
    for (i, n) in m.nodes.iter().enumerate() {
        let (c, h) = (l[i], half[i]);
        let (shape, fill) = if n.kind == ImNodeKind::Rule {
            (format!("<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"3\"", c.x - h.x, c.y - h.y, 2.0 * h.x, 2.0 * h.y), RULE_COLOR)
        } else {
            (format!("<ellipse cx=\"{:.1}\" cy=\"{:.1}\" rx=\"{:.1}\" ry=\"{:.1}\"", c.x, c.y, h.x, h.y), VAR_COLOR)
        };
        s.push_str(&format!(
            "<g class=\"node\">{shape} fill=\"{}\" stroke=\"#888\"/><text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-size=\"11\">{}</text></g>\n",
            hex(fill),
            c.x,
            c.y + 4.0,
            esc(&node_text(&n.label))
        ));
    }
    s.push_str("</svg>\n");
    s
}

// ---------------------------------------------------------------------
// a species of a snapshot
// ---------------------------------------------------------------------

/// The layout of a species: its agents on a circle (in order)
pub fn species_layout(s: &Species) -> CmLayout {
    let n = s.agents.len();
    let r = if n <= 1 { 0.0 } else { (n as f32 * 2.4 * (AGENT_RADIUS + 2.0 * SITE_RADIUS) / TAU).max(90.0) };
    let centres = circle(n, r);
    let mut agents = Vec::new();
    let mut sites = Vec::new();
    for (a, c) in s.agents.iter().zip(centres) {
        agents.push((c, AGENT_RADIUS));
        let k = a.sites.len();
        let ring = AGENT_RADIUS + SITE_RADIUS + 2.0;
        let base = if c == Pos2::ZERO { -TAU / 4.0 } else { c.y.atan2(c.x) - TAU / 2.0 + TAU / (2.0 * k.max(1) as f32) };
        sites.push(
            (0..k)
                .map(|j| {
                    let t = base + TAU * j as f32 / k as f32;
                    c + Vec2::new(ring * t.cos(), ring * t.sin())
                })
                .collect(),
        );
    }
    CmLayout { agents, sites }
}

/// Draw a species (agents, their sites with their states, the bonds)
pub fn species_ui(ui: &mut egui::Ui, s: &Species, l: &CmLayout, v: &mut View) {
    let (rect, painter) = canvas(ui, v);
    let p = |x: Pos2| v.to_screen(rect, x);
    let z = v.zoom;
    for &((i, j), (i2, j2)) in &s.bonds {
        let pts: Vec<Pos2> = bond_points(l.sites[i][j], l.sites[i2][j2], l.agents[i].0, i == i2).into_iter().map(p).collect();
        painter.add(egui::Shape::line(pts, Stroke::new(1.5, ui.visuals().text_color())));
    }
    for (i, _) in s.agents.iter().enumerate() {
        let (c, r) = l.agents[i];
        painter.circle(p(c), r * z, AGENT_COLOR, Stroke::new(1.0, Color32::DARK_RED));
        for q in &l.sites[i] {
            painter.circle(p(*q), SITE_RADIUS * z, BINDING_COLOR, Stroke::new(1.0, Color32::GRAY));
        }
    }
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    child.set_clip_rect(rect);
    let size = (13.0 * z).clamp(6.0, 40.0);
    for (i, a) in s.agents.iter().enumerate() {
        let (c, _) = l.agents[i];
        put_label(&mut child, p(c), size, egui::RichText::new(&a.name).strong().color(Color32::BLACK));
        for (j, st) in a.sites.iter().enumerate() {
            let at = l.sites[i][j];
            let text = match &st.state {
                Some(x) => format!("{}{{{x}}}", st.name),
                None => st.name.clone(),
            };
            let out = label_offset((at - c).normalized(), text.chars().count(), size * 0.85, SITE_RADIUS * z);
            put_label(&mut child, p(at) + out, size * 0.85, egui::RichText::new(text));
        }
    }
}

// ---------------------------------------------------------------------
// stories
// ---------------------------------------------------------------------

pub const STORY_INIT: Color32 = Color32::from_rgb(0x8f, 0xd0, 0x8f);
pub const STORY_OBS: Color32 = Color32::from_rgb(0xf4, 0x8f, 0x8f);
pub const STORY_PERT: Color32 = Color32::from_rgb(0x5f, 0xb8, 0x5f);

fn story_fill(k: StoryNodeKind) -> Color32 {
    match k {
        StoryNodeKind::Init => STORY_INIT,
        StoryNodeKind::Obs => STORY_OBS,
        StoryNodeKind::Pert => STORY_PERT,
        StoryNodeKind::Rule | StoryNodeKind::Hidden => RULE_COLOR,
    }
}

/// The half size of a story event's box (a hidden event: a point)
fn story_half(s: &Story) -> Vec<Vec2> {
    s.nodes
        .iter()
        .map(|n| if n.kind == StoryNodeKind::Hidden { Vec2::splat(2.0) } else { node_half_size(&node_text(&n.label)) })
        .collect()
}

/// A story's layout: layered by depth ([`layered`] on its causal edges:
/// the first events at the top, the observable at the bottom)
pub fn story_layout(s: &Story) -> Vec<Pos2> {
    let edges: Vec<(usize, usize)> = s.edges.iter().filter(|e| !e.conflict).map(|e| (e.from, e.to)).collect();
    layered(&story_half(s), &edges)
}

/// Draw a story: its events (boxes by kind: init, rule, observable,
/// perturbation), the causal edges (arrows) and the conflicts (dotted,
/// with a bar)
pub fn story_ui(ui: &mut egui::Ui, s: &Story, l: &[Pos2], v: &mut View) {
    let (rect, painter) = canvas(ui, v);
    let p = |x: Pos2| v.to_screen(rect, x);
    let z = v.zoom;
    let half: Vec<Vec2> = story_half(s).into_iter().map(|h| h * z).collect();
    let ink = ui.visuals().text_color();
    for e in &s.edges {
        if e.from >= l.len() || e.to >= l.len() || e.from == e.to {
            continue;
        }
        let (a, b) = arc_ends(p(l[e.from]), half[e.from], p(l[e.to]), half[e.to]);
        let dir = (b - a).normalized();
        let side = Vec2::new(-dir.y, dir.x);
        if e.conflict {
            painter.add(egui::Shape::dashed_line(&[a, b], Stroke::new(1.2, INHIBITION), 4.0 * z, 3.0 * z));
            let h = 5.0 * z;
            painter.line_segment([b + side * h, b - side * h], Stroke::new(2.0, INHIBITION));
        } else {
            painter.line_segment([a, b], Stroke::new(1.3, ink));
            let h = 7.0 * z;
            painter.add(egui::Shape::convex_polygon(vec![b, b - dir * h + side * h * 0.5, b - dir * h - side * h * 0.5], ink, Stroke::NONE));
        }
    }
    for (i, n) in s.nodes.iter().enumerate() {
        if n.kind == StoryNodeKind::Hidden || i >= l.len() {
            continue;
        }
        let r = Rect::from_center_size(p(l[i]), half[i] * 2.0);
        painter.rect(r, 3.0, story_fill(n.kind), Stroke::new(1.0, Color32::GRAY), egui::StrokeKind::Middle);
    }
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    child.set_clip_rect(rect);
    let size = (12.0 * z).clamp(6.0, 36.0);
    for (i, n) in s.nodes.iter().enumerate() {
        if n.kind == StoryNodeKind::Hidden || i >= l.len() {
            continue;
        }
        let lab = egui::Label::new(egui::RichText::new(node_text(&n.label)).size(size).color(Color32::BLACK)).selectable(false);
        child.put(Rect::from_center_size(p(l[i]), half[i] * 2.0), lab).on_hover_text(&n.label);
    }
}

/// A story as SVG (the layout drawn)
pub fn story_svg(s: &Story, l: &[Pos2]) -> String {
    let half = story_half(s);
    let (min, max) = bounds(l.iter().zip(&half).map(|(c, h)| (*c, h.x + 20.0)));
    let mut out = svg_head(min, max);
    out.push_str(
        "<defs><marker id=\"arrow\" viewBox=\"0 0 10 10\" refX=\"10\" refY=\"5\" markerWidth=\"8\" markerHeight=\"8\" orient=\"auto\">\
         <path d=\"M0,0 L10,5 L0,10 z\" fill=\"#333\"/></marker></defs>\n",
    );
    for e in &s.edges {
        if e.from >= l.len() || e.to >= l.len() || e.from == e.to {
            continue;
        }
        let (a, b) = arc_ends(l[e.from], half[e.from], l[e.to], half[e.to]);
        let style = if e.conflict { "class=\"conflict\" stroke=\"#d62728\" stroke-dasharray=\"4 3\"" } else { "class=\"causal\" stroke=\"#333\" marker-end=\"url(#arrow)\"" };
        out.push_str(&format!("<line {style} x1=\"{:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\"/>\n", a.x, a.y, b.x, b.y));
    }
    for (i, n) in s.nodes.iter().enumerate() {
        if n.kind == StoryNodeKind::Hidden || i >= l.len() {
            continue;
        }
        let (c, h) = (l[i], half[i]);
        out.push_str(&format!(
            "<g class=\"event\"><rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"3\" fill=\"{}\" stroke=\"#888\"/>\
             <text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-size=\"11\">{}</text></g>\n",
            c.x - h.x,
            c.y - h.y,
            2.0 * h.x,
            2.0 * h.y,
            hex(story_fill(n.kind)),
            c.x,
            c.y + 4.0,
            esc(&node_text(&n.label))
        ));
    }
    out.push_str("</svg>\n");
    out
}

// ---------------------------------------------------------------------
// flux map: a chord diagram
// ---------------------------------------------------------------------

/// The geometry of a chord diagram (the old UI's `flux.js`, `d3.chord`
/// with a pad angle of 0.05 and the subgroups in decreasing order): each
/// rule an arc of the circle as long as its row's total, each pair of
/// rules a chord between the parts of their arcs given to each other
#[derive(Debug, Clone, PartialEq)]
pub struct ChordLayout {
    /// each group's start and end angle (radians, clockwise from the top)
    pub groups: Vec<(f32, f32)>,
    /// (i, j, angle in i's arc, angle in j's arc, width i->j, width j->i)
    pub chords: Vec<(usize, usize, f32, f32, f32, f32)>,
}

/// The chord diagram of the non-negative matrix `m` (`m[i][j]`: the flux
/// of rule i on rule j, after the correction chosen)
pub fn chord_layout(m: &[Vec<f64>]) -> ChordLayout {
    let n = m.len();
    let at = |i: usize, j: usize| m.get(i).and_then(|r| r.get(j)).copied().filter(|x| x.is_finite() && *x > 0.0).unwrap_or(0.0);
    let totals: Vec<f64> = (0..n).map(|i| (0..n).map(|j| at(i, j)).sum()).collect();
    let sum: f64 = totals.iter().sum();
    const PAD: f32 = 0.05;
    let free = (TAU - PAD * n as f32).max(0.0);
    let k = if sum > 0.0 { free as f64 / sum } else { 0.0 };
    let mut groups = Vec::with_capacity(n);
    // the angle of each (i, j) part: its middle and its width
    let mut part = vec![vec![(0.0f32, 0.0f32); n]; n];
    let mut a = 0.0f32;
    for (i, row) in part.iter_mut().enumerate() {
        let start = a;
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by(|&x, &y| at(i, y).total_cmp(&at(i, x)).then(x.cmp(&y)));
        for j in order {
            let w = (at(i, j) * k) as f32;
            row[j] = (a + w / 2.0, w);
            a += w;
        }
        groups.push((start, a));
        a += PAD;
    }
    let mut chords = Vec::new();
    for i in 0..n {
        for j in i..n {
            if at(i, j) > 0.0 || at(j, i) > 0.0 {
                chords.push((i, j, part[i][j].0, part[j][i].0, part[i][j].1, part[j][i].1));
            }
        }
    }
    ChordLayout { groups, chords }
}

/// The point of the circle of radius `r` at `angle` (clockwise from the top)
fn on_circle(r: f32, angle: f32) -> Pos2 {
    Pos2::new(r * angle.sin(), -r * angle.cos())
}

pub const CHORD_RADIUS: f32 = 220.0;

/// Draw a chord diagram: `labels` around, `positive[i][j]`: the colour
/// of the chord between i and j (green: activation, red: inhibition, by
/// the larger of its two fluxes)
pub fn chord_ui(ui: &mut egui::Ui, labels: &[String], l: &ChordLayout, positive: &dyn Fn(usize, usize) -> bool, v: &mut View) {
    let (rect, painter) = canvas(ui, v);
    let p = |x: Pos2| v.to_screen(rect, x);
    let r = CHORD_RADIUS;
    for &(i, j, ai, aj, wi, wj) in &l.chords {
        let pos = if wi >= wj { positive(i, j) } else { positive(j, i) };
        let color = if pos { ACTIVATION } else { INHIBITION };
        let width = (((wi + wj) / 2.0) * r * v.zoom).clamp(1.0, 40.0);
        let (s, t) = (p(on_circle(r, ai)), p(on_circle(r, aj)));
        let pts: Vec<Pos2> = if i == j {
            let out = p(on_circle(r * 0.8, ai));
            vec![s, out, s]
        } else {
            let c = p(Pos2::ZERO);
            (0..=24).map(|k| {
                let t_ = k as f32 / 24.0;
                let u = 1.0 - t_;
                Pos2::new(u * u * s.x + 2.0 * u * t_ * c.x + t_ * t_ * t.x, u * u * s.y + 2.0 * u * t_ * c.y + t_ * t_ * t.y)
            }).collect()
        };
        painter.add(egui::Shape::line(pts, Stroke::new(width, color.gamma_multiply(0.55))));
    }
    for &(a0, a1) in &l.groups {
        let k = ((a1 - a0) / 0.02).ceil().max(1.0) as usize;
        let pts: Vec<Pos2> = (0..=k).map(|x| p(on_circle(r + 6.0, a0 + (a1 - a0) * x as f32 / k as f32))).collect();
        painter.add(egui::Shape::line(pts, Stroke::new(8.0 * v.zoom.min(2.0), ui.visuals().text_color())));
    }
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    child.set_clip_rect(rect);
    let size = (12.0 * v.zoom).clamp(6.0, 30.0);
    for (i, &(a0, a1)) in l.groups.iter().enumerate() {
        let Some(name) = labels.get(i) else { continue };
        let mid = (a0 + a1) / 2.0;
        let chars = name.chars().count();
        let dir = on_circle(1.0, mid).to_vec2();
        let at = p(on_circle(r + 18.0, mid)) + Vec2::new(dir.x * 0.35 * size * chars as f32, dir.y * 0.6 * size);
        put_label(&mut child, at, size, egui::RichText::new(name));
    }
}

// ---------------------------------------------------------------------
// helpers
// ---------------------------------------------------------------------

/// A canvas filling the space left: dragging pans, the wheel zooms
fn canvas(ui: &mut egui::Ui, v: &mut View) -> (Rect, egui::Painter) {
    let size = ui.available_size().max(Vec2::new(200.0, 160.0));
    let (response, painter) = ui.allocate_painter(size, egui::Sense::click_and_drag());
    if response.dragged() {
        v.offset += response.drag_delta();
    }
    if response.hovered() {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll != 0.0 {
            v.zoom_by((scroll / 200.0).exp());
        }
    }
    painter.rect_filled(response.rect, 0.0, ui.visuals().extreme_bg_color);
    (response.rect, painter.with_clip_rect(response.rect))
}

/// Where to centre a site's label (of `chars` characters, font `size`)
/// so that it sits outside the site, away from its agent: `dir` is the
/// unit vector from the agent's centre to the site, `r` the site's radius
pub fn label_offset(dir: Vec2, chars: usize, size: f32, r: f32) -> Vec2 {
    let half = Vec2::new(0.32 * size * chars as f32, 0.6 * size);
    dir * (r + 3.0) + Vec2::new(dir.x * half.x, dir.y * half.y)
}

/// A label centred at `at`
fn put_label(ui: &mut egui::Ui, at: Pos2, size: f32, text: egui::RichText) {
    let text = text.size(size);
    let galley_size = Vec2::new(0.7 * size * text.text().chars().count() as f32 + 8.0, 1.5 * size);
    ui.put(Rect::from_center_size(at, galley_size), egui::Label::new(text).selectable(false));
}

fn bounds(items: impl Iterator<Item = (Pos2, f32)>) -> (Pos2, Pos2) {
    let mut min = Pos2::new(f32::INFINITY, f32::INFINITY);
    let mut max = Pos2::new(f32::NEG_INFINITY, f32::NEG_INFINITY);
    for (c, r) in items {
        min = min.min(c - Vec2::splat(r));
        max = max.max(c + Vec2::splat(r));
    }
    if !min.x.is_finite() {
        return (Pos2::new(-50.0, -50.0), Pos2::new(50.0, 50.0));
    }
    (min, max)
}

fn svg_head(min: Pos2, max: Pos2) -> String {
    let (w, h) = (max.x - min.x, max.y - min.y);
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w:.0}\" height=\"{h:.0}\" viewBox=\"{:.1} {:.1} {w:.1} {h:.1}\" font-family=\"sans-serif\">\n\
         <rect x=\"{:.1}\" y=\"{:.1}\" width=\"{w:.1}\" height=\"{h:.1}\" fill=\"white\"/>\n",
        min.x, min.y, min.x, min.y
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use kappa_gui_api::{CmAgent, CmSite, ImEdge, ImNode};

    fn cm() -> ContactMap {
        let site = |n: &str, kind| CmSite { name: n.into(), kind, states: if kind == SiteKind::Internal { vec!["u".into(), "p".into()] } else { vec![] } };
        ContactMap {
            agents: vec![
                CmAgent { name: "A".into(), sites: vec![site("x", SiteKind::Binding), site("c", SiteKind::Binding)] },
                CmAgent { name: "B".into(), sites: vec![site("x", SiteKind::Binding)] },
                CmAgent { name: "C".into(), sites: vec![site("x1", SiteKind::Internal), site("x1", SiteKind::Binding)] },
            ],
            bonds: vec![((0, 0), (1, 0)), ((0, 1), (2, 1)), ((0, 1), (0, 1))],
            ..ContactMap::default()
        }
    }

    #[test]
    fn contact_layout_is_deterministic_and_apart() {
        let m = cm();
        let l = contact_layout(&m);
        assert_eq!(l, contact_layout(&m));
        assert_eq!(l.agents.len(), 3);
        assert_eq!(l.sites.iter().map(Vec::len).collect::<Vec<_>>(), [2, 1, 2]);
        // agents do not overlap; sites sit on their agent's ring
        for i in 0..3 {
            for j in i + 1..3 {
                assert!(l.agents[i].0.distance(l.agents[j].0) > 2.0 * (AGENT_RADIUS + 2.0 * SITE_RADIUS));
            }
            for s in &l.sites[i] {
                assert!((s.distance(l.agents[i].0) - (AGENT_RADIUS + SITE_RADIUS + 2.0)).abs() < 0.01);
            }
        }
        let svg = contact_map_svg(&m, &l);
        assert_eq!(svg.matches("class=\"agent\"").count(), 3);
        assert_eq!(svg.matches("class=\"site\"").count(), 5);
        assert_eq!(svg.matches("class=\"bond\"").count(), 3);
        assert!(svg.contains(">x1{u p}</text>"));
    }

    #[test]
    fn influence_layout_and_svg() {
        let node = |i: i64, kind, label: &str| ImNode { kind, id: i, flat: i, label: label.into(), range: None };
        let m = InfluenceMap {
            nodes: vec![node(0, ImNodeKind::Rule, "a.b"), node(1, ImNodeKind::Rule, "a.b_op"), node(0, ImNodeKind::Var, "AB")],
            edges: vec![
                ImEdge { from: 0, to: 2, positive: true, label: "[0->0]".into() },
                ImEdge { from: 1, to: 2, positive: false, label: "[0->0]".into() },
            ],
            ..InfluenceMap::default()
        };
        let l = influence_layout(&m);
        assert_eq!(l, influence_layout(&m));
        assert_eq!(l.len(), 3);
        let svg = influence_map_svg(&m, &l);
        assert_eq!(svg.matches("class=\"activation\"").count(), 1);
        assert_eq!(svg.matches("class=\"inhibition\"").count(), 1);
        assert_eq!(svg.matches("<rect x=").count() - 1, 2);
        assert_eq!(svg.matches("<ellipse").count(), 1);
        assert_eq!(node_text(&"x".repeat(40)).chars().count(), 30);
    }
    #[test]
    fn layered_layout() {
        // a DAG with a long edge and a diamond: layers by longest path,
        // each edge going down, no overlap in a row, deterministic
        let half = vec![Vec2::new(20.0, 10.0); 6];
        let edges = [(0, 1), (0, 2), (1, 3), (2, 3), (3, 4), (0, 4), (5, 4)];
        let l = layered(&half, &edges);
        assert_eq!(l, layered(&half, &edges));
        for &(a, b) in &edges {
            assert!(l[a].y < l[b].y, "{a} -> {b}");
        }
        assert_eq!(l[1].y, l[2].y);
        for i in 0..6 {
            for j in i + 1..6 {
                if (l[i].y - l[j].y).abs() < 0.1 {
                    assert!((l[i].x - l[j].x).abs() >= 40.0, "{i} and {j} overlap");
                }
            }
        }
        // a cycle is broken (a back edge counts reversed), self loops ignored
        let c = layered(&half[..3], &[(0, 1), (1, 2), (2, 0), (1, 1)]);
        assert!(c[0].y < c[1].y && c[1].y < c[2].y);
        assert_eq!(layered(&[], &[]), Vec::<Pos2>::new());
        assert_eq!(layered(&half[..1], &[]).len(), 1);
        // the barycentre order: the children of the left parent on the left
        let half = vec![Vec2::new(10.0, 10.0); 6];
        let l = layered(&half, &[(0, 5), (1, 4), (0, 3), (1, 2)]);
        assert!(l[0].x < l[1].x, "{l:?}");
        assert!(l[3].x.max(l[5].x) < l[2].x.min(l[4].x), "{l:?}");
    }

    #[test]
    fn undirected_orientation() {
        // a star around 2 and a separate pair: away from the roots
        let o = orient_undirected(6, &[(0, 2), (1, 2), (2, 3), (4, 5), (3, 3)]);
        assert_eq!(o, vec![(2, 0), (2, 1), (2, 3), (4, 5)]);
    }

    #[test]
    fn big_contact_map_is_layered() {
        let site = |n: &str| CmSite { name: n.into(), kind: SiteKind::Binding, states: vec![] };
        let n = 18;
        let m = ContactMap {
            agents: (0..n).map(|i| CmAgent { name: format!("A{i}"), sites: vec![site("l"), site("r")] }).collect(),
            bonds: (0..n - 1).map(|i| ((i, 1), (i + 1, 0))).collect(),
            ..ContactMap::default()
        };
        let l = contact_layout(&m);
        assert_eq!(l, contact_layout_layered(&m));
        for i in 0..n {
            for j in i + 1..n {
                assert!(l.agents[i].0.distance(l.agents[j].0) > 2.0 * (AGENT_RADIUS + 2.0 * SITE_RADIUS));
            }
            for s in &l.sites[i] {
                assert!((s.distance(l.agents[i].0) - (AGENT_RADIUS + SITE_RADIUS + 2.0)).abs() < 0.01);
            }
        }
        // 15 agents or fewer: the circle
        let small = ContactMap { agents: m.agents[..3].to_vec(), bonds: vec![((0, 1), (1, 0))], ..ContactMap::default() };
        assert_ne!(contact_layout(&small), contact_layout_layered(&small));
    }

    #[test]
    fn story_layout_and_svg() {
        use kappa_gui_api::{StoryEdge, StoryMode, StoryNode};
        let node = |l: &str, kind| StoryNode { label: l.into(), kind };
        let s = Story {
            mode: StoryMode::Weak,
            id: 0,
            hits: vec![],
            nodes: vec![node("Intro A", StoryNodeKind::Init), node("Intro B", StoryNodeKind::Init), node("a.b", StoryNodeKind::Rule), node("AB", StoryNodeKind::Obs), node("", StoryNodeKind::Hidden)],
            edges: vec![
                StoryEdge { from: 0, to: 2, conflict: false },
                StoryEdge { from: 1, to: 2, conflict: false },
                StoryEdge { from: 2, to: 3, conflict: false },
                StoryEdge { from: 3, to: 0, conflict: true },
            ],
            file: None,
        };
        let l = story_layout(&s);
        assert!(l[0].y < l[2].y && l[2].y < l[3].y && l[0].y == l[1].y);
        let svg = story_svg(&s, &l);
        assert_eq!(svg.matches("class=\"event\"").count(), 4);
        assert_eq!(svg.matches("class=\"causal\"").count(), 3);
        assert_eq!(svg.matches("class=\"conflict\"").count(), 1);
    }

    #[test]
    fn chord_geometry() {
        // rule 0 -> 1: 3, 1 -> 0: 1, 2: nothing
        let m = vec![vec![0.0, 3.0, 0.0], vec![1.0, 0.0, 0.0], vec![0.0, 0.0, 0.0]];
        let c = chord_layout(&m);
        assert_eq!(c.groups.len(), 3);
        let span = |g: (f32, f32)| g.1 - g.0;
        assert!((span(c.groups[0]) / span(c.groups[1]) - 3.0).abs() < 1e-3);
        assert_eq!(span(c.groups[2]), 0.0);
        // the arcs and pads fill the circle
        let total: f32 = c.groups.iter().map(|g| span(*g)).sum::<f32>() + 0.05 * 3.0;
        assert!((total - TAU).abs() < 1e-3);
        assert_eq!(c.chords.len(), 1);
        let (i, j, ai, aj, wi, wj) = c.chords[0];
        assert_eq!((i, j), (0, 1));
        assert!(ai > c.groups[0].0 && ai < c.groups[0].1 && aj > c.groups[1].0 && aj < c.groups[1].1);
        assert!((wi / wj - 3.0).abs() < 1e-3);
        assert!(chord_layout(&[]).groups.is_empty());
    }
}
