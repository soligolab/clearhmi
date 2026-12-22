//! The finger and the mouse on the trend: one state machine for the two engines
//! (plan `docs/plans/2026-12-10-grafici-trend-e-barre.md`, phase T1).
//!
//! Twin: `editor/src/canvas/trendGesture.ts`. The cases are in
//! `tests/fixtures/trend-gestures.json` and both test suites read them: the
//! browser and the panel answer a gesture in the same way.
//!
//! The machine knows only pixels. The caller converts x to a time, draws the
//! reading and the zoom box, and changes the view. The rules:
//! - a tap pins the values window at that point; a tap far from the pinned line
//!   moves it there; a tap on the line closes it (the finger margin is the side
//!   of the buttons, `finger_margin_px`; the mouse has 10 px);
//! - a finger drag reads the values; on release the window stays pinned;
//! - hold the finger still 500 ms, then drag: a zoom box, in time only until
//!   the box is taller than a quarter of the plot;
//! - with a zoom, a drag pans (the mouse with Shift draws a zoom box);
//! - in markers mode a tap adds a marker, or removes the one under it.
//!
//! The view stack (phase T2) is after the machine: what the trend shows, and
//! how the zooms, ↶, ⟲, ◀/▶ and the pan change it.

use serde::Deserialize;

/// A move up to this distance on each axis is still a tap.
pub const MOVE_THRESHOLD_PX: f64 = 8.0;
/// Hold the finger still this long and the drag selects a zoom.
pub const HOLD_MS: u64 = 500;
/// The margin of a tap around a drawn button, and around the pinned line and
/// the markers for the mouse. The finger uses `finger_margin_px`.
pub const TAP_MARGIN_PX: f64 = 10.0;
/// A finger zoom box takes the values (Y) too only when it is taller than this
/// part of the plot: a finger never drags in a perfect line.
pub const FINGER_Y_ZOOM_FRACTION: f64 = 0.25;
/// The legend entries are text: a small margin only.
const LEGEND_MARGIN_PX: f64 = 2.0;

