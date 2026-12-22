//! The layout of the bar chart, shared by the web and the LVGL panel (plan
//! `docs/plans/2026-12-10-grafici-trend-e-barre.md`, phases B1 to B5).
//!
//! Twin: `editor/src/canvas/barChart/barLayout.ts`. Both run the cases of
//! `tests/fixtures/bar-layout.json`. Pure geometry: the plot area, the axes,
//! the ticks, the bars with their value and name, the thresholds and the
//! legend, relative to the corner of the object. The renderers (`BarChart.tsx`,
//! LVGL `barre.rs`) only draw what this gives.
//!
//! The bands that hold text follow the font size, with the formulas the panel
//! already used (22-10-2026): 18 + font under the columns, 25 + minor font for
//! the ticks, minor font + 4 for a legend row. With the font size 10 they are
//! the numbers the web had (28, 34, 13).
//!
//! A text is never cut (phase B2): it fits, it is shortened with «…», or it is
//! not drawn. A number is never shortened. The width of a text comes from the
//! `measure` function: the panel measures with its font, the shared cases use
//! the estimate ([`estimate_width`]).
//!
//! Scales (decision Q28, 12-09-2026): side by side, each series has its own
//! scale (`min`/`max`, default 0..100); stacked, one shared scale. Ticks, the
//! zero line and the thresholds show only when one scale describes all bars.
//! Since phase B3 `bar_scale: shared` gives one round scale to all the bars
//! ([`crate::nice_ticks`]): the object `min`/`max` stay exact, otherwise the
//! union of the series (a series without them counts as 0..100), otherwise
//! the values. Without `bar_ticks` the ticks come from the length of the axis.
//!
//! The legend (phase B5) goes under the chart, over it or at its right, in
//! rows or in columns, with the value of each series when asked. A tap on an
//! entry hides the bar (`hidden`, not saved): a hidden bar keeps its place
//! without length and value; in a stacked bar its segment leaves the total.
//!
//! Phase B6: a series whose value is not known (`bad`: Bad, never received,
//! older than `stale_after_s`) has a grey dashed bar as long as its track,
//! with «?» for its value; in a stacked bar it has no segment, and «?» stands
//! over the column, because the total is not true any more. `bar_sort` orders
//! the bars side by side on their drawn length, the bad ones last.
//! `bar_track` draws the track of each bar side by side. A bar knows when its
//! value is negative, for `negative_color`.

use serde::{Deserialize, Serialize};

use crate::geometria_testo::corpo_secondario;
use crate::nice_ticks::nice_axis;
use crate::trend_measures::to_fixed;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LayoutSeries {
    pub label: String,
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Input {
    pub w: f64,
    pub h: f64,
    pub series: Vec<LayoutSeries>,
    /// One per series. A missing or non-finite value counts as 0.
    pub values: Vec<f64>,
    pub horizontal: bool,
    pub stacked: bool,
    /// Fraction of the slot left empty, kept in 0..0.9.
    pub gap: f64,
    pub show_values: bool,
    pub show_labels: bool,
    pub show_thresholds: bool,
    pub show_legend: bool,
    /// Number of ticks on the value axis; below 2, no ticks. Absent: none
    /// with the scale per series, from the length of the axis with the
    /// shared scale.
    #[serde(default)]
    pub ticks: Option<u32>,
    /// `bar_scale: shared` (phase B3): one round scale for all the bars.
    #[serde(default)]
    pub shared_scale: bool,
    /// The grid (phase B3): `grid_style`, `grid_line_width` (px, default 1),
    /// `grid_major_every` (default 1: the ticks only), `zero_line`.
    #[serde(default)]
    pub grid_style: GridStyle,
    #[serde(default)]
    pub grid_width: Option<f64>,
    #[serde(default)]
    pub grid_major_every: Option<f64>,
    #[serde(default = "yes")]
    pub zero_line: bool,
    pub decimals: usize,
    pub unit: String,
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
    #[serde(default)]
    pub warn_low: Option<f64>,
    #[serde(default)]
    pub warn_high: Option<f64>,
    #[serde(default)]
    pub alarm_low: Option<f64>,
    #[serde(default)]
    pub alarm_high: Option<f64>,
    /// The title of the value axis (`bar_y_label`); empty, no title.
    #[serde(default)]
    pub y_title: String,
    pub font_size: f64,
    /// The angle of the names under the columns (`bar_label_angle`, phase
    /// B4): 45 or 90 degrees, counterclockwise; any other value is 0.
    /// Vertical charts with the bars side by side only.
    #[serde(default)]
    pub label_angle: Option<f64>,
    /// `bar_values_vertical` (phase B4): the values turned by 90°, side by
    /// side and in the segments of a stacked bar. Vertical charts only.
    #[serde(default)]
    pub values_vertical: bool,
    /// The legend (phase B5): `bar_legend_position` (default bottom),
    /// `bar_legend_order` (default rows), `bar_legend_columns` (absent: 2
    /// under and over the chart, 1 at its right; 0: as many as fit, at most
    /// 6), `bar_legend_values` (default false).
    #[serde(default)]
    pub legend_position: Option<LegendPosition>,
    #[serde(default)]
    pub legend_order: Option<LegendOrder>,
    #[serde(default)]
    pub legend_columns: Option<f64>,
    #[serde(default)]
    pub legend_values: bool,
    /// The series hidden with a tap on the legend (phase B5, not saved).
    #[serde(default)]
    pub hidden: Vec<usize>,
    /// Phase B6: the series whose value is not known (Bad, never received,
    /// older than `stale_after_s`). They count as 0 for the scale and the
    /// total. A hidden series stays hidden.
    #[serde(default)]
    pub bad: Vec<usize>,
    /// `bar_sort` (phase B6), side by side only: on the drawn length, the bad
    /// bars last. A hidden series keeps the place of its true value.
    #[serde(default)]
    pub sort: Option<BarSort>,
    /// `bar_track` (phase B6), side by side only: the track of each bar, from
    /// the min to the max of its scale.
    #[serde(default)]
    pub track: bool,
}

/// The order of the bars side by side (`bar_sort`, phase B6). Absent or
/// `none`: the order of the series.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BarSort {
    None,
    Desc,
    Asc,
}

