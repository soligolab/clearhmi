//! The layout of the gauge, shared by the web and the LVGL panel (plan
//! `docs/archive/2026-12-12-revisione-gauge.md`, phases 1 to 4).
//!
//! Twin: `editor/src/canvas/gauge/gaugeLayout.ts`. Both run the cases of
//! `tests/fixtures/gauge-layout.json`. Pure geometry: the dial, the arcs, the
//! ticks, the needle, the hub and the texts, relative to the corner of the
//! object, in the order of drawing. The renderers (`Gauge.tsx`, LVGL
//! `gauge.rs`) only draw what this gives.
//!
//! Without the drawing fields the layout is the web gauge of before
//! (12-12-2026): centre at 0.62 of the height, radius `min(0.38·w, 0.52·h)`,
//! a track of 10 px, a needle of 2 px. Phase 1 added «?» for a value that is
//! not known, the mark of a value out of the scale, the true decimals, and
//! the flips inside the layout (the texts do not turn upside down). Before,
//! the panel drew an `lv_meter` that rounded the scale and the value to
//! integers, on a square of side `min(w, h)`. Phase 2 adds the drawing
//! fields: an absent field takes the value of the style (`gauge_style.rs`).
//! The ticks of `gauge_ticks` have round values (`nice_axis`), with minor
//! ticks between them; under 120 px of side there are no minor ticks and no
//! tick numbers, and a number that touches another one is not drawn. Phase 3
//! adds the styles arc and ring (`gauge_style.rs`): their own centre and
//! radius, the value large in the centre and made smaller until it fits in
//! the circle, the marks of the thresholds and the setpoint out of the
//! track, and a warning sign over the value in warning and in alarm. Phase 4
//! adds the instrument: a dial, the bands of the thresholds in the scale, the
//! ticks and the numbers inside, the unit over the hub and the value in a
//! window under it, with the border of the colour of the threshold.
//!
//! An angle is in degrees from north, clockwise. An arc goes clockwise from
//! `start` to `end`, with `start <= end`. A text `y` is its baseline.

use serde::{Deserialize, Serialize};

