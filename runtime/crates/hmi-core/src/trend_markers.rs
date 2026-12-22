//! The measure markers of the expanded trend (plan
//! docs/plans/2026-12-10-grafici-trend-e-barre.md, phase T5).
//!
//! The twin of `editor/src/canvas/trendMarkers.ts`: the list of markers,
//! the pair «from» / «to» and the interval of the measures. Both run the cases
//! of `tests/fixtures/trend-markers.json`.
//!
//! The rules (decisions of the maintainer, 10-12-2026 and 12-12-2026):
//! - a tap puts a marker; its number is the next one (M1, M2, …);
//! - past the maximum (`trend_max_markers`, 2..6, default 2) the oldest goes;
//! - after each new marker, the pair is the last two markers made;
//! - a tap on a marker removes it; if it was in the pair, the pair goes back
//!   to the last two markers that remain;
//! - «Clear markers» removes all of them, and the numbers start again at M1;
//! - the measures always go from the earlier marker to the later one, in
//!   whatever order «from» and «to» name them.

pub const MARKERS_DEFAULT: usize = 2;
pub const MARKERS_MIN: usize = 2;
pub const MARKERS_MAX: usize = 6;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Marker {
    /// The number shown as «M<n>»: 1 for the first marker after a clear.
    pub n: u32,
    pub ts: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MarkerState {
    /// In the order they were made: the first is the oldest.
    pub markers: Vec<Marker>,
    /// The number the next marker gets.
    pub next: u32,
    /// The pair chosen for the measures, as marker numbers.
    pub from: Option<u32>,
    pub to: Option<u32>,
}

impl Default for MarkerState {
    fn default() -> Self {
        MarkerState {
            markers: Vec::new(),
            next: 1,
            from: None,
            to: None,
        }
    }
}

/// The side of the pair that a choice changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    From,
    To,
}

/// `trend_max_markers` as the view uses it: absent or not a number gives 2,
/// the rest is rounded and kept in 2..6.
pub fn max_markers(v: Option<f64>) -> usize {
    match v {
        Some(v) if v.is_finite() => {
            // `Math.round` of JavaScript: a half goes up (3.5 → 4, −1.5 → −1).
            let r = (v + 0.5).floor();
            r.clamp(MARKERS_MIN as f64, MARKERS_MAX as f64) as usize
        }
        _ => MARKERS_DEFAULT,
    }
}

/// The pair of the last two markers made, or no pair with fewer than two.
fn last_pair(markers: &[Marker]) -> (Option<u32>, Option<u32>) {
    match markers {
        [.., a, b] => (Some(a.n), Some(b.n)),
        _ => (None, None),
    }
}

impl MarkerState {
    /// A new marker at `ts`. `max` is the field as it is (see [`max_markers`]).
    pub fn add(&self, ts: f64, max: Option<f64>) -> MarkerState {
        let mut markers = self.markers.clone();
        markers.push(Marker { n: self.next, ts });
        let m = max_markers(max);
        if markers.len() > m {
            markers.drain(..markers.len() - m);
        }
        let (from, to) = last_pair(&markers);
        MarkerState {
            markers,
            next: self.next + 1,
            from,
            to,
        }
    }

    pub fn remove(&self, n: u32) -> MarkerState {
        if !self.markers.iter().any(|m| m.n == n) {
            return self.clone();
        }
        let markers: Vec<Marker> = self.markers.iter().copied().filter(|m| m.n != n).collect();
        let pair_kept = matches!((self.from, self.to), (Some(f), Some(t)) if f != n && t != n);
        let (from, to) = if pair_kept {
            (self.from, self.to)
        } else {
            last_pair(&markers)
        };
        MarkerState {
            markers,
            next: self.next,
            from,
            to,
        }
    }

    /// A smaller maximum (the field changed with the view open) drops the oldest.
    pub fn limit(&self, max: Option<f64>) -> MarkerState {
        let m = max_markers(max);
        if self.markers.len() <= m {
            return self.clone();
        }
        let markers = self.markers[self.markers.len() - m..].to_vec();
        let kept = |n: Option<u32>| n.is_some_and(|n| markers.iter().any(|k| k.n == n));
        let (from, to) = if kept(self.from) && kept(self.to) {
            (self.from, self.to)
        } else {
            last_pair(&markers)
        };
        MarkerState {
            markers,
            next: self.next,
            from,
            to,
        }
    }

    /// «From» or «to» chosen.
    pub fn choose(&self, side: Side, n: u32) -> MarkerState {
        if !self.markers.iter().any(|m| m.n == n) {
            return self.clone();
        }
        let mut s = self.clone();
        match side {
            Side::From => s.from = Some(n),
            Side::To => s.to = Some(n),
        }
        s
    }

