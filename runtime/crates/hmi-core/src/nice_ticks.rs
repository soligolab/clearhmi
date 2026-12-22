//! The round numbers of an axis (plan `docs/plans/2026-12-10-grafici-trend-e-barre.md`,
//! phase B3; phase G1 uses them for the trend).
//!
//! The step is 1, 2, 2.5 or 5 × 10ⁿ, rounded up: not more ticks than asked,
//! so the numbers do not overlap. 2.5 gives 0, 25, 50, 75, 100 for five ticks
//! on 0..100; without it the step 50 gave three. An end can stay exact (a `min`/`max` the user
//! wrote) or move out to a multiple of the step (a scale from the series or
//! from the values). The ticks are the multiples of the step inside the scale:
//! an exact end that is not round has no tick (decision of the maintainer,
//! 12-12-2026).
//!
//! Twin: `editor/src/canvas/niceTicks.ts`. Both run the cases of
//! `tests/fixtures/nice-ticks.json`. Only + − × ÷ and floor/ceil here, no
//! logarithm: the two languages give the same bits.

use serde::{Deserialize, Serialize};

use crate::trend_measures::to_fixed;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NiceTick {
    pub value: f64,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NiceAxis {
    pub lo: f64,
    pub hi: f64,
    pub step: f64,
    /// The decimals of the step: 0 for 1, 2, 5, 10…; 1 for 0.1, 0.2, 0.5…
    pub decimals: usize,
    pub ticks: Vec<NiceTick>,
}

/// A small margin for the floor and the ceil: 0.30000000000000004 / 0.1 is a
/// little more than 3, and the ceil would give 4.
const EPS: f64 = 1e-9;

/// The smallest round step (1, 2, 2.5 or 5 × 10ⁿ) that is not below `rough`,
/// and its decimals.
pub fn nice_step(rough: f64) -> (f64, usize) {
    // NaN is not finite: the first test catches it too.
    if !rough.is_finite() || rough <= 0.0 {
        return (1.0, 0);
    }
    let mut base = 1.0_f64;
    let mut exp: i32 = 0;
    while base * 10.0 <= rough {
        base *= 10.0;
        exp += 1;
    }
    while base > rough {
        base /= 10.0;
        exp -= 1;
    }
    let f = rough / base;
    let mut extra = 0;
    let m = if f <= 1.0 {
        1.0
    } else if f <= 2.0 {
        2.0
    } else if f <= 2.5 {
        extra = 1;
        2.5
    } else if f <= 5.0 {
        5.0
    } else {
        base *= 10.0;
        exp += 1;
        1.0
    };
    (m * base, (extra - exp).max(0) as usize)
}

/// The axis from `lo` to `hi` with about `count` ticks (at least 2).
pub fn nice_axis(lo: f64, hi: f64, count: f64, round_lo: bool, round_hi: bool) -> NiceAxis {
    let mut a = if lo.is_finite() { lo } else { 0.0 };
    let mut b = if hi.is_finite() { hi } else { a + 1.0 };
    // Both are finite here.
    if b <= a {
        b = a + 1.0;
    }
    let n = (if count.is_finite() { count } else { 2.0 })
        .round()
        .max(2.0);
    let (step, decimals) = nice_step((b - a) / (n - 1.0));
    if round_lo {
        a = (a / step + EPS).floor() * step + 0.0;
    }
    if round_hi {
        b = (b / step - EPS).ceil() * step + 0.0;
    }
    let first = (a / step - EPS).ceil() as i64;
    let last = (b / step + EPS).floor() as i64;
    let ticks = (first..=last)
        .map(|k| {
            let value = k as f64 * step + 0.0;
            NiceTick {
                value,
                text: to_fixed(value, decimals),
            }
        })
        .collect();
    NiceAxis {
        lo: a,
        hi: b,
        step,
        decimals,
        ticks,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Input {
        lo: f64,
        hi: f64,
        count: f64,
        round_lo: bool,
        round_hi: bool,
    }

    #[derive(Deserialize)]
    struct Case {
        name: String,
        input: Input,
        axis: NiceAxis,
    }

    #[derive(Deserialize)]
    struct Fixture {
        steps: Vec<(f64, f64, usize)>,
        cases: Vec<Case>,
    }

    fn fixture() -> Fixture {
        serde_json::from_str(include_str!("../../../../tests/fixtures/nice-ticks.json")).unwrap()
    }

    #[test]
    fn the_steps_of_the_fixture() {
        for (rough, step, decimals) in fixture().steps {
            assert_eq!(nice_step(rough), (step, decimals), "rough {rough}");
        }
    }

    #[test]
    fn the_axes_of_the_fixture() {
        let fx = fixture();
        assert!(fx.cases.len() >= 8);
        for k in fx.cases {
            let i = &k.input;
            let got = nice_axis(i.lo, i.hi, i.count, i.round_lo, i.round_hi);
            assert_eq!(got, k.axis, "{}", k.name);
        }
    }
}