impl BarSort {
    /// The value of the field in the project; an unknown value is `None`.
    pub fn from_field(v: Option<&str>) -> Option<Self> {
        match v {
            Some("desc") => Some(Self::Desc),
            Some("asc") => Some(Self::Asc),
            Some("none") => Some(Self::None),
            _ => None,
        }
    }
}

/// Where the legend is (`bar_legend_position`). Absent: under the chart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LegendPosition {
    Bottom,
    Right,
    Top,
}

impl LegendPosition {
    /// The value of `bar_legend_position` in the project; absent or unknown
    /// is `None` (under the chart).
    pub fn from_field(v: Option<&str>) -> Option<Self> {
        match v {
            Some("bottom") => Some(Self::Bottom),
            Some("right") => Some(Self::Right),
            Some("top") => Some(Self::Top),
            _ => None,
        }
    }
}

/// The order of the legend entries (`bar_legend_order`). Absent: rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LegendOrder {
    Rows,
    Columns,
}

impl LegendOrder {
    /// The value of `bar_legend_order` in the project; absent or unknown is
    /// `None` (rows).
    pub fn from_field(v: Option<&str>) -> Option<Self> {
        match v {
            Some("rows") => Some(Self::Rows),
            Some("columns") => Some(Self::Columns),
            _ => None,
        }
    }
}

fn yes() -> bool {
    true
}

/// The style of the grid lines (`grid_style`). Absent: lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GridStyle {
    #[default]
    Lines,
    Dashed,
    Dots,
    None,
}