#[derive(Debug, Clone, Copy, PartialEq, Default, Deserialize)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    fn contains(&self, x: f64, y: f64, m: f64) -> bool {
        x >= self.x - m && x <= self.x + self.w + m && y >= self.y - m && y <= self.y + self.h + m
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct LegendEntry {
    pub rect: Rect,
    pub index: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct Button {
    pub rect: Rect,
    pub id: u32,
}

#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Context {
    /// The plot area: a tap outside it (and outside legend and buttons) does nothing.
    pub plot: Rect,
    pub legend: Vec<LegendEntry>,
    /// The entry drawn in place of a legend that does not fit (`legend_fits`).
    pub legend_menu: Option<Rect>,
    /// Buttons drawn in the chart (LVGL). On the web they are DOM buttons: empty.
    pub buttons: Vec<Button>,
    /// The x of the pinned window, or `None` when there is none or it is off the plot.
    pub pin_x: Option<f64>,
    pub marker_xs: Vec<f64>,
    pub markers_mode: bool,
    pub zoomed: bool,
    pub pan_enabled: bool,
    /// The margin of the finger around the pinned line and the markers: the side
    /// of the buttons of the trend. `None`: `TAP_MARGIN_PX`.
    pub finger_margin_px: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PointerKind {
    #[default]
    Finger,
    Mouse,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    #[default]
    Idle,
    Pressed,
    Reading,
    Panning,
    Selecting,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct State {
    pub phase: Phase,
    pub x0: f64,
    pub y0: f64,
    pub x: f64,
    pub y: f64,
    pub t0: u64,
    pub kind: PointerKind,
    pub shift: bool,
}

impl State {
    /// A finger or a mouse button is down.
    pub fn down(&self) -> bool {
        self.phase != Phase::Idle
    }

    fn beyond(&self, x: f64, y: f64) -> bool {
        (x - self.x0).abs() > MOVE_THRESHOLD_PX || (y - self.y0).abs() > MOVE_THRESHOLD_PX
    }

    /// A zoom box from the start to y takes the values too: for the finger past
    /// a quarter of the plot height, for the mouse past the drag threshold.
    fn box_with_y(&self, y: f64, c: &Context) -> bool {
        let limit = match self.kind {
            PointerKind::Finger => c.plot.h * FINGER_Y_ZOOM_FRACTION,
            PointerKind::Mouse => MOVE_THRESHOLD_PX,
        };
        (y - self.y0).abs() > limit
    }

    fn select_box(&self, x: f64, y: f64, c: &Context) -> Effect {
        Effect::SelectBox {
            x0: self.x0,
            y0: self.y0,
            x1: x,
            y1: y,
            with_y: self.box_with_y(y, c),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Event {
    Down {
        x: f64,
        y: f64,
        t: u64,
        kind: PointerKind,
        #[serde(default)]
        shift: bool,
    },
    Move {
        x: f64,
        y: f64,
        t: u64,
    },
    Up {
        x: f64,
        y: f64,
        t: u64,
    },
    Tick {
        t: u64,
    },
    Cancel,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Effect {
    Read {
        x: f64,
    },
    ReadEnd,
    /// `with_y`: the box takes the values too; without it the caller draws the
    /// box as tall as the plot, as the zoom will be.
    SelectBox {
        x0: f64,
        y0: f64,
        x1: f64,
        y1: f64,
        with_y: bool,
    },
    SelectEnd,
    Zoom {
        x0: f64,
        y0: f64,
        x1: f64,
        y1: f64,
        with_y: bool,
    },
    PanPreview {
        dx: f64,
    },
    PanCommit {
        dx: f64,
    },
    PanCancel,
    Pin {
        x: f64,
    },
    Unpin,
    Legend {
        index: usize,
    },
    LegendMenu,
    Button {
        id: u32,
    },
    Marker {
        x: f64,
    },
    MarkerRemove {
        index: usize,
    },
}

/// In markers mode, a tap or a lift at x: it removes the nearest marker in the
/// margin, or adds one.
fn marker_at(x: f64, c: &Context, margin: f64) -> Effect {
    let mut best: Option<(usize, f64)> = None;
    for (i, mx) in c.marker_xs.iter().enumerate() {
        let d = (mx - x).abs();
        if d <= margin && best.is_none_or(|(_, bd)| d < bd) {
            best = Some((i, d));
        }
    }
    match best {
        Some((index, _)) => Effect::MarkerRemove { index },
        None => Effect::Marker { x },
    }
}

fn margin_of(c: &Context, kind: PointerKind) -> f64 {
    match kind {
        PointerKind::Finger => c.finger_margin_px.unwrap_or(TAP_MARGIN_PX),
        PointerKind::Mouse => TAP_MARGIN_PX,
    }
}

/// What a tap at (x, y) does, in this order: legend, button, outside the plot,
/// marker, the pinned line, a new pin.
pub fn tap_at(x: f64, y: f64, c: &Context, kind: PointerKind) -> Vec<Effect> {
    let margin = margin_of(c, kind);
    if c.legend_menu
        .is_some_and(|r| r.contains(x, y, TAP_MARGIN_PX))
    {
        return vec![Effect::LegendMenu];
    }
    if let Some(l) = c
        .legend
        .iter()
        .find(|l| l.rect.contains(x, y, LEGEND_MARGIN_PX))
    {
        return vec![Effect::Legend { index: l.index }];
    }
    if let Some(b) = c
        .buttons
        .iter()
        .find(|b| b.rect.contains(x, y, TAP_MARGIN_PX))
    {
        return vec![Effect::Button { id: b.id }];
    }
    if !c.plot.contains(x, y, 0.0) {
        return Vec::new();
    }
    if c.markers_mode {
        return vec![marker_at(x, c, margin)];
    }
    if c.pin_x.is_some_and(|p| (x - p).abs() <= margin) {
        return vec![Effect::Unpin];
    }
    vec![Effect::Pin { x }]
}

fn clamp_to_plot(x: f64, p: &Rect) -> f64 {
    x.max(p.x).min(p.x + p.w)
}

fn on_move(s: &State, x: f64, y: f64, t: u64, c: &Context) -> (State, Vec<Effect>) {
    let mut n = State { x, y, ..*s };
    let mut fx = Vec::new();
    match s.phase {
        Phase::Idle => return (*s, fx),
        Phase::Pressed => {
            if s.beyond(x, y) {
                let pan = c.zoomed && c.pan_enabled && !(s.kind == PointerKind::Mouse && s.shift);
                if pan {
                    n.phase = Phase::Panning;
                    if s.kind == PointerKind::Finger {
                        fx.push(Effect::ReadEnd);
                    }
                    fx.push(Effect::PanPreview { dx: x - s.x0 });
                } else if s.kind == PointerKind::Mouse {
                    n.phase = Phase::Selecting;
                    fx.push(s.select_box(x, y, c));
                } else {
                    n.phase = Phase::Reading;
                    fx.push(Effect::Read { x });
                }
            } else if s.kind == PointerKind::Finger {
                if t.saturating_sub(s.t0) >= HOLD_MS {
                    n.phase = Phase::Selecting;
                    fx.push(Effect::ReadEnd);
                    fx.push(s.select_box(x, y, c));
                } else {
                    fx.push(Effect::Read { x });
                }
            }
        }
        Phase::Reading => fx.push(Effect::Read { x }),
        Phase::Panning => fx.push(Effect::PanPreview { dx: x - s.x0 }),
        Phase::Selecting => fx.push(s.select_box(x, y, c)),
    }
    (n, fx)
}

/// One event: the next state and what the caller must do, in order.
pub fn step(s: &State, e: &Event, c: &Context) -> (State, Vec<Effect>) {
    match *e {
        Event::Down {
            x,
            y,
            t,
            kind,
            shift,
        } => {
            let state = State {
                phase: Phase::Pressed,
                x0: x,
                y0: y,
                x,
                y,
                t0: t,
                kind,
                shift,
            };
            let fx = if kind == PointerKind::Finger {
                vec![Effect::Read { x }]
            } else {
                Vec::new()
            };
            (state, fx)
        }
        Event::Move { x, y, t } => on_move(s, x, y, t, c),
        Event::Tick { t } => {
            if s.phase == Phase::Pressed
                && s.kind == PointerKind::Finger
                && t.saturating_sub(s.t0) >= HOLD_MS
            {
                let n = State {
                    phase: Phase::Selecting,
                    ..*s
                };
                let fx = vec![Effect::ReadEnd, s.select_box(s.x, s.y, c)];
                (n, fx)
            } else {
                (*s, Vec::new())
            }
        }
        Event::Up { x, y, t } => {
            if s.phase == Phase::Idle {
                return (*s, Vec::new());
            }
            // An up away from the last move counts as a move there first; only
            // its new state matters, not what it would draw.
            let m = if s.x != x || s.y != y {
                on_move(s, x, y, t, c).0
            } else {
                *s
            };
            let mut fx = Vec::new();
            match m.phase {
                Phase::Idle => {}
                Phase::Pressed => {
                    if m.kind == PointerKind::Finger {
                        fx.push(Effect::ReadEnd);
                    }
                    fx.extend(tap_at(m.x0, m.y0, c, m.kind));
                }
                Phase::Reading => {
                    fx.push(Effect::ReadEnd);
                    let x = clamp_to_plot(m.x, &c.plot);
                    fx.push(if c.markers_mode {
                        marker_at(x, c, margin_of(c, m.kind))
                    } else {
                        Effect::Pin { x }
                    });
                }
                Phase::Panning => fx.push(Effect::PanCommit { dx: m.x - m.x0 }),
                Phase::Selecting => {
                    fx.push(Effect::SelectEnd);
                    if m.beyond(m.x, m.y) {
                        fx.push(Effect::Zoom {
                            x0: m.x0,
                            y0: m.y0,
                            x1: m.x,
                            y1: m.y,
                            with_y: m.box_with_y(m.y, c),
                        });
                    } else {
                        fx.extend(tap_at(m.x0, m.y0, c, m.kind));
                    }
                }
            }
            (State::default(), fx)
        }
        Event::Cancel => {
            let mut fx = Vec::new();
            match s.phase {
                Phase::Reading => fx.push(Effect::ReadEnd),
                Phase::Pressed if s.kind == PointerKind::Finger => fx.push(Effect::ReadEnd),
                Phase::Panning => fx.push(Effect::PanCancel),
                Phase::Selecting => fx.push(Effect::SelectEnd),
                _ => {}
            }
            (State::default(), fx)
        }
    }
}

// ── The side of the buttons (collaudo of the dev.42, 11-12-2026) ──────────
//
// ↶, ⟲, ⤢, ◀ and ▶ grow with the trend, and a finger can hit them.

/// The square of the colour and the space before the name of a legend entry.
pub const LEGEND_SWATCH_PX: f64 = 12.0;
/// The space between two legend entries.
pub const LEGEND_GAP_PX: f64 = 12.0;

/// The legend with entries as wide as `widths` (the text of each) fits in
/// `available` px. When it does not, the trend draws one entry that opens the
/// list of the traces (test of the 15-12-2026: 13 traces, the first in view).
pub fn legend_fits(widths: &[f64], available: f64) -> bool {
    if widths.is_empty() {
        return true;
    }
    let total: f64 = widths.iter().map(|w| LEGEND_SWATCH_PX + w).sum::<f64>()
        + LEGEND_GAP_PX * (widths.len() - 1) as f64;
    total <= available
}

/// `trend_button_pct` when the object has none.
pub const BUTTON_PCT_DEFAULT: f64 = 10.0;
pub const BUTTON_SIDE_MIN_PX: f64 = 28.0;
pub const BUTTON_SIDE_MAX_PX: f64 = 48.0;

/// The side of the buttons of a trend `w` × `h`: `pct` % of the shorter side,
/// from 28 to 48 px. It is also the margin of a finger tap on the pinned line
/// (`finger_margin_px`).
pub fn button_side(w: f64, h: f64, pct: Option<f64>) -> f64 {
    let p = pct
        .filter(|p| p.is_finite() && *p > 0.0)
        .unwrap_or(BUTTON_PCT_DEFAULT);
    (w.min(h) * p / 100.0)
        .round()
        .clamp(BUTTON_SIDE_MIN_PX, BUTTON_SIDE_MAX_PX)
}

// ── Where the plot starts (the «⬇ CSV» over the axis, 13-12-2026) ─────────
//
// The buttons sit in a row at the top right, 4 px from the edge. With buttons
// the plot starts under their row; the legend goes into the same row.

/// The distance of the row of buttons from the top edge.
pub const BUTTON_TOP_PX: f64 = 4.0;

/// The top of the plot and the centre line of the legend, as
/// `plotTop` in `trendGesture.ts`. `legend`: more than one tag; `buttons`: the
/// row of buttons is there; `side`: their side; `font`: the body of the axis
/// text, whose top number is centred on the top of the plot.
pub fn plot_top(legend: bool, buttons: bool, side: f64, font: f64) -> (f64, f64) {
    let base = 6.0 + if legend { 14.0 } else { 0.0 };
    if !buttons {
        return (base, base - 8.0);
    }
    (
        base.max(BUTTON_TOP_PX + side + 2.0 + (font / 2.0).ceil()),
        BUTTON_TOP_PX + side / 2.0,
    )
}

// ── The view stack (phase T2) ───────────────────────────────────────────────
//
// What the trend shows: a base and a list of zooms. The top zoom wins; without
// zooms, the base. ↶ removes the top zoom, ⟲ goes back to the live window and
// clears ◀/▶ too. A drag with a zoom moves the top zoom, never past now. ◀/▶
// move the base, only without zooms. A preset clears the zooms.

/// A time range in ms, with the value range of a zoom on the shared scale.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimeRange {
    pub from_ms: u64,
    pub to_ms: u64,
    #[serde(default)]
    pub y_lo: Option<f64>,
    #[serde(default)]
    pub y_hi: Option<f64>,
}

impl TimeRange {
    pub fn new(from_ms: u64, to_ms: u64, y: Option<(f64, f64)>) -> TimeRange {
        TimeRange {
            from_ms,
            to_ms,
            y_lo: y.map(|y| y.0),
            y_hi: y.map(|y| y.1),
        }
    }

    /// The value range of the zoom, when the box was tall enough.
    pub fn y(&self) -> Option<(f64, f64)> {
        Some((self.y_lo?, self.y_hi?))
    }
}

/// What the zooms rest on: the live window; the live window moved back with
/// ◀/▶ (fixed at the push, `back_ms` before now); a fixed range.
#[derive(Debug, Clone, Copy, PartialEq, Default, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "lowercase",
    rename_all_fields = "camelCase"
)]
pub enum ViewBase {
    #[default]
    Live,
    Back {
        back_ms: u64,
        from_ms: u64,
        to_ms: u64,
    },
    Fixed {
        from_ms: u64,
        to_ms: u64,
    },
}

#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
pub struct View {
    pub base: ViewBase,
    pub zooms: Vec<TimeRange>,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ViewOp {
    Zoom { range: TimeRange },
    ZoomBack,
    Reset,
    Pan { delta_ms: i64 },
    StepBack { step_ms: u64 },
    StepForward { step_ms: u64 },
    Fixed { from_ms: u64, to_ms: u64 },
}

/// The base moved `back_ms` before now, or live at 0.
fn back_base(back_ms: u64, window_ms: u64, now: u64) -> ViewBase {
    if back_ms == 0 {
        return ViewBase::Live;
    }
    let to_ms = now.saturating_sub(back_ms);
    ViewBase::Back {
        back_ms,
        from_ms: to_ms.saturating_sub(window_ms),
        to_ms,
    }
}

impl View {
    /// The live window: no zoom, and the base is live. Only this view polls.
    pub fn is_live(&self) -> bool {
        self.zooms.is_empty() && self.base == ViewBase::Live
    }

    pub fn top(&self) -> Option<&TimeRange> {
        self.zooms.last()
    }

    /// The range to draw and to ask the history for.
    pub fn range(&self, window_ms: u64, now: u64) -> TimeRange {
        if let Some(top) = self.top() {
            return *top;
        }
        match self.base {
            ViewBase::Live => TimeRange::new(now.saturating_sub(window_ms), now, None),
            ViewBase::Back { from_ms, to_ms, .. } | ViewBase::Fixed { from_ms, to_ms } => {
                TimeRange::new(from_ms, to_ms, None)
            }
        }
    }

    /// One operation on the view. An operation that does not apply gives the
    /// same view.
    pub fn apply(&self, o: &ViewOp, window_ms: u64, now: u64) -> View {
        let same = || self.clone();
        match *o {
            ViewOp::Zoom { range } => {
                if range.to_ms <= range.from_ms {
                    return same();
                }
                let mut v = self.clone();
                v.zooms.push(range);
                v
            }
            ViewOp::ZoomBack => {
                let mut v = self.clone();
                v.zooms.pop();
                v
            }
            ViewOp::Reset => View::default(),
            ViewOp::Pan { delta_ms } => {
                let Some(top) = self.top().copied() else {
                    return same();
                };
                // Never past now: a zoom that already ends after now does not
                // move forward.
                let d = delta_ms.min(now.saturating_sub(top.to_ms) as i64);
                if d == 0 {
                    return same();
                }
                let mut v = self.clone();
                if let Some(t) = v.zooms.last_mut() {
                    t.from_ms = t.from_ms.saturating_add_signed(d);
                    t.to_ms = t.to_ms.saturating_add_signed(d);
                }
                v
            }
            ViewOp::StepBack { step_ms } => {
                if !self.zooms.is_empty() || matches!(self.base, ViewBase::Fixed { .. }) {
                    return same();
                }
                let back = match self.base {
                    ViewBase::Back { back_ms, .. } => back_ms,
                    _ => 0,
                };
                View {
                    base: back_base(back + step_ms, window_ms, now),
                    zooms: Vec::new(),
                }
            }
            ViewOp::StepForward { step_ms } => match self.base {
                ViewBase::Back { back_ms, .. } if self.zooms.is_empty() => View {
                    base: back_base(back_ms.saturating_sub(step_ms), window_ms, now),
                    zooms: Vec::new(),
                },
                _ => same(),
            },
            ViewOp::Fixed { from_ms, to_ms } => {
                if to_ms <= from_ms {
                    return same();
                }
                View {
                    base: ViewBase::Fixed { from_ms, to_ms },
                    zooms: Vec::new(),
                }
            }
        }
    }
}

/// A pan of `dx` pixels on a plot `plot_w` wide that shows `span_ms`: a drag to
/// the right shows an earlier time. Whole milliseconds, toward zero.
pub fn pan_delta_ms(dx: f64, plot_w: f64, span_ms: u64) -> i64 {
    if plot_w <= 0.0 {
        return 0;
    }
    (-dx * span_ms as f64 / plot_w) as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Deserialize)]
    struct Case {
        name: String,
        #[serde(default)]
        context: Option<serde_json::Value>,
        events: Vec<Event>,
        effects: Vec<Vec<Effect>>,
        #[serde(rename = "final")]
        final_phase: Phase,
    }

    #[derive(Deserialize)]
    struct Fixture {
        base: serde_json::Value,
        cases: Vec<Case>,
        views: Views,
        #[serde(rename = "panDelta")]
        pan_delta: Vec<PanDelta>,
        #[serde(rename = "buttonSide")]
        button_side: Vec<ButtonSide>,
        #[serde(rename = "legendFits")]
        legend_fits: Vec<LegendFits>,
    }

    #[derive(Deserialize)]
    struct LegendFits {
        widths: Vec<f64>,
        available: f64,
        fits: bool,
    }

    #[derive(Deserialize)]
    struct ButtonSide {
        w: f64,
        h: f64,
        pct: Option<f64>,
        side: f64,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Views {
        window_ms: u64,
        cases: Vec<ViewCase>,
    }

    #[derive(Deserialize)]
    struct ViewCase {
        name: String,
        steps: Vec<ViewStep>,
    }

    #[derive(Deserialize)]
    struct ViewStep {
        now: u64,
        op: ViewOp,
        range: TimeRange,
        live: bool,
        zooms: usize,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct PanDelta {
        dx: f64,
        plot_w: f64,
        span_ms: u64,
        delta_ms: i64,
    }

    fn fixture() -> Fixture {
        serde_json::from_str(include_str!(
            "../../../../tests/fixtures/trend-gestures.json"
        ))
        .unwrap()
    }

    #[test]
    fn the_view_cases_of_the_fixture() {
        let fx = fixture();
        let w = fx.views.window_ms;
        for k in fx.views.cases {
            let mut v = View::default();
            for (i, s) in k.steps.iter().enumerate() {
                v = v.apply(&s.op, w, s.now);
                assert_eq!(v.range(w, s.now), s.range, "{} step {i}", k.name);
                assert_eq!(v.is_live(), s.live, "{} step {i}", k.name);
                assert_eq!(v.zooms.len(), s.zooms, "{} step {i}", k.name);
            }
        }
        for c in fx.pan_delta {
            assert_eq!(pan_delta_ms(c.dx, c.plot_w, c.span_ms), c.delta_ms);
        }
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct PlotTop {
        legend: bool,
        buttons: bool,
        side: f64,
        font: f64,
        top: f64,
        legend_y: f64,
    }

    #[test]
    fn the_plot_tops_of_the_fixture() {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct OnlyPlotTop {
            plot_top: Vec<PlotTop>,
        }
        let fx: OnlyPlotTop = serde_json::from_str(include_str!(
            "../../../../tests/fixtures/trend-gestures.json"
        ))
        .unwrap();
        assert!(!fx.plot_top.is_empty());
        for c in fx.plot_top {
            assert_eq!(
                plot_top(c.legend, c.buttons, c.side, c.font),
                (c.top, c.legend_y),
                "legend {} buttons {} side {} font {}",
                c.legend,
                c.buttons,
                c.side,
                c.font
            );
        }
    }

    #[test]
    fn the_button_sides_of_the_fixture() {
        for c in fixture().button_side {
            assert_eq!(
                button_side(c.w, c.h, c.pct),
                c.side,
                "{} x {} at {:?}",
                c.w,
                c.h,
                c.pct
            );
        }
    }

    #[test]
    fn the_legend_fits_of_the_fixture() {
        for k in fixture().legend_fits {
            assert_eq!(
                legend_fits(&k.widths, k.available),
                k.fits,
                "{:?} in {}",
                k.widths,
                k.available
            );
        }
    }

    #[test]
    fn the_cases_of_the_fixture() {
        let fx = fixture();
        for k in fx.cases {
            let mut ctx = fx.base.clone();
            if let (Some(serde_json::Value::Object(over)), serde_json::Value::Object(base)) =
                (k.context, &mut ctx)
            {
                for (key, v) in over {
                    base.insert(key, v);
                }
            }
            let ctx: Context = serde_json::from_value(ctx).unwrap();
            let mut state = State::default();
            let mut seen = Vec::new();
            for e in &k.events {
                let (s, fx) = step(&state, e, &ctx);
                state = s;
                seen.push(fx);
            }
            assert_eq!(seen, k.effects, "{}", k.name);
            assert_eq!(state.phase, k.final_phase, "{}", k.name);
        }
    }
}
