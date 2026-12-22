//! The pure part of the object «Energy» (`energy_view`) for the LVGL panel:
//! the periods on the calendar, the stacked bars, the breakdown, the numbers.
//!
//! Twin of `editor/src/canvas/energyViewModel.ts`. The cases are in
//! `tests/fixtures/energy-view-model.json`, read by the tests of both (plan
//! `docs/plans/2026-12-15-energy-view-lvgl.md`, phase E1).
//!
//! This module knows the calendar, not the clock: a period is a civil date
//! (year, month, day). The viewer changes a civil date into the instants of
//! the panel time, because a day has 23, 24 or 25 hours.
//!
//! One declared difference from the web: the panel writes numbers with a
//! point and no grouping, as all its numbers (`lvgl_render.rs`).

use serde::Deserialize;

use crate::project::{EnergyConfig, EnergyNode};
use crate::trend_measures::to_fixed;

/// The node of the house in the API.
pub const HOUSE: &str = "house";

/// The colours of the children, in order; «not attributed» is grey.
pub const PART_COLORS: [&str; 8] = [
    "#38bdf8", "#f59e0b", "#22c55e", "#a78bfa", "#f472b6", "#2dd4bf", "#fb923c", "#facc15",
];
pub const UNATTRIBUTED_COLOR: &str = "#64748b";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Period {
    Day,
    Month,
    Year,
}

impl Period {
    /// `energy_period` of the object; absent or unknown is the day.
    pub fn from_field(s: Option<&str>) -> Period {
        match s {
            Some("month") => Period::Month,
            Some("year") => Period::Year,
            _ => Period::Day,
        }
    }

    /// The grain of the bars, as the API names it.
    pub fn grain(self) -> &'static str {
        match self {
            Period::Day => "hour",
            Period::Month => "day",
            Period::Year => "month",
        }
    }

    /// The period below, for a tap on a bar: a month of a year, a day of a month.
    pub fn drill_down(self) -> Option<Period> {
        match self {
            Period::Year => Some(Period::Month),
            Period::Month => Some(Period::Day),
            Period::Day => None,
        }
    }
}

/// A date of the calendar. `month` and `day` start at 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Civil {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

fn leap(y: i32) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}

pub fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ if leap(year) => 29,
        _ => 28,
    }
}

/// The start of the period that holds `at`.
pub fn start_of(period: Period, at: Civil) -> Civil {
    match period {
        Period::Day => at,
        Period::Month => Civil { day: 1, ..at },
        Period::Year => Civil {
            year: at.year,
            month: 1,
            day: 1,
        },
    }
}

/// The start of the same period moved by `n` (−1 = the one before).
pub fn shift(period: Period, at: Civil, n: i32) -> Civil {
    let s = start_of(period, at);
    match period {
        Period::Day => {
            let mut c = s;
            for _ in 0..n.unsigned_abs() {
                if n > 0 {
                    if c.day < days_in_month(c.year, c.month) {
                        c.day += 1;
                    } else {
                        c = first_of_month(c.year, c.month as i32 + 1);
                    }
                } else if c.day > 1 {
                    c.day -= 1;
                } else {
                    c = first_of_month(c.year, c.month as i32 - 1);
                    c.day = days_in_month(c.year, c.month);
                }
            }
            c
        }
        Period::Month => first_of_month(s.year, s.month as i32 + n),
        Period::Year => Civil {
            year: s.year + n,
            month: 1,
            day: 1,
        },
    }
}

/// The first day of a month; `month` can be out of 1..=12 (0 = December of
/// the year before).
fn first_of_month(year: i32, month: i32) -> Civil {
    let m0 = month - 1;
    Civil {
        year: year + m0.div_euclid(12),
        month: m0.rem_euclid(12) as u32 + 1,
        day: 1,
    }
}

// ── What the API answers ────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
pub struct Bucket {
    pub start_ms: i64,
    #[serde(default)]
    pub kwh_in: f64,
}

#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
pub struct ChildSeries {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub buckets: Vec<Bucket>,
}

/// `GET /api/energy/series`.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
pub struct Series {
    pub node: String,
    #[serde(default)]
    pub buckets: Vec<Bucket>,
    #[serde(default)]
    pub children: Option<Vec<ChildSeries>>,
    #[serde(default)]
    pub unattributed: Option<Vec<Bucket>>,
}

#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
pub struct ChildEnergy {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub kwh: f64,
}

