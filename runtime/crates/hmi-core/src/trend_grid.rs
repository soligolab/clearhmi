//! The grid and the value axis of the trend (plan
//! `docs/plans/2026-12-10-grafici-trend-e-barre.md`, phase G1). The trend
//! takes the grid fields of the bar chart (phase B3): `grid_style`,
//! `grid_line_width`, `grid_major_every`, `zero_line`.
//!
//! The decisions of the maintainer (12-12-2026):
//! - the numbers of the shared axis are always round ([`nice_axis`], about 5
//!   ticks, the 5 numbers of before). A scale from the values moves out to a
//!   multiple of the step; a fixed scale (`y_min`/`y_max`, a Y zoom) stays
//!   exact. The horizontal lines go on the ticks;
//! - the time axis keeps its 4 divisions. Style, width and minor lines apply
//!   to its lines too;
//! - `zero_line` is off when the field is absent (on the bar chart it is on).
//!
//! The log scale keeps the 4 divisions of before: its numbers are not round.
//! Without a trace on the shared scale there are no numbers at the right, and
//! the horizontal lines stay at the 4 divisions. A trace with its own scale
//! has round numbers on its own column ([`trend_own_axis`]).
//!
//! Twin: `editor/src/canvas/trendGrid.ts`. Both run the cases of
//! `tests/fixtures/trend-grid.json`.

use serde::{Deserialize, Serialize};

use crate::nice_ticks::nice_axis;

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrendGridInput {
    /// The shared scale from the values, or the fixed scale.
    pub lo: f64,
    pub hi: f64,
    /// A fixed scale (`y_min`/`y_max`, or a Y zoom): the ends do not move.
    pub exact: bool,
    /// The log scale (shared scale only, with `lo` > 0).
    pub log: bool,
    /// At least one visible trace on the shared scale.
    pub shared: bool,
    #[serde(default)]
    pub grid_style: Option<String>,
    #[serde(default)]
    pub grid_width: Option<f64>,
    #[serde(default)]
    pub grid_major_every: Option<f64>,
    #[serde(default)]
    pub zero_line: Option<bool>,
}

/// A number of an axis: `f` from the bottom (0) to the top (1) of the plot.
/// No text on the log scale: the engine writes it as before G1.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrendTick {
    pub f: f64,
    pub value: f64,
    pub text: Option<String>,
}

