//! The plot as SVG geometry: one polyline per observable against the
//! time (`legend[0]`), axes with ticks, linear or log scales. Pure
//! functions (tested natively); the Leptos view is in `app.rs`.

use kappa_gui_api::Plot;

pub const WIDTH: f64 = 720.;
pub const HEIGHT: f64 = 420.;
const LEFT: f64 = 64.;
const RIGHT: f64 = 16.;
const TOP: f64 = 16.;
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

#[derive(Debug, Clone, PartialEq)]
pub struct Geometry {
    pub x_ticks: Vec<Tick>,
    pub y_ticks: Vec<Tick>,
    pub series: Vec<Series>,
    /// the plot area: left, top, right, bottom
    pub area: (f64, f64, f64, f64),
    pub x_label: String,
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

fn label(v: f64) -> String {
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
                    self.at(v).map(|at| Tick { at, label: label(v) })
                })
                .collect()
        } else {
            nice_ticks(self.lo, self.hi, 6).into_iter().filter_map(|v| self.at(v).map(|at| Tick { at, label: label(v) })).collect()
        }
    }
}

/// The geometry of `p` (`visible[i]`: draw observable `i`, `legend[i+1]`)
pub fn geometry(p: &Plot, log_x: bool, log_y: bool, visible: &[bool]) -> Geometry {
    let area = (LEFT, TOP, WIDTH - RIGHT, HEIGHT - BOTTOM);
    let shown = |i: usize| visible.get(i).copied().unwrap_or(true);
    let xs = Scale::new(p.series.iter().filter_map(|l| l.first().copied().flatten()), log_x, area.0, area.2);
    let ys = Scale::new(
        p.series.iter().flat_map(|l| l.iter().skip(1).enumerate().filter(|(i, _)| shown(*i)).filter_map(|(_, v)| *v)),
        log_y,
        area.3,
        area.1,
    );
    let series = p
        .legend
        .iter()
        .skip(1)
        .enumerate()
        .filter(|(i, _)| shown(*i))
        .map(|(i, name)| {
            let mut points = String::new();
            for l in &p.series {
                let (Some(Some(t)), Some(Some(v))) = (l.first(), l.get(i + 1)) else { continue };
                if let (Some(x), Some(y)) = (xs.at(*t), ys.at(*v)) {
                    if !points.is_empty() {
                        points.push(' ');
                    }
                    points.push_str(&format!("{x:.2},{y:.2}"));
                }
            }
            Series { name: name.clone(), color: COLORS[i % COLORS.len()], points }
        })
        .collect();
    Geometry {
        x_ticks: xs.ticks(),
        y_ticks: ys.ticks(),
        series,
        area,
        x_label: p.legend.first().cloned().unwrap_or_default(),
    }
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
        let g = geometry(&p, false, false, &[]);
        assert_eq!(g.series.len(), 2);
        assert_eq!(g.series[0].points, format!("{:.2},{:.2} {:.2},{:.2} {:.2},{:.2}", LEFT, HEIGHT - BOTTOM, (LEFT + WIDTH - RIGHT) / 2., (TOP + HEIGHT - BOTTOM) / 2., WIDTH - RIGHT, TOP));
        // a missing value is skipped
        assert_eq!(g.series[1].points.split(' ').count(), 2);
        // log scales skip 0
        let g = geometry(&p, true, true, &[true, false]);
        assert_eq!(g.series.len(), 1);
        assert_eq!(g.series[0].points.split(' ').count(), 2);
        assert!(g.x_ticks.iter().all(|t| t.at.is_finite()));
    }
}