/// `GET /api/energy/breakdown`.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
pub struct Breakdown {
    #[serde(default)]
    pub kwh_in: f64,
    #[serde(default)]
    pub children: Vec<ChildEnergy>,
    #[serde(default)]
    pub unattributed: Option<f64>,
}

/// `GET /api/energy/summary`: the totals by role; a role the project does not
/// have is `None`.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
pub struct Summary {
    #[serde(default)]
    pub house: f64,
    #[serde(default)]
    pub grid_import: Option<f64>,
    #[serde(default)]
    pub grid_export: Option<f64>,
    #[serde(default)]
    pub production: Option<f64>,
    #[serde(default)]
    pub self_consumption: Option<f64>,
    #[serde(default)]
    pub self_sufficiency_pct: Option<f64>,
}

// ── The bars ────────────────────────────────────────────────────────────────

/// One part of a bar.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Part {
    pub id: String,
    pub name: String,
    pub kwh: f64,
    pub color: String,
}

/// One bar: the node in a bucket, its parts, and the same bucket of the
/// period before.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Bar {
    pub start: i64,
    pub total: f64,
    pub parts: Vec<Part>,
    pub previous: Option<f64>,
}

fn part_color(j: usize) -> String {
    PART_COLORS[j % PART_COLORS.len()].to_string()
}

/// The bars of a series: stacked by child, with «not attributed» on top; a
/// node without children is one part. The previous period is matched by
/// position (the 3rd day with the 3rd day).
pub fn bars_of(series: &Series, previous: Option<&Series>, unattributed_name: &str) -> Vec<Bar> {
    let kids: &[ChildSeries] = series.children.as_deref().unwrap_or(&[]);
    series
        .buckets
        .iter()
        .enumerate()
        .map(|(i, b)| {
            let mut parts: Vec<Part> = if kids.is_empty() {
                vec![Part {
                    id: series.node.clone(),
                    name: series.node.clone(),
                    kwh: b.kwh_in,
                    color: part_color(0),
                }]
            } else {
                kids.iter()
                    .enumerate()
                    .map(|(j, k)| Part {
                        id: k.id.clone(),
                        name: k.name.clone(),
                        kwh: k.buckets.get(i).map_or(0.0, |x| x.kwh_in),
                        color: part_color(j),
                    })
                    .collect()
            };
            let rest = series
                .unattributed
                .as_ref()
                .and_then(|u| u.get(i))
                .map(|x| x.kwh_in);
            if let Some(rest) = rest.filter(|r| !kids.is_empty() && *r > 0.0) {
                parts.push(Part {
                    id: String::new(),
                    name: unattributed_name.to_string(),
                    kwh: rest,
                    color: UNATTRIBUTED_COLOR.to_string(),
                });
            }
            Bar {
                start: b.start_ms,
                total: b.kwh_in,
                parts,
                previous: previous.and_then(|p| p.buckets.get(i)).map(|x| x.kwh_in),
            }
        })
        .collect()
}

/// The top of the scale: the highest bar or ghost, never 0.
pub fn scale_max(bars: &[Bar]) -> f64 {
    let mut m: f64 = 0.0;
    for b in bars {
        let parts: f64 = b.parts.iter().map(|p| p.kwh).sum();
        m = m.max(b.total).max(b.previous.unwrap_or(0.0)).max(parts);
    }
    if m > 0.0 {
        m
    } else {
        1.0
    }
}

// ── The breakdown ───────────────────────────────────────────────────────────

/// One row of the breakdown. `id` is empty for «not attributed».
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct BreakdownRow {
    pub id: String,
    pub name: String,
    pub kwh: f64,
    pub pct: f64,
    pub color: String,
}