/// A line of the grid: `f` from the bottom (horizontal lines) or from the
/// left (vertical lines). A minor line has the grid colour at 50 %.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TrendGridLine {
    pub f: f64,
    pub minor: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrendGrid {
    /// The shared scale to draw: rounded out, or as it came.
    pub lo: f64,
    pub hi: f64,
    /// The numbers at the right, from the bottom. Empty without a shared trace.
    pub ticks: Vec<TrendTick>,
    /// The minor lines first, then the lines at the ticks. Never on the frame.
    pub horizontal: Vec<TrendGridLine>,
    pub vertical: Vec<TrendGridLine>,
    /// The width of the lines, and the dash pattern (empty: solid).
    pub width: f64,
    pub dash: Vec<f64>,
    /// `f` of the zero line, when there is one.
    pub zero: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrendOwnAxis {
    pub lo: f64,
    pub hi: f64,
    pub ticks: Vec<TrendTick>,
}

/// The numbers of an axis, about: the 5 of before G1.
pub const TREND_TICKS: f64 = 5.0;
/// The colour of the zero line: the axis lines of the bar chart.
pub const TREND_ZERO_COLOR: (u8, u8, u8) = (0x33, 0x41, 0x55);
const EPS: f64 = 1e-9;
const QUARTERS: [f64; 5] = [0.0, 0.25, 0.5, 0.75, 1.0];

/// The lines at the ticks inside the plot, and the minor lines between them
/// (`every` − 1 between two ticks), over all the plot.
fn grid_lines(majors: &[f64], f0: f64, step_f: f64, every: i64) -> Vec<TrendGridLine> {
    let inside = |f: f64| f > EPS && f < 1.0 - EPS;
    let mut out = Vec::new();
    if every > 1 && step_f > 0.0 {
        let sub = step_f / every as f64;
        let last = ((1.0 - f0) / sub + EPS).floor() as i64;
        let first = ((0.0 - f0) / sub - EPS).ceil() as i64;
        for j in first..=last {
            if j.rem_euclid(every) == 0 {
                continue;
            }
            let f = f0 + j as f64 * sub;
            if inside(f) {
                out.push(TrendGridLine { f, minor: true });
            }
        }
    }
    out.extend(
        majors
            .iter()
            .filter(|f| inside(**f))
            .map(|f| TrendGridLine {
                f: *f,
                minor: false,
            }),
    );
    out
}

pub fn trend_grid(c: &TrendGridInput) -> TrendGrid {
    let mut lo = if c.lo.is_finite() { c.lo } else { 0.0 };
    let mut hi = if c.hi.is_finite() { c.hi } else { lo + 1.0 };
    if hi <= lo {
        hi = lo + 1.0;
    }
    let style = c.grid_style.as_deref().unwrap_or("lines");
    let width = c.grid_width.filter(|w| *w > 0.0).unwrap_or(1.0);
    let every = c
        .grid_major_every
        .filter(|e| e.is_finite())
        .unwrap_or(1.0)
        .round()
        .max(1.0) as i64;
    let show = style != "none";

    let mut ticks = Vec::new();
    let mut majors: Vec<f64> = QUARTERS.to_vec();
    let mut f0 = 0.0;
    let mut step_f = 0.25;
    if c.shared && c.log && lo > 0.0 {
        let l_lo = lo.log10();
        let l_span = (hi.log10() - l_lo).max(1e-9);
        ticks = QUARTERS
            .iter()
            .map(|f| TrendTick {
                f: *f,
                value: 10f64.powf(l_lo + l_span * f),
                text: None,
            })
            .collect();
    } else if c.shared {
        let axis = nice_axis(lo, hi, TREND_TICKS, !c.exact, !c.exact);
        lo = axis.lo;
        hi = axis.hi;
        let span = hi - lo;
        ticks = axis
            .ticks
            .iter()
            .map(|t| TrendTick {
                f: (t.value - lo) / span,
                value: t.value,
                text: Some(t.text.clone()),
            })
            .collect();
        majors = ticks.iter().map(|t| t.f).collect();
        f0 = ticks.first().map(|t| t.f).unwrap_or(0.0);
        step_f = axis.step / span;
    }

    let zero = (c.zero_line == Some(true) && c.shared && !c.log && lo < 0.0 && hi > 0.0)
        .then(|| (0.0 - lo) / (hi - lo));
    TrendGrid {
        lo,
        hi,
        ticks,
        horizontal: if show {
            grid_lines(&majors, f0, step_f, every)
        } else {
            Vec::new()
        },
        vertical: if show {
            grid_lines(&QUARTERS, 0.0, 0.25, every)
        } else {
            Vec::new()
        },
        width,
        dash: match style {
            "dashed" => vec![4.0 * width, 3.0 * width],
            "dots" => vec![width, 2.0 * width],
            _ => Vec::new(),
        },
        zero,
    }
}

/// The scale and the round numbers of a trace with its own scale: always
/// from its values, so the ends move out to the step.
pub fn trend_own_axis(lo: f64, hi: f64) -> TrendOwnAxis {
    let axis = nice_axis(lo, hi, TREND_TICKS, true, true);
    let span = axis.hi - axis.lo;
    TrendOwnAxis {
        lo: axis.lo,
        hi: axis.hi,
        ticks: axis
            .ticks
            .iter()
            .map(|t| TrendTick {
                f: (t.value - axis.lo) / span,
                value: t.value,
                text: Some(t.text.clone()),
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    #[derive(Deserialize)]
    struct Case {
        name: String,
        input: TrendGridInput,
        grid: Value,
    }

    #[derive(Deserialize)]
    struct Own {
        name: String,
        lo: f64,
        hi: f64,
        axis: Value,
    }

    #[derive(Deserialize)]
    struct Fixture {
        cases: Vec<Case>,
        own: Vec<Own>,
    }

    fn fixture() -> Fixture {
        serde_json::from_str(include_str!("../../../../tests/fixtures/trend-grid.json")).unwrap()
    }

    /// The two values are the same JSON, with numbers within 1e-9. An absent
    /// field and null are the same.
    fn same(a: &Value, b: &Value, path: &str) -> Result<(), String> {
        match (a, b) {
            (Value::Number(x), Value::Number(y)) => {
                let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
                if (x - y).abs() <= 1e-9 {
                    Ok(())
                } else {
                    Err(format!("{path}: {x} != {y}"))
                }
            }
            (Value::Array(x), Value::Array(y)) => {
                if x.len() != y.len() {
                    return Err(format!("{path}: {} items != {}", x.len(), y.len()));
                }
                x.iter()
                    .zip(y)
                    .enumerate()
                    .try_for_each(|(i, (p, q))| same(p, q, &format!("{path}[{i}]")))
            }
            (Value::Object(x), Value::Object(y)) => {
                let mut keys: Vec<&String> = x.keys().chain(y.keys()).collect();
                keys.sort();
                keys.dedup();
                keys.into_iter().try_for_each(|k| {
                    same(
                        x.get(k).unwrap_or(&Value::Null),
                        y.get(k).unwrap_or(&Value::Null),
                        &format!("{path}.{k}"),
                    )
                })
            }
            _ if a == b => Ok(()),
            _ => Err(format!("{path}: {a} != {b}")),
        }
    }

    #[test]
    fn the_grids_of_the_fixture() {
        let fx = fixture();
        assert!(fx.cases.len() >= 15);
        for k in fx.cases {
            let got = serde_json::to_value(trend_grid(&k.input)).unwrap();
            if let Err(e) = same(&got, &k.grid, "grid") {
                panic!("{}: {e}", k.name);
            }
        }
    }

    #[test]
    fn the_own_scales_of_the_fixture() {
        for k in fixture().own {
            let got = serde_json::to_value(trend_own_axis(k.lo, k.hi)).unwrap();
            if let Err(e) = same(&got, &k.axis, "axis") {
                panic!("{}: {e}", k.name);
            }
        }
    }

    #[test]
    fn without_fields_the_lines_are_at_the_ticks_solid_and_without_zero_line() {
        let g = trend_grid(&TrendGridInput {
            lo: -10.0,
            hi: 30.0,
            shared: true,
            ..Default::default()
        });
        assert_eq!(g.width, 1.0);
        assert!(g.dash.is_empty());
        assert!(g.horizontal.iter().all(|l| !l.minor));
        assert_eq!(g.zero, None);
    }
}