impl GridStyle {
    /// The value of `grid_style` in the project; an unknown one is `lines`.
    pub fn from_field(v: Option<&str>) -> Self {
        match v {
            Some("dashed") => Self::Dashed,
            Some("dots") => Self::Dots,
            Some("none") => Self::None,
            _ => Self::Lines,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Anchor {
    Start,
    Middle,
    End,
}

/// What a text is: it gives the colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TextRole {
    Value,
    OnBar,
    Label,
    Tick,
    Legend,
    /// A legend entry of a hidden series (phase B5).
    LegendHidden,
    /// «?», a value not known (phase B6).
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Text {
    pub x: f64,
    /// The baseline.
    pub y: f64,
    pub text: String,
    pub anchor: Anchor,
    pub size: f64,
    pub role: TextRole,
    /// A turned text (phase B4): (x, y) is its centre, and the text turns
    /// around it by this angle in degrees, counterclockwise. `None`: not
    /// turned, and y is the baseline.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub angle: Option<f64>,
}

/// A bar (a segment, when stacked), with its value and its name under it.
/// Phase B6: `bad`, a value not known (a grey dashed bar as long as the
/// track); `negative`, a value under 0 (`negative_color`); `track`, the track
/// of the bar (`bar_track`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bar {
    pub index: usize,
    pub rect: Rect,
    pub radius: f64,
    pub value: Option<Text>,
    pub label: Option<Text>,
    pub bad: bool,
    pub negative: bool,
    pub track: Option<Rect>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThresholdKind {
    Warn,
    Alarm,
}

/// A line of the grid: at a tick, or a minor line between two ticks
/// (`grid_major_every`), drawn with the grid colour at 50 %.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GridLine {
    pub line: Line,
    pub minor: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Threshold {
    pub kind: ThresholdKind,
    pub line: Line,
}

/// A legend entry. No text when not even one letter and «…» fit. The value
/// (`bar_legend_values`) is at the right of the cell, never shortened: when it
/// does not fit, there is none. `hit` is the cell, for a tap.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LegendItem {
    pub index: usize,
    pub swatch: Rect,
    pub text: Option<Text>,
    pub value: Option<Text>,
    pub hit: Rect,
    pub hidden: bool,
}

/// The Y title (`bar_y_label`): its centre, turned by −90°, and its text,
/// shortened to the height of the plot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct YTitle {
    pub x: f64,
    pub y: f64,
    pub size: f64,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Layout {
    pub plot: Rect,
    /// The value axis, then the zero line when there is one scale.
    pub axes: Vec<Line>,
    /// The minor lines first, then the lines at the ticks.
    pub grid: Vec<GridLine>,
    /// The width of the grid lines, and the dash pattern (empty: solid).
    pub grid_width: f64,
    pub grid_dash: Vec<f64>,
    pub ticks: Vec<Text>,
    pub bars: Vec<Bar>,
    pub thresholds: Vec<Threshold>,
    pub legend: Vec<LegendItem>,
    /// «+k»: the k series the legend has no room for.
    pub legend_more: Option<Text>,
    pub y_title: Option<YTitle>,
    /// «?» over a stacked column with a segment not known (phase B6).
    pub unknown_mark: Option<Text>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Scale {
    lo: f64,
    hi: f64,
}

impl Scale {
    fn frac(&self, v: f64) -> f64 {
        let span = if self.hi - self.lo == 0.0 {
            1.0
        } else {
            self.hi - self.lo
        };
        ((v - self.lo) / span).clamp(0.0, 1.0)
    }
}

/// Where a text sits around its baseline, as a part of its size: above the
/// baseline 0.8, under it 0.2. The centre of a line is 0.4 under the middle.
const ASCENT: f64 = 0.8;
const DESCENT: f64 = 0.2;
const CENTRE: f64 = 0.4;
/// The legend under or over the chart takes at most this part of the height.
const LEGEND_MAX: f64 = 0.35;
/// The legend at the right and the names column of a horizontal chart take
/// at most this part of the width.
const NAMES_MAX: f64 = 0.4;
/// The margin of the floor and the ceil of the minor lines.
const EPS: f64 = 1e-9;

/// The unit after a value: a space and the unit without the spaces around it
/// (13-12-2026). Before, the unit came with no space, and the templates wrote
/// « W» to have one; the unit field of the IDE now removes the spaces.
pub fn unit_suffix(unit: &str) -> String {
    let u = unit.trim();
    if u.is_empty() {
        String::new()
    } else {
        format!(" {u}")
    }
}

/// The ticks of a shared scale without `bar_ticks`: about one every four
/// lines of text (40 px at the font 10), from 3 to 11 (decision of the
/// maintainer, 12-12-2026).
pub fn auto_ticks(axis_length: f64, font_size: f64) -> u32 {
    ((axis_length / (4.0 * font_size)).floor() + 1.0).clamp(3.0, 11.0) as u32
}

/// The scale of one series side by side: its `min`/`max`, default 0..100.
fn series_scale(s: &LayoutSeries) -> Scale {
    let (lo, hi) = (s.min.unwrap_or(0.0), s.max.unwrap_or(100.0));
    if hi > lo {
        Scale { lo, hi }
    } else {
        Scale { lo: 0.0, hi: 100.0 }
    }
}

fn text(x: f64, y: f64, t: String, anchor: Anchor, size: f64, role: TextRole) -> Text {
    Text {
        x,
        y,
        text: t,
        anchor,
        size,
        role,
        angle: None,
    }
}

/// A turned text (phase B4): its centre, and the angle in degrees,
/// counterclockwise.
fn turned(x: f64, y: f64, t: String, size: f64, role: TextRole, deg: f64) -> Text {
    Text {
        angle: Some(deg),
        ..text(x, y, t, Anchor::Middle, size, role)
    }
}

/// A turn of the names (phase B4): the angle in degrees, its sine and its
/// cosine, written out so that the two engines give the same numbers.
#[derive(Debug, Clone, Copy)]
struct Turn {
    deg: f64,
    sin: f64,
    cos: f64,
}

/// The turn of `bar_label_angle`: 45° or 90°; any other value is none.
fn turn_of(angle: Option<f64>) -> Option<Turn> {
    match angle {
        Some(45.0) => Some(Turn {
            deg: 45.0,
            sin: std::f64::consts::FRAC_1_SQRT_2,
            cos: std::f64::consts::FRAC_1_SQRT_2,
        }),
        Some(90.0) => Some(Turn {
            deg: 90.0,
            sin: 1.0,
            cos: 0.0,
        }),
        _ => None,
    }
}

/// The estimate of the width of a text: 0.6 × the size for each character.
/// The shared cases use it (twin of `estimateTextWidth` in
/// `editor/src/canvas/textWidth.ts`).
pub fn estimate_width(text: &str, size: f64) -> f64 {
    text.chars().count() as f64 * size * 0.6
}

/// `text` as it fits in `max_w` px: whole, shortened with «…», or `None` when
/// not even one character and «…» fit.
pub fn fit_text(
    text: &str,
    size: f64,
    max_w: f64,
    measure: &dyn Fn(&str, f64) -> f64,
) -> Option<String> {
    if text.is_empty() || max_w <= 0.0 {
        return None;
    }
    if measure(text, size) <= max_w {
        return Some(text.to_string());
    }
    let chars: Vec<char> = text.chars().collect();
    for k in (1..chars.len()).rev() {
        let head: String = chars[..k].iter().collect();
        let head = head.trim_end();
        if head.is_empty() {
            continue;
        }
        let t = format!("{head}…");
        if measure(&t, size) <= max_w {
            return Some(t);
        }
    }
    None
}

pub fn layout(c: &Input, measure: &dyn Fn(&str, f64) -> f64) -> Layout {
    let corpo = c.font_size;
    let minor = corpo_secondario(corpo);
    let n = c.series.len();
    let vals: Vec<f64> = (0..n)
        .map(|i| {
            c.values
                .get(i)
                .copied()
                .filter(|v| v.is_finite())
                .unwrap_or(0.0)
        })
        .collect();
    // A hidden series counts as 0 for the scale and the stack (phase B5), and
    // a series whose value is not known too (phase B6).
    let is_hidden = |i: usize| c.hidden.contains(&i);
    let is_bad = |i: usize| i < n && c.bad.contains(&i) && !is_hidden(i);
    let any_bad = (0..n).any(is_bad);
    let eff: Vec<f64> = vals
        .iter()
        .enumerate()
        .map(|(i, v)| if is_hidden(i) || is_bad(i) { 0.0 } else { *v })
        .collect();
    let total: f64 = eff.iter().sum();
    let data_lo = eff.iter().copied().fold(0.0_f64, f64::min);
    let data_hi = eff.iter().copied().fold(0.0_f64, f64::max);
    let shared = c.shared_scale;
    // With the scale per series, the shared scale is there only when stacked
    // or when all the series have the same scale. The round shared scale
    // comes after the bands, because its ticks depend on the length of the
    // axis.
    let mut common = if shared {
        None
    } else if c.stacked {
        Some(Scale {
            lo: c.min.unwrap_or(data_lo.min(0.0)),
            hi: c.max.unwrap_or(total.max(1.0)),
        })
    } else if n == 0 {
        None
    } else {
        let first = series_scale(&c.series[0]);
        c.series
            .iter()
            .all(|s| series_scale(s) == first)
            .then_some(first)
    };
    let ticks_visible = if shared {
        c.ticks.is_none_or(|t| t >= 2)
    } else {
        c.ticks.unwrap_or(0) > 1 && common.is_some()
    };

    // The legend (phase B5). Under or over the chart: 2 columns as wide as
    // half the frame, at most LEGEND_MAX of the height. At the right: 1
    // column as wide as the widest entry, at most NAMES_MAX of the width, as
    // high as the frame under the band of the values. What has no room
    // becomes the last entry, «+k».
    let legend_pos = c.legend_position.unwrap_or(LegendPosition::Bottom);
    let right = legend_pos == LegendPosition::Right;
    let legend_row = minor + 4.0;
    let pad_top = 20.0;
    let value_texts: Vec<String> = vals
        .iter()
        .enumerate()
        .map(|(i, v)| {
            if is_bad(i) {
                "?".to_string()
            } else {
                format!("{}{}", to_fixed(*v, c.decimals), unit_suffix(&c.unit))
            }
        })
        .collect();
    let entry_w = 22.0
        + c.series
            .iter()
            .fold(0.0_f64, |m, s| m.max(measure(&s.label, minor)))
        + if c.legend_values {
            6.0 + value_texts
                .iter()
                .fold(0.0_f64, |m, t| m.max(measure(t, minor)))
        } else {
            0.0
        };
    let cols_set = c
        .legend_columns
        .filter(|v| v.is_finite())
        .map(|v| v.round() as i64);
    let rows_fit = if right {
        ((c.h - pad_top - 4.0) / legend_row).floor().max(0.0) as usize
    } else {
        ((c.h * LEGEND_MAX - 4.0) / legend_row).floor().max(0.0) as usize
    };
    let legend_cols: usize = match cols_set {
        Some(k) if k > 0 => k.min(6) as usize,
        None if right => 1,
        None => 2,
        // As few columns as hold all the entries, as many as the width
        // allows.
        Some(_) if right => {
            let by_width = ((c.w * NAMES_MAX) / entry_w).floor().max(1.0) as usize;
            n.div_ceil(rows_fit.max(1)).clamp(1, by_width.min(6))
        }
        Some(_) => (((c.w / entry_w).floor() as usize).min(n)).clamp(1, 6),
    };
    let legend_rows = if c.show_legend {
        n.div_ceil(legend_cols).min(rows_fit)
    } else {
        0
    };
    let legend_h = if legend_rows > 0 && !right {
        legend_rows as f64 * legend_row + 4.0
    } else {
        0.0
    };
    let legend_w = if legend_rows > 0 && right {
        (legend_cols as f64 * entry_w).min(c.w * NAMES_MAX)
    } else {
        0.0
    };
    // The legend over the chart pushes down the plot and the band of the
    // values.
    let top_band = if legend_pos == LegendPosition::Top {
        legend_h
    } else {
        0.0
    };
    // The texts right of the plot (the values of a horizontal chart, the last
    // tick number) stop at the legend at the right, or at the frame.
    let right_edge = c.w - 2.0 - legend_w;

    // The bands. From the left: the Y title, then the ticks (vertical) or the
    // names (horizontal). Under the plot: the names (vertical) or the ticks
    // (horizontal), then the legend. The names band holds the widest name, up
    // to NAMES_MAX.
    let title_band = if c.y_title.is_empty() {
        0.0
    } else {
        corpo + 4.0
    };
    let names_band = if c.horizontal && c.show_labels {
        let widest = c
            .series
            .iter()
            .fold(0.0_f64, |m, s| m.max(measure(&s.label, corpo)));
        (widest + 6.0).max(42.0).min(c.w * NAMES_MAX)
    } else {
        0.0
    };
    // Phase B4, vertical charts only: the turned names (side by side) and
    // the values turned by 90°. The band of the turned names holds the widest
    // name, up to NAMES_MAX of the height.
    let name_turn = if !c.horizontal && !c.stacked && c.show_labels {
        turn_of(c.label_angle)
    } else {
        None
    };
    let vert_values = !c.horizontal && c.values_vertical;
    let pad_t = pad_top + top_band;
    let bottom_band = if !c.horizontal && c.show_labels {
        match name_turn {
            Some(t) => {
                let widest = c
                    .series
                    .iter()
                    .fold(0.0_f64, |m, s| m.max(measure(&s.label, corpo)));
                (widest * t.sin + corpo * t.cos + 8.0).min(c.h * NAMES_MAX)
            }
            None => 18.0 + corpo,
        }
    } else if c.horizontal && ticks_visible {
        (minor + 6.0).max(8.0)
    } else {
        8.0
    };
    let pad_b = bottom_band
        + if legend_pos == LegendPosition::Bottom {
            legend_h
        } else {
            0.0
        };
    let pad_r = 8.0 + legend_w;
    let plot_h = (c.h - pad_t - pad_b).max(10.0);
    // Horizontal, the band on the left does not depend on the ticks.
    let axis_length = if c.horizontal {
        (c.w - (title_band + 8.0 + names_band) - pad_r).max(10.0)
    } else {
        plot_h
    };

    // The scale and its ticks, as parts of the scale. `step_f` is the
    // distance between two ticks, for the minor lines.
    let mut tick_values: Vec<(f64, String)> = Vec::new();
    let mut step_f = 0.0;
    if shared {
        let (lo, hi) = if c.stacked {
            (data_lo.min(0.0), total.max(1.0))
        } else if c.series.iter().any(|s| s.min.is_some() || s.max.is_some()) {
            (
                c.series
                    .iter()
                    .fold(f64::INFINITY, |m, s| m.min(series_scale(s).lo)),
                c.series
                    .iter()
                    .fold(f64::NEG_INFINITY, |m, s| m.max(series_scale(s).hi)),
            )
        } else {
            (data_lo.min(0.0), data_hi.max(0.0))
        };
        let count = match c.ticks {
            Some(t) if t >= 2 => t,
            _ => auto_ticks(axis_length, corpo),
        };
        let axis = nice_axis(
            c.min.unwrap_or(lo),
            c.max.unwrap_or(hi),
            count as f64,
            c.min.is_none(),
            c.max.is_none(),
        );
        common = Some(Scale {
            lo: axis.lo,
            hi: axis.hi,
        });
        if ticks_visible {
            let span = axis.hi - axis.lo;
            tick_values = axis
                .ticks
                .into_iter()
                .map(|t| ((t.value - axis.lo) / span, t.text))
                .collect();
            step_f = axis.step / span;
        }
    } else if let (true, Some(sc)) = (ticks_visible, common) {
        let nt = c.ticks.unwrap_or(0);
        for i in 0..nt {
            let f = i as f64 / (nt - 1) as f64;
            let v = sc.lo + f * (sc.hi - sc.lo);
            tick_values.push((f, to_fixed(v, if v.abs() < 10.0 { c.decimals } else { 0 })));
        }
        step_f = 1.0 / (nt - 1) as f64;
    }
    // Stacked, the segments use the shared scale: there is always one.
    let stack_scale = common.unwrap_or(Scale { lo: 0.0, hi: 1.0 });

    // The tick band (vertical): the widest number, never narrower than
    // before B2.
    let tick_band = if !c.horizontal && ticks_visible {
        let widest = tick_values
            .iter()
            .fold(0.0_f64, |m, (_, t)| m.max(measure(t, minor)));
        (25.0 + minor).max(widest + 8.0)
    } else {
        8.0
    };
    let pad_l = title_band + tick_band + names_band;
    let plot_w = (c.w - pad_l - pad_r).max(10.0);
    let slot = (if c.horizontal { plot_h } else { plot_w })
        / if c.stacked { 1.0 } else { n.max(1) as f64 };
    let bar_w = slot * (1.0 - c.gap.clamp(0.0, 0.9));
    let (base_x, base_y) = (pad_l, pad_t);
    let axis_y = base_y + plot_h;

    let title = if c.y_title.is_empty() {
        None
    } else {
        fit_text(&c.y_title, corpo, plot_h, measure)
    };
    let mut out = Layout {
        plot: Rect {
            x: base_x,
            y: base_y,
            w: plot_w,
            h: plot_h,
        },
        axes: vec![Line {
            x0: base_x,
            y0: base_y,
            x1: base_x,
            y1: axis_y,
        }],
        grid: Vec::new(),
        grid_width: 1.0,
        grid_dash: Vec::new(),
        ticks: Vec::new(),
        bars: Vec::new(),
        thresholds: Vec::new(),
        legend: Vec::new(),
        legend_more: None,
        y_title: title.map(|t| YTitle {
            x: title_band / 2.0,
            y: base_y + plot_h / 2.0,
            size: corpo,
            text: t,
        }),
        unknown_mark: None,
    };

    if let (Some(sc), true) = (common, c.zero_line) {
        let zf = sc.frac(0.0);
        out.axes.push(if c.horizontal {
            let zx = base_x + plot_w * zf;
            Line {
                x0: zx,
                y0: base_y,
                x1: zx,
                y1: axis_y,
            }
        } else {
            let zy = axis_y - plot_h * zf;
            Line {
                x0: base_x,
                y0: zy,
                x1: base_x + plot_w,
                y1: zy,
            }
        });
    }

    // The grid: style, width, minor lines between the ticks.
    let gw = c.grid_width.filter(|w| *w > 0.0).unwrap_or(1.0);
    out.grid_width = gw;
    out.grid_dash = match c.grid_style {
        GridStyle::Dashed => vec![4.0 * gw, 3.0 * gw],
        GridStyle::Dots => vec![gw, 2.0 * gw],
        _ => Vec::new(),
    };
    let show_grid = c.grid_style != GridStyle::None;
    let every = c.grid_major_every.unwrap_or(1.0).round().max(1.0) as i64;
    if show_grid && every > 1 && !tick_values.is_empty() && step_f > 0.0 {
        let sub = step_f / every as f64;
        let f0 = tick_values[0].0;
        let last = ((1.0 - f0) / sub + EPS).floor() as i64;
        for j in ((0.0 - f0) / sub - EPS).ceil() as i64..=last {
            if j.rem_euclid(every) == 0 {
                continue;
            }
            let f = f0 + j as f64 * sub;
            out.grid.push(GridLine {
                minor: true,
                line: if c.horizontal {
                    Line {
                        x0: base_x + plot_w * f,
                        y0: base_y,
                        x1: base_x + plot_w * f,
                        y1: axis_y,
                    }
                } else {
                    Line {
                        x0: base_x,
                        y0: axis_y - plot_h * f,
                        x1: base_x + plot_w,
                        y1: axis_y - plot_h * f,
                    }
                },
            });
        }
    }

    for (f, t) in tick_values {
        if c.horizontal {
            let tx = base_x + plot_w * f;
            if show_grid {
                out.grid.push(GridLine {
                    minor: false,
                    line: Line {
                        x0: tx,
                        y0: base_y,
                        x1: tx,
                        y1: axis_y + 3.0,
                    },
                });
            }
            // Under the axis, centred on the tick, but inside the frame.
            let half = measure(&t, minor) / 2.0;
            let (x, anchor) = if tx + half > right_edge {
                (right_edge, Anchor::End)
            } else if tx - half < 2.0 {
                (2.0, Anchor::Start)
            } else {
                (tx, Anchor::Middle)
            };
            out.ticks.push(text(
                x,
                axis_y + minor + 3.0,
                t,
                anchor,
                minor,
                TextRole::Tick,
            ));
        } else {
            let ty = axis_y - plot_h * f;
            if show_grid {
                out.grid.push(GridLine {
                    minor: false,
                    line: Line {
                        x0: base_x - 3.0,
                        y0: ty,
                        x1: base_x + plot_w,
                        y1: ty,
                    },
                });
            }
            out.ticks.push(text(
                base_x - 5.0,
                ty + 3.0,
                t,
                Anchor::End,
                minor,
                TextRole::Tick,
            ));
        }
    }

    // `bar_sort` (phase B6): the slot of each bar side by side. The key is
    // the drawn length, signed: with the shared scale it goes as the value.
    // The bad bars go last, in their order; the ties keep the order of the
    // series.
    let scale_of = |s: &LayoutSeries| match (shared, common) {
        (true, Some(sc)) => sc,
        _ => series_scale(s),
    };
    let mut order: Vec<usize> = (0..n).collect();
    let sort = if c.stacked { None } else { c.sort };
    if let Some(dir @ (BarSort::Desc | BarSort::Asc)) = sort {
        let key = |i: usize| {
            let sc = scale_of(&c.series[i]);
            sc.frac(vals[i]) - sc.frac(0.0)
        };
        order.sort_by(|&a, &b| {
            let (ba, bb) = (is_bad(a), is_bad(b));
            if ba != bb {
                return if ba {
                    std::cmp::Ordering::Greater
                } else {
                    std::cmp::Ordering::Less
                };
            }
            let d = if ba {
                0.0
            } else if dir == BarSort::Desc {
                key(b) - key(a)
            } else {
                key(a) - key(b)
            };
            if d != 0.0 {
                d.partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal)
            } else {
                a.cmp(&b)
            }
        });
    }
    let mut slot_of = vec![0usize; n];
    for (k, &i) in order.iter().enumerate() {
        slot_of[i] = k;
    }

    for (i, s) in c.series.iter().enumerate() {
        // A hidden series (phase B5) has no length and no value; in a stacked
        // bar it has no segment. A series not known (phase B6) has no segment
        // either; side by side it is the grey track with «?».
        if c.stacked && (is_hidden(i) || is_bad(i)) {
            continue;
        }
        let v = eff[i];
        let bad = is_bad(i);
        let show_value = bad || (c.show_values && !is_hidden(i));
        let val_text = if bad {
            "?".to_string()
        } else {
            format!("{}{}", to_fixed(v, c.decimals), unit_suffix(&c.unit))
        };
        let tw = if show_value {
            measure(&val_text, corpo)
        } else {
            0.0
        };
        let value = |x: f64, y: f64, anchor: Anchor, role: TextRole| {
            let role = if bad { TextRole::Unknown } else { role };
            Some(text(x, y, val_text.clone(), anchor, corpo, role))
        };
        // A value turned by 90° (phase B4): its centre; its length goes along
        // the bar, its size across.
        let upright = |x: f64, y: f64, role: TextRole| {
            Some(turned(x, y, val_text.clone(), corpo, role, 90.0))
        };
        if c.stacked {
            // One bar made of the segments, from the base: the shared scale.
            // The value sits in the middle of its segment, when it fits there.
            let before: f64 = eff[..i].iter().sum();
            let (f0, f1) = (stack_scale.frac(before), stack_scale.frac(before + v));
            if c.horizontal {
                let x0 = base_x + plot_w * f0.min(f1);
                let seg_w = plot_w * (f1 - f0).abs();
                let by = base_y + (plot_h - bar_w) / 2.0;
                out.bars.push(Bar {
                    index: i,
                    rect: Rect {
                        x: x0,
                        y: by,
                        w: seg_w,
                        h: bar_w,
                    },
                    radius: 0.0,
                    value: if show_value && tw + 6.0 <= seg_w && corpo <= bar_w {
                        value(
                            x0 + seg_w / 2.0,
                            by + bar_w / 2.0 + corpo * CENTRE,
                            Anchor::Middle,
                            TextRole::OnBar,
                        )
                    } else {
                        None
                    },
                    label: None,
                    bad: false,
                    negative: v < 0.0,
                    track: None,
                });
            } else {
                let y0 = axis_y - plot_h * f0.max(f1);
                let seg_h = plot_h * (f1 - f0).abs();
                let bx = base_x + (plot_w - bar_w) / 2.0;
                out.bars.push(Bar {
                    index: i,
                    rect: Rect {
                        x: bx,
                        y: y0,
                        w: bar_w,
                        h: seg_h,
                    },
                    radius: 0.0,
                    value: if show_value && vert_values {
                        if tw + 2.0 <= seg_h && corpo + 4.0 <= bar_w {
                            upright(bx + bar_w / 2.0, y0 + seg_h / 2.0, TextRole::OnBar)
                        } else {
                            None
                        }
                    } else if show_value && corpo + 2.0 <= seg_h && tw + 4.0 <= bar_w {
                        value(
                            bx + bar_w / 2.0,
                            y0 + seg_h / 2.0 + corpo * CENTRE,
                            Anchor::Middle,
                            TextRole::OnBar,
                        )
                    } else {
                        None
                    },
                    label: None,
                    bad: false,
                    negative: v < 0.0,
                    track: None,
                });
            }
            continue;
        }
        // Side by side: one bar per series, from the zero of its own scale.
        // The value goes beyond the end of the bar; when it has no room there,
        // inside the end of the bar; when it has no room there either,
        // nowhere. A negative value on a scale that starts at 0 has a bar of
        // no length: its value goes on the other side of the zero.
        // A bar not known (phase B6) is as long as its track, and its «?»
        // goes where the value of a positive bar goes.
        let sc = scale_of(s);
        let (fv, zf) = if bad {
            (1.0, 0.0)
        } else {
            (sc.frac(v), sc.frac(0.0))
        };
        let k = slot_of[i] as f64;
        if c.horizontal {
            let (vx, zx) = (base_x + plot_w * fv, base_x + plot_w * zf);
            let (bx, bw) = (vx.min(zx), (vx - zx).abs());
            let by = base_y + k * slot + (slot - bar_w) / 2.0;
            let ty = by + bar_w / 2.0 + corpo * CENTRE;
            // One line of text for each slot, or the texts of two bars overlap.
            let row_fits = corpo <= slot;
            let inside = row_fits && tw + 6.0 <= bw && corpo <= bar_w;
            let right = bx + bw + 3.0 + tw <= right_edge;
            let val = if !(show_value && row_fits) {
                None
            } else if v < 0.0 {
                if bx - 3.0 - tw >= base_x + 2.0 {
                    value(bx - 3.0, ty, Anchor::End, TextRole::Value)
                } else if inside {
                    value(bx + 3.0, ty, Anchor::Start, TextRole::OnBar)
                } else if bw == 0.0 && right {
                    value(bx + 3.0, ty, Anchor::Start, TextRole::Value)
                } else {
                    None
                }
            } else if right {
                value(bx + bw + 3.0, ty, Anchor::Start, TextRole::Value)
            } else if inside {
                value(bx + bw - 3.0, ty, Anchor::End, TextRole::OnBar)
            } else {
                None
            };
            let name = if c.show_labels && row_fits {
                fit_text(&s.label, corpo, names_band, measure)
            } else {
                None
            };
            out.bars.push(Bar {
                index: i,
                rect: Rect {
                    x: bx,
                    y: by,
                    w: bw,
                    h: bar_w,
                },
                radius: 2.0,
                value: val,
                label: name.map(|t| {
                    text(
                        title_band + 4.0,
                        ty,
                        t,
                        Anchor::Start,
                        corpo,
                        TextRole::Label,
                    )
                }),
                bad,
                negative: v < 0.0,
                track: (c.track && !bad).then_some(Rect {
                    x: base_x,
                    y: by,
                    w: plot_w,
                    h: bar_w,
                }),
            });
        } else {
            let bx = base_x + k * slot + (slot - bar_w) / 2.0;
            let cx = bx + bar_w / 2.0;
            let (vy, zy) = (axis_y - plot_h * fv, axis_y - plot_h * zf);
            let (by, bh) = (vy.min(zy), (vy - zy).abs());
            let col_fits = tw <= slot - 2.0;
            let inside = corpo + 4.0 <= bh && tw + 4.0 <= bar_w;
            // Over the bar, inside the frame (the band above the plot too),
            // under the legend over the chart.
            let over = col_fits && by - 3.0 - corpo * ASCENT >= top_band + 2.0;
            // Turned by 90° (phase B4): the same places, with the length of
            // the text along the bar and its size across.
            let col_fits_up = corpo <= slot - 2.0;
            let inside_up = tw + 4.0 <= bh && corpo + 4.0 <= bar_w;
            let over_up = col_fits_up && by - 3.0 - tw >= top_band + 2.0;
            let val = if !show_value {
                None
            } else if vert_values && !bad {
                if v < 0.0 {
                    if col_fits_up && by + bh + 3.0 + tw <= axis_y {
                        upright(cx, by + bh + 3.0 + tw / 2.0, TextRole::Value)
                    } else if inside_up {
                        upright(cx, by + bh - 2.0 - tw / 2.0, TextRole::OnBar)
                    } else if bh == 0.0 && over_up {
                        upright(cx, by - 3.0 - tw / 2.0, TextRole::Value)
                    } else {
                        None
                    }
                } else if over_up {
                    upright(cx, by - 3.0 - tw / 2.0, TextRole::Value)
                } else if inside_up {
                    upright(cx, by + 2.0 + tw / 2.0, TextRole::OnBar)
                } else {
                    None
                }
            } else if v < 0.0 {
                // Under the bar, but not into the names under the plot.
                let y = by + bh + 3.0 + corpo * ASCENT;
                if col_fits && y + corpo * DESCENT <= axis_y {
                    value(cx, y, Anchor::Middle, TextRole::Value)
                } else if inside {
                    value(
                        cx,
                        by + bh - 2.0 - corpo * DESCENT,
                        Anchor::Middle,
                        TextRole::OnBar,
                    )
                } else if bh == 0.0 && over {
                    value(cx, by - 3.0, Anchor::Middle, TextRole::Value)
                } else {
                    None
                }
            } else if over {
                value(cx, by - 3.0, Anchor::Middle, TextRole::Value)
            } else if inside {
                value(
                    cx,
                    by + 2.0 + corpo * ASCENT,
                    Anchor::Middle,
                    TextRole::OnBar,
                )
            } else {
                None
            };
            let label = match name_turn {
                // A turned name (phase B4) hangs from its end, 4 px under the
                // axis at the centre of its column, and goes down to the
                // left. It stays inside its band and inside the frame. Two
                // neighbours closer than the size of the text overlap: then
                // no name.
                Some(t) if c.show_labels => {
                    if slot * t.sin >= corpo + 2.0 {
                        let along_band = (bottom_band - 8.0 - corpo * t.cos) / t.sin;
                        let along_frame = if t.cos > 0.0 {
                            (cx - 2.0 - (corpo * t.sin) / 2.0) / t.cos
                        } else {
                            f64::INFINITY
                        };
                        fit_text(&s.label, corpo, along_band.min(along_frame), measure).map(
                            |name| {
                                let len = measure(&name, corpo);
                                turned(
                                    cx - (t.cos * len) / 2.0,
                                    axis_y + 4.0 + (t.cos * corpo) / 2.0 + (t.sin * len) / 2.0,
                                    name,
                                    corpo,
                                    TextRole::Label,
                                    t.deg,
                                )
                            },
                        )
                    } else {
                        None
                    }
                }
                _ if c.show_labels => fit_text(&s.label, corpo, slot - 2.0, measure).map(|t| {
                    text(
                        cx,
                        axis_y + corpo + 4.0,
                        t,
                        Anchor::Middle,
                        corpo,
                        TextRole::Label,
                    )
                }),
                _ => None,
            };
            out.bars.push(Bar {
                index: i,
                rect: Rect {
                    x: bx,
                    y: by,
                    w: bar_w,
                    h: bh,
                },
                radius: 2.0,
                value: val,
                label,
                bad,
                negative: v < 0.0,
                track: (c.track && !bad).then_some(Rect {
                    x: bx,
                    y: base_y,
                    w: bar_w,
                    h: plot_h,
                }),
            });
        }
    }

    // A stacked column with a segment not known (phase B6): «?» over it, or
    // at its right when horizontal, inside the frame.
    if c.stacked && any_bad {
        let tw = measure("?", corpo);
        let mark = |x: f64, y: f64, anchor: Anchor| {
            Some(text(
                x,
                y,
                "?".to_string(),
                anchor,
                corpo,
                TextRole::Unknown,
            ))
        };
        if c.horizontal {
            let by = base_y + (plot_h - bar_w) / 2.0;
            let ty = by + bar_w / 2.0 + corpo * CENTRE;
            let end = out
                .bars
                .iter()
                .fold(base_x + plot_w * stack_scale.frac(0.0), |m, b| {
                    m.max(b.rect.x + b.rect.w)
                });
            out.unknown_mark = if end + 3.0 + tw <= right_edge {
                mark(end + 3.0, ty, Anchor::Start)
            } else {
                mark(right_edge, ty, Anchor::End)
            };
        } else {
            let top = out
                .bars
                .iter()
                .fold(axis_y - plot_h * stack_scale.frac(0.0), |m, b| {
                    m.min(b.rect.y)
                });
            out.unknown_mark = mark(
                base_x + plot_w / 2.0,
                (top - 3.0).max(top_band + 2.0 + corpo * ASCENT),
                Anchor::Middle,
            );
        }
    }

    // Thresholds: one scale only, and strictly inside it (on the edge a dashed
    // line would look like the edge itself).
    if let (true, Some(sc)) = (c.show_thresholds, common) {
        for (v, kind) in [
            (c.warn_high, ThresholdKind::Warn),
            (c.alarm_high, ThresholdKind::Alarm),
            (c.warn_low, ThresholdKind::Warn),
            (c.alarm_low, ThresholdKind::Alarm),
        ] {
            let Some(v) = v.filter(|v| *v > sc.lo && *v < sc.hi) else {
                continue;
            };
            let f = sc.frac(v);
            let line = if c.horizontal {
                let x = base_x + plot_w * f;
                Line {
                    x0: x,
                    y0: base_y,
                    x1: x,
                    y1: axis_y,
                }
            } else {
                let y = axis_y - plot_h * f;
                Line {
                    x0: base_x,
                    y0: y,
                    x1: base_x + plot_w,
                    y1: y,
                }
            };
            out.thresholds.push(Threshold { kind, line });
        }
    }

    // The legend: the cells in rows (left to right, then down) or in columns
    // (down, then right), the names shortened to the cell. With more series
    // than cells, the last cell says «+k». The value is at the right of the
    // cell, and the name has the room left of it.
    if legend_rows > 0 {
        let cells = legend_rows * legend_cols;
        let shown = if n > cells { cells - 1 } else { n };
        let rows_used = n.min(cells).div_ceil(legend_cols);
        let col_w = if right {
            legend_w / legend_cols as f64
        } else {
            c.w / legend_cols as f64
        };
        let x0 = if right { c.w - legend_w } else { 6.0 };
        let y0 = match legend_pos {
            LegendPosition::Bottom => c.h - legend_h + 2.0,
            LegendPosition::Top => 2.0,
            LegendPosition::Right => pad_t,
        };
        let by_columns = c.legend_order == Some(LegendOrder::Columns);
        let cell = |k: usize| {
            let (col, row) = if by_columns {
                (k / rows_used, k % rows_used)
            } else {
                (k % legend_cols, k / legend_cols)
            };
            (x0 + col as f64 * col_w, y0 + row as f64 * legend_row)
        };
        // The swatch is 8 px: with a bigger font it goes down to the middle of
        // the text. The baseline is 2 px over the bottom of the line.
        let swatch_dy = ((minor - 9.0) / 2.0).max(0.0);
        for (i, s) in c.series.iter().enumerate().take(shown) {
            let (lx, ly) = cell(i);
            let off = is_hidden(i);
            let role = if off {
                TextRole::LegendHidden
            } else {
                TextRole::Legend
            };
            // EPS: the widest entry gives exactly its own width back, and the
            // sum and the difference must not cut it by a rounding.
            let room = col_w - 22.0;
            let vt = c
                .legend_values
                .then(|| value_texts[i].clone())
                .filter(|t| measure(t, minor) <= room + EPS);
            let name_room = match &vt {
                Some(t) => room - measure(t, minor) - 6.0,
                None => room,
            } + EPS;
            out.legend.push(LegendItem {
                index: i,
                swatch: Rect {
                    x: lx,
                    y: ly + swatch_dy,
                    w: 8.0,
                    h: 8.0,
                },
                text: fit_text(&s.label, minor, name_room, measure)
                    .map(|t| text(lx + 12.0, ly + minor - 2.0, t, Anchor::Start, minor, role)),
                value: vt.map(|t| {
                    let role = if !off && is_bad(i) {
                        TextRole::Unknown
                    } else {
                        role
                    };
                    text(
                        lx + col_w - 10.0,
                        ly + minor - 2.0,
                        t,
                        Anchor::End,
                        minor,
                        role,
                    )
                }),
                hit: Rect {
                    x: lx - 3.0,
                    y: ly - 2.0,
                    w: col_w,
                    h: legend_row,
                },
                hidden: off,
            });
        }
        if shown < n {
            let (lx, ly) = cell(shown);
            out.legend_more = Some(text(
                lx,
                ly + minor - 2.0,
                format!("+{}", n - shown),
                Anchor::Start,
                minor,
                TextRole::Legend,
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    #[derive(Deserialize)]
    struct Case {
        name: String,
        input: Input,
        layout: Value,
    }

    #[derive(Deserialize)]
    struct Fixture {
        cases: Vec<Case>,
    }

    /// The two values are the same JSON, with numbers within 1e-6.
    fn same(a: &Value, b: &Value, path: &str) -> Result<(), String> {
        match (a, b) {
            (Value::Number(x), Value::Number(y)) => {
                let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
                if (x - y).abs() <= 1e-6 {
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
    fn the_cases_of_the_fixture() {
        let fx: Fixture =
            serde_json::from_str(include_str!("../../../../tests/fixtures/bar-layout.json"))
                .unwrap();
        assert!(fx.cases.len() >= 8);
        for k in fx.cases {
            let got = serde_json::to_value(layout(&k.input, &estimate_width)).unwrap();
            if let Err(e) = same(&got, &k.layout, "layout") {
                panic!("{}: {e}", k.name);
            }
        }
    }

    #[test]
    fn without_bar_ticks_one_tick_every_four_lines_from_3_to_11() {
        assert_eq!(auto_ticks(172.0, 10.0), 5);
        assert_eq!(auto_ticks(40.0, 10.0), 3);
        assert_eq!(auto_ticks(1000.0, 10.0), 11);
        assert_eq!(auto_ticks(168.0, 14.0), 4);
    }

    #[test]
    fn a_value_that_is_not_a_number_counts_as_zero() {
        let mut c: Input = serde_json::from_value(serde_json::json!({
            "w": 240.0, "h": 180.0, "series": [{"label": "A"}], "values": [0.0],
            "horizontal": false, "stacked": false, "gap": 0.2, "showValues": true, "showLabels": true,
            "showThresholds": true, "showLegend": false, "ticks": 0, "decimals": 1, "unit": "",
            "fontSize": 10.0
        }))
        .unwrap();
        let zero = layout(&c, &estimate_width);
        c.values = vec![f64::NAN];
        assert_eq!(layout(&c, &estimate_width), zero);
        c.values = vec![];
        assert_eq!(layout(&c, &estimate_width), zero);
    }

    #[test]
    fn a_text_is_whole_shortened_or_absent() {
        // 0.6 × 10 = 6 px for each character.
        let m = &estimate_width;
        assert_eq!(fit_text("Pump", 10.0, 24.0, m).as_deref(), Some("Pump"));
        assert_eq!(
            fit_text("Heat pump", 10.0, 30.0, m).as_deref(),
            Some("Heat…")
        );
        // The space before «…» goes away.
        assert_eq!(
            fit_text("Heat pump", 10.0, 36.0, m).as_deref(),
            Some("Heat…")
        );
        assert_eq!(fit_text("Heat pump", 10.0, 11.0, m), None);
        assert_eq!(fit_text("", 10.0, 100.0, m), None);
    }
}