    /// The panel has no menus (phase T5): «from» and «to» are buttons that go
    /// to the next marker at each tap, in the order the markers were made,
    /// and back to the first after the last.
    pub fn cycle(&self, side: Side) -> MarkerState {
        if self.markers.is_empty() {
            return self.clone();
        }
        let current = match side {
            Side::From => self.from,
            Side::To => self.to,
        };
        let i = current
            .and_then(|n| self.markers.iter().position(|m| m.n == n))
            .map_or(0, |i| (i + 1) % self.markers.len());
        self.choose(side, self.markers[i].n)
    }

    /// The interval of the measures: from the earlier marker of the pair to
    /// the later one. `None` without a pair, with the same marker twice, or
    /// with two markers at the same instant (the interval would be empty).
    pub fn range(&self) -> Option<MeasureRange> {
        let a = self.markers.iter().find(|m| Some(m.n) == self.from)?;
        let b = self.markers.iter().find(|m| Some(m.n) == self.to)?;
        if a.n == b.n {
            return None;
        }
        let (first, second) = if a.ts <= b.ts { (*a, *b) } else { (*b, *a) };
        let from_ms = js_round(first.ts);
        let to_ms = js_round(second.ts);
        (to_ms > from_ms).then_some(MeasureRange {
            first,
            second,
            from_ms,
            to_ms,
        })
    }
}

/// `Math.round` of JavaScript for a time in ms.
fn js_round(v: f64) -> u64 {
    (v + 0.5).floor().max(0.0) as u64
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeasureRange {
    /// The earlier marker of the pair, and the later one.
    pub first: Marker,
    pub second: Marker,
    pub from_ms: u64,
    pub to_ms: u64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[derive(Deserialize)]
    struct Fixture {
        max_markers: Vec<MaxCase>,
        cases: Vec<Case>,
    }

    #[derive(Deserialize)]
    struct MaxCase {
        value: Option<f64>,
        max: usize,
    }

    #[derive(Deserialize)]
    #[serde(tag = "op", rename_all = "lowercase")]
    enum Op {
        Add { ts: f64 },
        Remove { n: u32 },
        Clear,
        Choose { side: String, n: u32 },
        Limit { max: f64 },
    }

    #[derive(Deserialize)]
    struct Case {
        name: String,
        max: f64,
        ops: Vec<Op>,
        markers: Vec<(u32, f64)>,
        next: u32,
        from: Option<u32>,
        to: Option<u32>,
        range: Option<(u64, u64)>,
    }

    fn fixture() -> Fixture {
        serde_json::from_str(include_str!(
            "../../../../tests/fixtures/trend-markers.json"
        ))
        .unwrap()
    }

    #[test]
    fn the_maximum_of_the_fixture() {
        for k in fixture().max_markers {
            assert_eq!(max_markers(k.value), k.max, "value {:?}", k.value);
        }
    }

    #[test]
    fn the_cases_of_the_fixture() {
        for k in fixture().cases {
            let mut s = MarkerState::default();
            for op in &k.ops {
                s = match op {
                    Op::Add { ts } => s.add(*ts, Some(k.max)),
                    Op::Remove { n } => s.remove(*n),
                    Op::Clear => MarkerState::default(),
                    Op::Choose { side, n } => {
                        let side = if side == "from" { Side::From } else { Side::To };
                        s.choose(side, *n)
                    }
                    Op::Limit { max } => s.limit(Some(*max)),
                };
            }
            let markers: Vec<(u32, f64)> = s.markers.iter().map(|m| (m.n, m.ts)).collect();
            assert_eq!(markers, k.markers, "{}", k.name);
            assert_eq!(s.next, k.next, "{}", k.name);
            assert_eq!((s.from, s.to), (k.from, k.to), "{}", k.name);
            assert_eq!(
                s.range().map(|r| (r.from_ms, r.to_ms)),
                k.range,
                "{}",
                k.name
            );
        }
    }

    #[test]
    fn from_and_to_go_to_the_next_marker_and_back_to_the_first() {
        let mut s = MarkerState::default();
        for ts in [1000.0, 2000.0, 3000.0] {
            s = s.add(ts, Some(3.0));
        }
        assert_eq!((s.from, s.to), (Some(2), Some(3)));
        s = s.cycle(Side::From);
        assert_eq!(s.from, Some(3));
        s = s.cycle(Side::From);
        assert_eq!(s.from, Some(1));
        s = s.cycle(Side::To);
        assert_eq!(s.to, Some(1));
        assert!(MarkerState::default().cycle(Side::To) == MarkerState::default());
    }
}