/// The breakdown of a period: the children by energy, then «not attributed».
/// The colour of a child is the colour of its part in the bars.
pub fn breakdown_rows(b: &Breakdown, unattributed_name: &str) -> Vec<BreakdownRow> {
    let total = if b.kwh_in > 0.0 {
        b.kwh_in
    } else {
        b.children.iter().map(|c| c.kwh).sum()
    };
    let pct = |v: f64| if total > 0.0 { v / total * 100.0 } else { 0.0 };
    let mut rows: Vec<BreakdownRow> = b
        .children
        .iter()
        .enumerate()
        .map(|(j, c)| BreakdownRow {
            id: c.id.clone(),
            name: c.name.clone(),
            kwh: c.kwh,
            pct: pct(c.kwh),
            color: part_color(j),
        })
        .collect();
    // A stable sort, as `Array.prototype.sort`: equal children keep their order.
    rows.sort_by(|x, y| {
        y.kwh
            .partial_cmp(&x.kwh)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    if let Some(u) = b.unattributed.filter(|u| *u > 0.0) {
        rows.push(BreakdownRow {
            id: String::new(),
            name: unattributed_name.to_string(),
            kwh: u,
            pct: pct(u),
            color: UNATTRIBUTED_COLOR.to_string(),
        });
    }
    rows
}

// ── The tree of the consumers ───────────────────────────────────────────────

/// A node of the tree by id.
pub fn find_node<'a>(cfg: Option<&'a EnergyConfig>, id: &str) -> Option<&'a EnergyNode> {
    fn walk<'a>(ns: &'a [EnergyNode], id: &str) -> Option<&'a EnergyNode> {
        for n in ns {
            if n.id == id {
                return Some(n);
            }
            if let Some(f) = walk(&n.children, id) {
                return Some(f);
            }
        }
        None
    }
    walk(&cfg?.consumers, id)
}

/// The name of a node: its name, else its id; the house has its word.
pub fn node_name(cfg: Option<&EnergyConfig>, id: &str, house_word: &str) -> String {
    if id == HOUSE {
        return house_word.to_string();
    }
    match find_node(cfg, id) {
        Some(n) if !n.name.is_empty() => n.name.clone(),
        _ => id.to_string(),
    }
}

/// A node goes down on a tap when it has children.
pub fn can_descend(cfg: Option<&EnergyConfig>, id: &str) -> bool {
    if id.is_empty() {
        return false;
    }
    if id == HOUSE {
        return cfg.is_some_and(|c| !c.consumers.is_empty());
    }
    find_node(cfg, id).is_some_and(|n| !n.children.is_empty())
}

/// The path from the house to a node, the node included: the house alone
/// when the node is the house or is not in the tree.
pub fn path_to(cfg: Option<&EnergyConfig>, id: &str) -> Vec<String> {
    fn walk(ns: &[EnergyNode], id: &str, path: &mut Vec<String>) -> bool {
        for n in ns {
            path.push(n.id.clone());
            if n.id == id || walk(&n.children, id, path) {
                return true;
            }
            path.pop();
        }
        false
    }
    let mut path = vec![HOUSE.to_string()];
    if id != HOUSE {
        if let Some(c) = cfg {
            walk(&c.consumers, id, &mut path);
        }
    }
    path
}

// ── The numbers ─────────────────────────────────────────────────────────────

/// An energy: 2 decimals under 10, 1 under 100, then none.
pub fn kwh_text(v: Option<f64>) -> String {
    let Some(v) = v.filter(|v| v.is_finite()) else {
        return "—".into();
    };
    let d = if v.abs() < 10.0 {
        2
    } else if v.abs() < 100.0 {
        1
    } else {
        0
    };
    format!("{} kWh", to_fixed(v, d))
}

/// A power in W: «850 W», «1.25 kW».
pub fn power_text(w: Option<f64>) -> String {
    let Some(w) = w.filter(|w| w.is_finite()) else {
        return "—".into();
    };
    if w.abs() < 1000.0 {
        format!("{} W", to_fixed(w, 0))
    } else {
        format!("{} kW", to_fixed(w / 1000.0, 2))
    }
}

