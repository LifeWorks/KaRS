//! Graphs drawn on an egui canvas: the contact map, the influence map
//! and the species of a snapshot.
//!
//! Each graph has a deterministic layout (a function of the graph only,
//! in "model" units), drawn through a [`View`] (pan by dragging, zoom with
//! the wheel or the buttons). The names of the nodes are egui labels put
//! at their places, so a screen reader (and the tests) find them in the
//! accessibility tree. The same layouts are written as SVG.

use egui::{Color32, Pos2, Rect, Stroke, Vec2};
use kappa_gui_api::{ContactMap, ImNodeKind, InfluenceMap, SiteKind, Species};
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
// contact map
// ---------------------------------------------------------------------

/// The contact map's layout: the agents on a circle (in KaSa's order),
/// each agent's sites around it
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
/// (rules, then variables)
pub fn influence_layout(m: &InfluenceMap) -> Vec<Pos2> {
    let n = m.nodes.len();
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
}