use crate::bar_layout::fit_text;
use crate::gauge_style::{
    self, CapName, Geometry, HubColor, LabelPosition, Marks, NeedleShape, ValuePosition,
};
use crate::geometria_testo::{corpo_annotazione, corpo_secondario};
use crate::nice_ticks::{nice_axis, NiceAxis};
use crate::trend_measures::to_fixed;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Zone {
    pub from: f64,
    pub to: f64,
    pub color: String,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Input {
    pub w: f64,
    pub h: f64,
    pub min: f64,
    pub max: f64,
    /// The value of the tag; `None` when it was never received or is not a
    /// number.
    #[serde(default)]
    pub value: Option<f64>,
    /// Where the needle and the value arc are while they move to `value`
    /// (`transition_duration_ms`); `None`: at `value`. The text and the
    /// colour follow `value`.
    #[serde(default)]
    pub needle_value: Option<f64>,
    /// The value of `gauge_sp_tag`; `None` when there is none.
    #[serde(default)]
    pub setpoint: Option<f64>,
    /// `gauge_style`; `None`: classic.
    #[serde(default)]
    pub style: Option<String>,
    /// The page background is dark (or not known); `Some(false)`: a light
    /// page. The «auto» colours of a style follow it. Absent: dark.
    #[serde(default)]
    pub dark_page: Option<bool>,
    #[serde(default)]
    pub start_angle: Option<f64>,
    #[serde(default)]
    pub end_angle: Option<f64>,
    #[serde(default)]
    pub flip_h: bool,
    #[serde(default)]
    pub flip_v: bool,
    /// `gauge_ticks`: about how many numbered ticks, with round values; 0 or
    /// 1: only min and max.
    #[serde(default)]
    pub ticks: Option<f64>,
    #[serde(default)]
    pub zones: Vec<Zone>,
    #[serde(default)]
    pub warn_low: Option<f64>,
    #[serde(default)]
    pub warn_high: Option<f64>,
    #[serde(default)]
    pub alarm_low: Option<f64>,
    #[serde(default)]
    pub alarm_high: Option<f64>,
    /// `fill`, the colour of the value arc; absent `#22c55e`.
    #[serde(default)]
    pub fill: Option<String>,
    /// `stroke` as the engine draws it (with the project colours).
    pub needle_color: String,
    /// `gauge_sp_color`; absent `#f59e0b`.
    #[serde(default)]
    pub sp_color: Option<String>,
    /// The `color` of the object, explicit only: unit, label and numbers.
    #[serde(default)]
    pub color: Option<String>,
    /// `color` as the engine draws it (the automatic tone of the page).
    pub value_color: String,
    /// `decimals`; absent 1.
    #[serde(default)]
    pub decimals: Option<f64>,
    #[serde(default)]
    pub unit: Option<String>,
    #[serde(default)]
    pub label: Option<String>,
    /// `show_value`; absent true.
    #[serde(default)]
    pub show_value: Option<bool>,
    #[serde(default)]
    pub font_size: Option<f64>,
    #[serde(default)]
    pub unit_font_size: Option<f64>,
    #[serde(default)]
    pub label_font_size: Option<f64>,
    // The drawing fields of phase 2: `None`, the value of the style.
    #[serde(default)]
    pub track_thickness: Option<f64>,
    #[serde(default)]
    pub track_cap: Option<CapName>,
    #[serde(default)]
    pub track_color: Option<String>,
    #[serde(default)]
    pub zone_opacity: Option<f64>,
    #[serde(default)]
    pub needle_shape: Option<NeedleShape>,
    #[serde(default)]
    pub needle_width: Option<f64>,
    #[serde(default)]
    pub needle_length: Option<f64>,
    #[serde(default)]
    pub hub_size: Option<f64>,
    #[serde(default)]
    pub minor_ticks: Option<f64>,
    #[serde(default)]
    pub tick_length: Option<f64>,
    #[serde(default)]
    pub tick_width: Option<f64>,
    #[serde(default)]
    pub tick_color: Option<String>,
    /// The colour of the numbers of the scale (13-12-2026); `None`: `color`,
    /// then the style.
    #[serde(default)]
    pub number_color: Option<String>,
    #[serde(default)]
    pub tick_labels: Option<bool>,
    #[serde(default)]
    pub dial_color: Option<String>,
    #[serde(default)]
    pub bezel_color: Option<String>,
    #[serde(default)]
    pub bezel_width: Option<f64>,
    #[serde(default)]
    pub value_position: Option<ValuePosition>,
    #[serde(default)]
    pub label_position: Option<LabelPosition>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Cap {
    Round,
    Butt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ShapeRole {
    Dial,
    Bezel,
    Track,
    Zone,
    /// The band of a threshold in the scale (instrument).
    Band,
    Value,
    MinorTick,
    Tick,
    Threshold,
    Setpoint,
    Needle,
    Hub,
    Hole,
    OutOfRange,
    /// The triangle of the warning sign.
    Warn,
    /// The «!» in the warning sign: a line and a dot.
    WarnMark,
    /// The window of the value under the hub (instrument).
    Window,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Shape {
    Arc {
        role: ShapeRole,
        cx: f64,
        cy: f64,
        r: f64,
        start: f64,
        end: f64,
        width: f64,
        color: String,
        opacity: f64,
        cap: Cap,
    },
    Line {
        role: ShapeRole,
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
        width: f64,
        color: String,
        cap: Cap,
    },
    Circle {
        role: ShapeRole,
        cx: f64,
        cy: f64,
        r: f64,
        color: String,
    },
    Polygon {
        role: ShapeRole,
        /// x0, y0, x1, y1, …
        points: Vec<f64>,
        color: String,
    },
    Rect {
        role: ShapeRole,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        /// The radius of the corners.
        rx: f64,
        color: String,
        stroke: String,
        #[serde(rename = "strokeWidth")]
        stroke_width: f64,
    },
}

impl Shape {
    pub fn role(&self) -> ShapeRole {
        match self {
            Shape::Arc { role, .. }
            | Shape::Line { role, .. }
            | Shape::Circle { role, .. }
            | Shape::Polygon { role, .. }
            | Shape::Rect { role, .. } => *role,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TextRole {
    Tick,
    Min,
    Max,
    Value,
    Unknown,
    Unit,
    Label,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Anchor {
    Start,
    Middle,
    End,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Text {
    pub role: TextRole,
    pub x: f64,
    pub y: f64,
    pub text: String,
    pub anchor: Anchor,
    pub size: f64,
    pub bold: bool,
    pub color: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Layout {
    pub cx: f64,
    pub cy: f64,
    pub r: f64,
    /// In the order of drawing.
    pub shapes: Vec<Shape>,
    /// Drawn over the shapes.
    pub texts: Vec<Text>,
}

/// The fixed colours of the gauge. Twin of `GAUGE_COLORS`.
pub mod colors {
    pub const FILL: &str = "#22c55e";
    pub const NUMBER: &str = "#64748b";
    pub const TEXT: &str = "#94a3b8";
    pub const UNKNOWN: &str = "#94a3b8";
    pub const HOLE: &str = "#0f172a";
    /// The «!» in the warning sign.
    pub const WARN_MARK: &str = "#111827";
    pub const SETPOINT: &str = "#f59e0b";
    pub const WARN: &str = "#eab308";
    pub const ALARM: &str = "#ef4444";
    /// The value on the full box of an alarm (ISA).
    pub const BOX_TEXT: &str = "#ffffff";
}

/// Under this side (px) there are no minor ticks and no tick numbers. Twin of
/// `GAUGE_SMALL_SIDE`.
pub const SMALL_SIDE: f64 = 120.0;

fn is_integer(v: f64) -> bool {
    v.is_finite() && v.fract() == 0.0
}

/// The text of a scale number: an integer as it is, otherwise as JS writes
/// it. Twin of `gaugeNumberText`.
pub fn number_text(v: f64) -> String {
    if is_integer(v) {
        to_fixed(v, 0)
    } else {
        format!("{v}")
    }
}

/// The colour of a value against the thresholds, or `None`. Twin of
/// `thresholdColor` in `SvgCanvas.tsx`.
fn threshold_color(v: f64, i: &Input) -> Option<&'static str> {
    if i.alarm_high.is_some_and(|t| v >= t) || i.alarm_low.is_some_and(|t| v <= t) {
        return Some(colors::ALARM);
    }
    if i.warn_high.is_some_and(|t| v >= t) || i.warn_low.is_some_and(|t| v <= t) {
        return Some(colors::WARN);
    }
    None
}

fn finite(v: Option<f64>) -> Option<f64> {
    v.filter(|x| x.is_finite())
}

/// `Math.max(lo, Math.min(hi, v))` of the twin: never a panic, also with
/// `lo > hi`.
fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
    lo.max(hi.min(v))
}

/// `Math.round` of JS: the half goes up, also below zero.
fn js_round(v: f64) -> f64 {
    (v + 0.5).floor()
}

/// The ease of the movement of the needle (`transition_duration_ms`): fast at
/// the start, slow at the end, as the CSS `ease-out` of the other objects.
/// `t` from 0 to 1. Twin of `gaugeEase`.
pub fn ease(t: f64) -> f64 {
    let u = clamp(t, 0.0, 1.0);
    1.0 - (1.0 - u).powi(3)
}

/// A box around a point, in px from the centre: x, y, half width, half
/// height.
type FigureBox = [f64; 4];

/// The box of the figure of a gauge around its centre, in px, for a radius
/// `r`: the arc from `a0` to `a1` and the centre, and the boxes of `parts`
/// (the value, the numbers at the ends).
/// Twin of `figureBox`. Returns (x0, x1, y0, y1).
fn figure_box(
    a0: f64,
    a1: f64,
    r: f64,
    parts: &dyn Fn(f64, f64, f64) -> Vec<FigureBox>,
) -> (f64, f64, f64, f64) {
    let (mut x0, mut x1, mut y0, mut y1) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    let mut add = |x: f64, y: f64| {
        x0 = x0.min(x);
        x1 = x1.max(x);
        y0 = y0.min(y);
        y1 = y1.max(y);
    };
    // A point at the angle a (0 at the top, clockwise): (r·sin a, −r·cos a).
    let at = |a: f64| {
        let rad = a * std::f64::consts::PI / 180.0;
        (r * rad.sin(), -r * rad.cos())
    };
    let (lo, hi) = (a0.min(a1), a0.max(a1));
    let (x, y) = at(lo);
    add(x, y);
    let (x, y) = at(hi);
    add(x, y);
    let mut k = (lo / 90.0).ceil();
    while k * 90.0 < hi {
        let (x, y) = at(k * 90.0);
        add(x, y);
        k += 1.0;
    }
    for [x, y, hw, hh] in parts(r, a0, a1) {
        add(x - hw, y - hh);
        add(x + hw, y + hh);
    }
    (x0, x1, y0, y1)
}

/// The centre and the radius of the scale of a gauge: they depend on the
/// style and, for the arc and the ring, on the place of the label.
///
/// Part 5 of the plan of the presets (13-12-2026): with angles other than
/// those of the style, the figure grows until it fills the box, out of the
/// band of the label and 2 px from the sides, and it goes in the middle. The
/// figure is the arc and the centre, the value, and the numbers at the ends
/// of the scale, with the width of a text estimated (characters × size ×
/// 0.6). With the angles of the style nothing changes, and a dial or a bezel
/// (the instrument) keeps its round place. The radius grows to 2 times at
/// most. Twin of `gaugeGeometryOf`.
pub fn geometry_of(i: &Input) -> Geometry {
    let (top, bottom) = label_bands(i);
    let g = gauge_style::geometry(i.style.as_deref(), i.w, i.h, top, bottom);
    let dark = i.dark_page != Some(false);
    let d = gauge_style::defaults(i.style.as_deref(), g.r, dark);
    let start = finite(i.start_angle).unwrap_or(d.start_angle);
    let end = finite(i.end_angle).unwrap_or(d.end_angle);
    if start == d.start_angle && end == d.end_angle {
        return g;
    }
    let bezel_width = clamp(finite(i.bezel_width).unwrap_or(d.bezel_width), 0.0, 20.0);
    let dial = i.dial_color.clone().or(d.dial_color.clone());
    let bezel = i.bezel_color.clone().or(d.bezel_color.clone());
    if dial.is_some_and(|c| !c.is_empty())
        || (bezel.is_some_and(|c| !c.is_empty()) && bezel_width > 0.0)
    {
        return g;
    }
    let value_shown = i.show_value != Some(false);
    let value_position = i.value_position.unwrap_or(d.value_position);
    let value_size = finite(i.font_size).unwrap_or(20.0);
    let unit_size = finite(i.unit_font_size).unwrap_or(11.0);
    let has_unit = i.unit.as_deref().is_some_and(|u| !u.is_empty());
    let numbers = !d.inside && i.tick_labels.unwrap_or(d.tick_labels);
    let number_size = corpo_secondario(finite(i.label_font_size).unwrap_or(11.0));
    let parts = |r: f64, a0: f64, a1: f64| -> Vec<FigureBox> {
        let mut out = Vec::new();
        if value_shown && value_position == ValuePosition::Below {
            // The classic value: its baseline at 0.35·r, the unit under it,
            // and the part of the letters under the line.
            let tail = if has_unit {
                js_round(unit_size * 1.45) + 0.25 * unit_size
            } else {
                0.25 * value_size
            };
            out.push([0.0, 0.35 * r + tail / 2.0, 0.0, tail / 2.0]);
        } else if value_shown && value_position == ValuePosition::Center {
            // The block of the layout: the warning sign, the value, the unit,
            // and the air of the box of ISA.
            let pad = if d.value_box { 0.3 } else { 0.0 };
            let sign_h = if d.warn_sign {
                1.7 * (0.13 * r).max(3.0) + 2.0
            } else {
                0.0
            };
            let unit = if has_unit {
                (0.25 + pad) * value_size + 0.72 * unit_size
            } else {
                pad * value_size
            };
            out.push([
                0.0,
                0.0,
                0.0,
                (sign_h + (0.72 + pad) * value_size + unit) / 2.0,
            ]);
        }
        if numbers {
            // Min and max out of the ends of the track.
            let t = clamp(
                finite(i.track_thickness).unwrap_or_else(|| {
                    gauge_style::defaults(i.style.as_deref(), r, dark).track_thickness
                }),
                1.0,
                r.max(1.0),
            );
            let rn = r + t / 2.0 + 9.0;
            for (a, v) in [(a0, i.min), (a1, i.max)] {
                let rad = a * std::f64::consts::PI / 180.0;
                out.push([
                    rn * rad.sin(),
                    -rn * rad.cos(),
                    crate::bar_layout::estimate_width(&number_text(v), number_size) / 2.0,
                    number_size / 2.0,
                ]);
            }
        }
        out
    };
    // The zone: the box, out of the band of the label, 2 px from the sides.
    let zone = (2.0, i.w - 2.0, top + 2.0, i.h - bottom - 2.0);
    let (zw, zh) = ((zone.1 - zone.0).max(1.0), (zone.3 - zone.2).max(1.0));
    let mut r = g.r;
    for _ in 0..3 {
        let b = figure_box(start, end, r, &parts);
        let scale = (zw / (b.1 - b.0).max(1e-6)).min(zh / (b.3 - b.2).max(1e-6));
        r = clamp(r * scale, 1.0, 2.0 * g.r);
    }
    let b = figure_box(start, end, r, &parts);
    Geometry {
        cx: (zone.0 + zone.1) / 2.0 - (b.0 + b.1) / 2.0,
        cy: (zone.2 + zone.3) / 2.0 - (b.2 + b.3) / 2.0,
        r,
    }
}

/// The heights of the band of the label at the top and at the bottom (0: no
/// label there).
fn label_bands(i: &Input) -> (f64, f64) {
    let label_position = i
        .label_position
        .unwrap_or_else(|| gauge_style::defaults(i.style.as_deref(), 0.0, true).label_position);
    let band = if i.label.as_deref().is_some_and(|l| !l.is_empty()) {
        finite(i.label_font_size).unwrap_or(11.0) + 4.0
    } else {
        0.0
    };
    match label_position {
        LabelPosition::Top => (band, 0.0),
        LabelPosition::Bottom => (0.0, band),
    }
}

/// The layout. `measure` gives the width in px of a text at a size in px: the
/// panel measures with its font, the fixture uses
/// `bar_layout::estimate_width`.
pub fn layout(i: &Input, measure: &dyn Fn(&str, f64) -> f64) -> Layout {
    let (w, h) = (i.w, i.h);
    let Geometry { cx, cy, r } = geometry_of(i);
    let s = gauge_style::defaults(i.style.as_deref(), r, i.dark_page != Some(false));
    let start_a = finite(i.start_angle).unwrap_or(s.start_angle);
    let end_a = finite(i.end_angle).unwrap_or(s.end_angle);
    let sweep = end_a - start_a;
    let (min, max) = (i.min, i.max);
    let span = max - min;
    let frac = |v: f64| {
        if span == 0.0 {
            0.0
        } else {
            clamp((v - min) / span, 0.0, 1.0)
        }
    };
    let angle_of = |v: f64| start_a + frac(v) * sweep;
    let polar = |rr: f64, a: f64| {
        let rad = (a - 90.0) * std::f64::consts::PI / 180.0;
        (cx + rr * rad.cos(), cy + rr * rad.sin())
    };
    let label_size = finite(i.label_font_size).unwrap_or(11.0);
    let value_size = finite(i.font_size).unwrap_or(20.0);
    let unit_size = finite(i.unit_font_size).unwrap_or(11.0);
    let decimals = clamp(js_round(finite(i.decimals).unwrap_or(1.0)), 0.0, 10.0) as usize;

    // The drawing fields, inside sensible limits.
    let t_w = clamp(
        finite(i.track_thickness).unwrap_or(s.track_thickness),
        1.0,
        r.max(1.0),
    );
    let cap = if i.track_cap.unwrap_or(s.track_cap) == CapName::Flat {
        Cap::Butt
    } else {
        Cap::Round
    };
    let track_color = i.track_color.clone().or(s.track_color.clone());
    let zone_opacity = clamp(finite(i.zone_opacity).unwrap_or(s.zone_opacity), 0.0, 100.0) / 100.0;
    let needle_shape = i.needle_shape.unwrap_or(s.needle_shape);
    let needle_width = clamp(
        finite(i.needle_width).unwrap_or(s.needle_width),
        0.5,
        (r / 2.0).max(0.5),
    );
    let needle_length = clamp(
        finite(i.needle_length).unwrap_or(s.needle_length),
        10.0,
        130.0,
    ) / 100.0
        * r;
    let hub = clamp(finite(i.hub_size).unwrap_or(s.hub_size), 0.0, r / 2.0);
    let small = w.min(h) < SMALL_SIDE;
    let tick_length = clamp(
        finite(i.tick_length).unwrap_or(s.tick_length),
        0.0,
        r.max(0.0),
    );
    let tick_width = clamp(finite(i.tick_width).unwrap_or(s.tick_width), 0.5, 10.0);
    let tick_color = i.tick_color.clone().unwrap_or(s.tick_color);
    let tick_labels = i.tick_labels.unwrap_or(s.tick_labels);
    let dial_color = i.dial_color.clone().or(s.dial_color);
    let bezel_color = i.bezel_color.clone().or(s.bezel_color);
    let bezel_width = clamp(finite(i.bezel_width).unwrap_or(s.bezel_width), 0.0, 20.0);
    let value_position = i.value_position.unwrap_or(s.value_position);
    let label_position = i.label_position.unwrap_or(s.label_position);

    // The radii of the parts, from the track: with the track of 10 px they
    // are the numbers of before (ticks from R−7 to R+1, numbers at R+13).
    // Inside (the instrument) the ticks go in from a little out of the track,
    // the numbers are inside them, and the dial holds them.
    let inside = s.inside;
    let inner = r - t_w / 2.0;
    let outer = r + t_w / 2.0;
    let tick_out = outer + 0.6 * t_w;
    let tick_in = if inside {
        tick_out - tick_length
    } else {
        inner - 2.0
    };
    // The pointer of the needle «triangle» is out of the track: the numbers go
    // out of it too.
    let pointer = if needle_shape == NeedleShape::Triangle {
        (4.0 * needle_width).max(8.0)
    } else {
        0.0
    };
    let scale_out = if inside {
        tick_out
    } else {
        outer.max(tick_in + tick_length).max(if pointer > 0.0 {
            outer + 1.0 + pointer
        } else {
            0.0
        })
    };
    // ISA: the grey ticks of the thresholds and the band of the normal range
    // go in from the track by 8 px; the value in the centre stays inside them.
    let isa = s.marks == Marks::Isa;
    let mark_in = if isa { inner - 8.0 } else { inner };
    let numbers_r = scale_out + 8.0;
    let dial_r = if inside {
        tick_out + 0.08 * r
    } else {
        outer + 4.0
    };
    // The size of a text inside the dial: never larger than a part of it.
    let inside_size = |size: f64, part: f64| {
        if inside {
            size.min((part * dial_r).max(6.0))
        } else {
            size
        }
    };
    // Where the middle of a number goes: out of the scale, or inside the
    // ticks, by half of its box in that direction.
    let number_at = |a: f64, text: &str, size: f64| {
        let rad = a * std::f64::consts::PI / 180.0;
        let half = rad.sin().abs() * measure(text, size) / 2.0 + rad.cos().abs() * size / 2.0;
        polar(
            if inside {
                (tick_in - 3.5 - half).max(0.0)
            } else {
                scale_out + 3.5 + half
            },
            a,
        )
    };

    let mut shapes: Vec<Shape> = Vec::new();
    let mut texts: Vec<Text> = Vec::new();

    #[allow(clippy::too_many_arguments)]
    let arc = |shapes: &mut Vec<Shape>,
               role: ShapeRole,
               a: f64,
               b: f64,
               rr: f64,
               width: f64,
               color: &str,
               opacity: f64,
               cap: Cap| {
        if a == b {
            return;
        }
        let (start, end) = if a < b { (a, b) } else { (b, a) };
        shapes.push(Shape::Arc {
            role,
            cx,
            cy,
            r: rr,
            start,
            end,
            width,
            color: color.to_string(),
            opacity,
            cap,
        });
    };
    #[allow(clippy::too_many_arguments)]
    let radial = |shapes: &mut Vec<Shape>,
                  role: ShapeRole,
                  a: f64,
                  r1: f64,
                  r2: f64,
                  width: f64,
                  color: &str,
                  cap: Cap| {
        let (x1, y1) = polar(r1, a);
        let (x2, y2) = polar(r2, a);
        shapes.push(Shape::Line {
            role,
            x1,
            y1,
            x2,
            y2,
            width,
            color: color.to_string(),
            cap,
        });
    };
    // A number that touches one already written is not written (with 2 px
    // of air).
    let mut boxes: Vec<(f64, f64, f64, f64)> = Vec::new();
    // Left, right, top, bottom.
    let box_of = |x: f64, y: f64, text: &str, size: f64| {
        let half = measure(text, size) / 2.0;
        (
            x - half - 1.0,
            x + half + 1.0,
            y - size * 0.8 - 1.0,
            y + size * 0.2 + 1.0,
        )
    };
    let mut fits = |x: f64, y: f64, text: &str, size: f64| {
        let b = box_of(x, y, text, size);
        if boxes
            .iter()
            .any(|o| b.0 < o.1 && o.0 < b.1 && b.2 < o.3 && o.2 < b.3)
        {
            return false;
        }
        boxes.push(b);
        true
    };

    let known = finite(i.value);
    let value = known.unwrap_or(0.0);
    let shown = match (known, finite(i.needle_value)) {
        (Some(_), Some(n)) => n,
        _ => value,
    };
    let state_color = known.and_then(|v| threshold_color(v, i));
    let arc_color: String = state_color
        .map(str::to_string)
        .or_else(|| i.fill.clone())
        .unwrap_or_else(|| colors::FILL.to_string());
    // ISA: no saturated colour in the normal state; in warning and in alarm
    // the needle takes the colour of the threshold.
    let needle_color: String = match state_color {
        Some(c) if s.needle_state => c.to_string(),
        _ => i.needle_color.clone(),
    };
    let number_color = i
        .number_color
        .clone()
        .or_else(|| i.color.clone())
        .unwrap_or_else(|| s.number_color.clone());
    let text_color = i.color.clone().unwrap_or_else(|| s.text_color.clone());

    // The dial and its bezel, under everything.
    if let Some(c) = dial_color.as_ref().filter(|c| !c.is_empty()) {
        shapes.push(Shape::Circle {
            role: ShapeRole::Dial,
            cx,
            cy,
            r: dial_r,
            color: c.clone(),
        });
    }
    if let Some(c) = bezel_color
        .as_deref()
        .filter(|c| !c.is_empty() && bezel_width > 0.0)
    {
        arc(
            &mut shapes,
            ShapeRole::Bezel,
            0.0,
            360.0,
            dial_r + bezel_width / 2.0,
            bezel_width,
            c,
            1.0,
            Cap::Butt,
        );
    }

    // The track, the zones over it, the bands of the thresholds, then the
    // ticks with their numbers.
    if let Some(c) = track_color.as_deref().filter(|c| !c.is_empty()) {
        arc(
            &mut shapes,
            ShapeRole::Track,
            start_a,
            end_a,
            r,
            t_w,
            c,
            1.0,
            cap,
        );
    }
    for z in &i.zones {
        if !z.from.is_finite() || !z.to.is_finite() {
            continue;
        }
        arc(
            &mut shapes,
            ShapeRole::Zone,
            angle_of(z.from),
            angle_of(z.to),
            r,
            t_w,
            &z.color,
            zone_opacity,
            Cap::Butt,
        );
    }
    if let Some(c) = s.band_color.as_deref().filter(|c| {
        isa && !c.is_empty()
            && [i.warn_low, i.warn_high, i.alarm_low, i.alarm_high]
                .into_iter()
                .any(|v| finite(v).is_some())
    }) {
        // The normal range, between the nearest thresholds: a darker grey
        // band just inside the track.
        let a = finite(i.warn_low).or(finite(i.alarm_low)).unwrap_or(min);
        let b = finite(i.warn_high).or(finite(i.alarm_high)).unwrap_or(max);
        arc(
            &mut shapes,
            ShapeRole::Band,
            angle_of(a),
            angle_of(b),
            inner - 4.0,
            7.0,
            c,
            1.0,
            Cap::Butt,
        );
    }
    if s.marks == Marks::Bands {
        // From each threshold to the end of the scale on its side, as on a
        // manometer: yellow from the warning to the alarm, red after the
        // alarm.
        let mut band = |a: f64, b: f64, color: &str| {
            arc(
                &mut shapes,
                ShapeRole::Band,
                angle_of(a),
                angle_of(b),
                r,
                t_w,
                color,
                1.0,
                Cap::Butt,
            )
        };
        let (wl, wh) = (finite(i.warn_low), finite(i.warn_high));
        let (al, ah) = (finite(i.alarm_low), finite(i.alarm_high));
        if let Some(v) = wh {
            band(v, ah.unwrap_or(max), colors::WARN);
        }
        if let Some(v) = ah {
            band(v, max, colors::ALARM);
        }
        if let Some(v) = wl {
            band(al.unwrap_or(min), v, colors::WARN);
        }
        if let Some(v) = al {
            band(min, v, colors::ALARM);
        }
    }
    let ticks = js_round(finite(i.ticks).unwrap_or(s.ticks));
    let lo = min.min(max);
    let hi = min.max(max);
    if ticks > 1.0 && span != 0.0 {
        let axis = gauge_axis(lo, hi, ticks);
        // Without the field, the instrument has 1 minor tick for a step of
        // 2·10ⁿ (halves), 4 for the others (fifths).
        let minor = if small {
            0.0
        } else if let Some(m) = finite(i.minor_ticks) {
            clamp(js_round(m), 0.0, 9.0)
        } else if s.minor_auto {
            if step_is_two(axis.step) {
                1.0
            } else {
                4.0
            }
        } else {
            clamp(js_round(s.minor_ticks), 0.0, 9.0)
        };
        if minor > 0.0 {
            let step = axis.step / (minor + 1.0);
            let m = minor as i64 + 1;
            let (m1, m2) = if inside {
                (tick_out - tick_length / 2.0, tick_out)
            } else {
                (tick_in, tick_in + tick_length / 2.0)
            };
            let first = (lo / step - 1e-9).ceil() as i64;
            let last = (hi / step + 1e-9).floor() as i64;
            for k in first..=last {
                if k % m == 0 {
                    continue;
                }
                radial(
                    &mut shapes,
                    ShapeRole::MinorTick,
                    angle_of(k as f64 * step),
                    m1,
                    m2,
                    tick_width,
                    &tick_color,
                    Cap::Butt,
                );
            }
        }
        for t in &axis.ticks {
            let a = angle_of(t.value);
            radial(
                &mut shapes,
                ShapeRole::Tick,
                a,
                tick_in,
                tick_in + tick_length,
                tick_width,
                &tick_color,
                Cap::Butt,
            );
            if !tick_labels || small {
                continue;
            }
            // The middle of the number goes out of the scale by half of its
            // box in that direction: a wide number at the side does not touch
            // the track. At the top it is R + 13, as before phase 2.
            let size = inside_size(corpo_annotazione(label_size), 0.14);
            let (x, y) = number_at(a, &t.text, size);
            if !fits(x, y + 3.0, &t.text, size) {
                continue;
            }
            texts.push(Text {
                role: TextRole::Tick,
                x,
                y: y + 3.0,
                text: t.text.clone(),
                anchor: Anchor::Middle,
                size,
                bold: false,
                color: number_color.clone(),
            });
        }
    }

    // The value arc, from the start of the scale to the value.
    let pct = frac(shown);
    let value_angle = start_a + pct * sweep;
    if s.value_arc && known.is_some() && pct > 0.0 {
        arc(
            &mut shapes,
            ShapeRole::Value,
            start_a,
            value_angle,
            r,
            t_w,
            &arc_color,
            1.0,
            cap,
        );
    }

    // The mark of a value out of the scale: a small triangle after the end of
    // the arc that the value passed, in the colour of the arc.
    if known.is_some() && span != 0.0 && (value > hi || value < lo) {
        let at_end = (value > max) == (max > min);
        let a = if at_end { end_a } else { start_a };
        let sg = if sweep == 0.0 { 1.0 } else { sweep.signum() };
        let dir = if at_end { 1.0 } else { -1.0 } * sg;
        let rad = a * std::f64::consts::PI / 180.0;
        let (tx, ty) = (rad.cos() * dir, rad.sin() * dir);
        let (nx, ny) = (rad.sin(), -rad.cos());
        let (ex, ey) = polar(r, a);
        let base = t_w / 2.0 + 3.0;
        let (bx, by) = (ex + tx * base, ey + ty * base);
        let (px, py) = (bx + tx * 7.0, by + ty * 7.0);
        shapes.push(Shape::Polygon {
            role: ShapeRole::OutOfRange,
            points: vec![
                bx + nx * 4.5,
                by + ny * 4.5,
                px,
                py,
                bx - nx * 4.5,
                by - ny * 4.5,
            ],
            color: if s.needle_state {
                needle_color.clone()
            } else {
                arc_color.clone()
            },
        });
    }

    // The ticks of the thresholds, across the track or out of it; the bands
    // need none.
    let outside = s.marks == Marks::Outside;
    let bands = s.marks == Marks::Bands;
    // ISA: the ticks are grey, in the colour of the track.
    let isa_mark_color: String = track_color
        .clone()
        .filter(|c| !c.is_empty())
        .unwrap_or_else(|| tick_color.clone());
    for (v, c) in [
        (i.warn_low, colors::WARN),
        (i.warn_high, colors::WARN),
        (i.alarm_low, colors::ALARM),
        (i.alarm_high, colors::ALARM),
    ] {
        if let Some(v) = finite(v).filter(|_| !bands) {
            let (r1, r2, width, color) = if outside {
                (outer + 1.0, outer + 5.0, 2.0, c)
            } else if isa {
                (mark_in, outer + 2.0, 1.5, isa_mark_color.as_str())
            } else {
                (inner - 3.0, outer - 3.0, 2.0, c)
            };
            radial(
                &mut shapes,
                ShapeRole::Threshold,
                angle_of(v),
                r1,
                r2,
                width,
                color,
                Cap::Butt,
            );
        }
    }

    // The setpoint: a short segment across the track, or a small triangle
    // out of it with its point towards the track.
    if let Some(sp) = finite(i.setpoint) {
        let a = angle_of(sp);
        let color = i.sp_color.as_deref().unwrap_or(colors::SETPOINT);
        if outside {
            let (tx, ty) = polar(outer + 2.0, a);
            let (x1, y1) = polar(outer + 8.0, a - 4.0);
            let (x2, y2) = polar(outer + 8.0, a + 4.0);
            shapes.push(Shape::Polygon {
                role: ShapeRole::Setpoint,
                points: vec![tx, ty, x1, y1, x2, y2],
                color: color.to_string(),
            });
        } else {
            radial(
                &mut shapes,
                ShapeRole::Setpoint,
                a,
                inner - 7.0,
                outer + 1.0,
                2.5,
                color,
                Cap::Round,
            );
        }
    }

    // The window of the value goes here, under the needle (see below).
    let window_at = shapes.len();

    // The needle and the hub. A value not known has no needle.
    if known.is_some() {
        let rad = value_angle * std::f64::consts::PI / 180.0;
        let (nx, ny) = (rad.cos(), rad.sin());
        match needle_shape {
            NeedleShape::Line => {
                let (x2, y2) = polar(needle_length, value_angle);
                let (x1, y1) = polar(r * 0.12, value_angle + 180.0);
                shapes.push(Shape::Line {
                    role: ShapeRole::Needle,
                    x1,
                    y1,
                    x2,
                    y2,
                    width: needle_width,
                    color: needle_color.clone(),
                    cap: Cap::Round,
                });
            }
            NeedleShape::Tapered => {
                // A thin kite: wide at the hub, a point at the tip, a short
                // tail.
                let (tx, ty) = polar(needle_length, value_angle);
                let (bx, by) = polar(r * 0.2, value_angle + 180.0);
                shapes.push(Shape::Polygon {
                    role: ShapeRole::Needle,
                    points: vec![
                        tx,
                        ty,
                        cx + nx * needle_width,
                        cy + ny * needle_width,
                        bx,
                        by,
                        cx - nx * needle_width,
                        cy - ny * needle_width,
                    ],
                    color: needle_color.clone(),
                });
            }
            NeedleShape::Triangle => {
                // A pointer out of the track, its point towards the centre.
                let (tx, ty) = polar(outer + 1.0, value_angle);
                let (bx, by) = polar(outer + 1.0 + pointer, value_angle);
                let half = pointer * 0.55;
                shapes.push(Shape::Polygon {
                    role: ShapeRole::Needle,
                    points: vec![
                        tx,
                        ty,
                        bx + nx * half,
                        by + ny * half,
                        bx - nx * half,
                        by - ny * half,
                    ],
                    color: needle_color.clone(),
                });
            }
            NeedleShape::None => {}
        }
    }
    // The colour of the bezel, empty or absent: the one of the needle.
    let bezel_or_needle = bezel_color
        .clone()
        .filter(|c| !c.is_empty())
        .unwrap_or_else(|| i.needle_color.clone());
    if hub > 0.0 {
        if s.hub_color == HubColor::Bezel {
            shapes.push(Shape::Circle {
                role: ShapeRole::Hub,
                cx,
                cy,
                r: hub,
                color: bezel_or_needle,
            });
        } else {
            shapes.push(Shape::Circle {
                role: ShapeRole::Hub,
                cx,
                cy,
                r: hub,
                color: i.needle_color.clone(),
            });
            shapes.push(Shape::Circle {
                role: ShapeRole::Hole,
                cx,
                cy,
                r: hub / 2.0,
                color: colors::HOLE.into(),
            });
        }
    }

    // Min and max under the ends of the arc, when there are no ticks. Before,
    // `gauge_ticks: 1` drew neither the ticks nor min and max.
    if ticks <= 1.0 && tick_labels {
        for (role, a, v) in [(TextRole::Min, start_a, min), (TextRole::Max, end_a, max)] {
            let size = inside_size(corpo_secondario(label_size), 0.14);
            let (x, y) = if inside {
                number_at(a, &number_text(v), size)
            } else {
                polar(numbers_r + 1.0, a)
            };
            // Inside, the window of the value keeps away from them.
            if inside {
                boxes.push(box_of(x, y + 3.0, &number_text(v), size));
            }
            texts.push(Text {
                role,
                x,
                y: y + if inside { 3.0 } else { 4.0 },
                text: number_text(v),
                anchor: Anchor::Middle,
                size,
                bold: false,
                color: number_color.clone(),
            });
        }
    }

    // The value, the unit under it, the label at the top or at the bottom.
    // In the centre the value, the unit and the place of the warning sign are
    // one block in the middle of the circle, made smaller until the widest
    // value of the scale fits in it (never under 6 px).
    let sign = if inside {
        (0.1 * r).max(3.0)
    } else {
        (0.13 * r).max(3.0)
    };
    let warn_color = if s.warn_sign { state_color } else { None };
    let unit = i.unit.as_deref().filter(|u| !u.is_empty());
    let label = i.label.as_deref().filter(|l| !l.is_empty());
    let mut warn_x = cx;
    let mut warn_y = cy;
    let mut value_x = cx;
    let mut windowed = false;
    // The label: at the top or at the bottom of the box, or inside the dial.
    let mut ls = inside_size(label_size, 0.13);
    let label_y = match (inside, label_position) {
        (true, LabelPosition::Bottom) => cy + 0.73 * dial_r,
        (true, LabelPosition::Top) => cy - 0.36 * dial_r,
        (false, LabelPosition::Bottom) => h - (label_size * 0.25).max(3.0),
        (false, LabelPosition::Top) => label_size + 3.0,
    };
    let mut label_text = label.map(str::to_string);
    if let Some(l) = label.filter(|_| inside) {
        // Inside the dial the label becomes smaller until it does not touch
        // the numbers of the scale at its sides (never under 6 px); then it
        // is shortened with «…», or not drawn (the rule of the texts of the
        // bar chart, `fit_text`).
        let mut half = f64::INFINITY;
        for &(bl, br, bt, bb) in &boxes {
            if bb <= label_y - 0.8 * ls || bt >= label_y + 0.2 * ls {
                continue;
            }
            if bl > cx {
                half = half.min(bl - cx - 1.0);
            } else if br < cx {
                half = half.min(cx - br - 1.0);
            }
        }
        let lw = measure(l, ls);
        if half.is_finite() && lw > 0.0 {
            ls = ls.min((ls * 2.0 * half.max(0.0) / lw).max(6.0));
            label_text = fit_text(l, ls, 2.0 * half.max(0.0), measure);
        }
    }
    if i.show_value != Some(false) {
        let text = match known {
            Some(v) => to_fixed(v, decimals),
            None => "?".into(),
        };
        let window = s
            .window_color
            .clone()
            .filter(|c| !c.is_empty() && value_position == ValuePosition::Below);
        let mut value_color = i.value_color.clone();
        let mut warn_lift = 0.0;
        let (y, uy, vs, us) = match (window, value_position) {
            (Some(fill), _) => {
                // The window under the hub (the instrument), the unit over the
                // hub. The warning sign and the value are one group in the
                // middle of the window: the place of the sign is there also
                // without a warning, so the value does not move when the
                // warning comes. Out of the window the sign would touch the
                // numbers at the ends of the scale. The value becomes smaller
                // until the widest value of the scale fits beside the sign and
                // the window does not touch the label.
                let limit = if label_text.is_some() && label_position == LabelPosition::Bottom {
                    label_y - 0.8 * ls
                } else {
                    cy + 0.9 * dial_r
                };
                let widest = measure(&text, value_size)
                    .max(measure(&to_fixed(min, decimals), value_size))
                    .max(measure(&to_fixed(max, decimals), value_size));
                let sign_w = if s.warn_sign { 1.9 * sign + 3.0 } else { 0.0 };
                let size_in = |top: f64, width: f64| {
                    let by_width = if widest > 0.0 {
                        value_size * (width - 6.0 - sign_w) / widest
                    } else {
                        value_size
                    };
                    value_size.min(by_width.min((limit - top - 2.0) / 1.3).max(6.0))
                };
                // Two places, and the one with the larger value wins (the
                // first one if the same). Under the hub, as wide as the
                // numbers of the scale at its sides let it (the ends of the
                // scale), with 2 px of air; or under those numbers, 0.8 of the
                // dial wide.
                let full = 0.4 * dial_r;
                let mut wy = cy + 0.3 * dial_r;
                let mut half = full;
                let mut under = wy;
                for &(l, r, t, b) in &boxes {
                    if b <= wy || t >= limit {
                        continue;
                    }
                    if l > cx {
                        half = half.min(l - cx - 1.0);
                    } else if r < cx {
                        half = half.min(cx - r - 1.0);
                    }
                    if l < cx + full && r > cx - full {
                        under = under.max(b + 1.0);
                    }
                }
                let mut vs = size_in(wy, 2.0 * half.max(0.0));
                if size_in(under, 2.0 * full) > vs {
                    wy = under;
                    half = full;
                    vs = size_in(wy, 2.0 * full);
                }
                let ww = 2.0 * half.max(0.0);
                let us = inside_size(unit_size, 0.15);
                let wh = 1.3 * vs;
                shapes.insert(
                    window_at,
                    Shape::Rect {
                        role: ShapeRole::Window,
                        x: cx - ww / 2.0,
                        y: wy,
                        w: ww,
                        h: wh,
                        rx: 2.0,
                        color: fill,
                        stroke: state_color.map_or_else(
                            || {
                                bezel_color
                                    .clone()
                                    .filter(|c| !c.is_empty())
                                    .unwrap_or_else(|| tick_color.clone())
                            },
                            str::to_string,
                        ),
                        stroke_width: if state_color.is_some() { 1.6 } else { 0.8 },
                    },
                );
                let widest_now = if widest > 0.0 {
                    widest * vs / value_size
                } else {
                    0.0
                };
                value_x = cx + sign_w / 2.0;
                warn_x = cx - (sign_w + widest_now) / 2.0 + 0.95 * sign;
                warn_y = wy + wh / 2.0 + 0.15 * sign;
                windowed = true;
                (wy + 1.02 * vs, cy - 0.18 * dial_r, vs, us)
            }
            (None, ValuePosition::Center) => {
                // With the box of ISA the value has `pad`·vs of air above and
                // under it, and `pad_w`·vs at the sides; the place of the box
                // is there also without a warning, so the value does not move
                // when the warning comes.
                let (pad, pad_w) = if s.value_box { (0.3, 0.5) } else { (0.0, 0.0) };
                let ri = (mark_in - 2.0).max(1.0);
                let widest = measure(&text, value_size)
                    .max(measure(&to_fixed(min, decimals), value_size))
                    .max(measure(&to_fixed(max, decimals), value_size));
                let unit_w = unit.map_or(0.0, |u| measure(u, unit_size));
                let sign_h = if s.warn_sign { 1.7 * sign + 2.0 } else { 0.0 };
                let var_h = (0.72 + pad) * value_size
                    + if unit.is_some() {
                        (0.25 + pad) * value_size + 0.72 * unit_size
                    } else {
                        pad * value_size
                    };
                let mut k: f64 = 1.0;
                if widest > 0.0 {
                    k = k.min(1.7 * ri / (widest + pad_w * value_size));
                }
                if unit_w > 0.0 {
                    k = k.min(1.2 * ri / unit_w);
                }
                k = k.min((1.2 * ri - sign_h).max(0.0) / var_h);
                let vs = value_size.min((value_size * k).max(6.0));
                let us = unit_size.min((unit_size * k).max(6.0));
                let block_h = sign_h
                    + (0.72 + pad) * vs
                    + if unit.is_some() {
                        (0.25 + pad) * vs + 0.72 * us
                    } else {
                        pad * vs
                    };
                let y = cy - block_h / 2.0 + sign_h + (pad + 0.72) * vs;
                if let Some(c) = state_color.filter(|_| s.value_box) {
                    // Outlined in warning, full in alarm, with the value in
                    // white.
                    let bw = if widest > 0.0 {
                        widest * vs / value_size
                    } else {
                        0.0
                    } + pad_w * vs;
                    let alarm = c == colors::ALARM;
                    shapes.push(Shape::Rect {
                        role: ShapeRole::Window,
                        x: cx - bw / 2.0,
                        y: y - (0.72 + pad) * vs,
                        w: bw,
                        h: (0.72 + 2.0 * pad) * vs,
                        rx: 2.0,
                        color: if alarm { c.to_string() } else { "none".into() },
                        stroke: c.to_string(),
                        stroke_width: 2.0,
                    });
                    if alarm {
                        value_color = colors::BOX_TEXT.into();
                    }
                }
                warn_lift = pad * vs;
                (y, y + (pad + 0.25) * vs + 0.72 * us, vs, us)
            }
            (None, ValuePosition::Below) => {
                let y = cy + r * 0.35;
                (y, y + js_round(unit_size * 1.45), value_size, unit_size)
            }
        };
        if !windowed {
            warn_y = y - 0.72 * vs - warn_lift - 2.0 - 0.7 * sign;
        }
        texts.push(Text {
            role: if known.is_some() {
                TextRole::Value
            } else {
                TextRole::Unknown
            },
            x: value_x,
            y,
            text,
            anchor: Anchor::Middle,
            size: vs,
            bold: true,
            color: if known.is_some() {
                value_color
            } else {
                colors::UNKNOWN.into()
            },
        });
        if let Some(u) = unit {
            texts.push(Text {
                role: TextRole::Unit,
                x: cx,
                y: uy,
                text: u.to_string(),
                anchor: Anchor::Middle,
                size: us,
                bold: false,
                color: text_color.clone(),
            });
        }
    }
    if let Some(l) = label_text {
        texts.push(Text {
            role: TextRole::Label,
            x: cx,
            y: label_y,
            text: l,
            anchor: Anchor::Middle,
            size: ls,
            bold: false,
            color: text_color,
        });
    }

    let out = Layout {
        cx,
        cy,
        r,
        shapes,
        texts,
    };
    let mut done = if i.flip_h || i.flip_v {
        mirror(out, w, h, i.flip_h, i.flip_v)
    } else {
        out
    };
    // The warning sign goes after the flips: it stays upright, at the
    // mirrored place.
    if let Some(c) = warn_color {
        let x = if i.flip_h { w - warn_x } else { warn_x };
        let y = if i.flip_v { h - warn_y } else { warn_y };
        done.shapes.extend(warn_sign(x, y, sign, c));
    }
    done
}

/// The numbered ticks of the scale. The ends of a gauge are fixed, so the
/// count asked, then one more, then one less: the first axis with a number at
/// the two ends. If none has them, the count asked. Twin of `gaugeAxis`.
pub fn gauge_axis(lo: f64, hi: f64, count: f64) -> NiceAxis {
    let tol = 1e-9 * (hi - lo).max(1.0);
    for c in [count, count + 1.0, count - 1.0] {
        if c < 2.0 {
            continue;
        }
        let a = nice_axis(lo, hi, c, false, false);
        if let (Some(f), Some(l)) = (a.ticks.first(), a.ticks.last()) {
            if a.ticks.len() > 1 && (f.value - lo).abs() <= tol && (l.value - hi).abs() <= tol {
                return a;
            }
        }
    }
    nice_axis(lo, hi, count, false, false)
}

/// The step of an axis is 2·10ⁿ.
fn step_is_two(step: f64) -> bool {
    let p = 10f64.powf(step.log10().floor());
    (step / p - 2.0).abs() < 1e-6
}

/// The warning sign: a triangle of the colour of the threshold, its middle
/// at (x, y), with a «!» drawn as a line and a dot (the same on the two
/// engines at any size, also under the 6 px of the smallest font of the
/// panel). Twin of `warnSign`.
fn warn_sign(x: f64, y: f64, s: f64, color: &str) -> [Shape; 3] {
    [
        Shape::Polygon {
            role: ShapeRole::Warn,
            points: vec![
                x,
                y - s,
                x + 0.95 * s,
                y + 0.7 * s,
                x - 0.95 * s,
                y + 0.7 * s,
            ],
            color: color.to_string(),
        },
        Shape::Line {
            role: ShapeRole::WarnMark,
            x1: x,
            y1: y - 0.45 * s,
            x2: x,
            y2: y + 0.2 * s,
            width: (0.22 * s).max(1.0),
            color: colors::WARN_MARK.into(),
            cap: Cap::Butt,
        },
        Shape::Circle {
            role: ShapeRole::WarnMark,
            cx: x,
            cy: y + 0.45 * s,
            r: (0.13 * s).max(0.6),
            color: colors::WARN_MARK.into(),
        },
    ]
}

/// The flips (`flip_h`, `flip_v`): the shapes as in a mirror, the texts at
/// the mirrored place but not upside down. Around the vertical axis an angle
/// from north becomes its opposite, around the horizontal one `180 − a`; a
/// mirror turns the direction of an arc, so its two ends change place. Before
/// phase 1 the panel did this in `angoli_gauge`.
fn mirror(l: Layout, w: f64, h: f64, fh: bool, fv: bool) -> Layout {
    let mx = |x: f64| if fh { w - x } else { x };
    let my = |y: f64| if fv { h - y } else { y };
    let ma = |a: f64| {
        let mut r = a;
        if fh {
            r = -r;
        }
        if fv {
            r = 180.0 - r;
        }
        r
    };
    let shapes = l
        .shapes
        .into_iter()
        .map(|s| match s {
            Shape::Arc {
                role,
                cx,
                cy,
                r,
                start,
                end,
                width,
                color,
                opacity,
                cap,
            } => {
                // One mirror turns the direction, two give a half turn.
                let (a, b) = if fh != fv {
                    (ma(end), ma(start))
                } else {
                    (ma(start), ma(end))
                };
                // Keep `start` in [-180, 180), with `start <= end` as before.
                let shift = ((a + 180.0) / 360.0).floor() * 360.0;
                Shape::Arc {
                    role,
                    cx: mx(cx),
                    cy: my(cy),
                    r,
                    start: a - shift,
                    end: b - shift,
                    width,
                    color,
                    opacity,
                    cap,
                }
            }
            Shape::Line {
                role,
                x1,
                y1,
                x2,
                y2,
                width,
                color,
                cap,
            } => Shape::Line {
                role,
                x1: mx(x1),
                y1: my(y1),
                x2: mx(x2),
                y2: my(y2),
                width,
                color,
                cap,
            },
            Shape::Circle {
                role,
                cx,
                cy,
                r,
                color,
            } => Shape::Circle {
                role,
                cx: mx(cx),
                cy: my(cy),
                r,
                color,
            },
            Shape::Rect {
                role,
                x,
                y,
                w: rw,
                h: rh,
                rx,
                color,
                stroke,
                stroke_width,
            } => Shape::Rect {
                role,
                x: if fh { w - x - rw } else { x },
                y: if fv { h - y - rh } else { y },
                w: rw,
                h: rh,
                rx,
                color,
                stroke,
                stroke_width,
            },
            Shape::Polygon {
                role,
                points,
                color,
            } => Shape::Polygon {
                role,
                points: points
                    .iter()
                    .enumerate()
                    .map(|(k, v)| if k % 2 == 0 { mx(*v) } else { my(*v) })
                    .collect(),
                color,
            },
        })
        .collect();
    let texts = l
        .texts
        .into_iter()
        .map(|t| Text {
            x: mx(t.x),
            // The middle of the text goes to the mirrored place: about 0.35
            // of the size over the baseline.
            y: if fv { h - t.y + 0.7 * t.size } else { t.y },
            anchor: match (fh, t.anchor) {
                (true, Anchor::Start) => Anchor::End,
                (true, Anchor::End) => Anchor::Start,
                (_, a) => a,
            },
            ..t
        })
        .collect();
    Layout {
        cx: mx(l.cx),
        cy: my(l.cy),
        r: l.r,
        shapes,
        texts,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn lay(i: &Input) -> Layout {
        layout(i, &crate::bar_layout::estimate_width)
    }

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
            serde_json::from_str(include_str!("../../../../tests/fixtures/gauge-layout.json"))
                .unwrap();
        assert!(fx.cases.len() >= 15);
        for k in fx.cases {
            let got = serde_json::to_value(lay(&k.input)).unwrap();
            if let Err(e) = same(&got, &k.layout, "layout") {
                panic!("{}: {e}", k.name);
            }
        }
    }

    fn base() -> Input {
        Input {
            w: 160.0,
            h: 140.0,
            min: 0.0,
            max: 100.0,
            value: Some(42.5),
            needle_color: "#e2e8f0".into(),
            value_color: "#e2e8f0".into(),
            ..Default::default()
        }
    }

    fn text(l: &Layout, role: TextRole) -> Option<String> {
        l.texts
            .iter()
            .find(|t| t.role == role)
            .map(|t| t.text.clone())
    }

    #[test]
    fn the_value_has_the_true_decimals() {
        let l = lay(&Input {
            min: 49.0,
            max: 51.0,
            value: Some(50.3),
            ..base()
        });
        assert_eq!(text(&l, TextRole::Value).as_deref(), Some("50.3"));
        assert_eq!(text(&l, TextRole::Min).as_deref(), Some("49"));
    }

    #[test]
    fn a_value_not_known_is_a_question_mark_without_needle() {
        let l = lay(&Input {
            value: Some(f64::NAN),
            ..base()
        });
        assert_eq!(text(&l, TextRole::Unknown).as_deref(), Some("?"));
        assert!(!l.shapes.iter().any(|s| s.role() == ShapeRole::Needle));
        assert_eq!(
            l,
            lay(&Input {
                value: None,
                ..base()
            })
        );
    }

    fn arc_of(l: &Layout, role: ShapeRole) -> Option<(f64, f64)> {
        l.shapes.iter().find_map(|s| match s {
            Shape::Arc {
                role: r,
                start,
                end,
                ..
            } if *r == role => Some((*start, *end)),
            _ => None,
        })
    }

    #[test]
    fn a_mirror_moves_an_arc_that_is_not_symmetric() {
        // From noon to 3 o'clock (0…90): mirrored around the vertical axis it
        // goes from 9 o'clock to noon (−90…0); around the horizontal one,
        // `180 − a`, from 3 to 6 o'clock (90…180). Before phase 1 the panel
        // did this in `angoli_gauge`.
        let quarter = Input {
            start_angle: Some(0.0),
            end_angle: Some(90.0),
            ..base()
        };
        let track = |fh, fv| {
            arc_of(
                &lay(&Input {
                    flip_h: fh,
                    flip_v: fv,
                    ..quarter.clone()
                }),
                ShapeRole::Track,
            )
        };
        assert_eq!(track(false, false), Some((0.0, 90.0)));
        assert_eq!(track(true, false), Some((-90.0, 0.0)));
        assert_eq!(track(false, true), Some((90.0, 180.0)));
        assert_eq!(track(true, true), Some((-180.0, -90.0)));
    }

    #[test]
    fn one_mirror_turns_the_direction_two_do_not() {
        // The value arc starts at the end of the minimum. A symmetric arc
        // mirrored once does not move, but the minimum goes to the other end.
        let v = |fh, fv| {
            arc_of(
                &lay(&Input {
                    flip_h: fh,
                    flip_v: fv,
                    value: Some(25.0),
                    ..base()
                }),
                ShapeRole::Value,
            )
            .unwrap()
        };
        let (s, e) = v(false, false);
        assert_eq!((s, e), (-135.0, -67.5));
        assert_eq!(v(true, false), (67.5, 135.0));
        // Two mirrors are a half turn: the value arc turns by 180°.
        assert_eq!(v(true, true), (45.0, 112.5));
    }

    #[test]
    fn the_ease_of_the_needle() {
        assert_eq!(ease(0.0), 0.0);
        assert_eq!(ease(1.0), 1.0);
        assert!((ease(0.5) - 0.875).abs() < 1e-12);
        assert_eq!(ease(2.0), 1.0);
    }

    #[test]
    fn the_needle_on_its_way_moves_the_arc_not_the_text() {
        let l = lay(&Input {
            value: Some(80.0),
            needle_value: Some(30.0),
            alarm_high: Some(75.0),
            ..base()
        });
        assert_eq!(text(&l, TextRole::Value).as_deref(), Some("80.0"));
        let (s, e) = arc_of(&l, ShapeRole::Value).unwrap();
        assert_eq!(s, -135.0);
        assert!((e - (-135.0 + 0.3 * 270.0)).abs() < 1e-9);
    }

    #[test]
    fn the_scale_numbers() {
        assert_eq!(number_text(50.0), "50");
        assert_eq!(number_text(-0.0), "0");
        assert_eq!(number_text(49.5), "49.5");
    }

    fn shape(l: &Layout, role: ShapeRole) -> Option<&Shape> {
        l.shapes.iter().find(|s| s.role() == role)
    }

    #[test]
    fn the_warning_sign_only_in_the_new_styles_and_upright() {
        let arc = |flip_v: bool, value: f64| Input {
            style: Some("arc".into()),
            value: Some(value),
            warn_high: Some(70.0),
            flip_v,
            ..base()
        };
        assert!(shape(&lay(&arc(false, 50.0)), ShapeRole::Warn).is_none());
        let classic = Input {
            value: Some(75.0),
            warn_high: Some(70.0),
            ..base()
        };
        assert!(shape(&lay(&classic), ShapeRole::Warn).is_none());
        for flip_v in [false, true] {
            let l = lay(&arc(flip_v, 75.0));
            let Some(Shape::Polygon { points, color, .. }) = shape(&l, ShapeRole::Warn) else {
                panic!("no warning sign");
            };
            assert_eq!(color, colors::WARN);
            // The point at the top: its y is the smallest.
            assert!(points[1] < points[3] && points[1] < points[5]);
        }
    }

    #[test]
    fn the_ring_is_a_whole_turn_with_the_thresholds_out_of_the_track() {
        let l = lay(&Input {
            style: Some("ring".into()),
            w: 120.0,
            h: 120.0,
            value: Some(100.0),
            warn_high: Some(70.0),
            ..base()
        });
        assert_eq!(arc_of(&l, ShapeRole::Value), Some((0.0, 360.0)));
        let Some(Shape::Arc { r, width, .. }) = shape(&l, ShapeRole::Track) else {
            panic!("no track");
        };
        let outer = r + width / 2.0;
        let Some(Shape::Line { x1, y1, .. }) = shape(&l, ShapeRole::Threshold) else {
            panic!("no threshold");
        };
        assert!(((x1 - l.cx).hypot(y1 - l.cy) - (outer + 1.0)).abs() < 1e-9);
        assert!(text(&l, TextRole::Min).is_none());
    }

    #[test]
    fn the_auto_colours_follow_the_page() {
        let track = |dark_page: Option<bool>| {
            let l = lay(&Input {
                style: Some("arc".into()),
                dark_page,
                ..base()
            });
            match shape(&l, ShapeRole::Track) {
                Some(Shape::Arc { color, .. }) => color.clone(),
                _ => panic!("no track"),
            }
        };
        assert_eq!(track(None), "#1e293b");
        assert_eq!(track(Some(true)), "#1e293b");
        assert_eq!(track(Some(false)), "#cbd5e1");
    }

    fn instrument() -> Input {
        Input {
            style: Some("instrument".into()),
            w: 200.0,
            h: 200.0,
            max: 120.0,
            value: Some(62.0),
            decimals: Some(0.0),
            warn_high: Some(70.0),
            alarm_high: Some(90.0),
            unit: Some("bar".into()),
            label: Some("Pressure".into()),
            ..base()
        }
    }

    #[test]
    fn the_instrument_has_bands_a_dial_and_no_track() {
        let l = lay(&instrument());
        assert!(shape(&l, ShapeRole::Track).is_none());
        assert!(shape(&l, ShapeRole::Value).is_none());
        assert!(shape(&l, ShapeRole::Hole).is_none());
        assert!(shape(&l, ShapeRole::Threshold).is_none());
        let bands: Vec<&str> = l
            .shapes
            .iter()
            .filter_map(|s| match s {
                Shape::Arc {
                    role: ShapeRole::Band,
                    color,
                    ..
                } => Some(color.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(bands, [colors::WARN, colors::ALARM]);
        let ticks: Vec<String> = l
            .texts
            .iter()
            .filter(|t| t.role == TextRole::Tick)
            .map(|t| t.text.clone())
            .collect();
        assert_eq!(ticks, ["0", "20", "40", "60", "80", "100", "120"]);
    }

    #[test]
    fn the_window_is_under_the_needle_and_takes_the_threshold_colour() {
        let pos = |l: &Layout, role| l.shapes.iter().position(|s| s.role() == role);
        let l = lay(&instrument());
        assert!(pos(&l, ShapeRole::Window) < pos(&l, ShapeRole::Needle));
        let Some(Shape::Rect {
            stroke_width, y, ..
        }) = shape(&l, ShapeRole::Window)
        else {
            panic!("no window");
        };
        assert_eq!(*stroke_width, 0.8);
        assert!(*y > l.cy);
        let l = lay(&Input {
            value: Some(78.0),
            ..instrument()
        });
        let Some(Shape::Rect { x, stroke, .. }) = shape(&l, ShapeRole::Window) else {
            panic!("no window");
        };
        assert_eq!(stroke, colors::WARN);
        let Some(Shape::Polygon { points, .. }) = shape(&l, ShapeRole::Warn) else {
            panic!("no sign");
        };
        // The sign is in the window, at the left of the value.
        let value_x = l
            .texts
            .iter()
            .find(|t| t.role == TextRole::Value)
            .map(|t| t.x)
            .unwrap();
        assert!(points[4] > *x && points[2] < value_x);
    }

    fn isa(value: f64) -> Input {
        Input {
            style: Some("isa".into()),
            w: 170.0,
            h: 140.0,
            value: Some(value),
            decimals: Some(0.0),
            warn_high: Some(70.0),
            alarm_high: Some(90.0),
            unit: Some("%".into()),
            label: Some("Level".into()),
            ..base()
        }
    }

    fn color_of(s: &Shape) -> &str {
        match s {
            Shape::Arc { color, .. }
            | Shape::Line { color, .. }
            | Shape::Circle { color, .. }
            | Shape::Polygon { color, .. }
            | Shape::Rect { color, .. } => color,
        }
    }

    #[test]
    fn the_isa_normal_state_is_grey_with_a_band_and_grey_threshold_ticks() {
        let l = lay(&isa(62.0));
        for s in &l.shapes {
            assert!(![colors::FILL, colors::WARN, colors::ALARM].contains(&color_of(s)));
        }
        assert!(shape(&l, ShapeRole::Value).is_none());
        assert!(shape(&l, ShapeRole::Hub).is_none());
        assert!(shape(&l, ShapeRole::Window).is_none());
        let Some(Shape::Arc { start, end, .. }) = shape(&l, ShapeRole::Band) else {
            panic!("no band");
        };
        assert!((start + 135.0).abs() < 1e-6);
        assert!((end - (-135.0 + 0.7 * 270.0)).abs() < 1e-6);
        let ticks = l
            .shapes
            .iter()
            .filter(|s| s.role() == ShapeRole::Threshold)
            .collect::<Vec<_>>();
        assert_eq!(ticks.len(), 2);
        assert!(ticks.iter().all(|s| color_of(s) == "#64748b"));
        // Without thresholds there is no band.
        let none = lay(&Input {
            warn_high: None,
            alarm_high: None,
            ..isa(62.0)
        });
        assert!(shape(&none, ShapeRole::Band).is_none());
    }

    #[test]
    fn the_isa_box_is_outlined_in_warning_and_full_in_alarm() {
        let warn = lay(&isa(78.0));
        assert_eq!(
            color_of(shape(&warn, ShapeRole::Needle).unwrap()),
            colors::WARN
        );
        let Some(Shape::Rect {
            color,
            stroke,
            stroke_width,
            ..
        }) = shape(&warn, ShapeRole::Window)
        else {
            panic!("no box");
        };
        assert_eq!((color.as_str(), stroke.as_str()), ("none", colors::WARN));
        assert_eq!(*stroke_width, 2.0);
        let alarm = lay(&isa(95.0));
        assert_eq!(
            color_of(shape(&alarm, ShapeRole::Window).unwrap()),
            colors::ALARM
        );
        let value = alarm
            .texts
            .iter()
            .find(|t| t.role == TextRole::Value)
            .unwrap();
        assert_eq!(value.color, colors::BOX_TEXT);
        // The value does not move when the warning comes.
        let normal = lay(&isa(62.0));
        let y = |l: &Layout| {
            l.texts
                .iter()
                .find(|t| t.role == TextRole::Value)
                .unwrap()
                .y
        };
        assert!((y(&normal) - y(&warn)).abs() < 1e-9);
    }

    #[test]
    fn the_axis_of_a_gauge_ends_on_a_number() {
        let values = |a: NiceAxis| a.ticks.iter().map(|t| t.value).collect::<Vec<_>>();
        assert_eq!(
            values(gauge_axis(0.0, 100.0, 6.0)),
            [0.0, 20.0, 40.0, 60.0, 80.0, 100.0]
        );
        assert_eq!(
            values(gauge_axis(0.0, 97.0, 6.0)),
            [0.0, 20.0, 40.0, 60.0, 80.0]
        );
        assert!(step_is_two(20.0) && step_is_two(0.2) && !step_is_two(25.0) && !step_is_two(5.0));
    }
}