/// A percentage without decimals. The half goes up, as `Math.round`.
pub fn pct_text(v: Option<f64>) -> String {
    match v.filter(|v| v.is_finite()) {
        Some(v) => format!("{} %", (v + 0.5).floor() as i64),
        None => "—".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Deserialize)]
    struct ShiftCase {
        period: Period,
        at: [i32; 3],
        n: i32,
        out: [i32; 3],
    }
    #[derive(Deserialize)]
    struct DrillCase {
        period: Period,
        out: Option<Period>,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct BarsCase {
        name: String,
        series: Series,
        previous: Option<Series>,
        unattributed: String,
        bars: Vec<Bar>,
        scale_max: f64,
    }
    #[derive(Deserialize)]
    struct BreakdownCase {
        name: String,
        input: Breakdown,
        unattributed: String,
        rows: Vec<BreakdownRow>,
    }
    #[derive(Deserialize)]
    struct TextCase {
        kind: String,
        v: Option<f64>,
        text: String,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct DescendCase {
        id: String,
        can_descend: bool,
        name: String,
    }
    #[derive(Deserialize)]
    struct Descend {
        config: EnergyConfig,
        cases: Vec<DescendCase>,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Fixture {
        shift: Vec<ShiftCase>,
        drill_down: Vec<DrillCase>,
        bars: Vec<BarsCase>,
        breakdown: Vec<BreakdownCase>,
        texts: Vec<TextCase>,
        descend: Descend,
    }

    fn fixture() -> Fixture {
        serde_json::from_str(include_str!(
            "../../../../tests/fixtures/energy-view-model.json"
        ))
        .unwrap()
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-9
    }

    #[test]
    fn the_periods_move_on_the_calendar() {
        let fx = fixture();
        assert!(!fx.shift.is_empty());
        for k in fx.shift {
            let at = Civil {
                year: k.at[0],
                month: k.at[1] as u32,
                day: k.at[2] as u32,
            };
            let c = shift(k.period, at, k.n);
            assert_eq!(
                [c.year, c.month as i32, c.day as i32],
                k.out,
                "{:?} {:?} {}",
                k.period,
                k.at,
                k.n
            );
        }
        for k in fx.drill_down {
            assert_eq!(k.period.drill_down(), k.out);
        }
    }

    #[test]
    fn the_bars_of_the_fixture() {
        for k in fixture().bars {
            let bars = bars_of(&k.series, k.previous.as_ref(), &k.unattributed);
            assert_eq!(bars.len(), k.bars.len(), "{}", k.name);
            for (a, b) in bars.iter().zip(&k.bars) {
                assert_eq!(a.start, b.start, "{}", k.name);
                assert!(close(a.total, b.total), "{}", k.name);
                assert_eq!(a.previous.is_some(), b.previous.is_some(), "{}", k.name);
                assert!(close(a.previous.unwrap_or(0.0), b.previous.unwrap_or(0.0)));
                assert_eq!(a.parts.len(), b.parts.len(), "{}", k.name);
                for (p, q) in a.parts.iter().zip(&b.parts) {
                    assert_eq!(
                        (&p.id, &p.name, &p.color),
                        (&q.id, &q.name, &q.color),
                        "{}",
                        k.name
                    );
                    assert!(close(p.kwh, q.kwh), "{}", k.name);
                }
            }
            assert!(close(scale_max(&bars), k.scale_max), "{}", k.name);
        }
    }

    #[test]
    fn the_breakdowns_of_the_fixture() {
        for k in fixture().breakdown {
            let rows = breakdown_rows(&k.input, &k.unattributed);
            assert_eq!(rows.len(), k.rows.len(), "{}", k.name);
            for (a, b) in rows.iter().zip(&k.rows) {
                assert_eq!(
                    (&a.id, &a.name, &a.color),
                    (&b.id, &b.name, &b.color),
                    "{}",
                    k.name
                );
                assert!(close(a.kwh, b.kwh) && close(a.pct, b.pct), "{}", k.name);
            }
        }
    }

    #[test]
    fn the_numbers_of_the_fixture() {
        for k in fixture().texts {
            let got = match k.kind.as_str() {
                "kwh" => kwh_text(k.v),
                "power" => power_text(k.v),
                _ => pct_text(k.v),
            };
            assert_eq!(got, k.text, "{} {:?}", k.kind, k.v);
        }
    }

    #[test]
    fn the_tree_of_the_fixture() {
        let fx = fixture().descend;
        for k in fx.cases {
            assert_eq!(
                can_descend(Some(&fx.config), &k.id),
                k.can_descend,
                "{}",
                k.id
            );
            assert_eq!(
                node_name(Some(&fx.config), &k.id, "House"),
                k.name,
                "{}",
                k.id
            );
        }
        assert_eq!(path_to(Some(&fx.config), "nas"), ["house", "rack", "nas"]);
        assert_eq!(path_to(Some(&fx.config), "house"), ["house"]);
        assert_eq!(path_to(Some(&fx.config), "ghost"), ["house"]);
        assert!(!can_descend(None, HOUSE));
    }

    #[test]
    fn february_has_29_days_in_a_leap_year() {
        assert_eq!(days_in_month(2024, 2), 29);
        assert_eq!(days_in_month(2026, 2), 28);
        assert_eq!(days_in_month(2100, 2), 28);
        assert_eq!(days_in_month(2000, 2), 29);
    }
}
