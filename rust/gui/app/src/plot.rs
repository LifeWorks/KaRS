//! The plot's data side: the old UI's plot window (number of points,
//! offset), the X axis choice, the colours, and the SVG export (one
//! polyline per column against the column chosen as X axis, axes with
//! ticks, linear or log scales, a legend). Pure functions; the egui_plot
//! view is in `app.rs`.

use kappa_gui_api::{Plot, PlotLimit};

pub const WIDTH: f64 = 720.;
pub const HEIGHT: f64 = 420.;
const LEFT: f64 = 64.;
const RIGHT: f64 = 16.;
const TOP: f64 = 30.;
const BOTTOM: f64 = 40.;

/// A categorical palette (distinct in light and dark), cycled
pub const COLORS: &[&str] =
    &["#1f77b4", "#d62728", "#2ca02c", "#ff7f0e", "#9467bd", "#8c564b", "#e377c2", "#17becf", "#bcbd22", "#7f7f7f"];

#[derive(Debug, Clone, PartialEq)]
pub struct Tick {
    /// position on its axis, in SVG units
    pub at: f64,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Series {
    pub name: String,
    pub color: &'static str,
    /// the `points` attribute of the polyline
    pub points: String,
}

/// An entry of the legend drawn in the SVG (above the plot area)
#[derive(Debug, Clone, PartialEq)]
pub struct LegendItem {
    pub name: String,
    pub color: &'static str,
    pub x: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Geometry {
    pub x_ticks: Vec<Tick>,
    pub y_ticks: Vec<Tick>,
    pub series: Vec<Series>,
    /// the plot area: left, top, right, bottom
    pub area: (f64, f64, f64, f64),
    pub x_label: String,
    pub legend: Vec<LegendItem>,
}

/// [`color_of`] as an egui colour
pub fn egui_color(col: usize, n: usize) -> egui::Color32 {
    let h = color_of(col, n).trim_start_matches('#');
    let byte = |i: usize| h.get(i..i + 2).and_then(|x| u8::from_str_radix(x, 16).ok()).unwrap_or(0x80);
    egui::Color32::from_rgb(byte(0), byte(2), byte(4))
}

/// The colour of column `col` of a plot of `n` columns: the observables
/// (columns 1..n) first, then the time, as the old `plot.js` numbers them
pub fn color_of(col: usize, n: usize) -> &'static str {
    let i = if col == 0 { n.saturating_sub(1) } else { col - 1 };
    COLORS[i % COLORS.len()]
}

/// The choices of X axis, in the old UI's order (`#plot-axis-select`: the
/// observables, then the time): (option value, column)
pub fn axis_options(n: usize) -> Vec<(usize, usize)> {
    (1..n).chain(std::iter::once(0)).enumerate().take(n).collect()
}

/// The lines to ask the engine for (the old `tab_plot.ml`): the last
/// `points` lines while the simulation runs; once paused, `points` lines
/// from `offset` (default: the last ones), and the offset slider's
/// (value, maximum) when there is more than one window
pub fn window(running: bool, size: i64, points: i64, offset: Option<i64>) -> (PlotLimit, Option<(i64, i64)>) {
    if running {
        return (PlotLimit { offset: None, points: Some(points) }, None);
    }
    let max = (size - points).max(0);
    if max == 0 {
        return (PlotLimit { offset: None, points: Some(points) }, None);
    }
    let cur = offset.unwrap_or(max).clamp(0, max);
    (PlotLimit { offset: Some(cur), points: Some(points) }, Some((cur, max)))
}

/// "Nice" tick values covering `[lo, hi]` (about `n` of them)
pub fn nice_ticks(lo: f64, hi: f64, n: usize) -> Vec<f64> {
    if !(lo.is_finite() && hi.is_finite()) || n == 0 {
        return Vec::new();
    }
    if hi <= lo {
        return vec![lo];
    }
    let raw = (hi - lo) / n as f64;
    let mag = 10f64.powf(raw.log10().floor());
    let step = [1., 2., 5., 10.].iter().map(|m| m * mag).find(|s| *s >= raw).unwrap_or(10. * mag);
    let first = (lo / step).ceil() as i64;
    let last = (hi / step).floor() as i64;
    (first..=last).map(|k| k as f64 * step).collect()
}

pub fn tick_label(v: f64) -> String {
    if v != 0. && (v.abs() >= 1e5 || v.abs() < 1e-3) {
        format!("{v:.1e}")
    } else {
        let s = format!("{v:.4}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

/// A scale: data value to SVG coordinate (`None`: not drawable, e.g. 0 on
/// a log scale)
struct Scale {
    lo: f64,
    hi: f64,
    from: f64,
    to: f64,
    log: bool,
}

impl Scale {
    fn new(values: impl Iterator<Item = f64>, log: bool, from: f64, to: f64) -> Scale {
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for v in values.filter(|v| v.is_finite() && (!log || *v > 0.)) {
            let v = if log { v.log10() } else { v };
            lo = lo.min(v);
            hi = hi.max(v);
        }
        if !lo.is_finite() {
            (lo, hi) = (0., 1.);
        }
        if hi <= lo {
            hi = lo + 1.;
        }
        Scale { lo, hi, from, to, log }
    }

    fn at(&self, v: f64) -> Option<f64> {
        let v = if self.log {
            if v > 0. {
                v.log10()
            } else {
                return None;
            }
        } else {
            v
        };
        v.is_finite().then(|| self.from + (v - self.lo) / (self.hi - self.lo) * (self.to - self.from))
    }

    fn ticks(&self) -> Vec<Tick> {
        if self.log {
            let (a, b) = (self.lo.ceil() as i64, self.hi.floor() as i64);
            (a..=b)
                .filter_map(|k| {
                    let v = 10f64.powi(k as i32);
                    self.at(v).map(|at| Tick { at, label: tick_label(v) })
                })
                .collect()
        } else {
            nice_ticks(self.lo, self.hi, 6).into_iter().filter_map(|v| self.at(v).map(|at| Tick { at, label: tick_label(v) })).collect()
        }
    }
}

/// The geometry of `p` with column `x_col` as X axis (`visible[c]`:
/// draw column `c`; the X column is never drawn)
pub fn geometry(p: &Plot, x_col: usize, log_x: bool, log_y: bool, visible: &[bool]) -> Geometry {
    let area = (LEFT, TOP, WIDTH - RIGHT, HEIGHT - BOTTOM);
    let n = p.legend.len();
    let x_col = if x_col < n { x_col } else { 0 };
    let shown = |c: usize| c != x_col && visible.get(c).copied().unwrap_or(true);
    let xs = Scale::new(p.series.iter().filter_map(|l| l.get(x_col).copied().flatten()), log_x, area.0, area.2);
    let ys = Scale::new(
        p.series.iter().flat_map(|l| l.iter().enumerate().filter(|(c, _)| shown(*c)).filter_map(|(_, v)| *v)),
        log_y,
        area.3,
        area.1,
    );
    let cols: Vec<usize> = (1..n).chain(std::iter::once(0)).filter(|c| c < &n && shown(*c)).collect();
    let series = cols
        .iter()
        .map(|&c| {
            let mut points = String::new();
            for l in &p.series {
                let (Some(Some(t)), Some(Some(v))) = (l.get(x_col), l.get(c)) else { continue };
                if let (Some(x), Some(y)) = (xs.at(*t), ys.at(*v)) {
                    if !points.is_empty() {
                        points.push(' ');
                    }
                    points.push_str(&format!("{x:.2},{y:.2}"));
                }
            }
            Series { name: p.legend[c].clone(), color: color_of(c, n), points }
        })
        .collect();
    let mut legend = Vec::new();
    let mut x = LEFT;
    for &c in &cols {
        legend.push(LegendItem { name: p.legend[c].clone(), color: color_of(c, n), x });
        x += 22. + 7. * p.legend[c].chars().count() as f64;
    }
    Geometry {
        x_ticks: xs.ticks(),
        y_ticks: ys.ticks(),
        series,
        area,
        x_label: p.legend.get(x_col).cloned().unwrap_or_default(),
        legend,
    }
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// The plot as an SVG document (the old UI's "svg" export of its plot):
/// what [`geometry`] draws, with axes, ticks and legend
pub fn to_svg(p: &Plot, x_col: usize, log_x: bool, log_y: bool, visible: &[bool]) -> String {
    let g = geometry(p, x_col, log_x, log_y, visible);
    let (l, t, r, b) = g.area;
    let mut o = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{WIDTH}\" height=\"{HEIGHT}\" viewBox=\"0 0 {WIDTH} {HEIGHT}\" font-family=\"sans-serif\" font-size=\"11\">\n"
    );
    o.push_str(&format!("<rect x=\"0\" y=\"0\" width=\"{WIDTH}\" height=\"{HEIGHT}\" fill=\"white\"/>\n"));
    o.push_str(&format!(
        "<g stroke=\"#444\" fill=\"none\"><line x1=\"{l}\" y1=\"{b}\" x2=\"{r}\" y2=\"{b}\"/><line x1=\"{l}\" y1=\"{t}\" x2=\"{l}\" y2=\"{b}\"/></g>\n"
    ));
    for tk in &g.x_ticks {
        o.push_str(&format!(
            "<line x1=\"{x:.2}\" y1=\"{b}\" x2=\"{x:.2}\" y2=\"{y2}\" stroke=\"#444\"/><text x=\"{x:.2}\" y=\"{ty}\" text-anchor=\"middle\">{}</text>\n",
            xml_escape(&tk.label),
            x = tk.at,
            y2 = b + 4.,
            ty = b + 16.
        ));
    }
    for tk in &g.y_ticks {
        o.push_str(&format!(
            "<line x1=\"{x1}\" y1=\"{y:.2}\" x2=\"{l}\" y2=\"{y:.2}\" stroke=\"#444\"/><text x=\"{tx}\" y=\"{ty:.2}\" text-anchor=\"end\">{}</text>\n",
            xml_escape(&tk.label),
            x1 = l - 4.,
            y = tk.at,
            tx = l - 6.,
            ty = tk.at + 4.
        ));
    }
    o.push_str(&format!(
        "<text x=\"{:.2}\" y=\"{}\" text-anchor=\"middle\">{}</text>\n",
        (l + r) / 2.,
        HEIGHT - 6.,
        xml_escape(&g.x_label)
    ));
    for s in &g.series {
        o.push_str(&format!(
            "<polyline fill=\"none\" stroke=\"{}\" stroke-width=\"1.5\" points=\"{}\"><title>{}</title></polyline>\n",
            s.color,
            s.points,
            xml_escape(&s.name)
        ));
    }
    for it in &g.legend {
        o.push_str(&format!(
            "<rect x=\"{x:.2}\" y=\"10\" width=\"12\" height=\"10\" fill=\"{c}\"/><text x=\"{tx:.2}\" y=\"19\">{}</text>\n",
            xml_escape(&it.name),
            x = it.x,
            c = it.color,
            tx = it.x + 16.
        ));
    }
    o.push_str("</svg>\n");
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ticks() {
        assert_eq!(nice_ticks(0., 100., 5), vec![0., 20., 40., 60., 80., 100.]);
        assert_eq!(nice_ticks(0., 1., 4), vec![0., 0.5, 1.]);
        assert_eq!(nice_ticks(3., 3., 4), vec![3.]);
        assert!(nice_ticks(f64::NAN, 1., 4).is_empty());
    }

    #[test]
    fn polylines() {
        let p = Plot {
            legend: vec!["[T]".into(), "a".into(), "b".into()],
            series: vec![vec![Some(0.), Some(0.), Some(10.)], vec![Some(1.), Some(5.), None], vec![Some(2.), Some(10.), Some(0.)]],
        };
        let g = geometry(&p, 0, false, false, &[]);
        assert_eq!(g.series.len(), 2);
        assert_eq!(g.series[0].points, format!("{:.2},{:.2} {:.2},{:.2} {:.2},{:.2}", LEFT, HEIGHT - BOTTOM, (LEFT + WIDTH - RIGHT) / 2., (TOP + HEIGHT - BOTTOM) / 2., WIDTH - RIGHT, TOP));
        // a missing value is skipped
        assert_eq!(g.series[1].points.split(' ').count(), 2);
        // log scales skip 0
        let g = geometry(&p, 0, true, true, &[true, true, false]);
        assert_eq!(g.series.len(), 1);
        assert_eq!(g.legend.len(), 1);
        assert_eq!(g.series[0].points.split(' ').count(), 2);
        assert!(g.x_ticks.iter().all(|t| t.at.is_finite()));
    }

    #[test]
    fn x_axis_choice() {
        let p = Plot {
            legend: vec!["[T]".into(), "a".into(), "b".into()],
            series: vec![vec![Some(0.), Some(1.), Some(10.)], vec![Some(1.), Some(2.), Some(20.)]],
        };
        // the old select: the observables, then the time
        assert_eq!(axis_options(3), vec![(0, 1), (1, 2), (2, 0)]);
        // "a" as X: "b" and the time are drawn, "b" from (1, 10) to (2, 20)
        let g = geometry(&p, 1, false, false, &[]);
        assert_eq!(g.x_label, "a");
        assert_eq!(g.series.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["b", "[T]"]);
        let first = format!("{:.2},{:.2}", LEFT, (TOP + HEIGHT - BOTTOM) / 2.);
        assert_eq!(g.series[0].points.split(' ').next(), Some(first.as_str()));
        assert_eq!(g.series[1].color, color_of(0, 3));
        assert_ne!(color_of(0, 3), color_of(1, 3));
        // hiding a column
        assert_eq!(geometry(&p, 1, false, false, &[false, true, false]).series.len(), 0);
    }

    #[test]
    fn svg_export() {
        let p = Plot {
            legend: vec!["[T]".into(), "a<b".into(), "c".into()],
            series: vec![vec![Some(0.), Some(1.), Some(10.)], vec![Some(1.), Some(2.), Some(20.)]],
        };
        let s = to_svg(&p, 0, false, false, &[true, true, false]);
        assert!(s.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\""));
        assert!(s.trim_end().ends_with("</svg>"));
        assert_eq!(s.matches("<polyline").count(), 1);
        assert!(s.contains("<title>a&lt;b</title>"));
        assert!(!s.contains("a<b"));
        assert_eq!(to_svg(&p, 0, true, true, &[]).matches("<polyline").count(), 2);
        assert_eq!(egui_color(1, 3), egui::Color32::from_rgb(0x1f, 0x77, 0xb4));
    }

    #[test]
    fn plot_window() {
        // running: the last points
        assert_eq!(window(true, 2000, 1000, Some(3)), (PlotLimit { offset: None, points: Some(1000) }, None));
        // paused, everything fits: no slider
        assert_eq!(window(false, 101, 1000, None), (PlotLimit { offset: None, points: Some(1000) }, None));
        // paused, more lines: the last window by default, then the chosen one, clamped
        assert_eq!(window(false, 2001, 1000, None), (PlotLimit { offset: Some(1001), points: Some(1000) }, Some((1001, 1001))));
        assert_eq!(window(false, 2001, 1000, Some(83)), (PlotLimit { offset: Some(83), points: Some(1000) }, Some((83, 1001))));
        assert_eq!(window(false, 2001, 50, Some(5000)).1, Some((1951, 1951)));
    }
}
