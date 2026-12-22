//! The measures of the trend between two markers, and the texts of the values
//! (plan `docs/plans/2026-12-10-grafici-trend-e-barre.md`, phase T3).
//!
//! Twin: `editor/src/canvas/trendMeasures.ts`. The cases are in
//! `tests/fixtures/trend-measures.json` (section `format`) and both test
//! suites read them: the browser and the panel write the same texts.
//!
//! The server computes the numbers from the real samples of the interval
//! (`hmi_historian::measures_between`, section `compute` of the same fixture),
//! not the client from the loaded buckets: the buckets lose the edges and the
//! switches, and the two engines must give the same numbers.
//!
//! The rules of the texts (decisions of the maintainer, 10-12-2026 and
//! 11-12-2026):
//! - a reading uses the decimals and the unit of the tag; without the
//!   decimals, `format_value` (the `fmtValue` of the trend); the decimal point
//!   is a point, as in the other values;
//! - Δt and the time on are in the style of the pan label: «45s», «2h05m»,
//!   «3d04h»;
//! - the integral of a power (W, VA, var) is an energy (Wh); of a flow («/h»,
//!   «/min», «/s») the quantity; of any other unit «unit·h». An SI prefix
//!   (m, k, M, G, T) keeps the number in 1 ≤ |x| < 1000, only for the units
//!   that take a prefix in the list of units (`crate::units`);
//! - a delta and a slope carry their sign;
//! - a missing value is «—».

use crate::units;
use serde::{Deserialize, Serialize};

/// The text of a value that is not there (a gap, no samples).
pub const MISSING: &str = "—";

/// The measures of one trace in `[from_ms, to_ms]`. The server fills them;
/// `None` is a value that is not there (a gap at a marker, no samples).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Measures {
    #[serde(default)]
    pub tag: String,
    /// All the good samples are `Bool`: an on/off trace. Then `on_ms` and
    /// `switches`, and no integral, slope or delta.
    #[serde(default)]
    pub boolean: bool,
    /// The samples recorded inside the interval, of any quality.
    #[serde(default)]
    pub samples: u64,
    /// The time of the interval covered by a value in force.
    #[serde(default)]
    pub covered_ms: u64,
    /// The value in force at each marker: held until the next sample, within
    /// `VALIDITA_MS`; a Bad sample holds nothing.
    pub value_from: Option<f64>,
    pub value_to: Option<f64>,
    pub delta: Option<f64>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    /// Weighted by time; with only isolated points, their plain mean.
    pub mean: Option<f64>,
    /// The value multiplied by the hours it held: W → Wh, m³/h → m³.
    pub integral_h: Option<f64>,
    /// The delta in one hour.
    pub slope_per_h: Option<f64>,
    /// On/off traces: the time with the value on.
    pub on_ms: Option<u64>,
    /// On/off traces: the changes of the value inside the interval.
    pub switches: Option<u64>,
}

/// The texts of the measures of one trace, ready to show.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MeasureTexts {
    pub dt: String,
    pub from: String,
    pub to: String,
    pub delta: String,
    pub min: String,
    pub max: String,
    pub mean: String,
    pub integral: String,
    pub slope: String,
    pub on: String,
    pub switches: String,
}

/// `v` with `d` decimals, rounded half away from zero. No «-0.00»: a value
/// that rounds to zero is «0.00», as on the web.
pub fn to_fixed(v: f64, d: usize) -> String {
    let m = 10f64.powi(d as i32);
    let r = (v * m).round() / m;
    let r = if r == 0.0 { 0.0 } else { r };
    format!("{r:.d$}")
}

/// The `fmtValue` of the trend: an integer as it is, from 1000 up no
/// decimals, otherwise 2.
pub fn format_value(v: f64) -> String {
    if v.is_finite() && v.fract() == 0.0 && v.abs() < 1e15 {
        return format!("{}", v as i64);
    }
    if v.abs() >= 1000.0 {
        return to_fixed(v, 0);
    }
    to_fixed(v, 2)
}

fn with_unit(body: String, unit: Option<&str>) -> String {
    match unit.map(str::trim).filter(|u| !u.is_empty()) {
        Some(u) => format!("{body} {u}"),
        None => body,
    }
}

fn signed(body: String, v: f64) -> String {
    if v > 0.0 {
        format!("+{body}")
    } else {
        body
    }
}

/// A reading: the decimals and the unit of the tag, or `format_value`.
pub fn format_reading(v: f64, decimals: Option<i64>, unit: Option<&str>) -> String {
    let body = match decimals {
        Some(d) => to_fixed(v, d.clamp(0, 10) as usize),
        None => format_value(v),
    };
    with_unit(body, unit)
}

/// A duration in the style of the pan label: «30s», «12m», «2h05m», «3d04h».
/// Under a minute the seconds: the pan label rounds 30 s to «1m», and a Δt
/// between two markers wants the seconds.
pub fn format_duration(ms: u64) -> String {
    if ms < 60_000 {
        return format!("{}s", (ms as f64 / 1000.0).round() as u64);
    }
    let total_min = (ms as f64 / 60_000.0).round() as u64;
    if total_min < 60 {
        return format!("{total_min}m");
    }
    let (h, m) = (total_min / 60, total_min % 60);
    if h < 24 {
        return if m == 0 {
            format!("{h}h")
        } else {
            format!("{h}h{m:02}m")
        };
    }
    let (d, h) = (h / 24, h % 24);
    if h == 0 {
        format!("{d}d")
    } else {
        format!("{d}d{h:02}h")
    }
}

/// The unit of the integral of `unit`, and the factor for `integral_h`.
pub fn integral_unit(unit: &str) -> (String, f64) {
    let unit = unit.trim();
    for (suffix, factor) in [("/h", 1.0), ("/min", 60.0), ("/s", 3600.0)] {
        if let Some(quantity) = unit.strip_suffix(suffix) {
            return (quantity.to_string(), factor);
        }
    }
    if unit.is_empty() {
        return ("h".to_string(), 1.0);
    }
    if let Some((_, base)) = units::split_prefix(unit) {
        if units::has_h_integral(base) {
            return (format!("{unit}h"), 1.0);
        }
    }
    (format!("{unit}·h"), 1.0)
}

/// `x` in `unit`, with the prefix that keeps the number in 1 ≤ |x| < 1000.
/// The prefix goes from the prefix of `unit` (or none, if `unit` is bigger)
/// up to T. A unit that a prefix cannot change (m³, °C·h, a text of the
/// user) stays as it is.
pub fn format_scaled(x: f64, unit: &str) -> String {
    let Some((p, base)) = units::split_prefix(unit) else {
        return with_unit(to_fixed(x, decimals_for(x)), Some(unit));
    };
    let v = x * 1000f64.powi(p);
    let low = p.min(0);
    if v == 0.0 {
        let zero_unit = format!("{}{base}", units::prefix_text(low));
        return with_unit("0".to_string(), Some(&zero_unit));
    }
    let mut q = low;
    while q < 4 && v.abs() >= 1000f64.powi(q + 1) {
        q += 1;
    }
    let n = v / 1000f64.powi(q);
    with_unit(
        to_fixed(n, decimals_for(n)),
        Some(&format!("{}{base}", units::prefix_text(q))),
    )
}

/// The decimals of a scaled number: 2 below 10, 1 below 100, else none.
fn decimals_for(n: f64) -> usize {
    if n.abs() < 10.0 {
        2
    } else if n.abs() < 100.0 {
        1
    } else {
        0
    }
}

/// The integral: W → Wh, m³/h → m³, °C → °C·h, with the prefix.
pub fn format_integral(integral_h: f64, unit: &str) -> String {
    let (u, factor) = integral_unit(unit);
    format_scaled(integral_h * factor, &u)
}

/// The slope: «+1.2 °C/h».
pub fn format_slope(slope_per_h: f64, decimals: Option<i64>, unit: Option<&str>) -> String {
    let body = signed(format_reading(slope_per_h, decimals, None), slope_per_h);
    match unit.map(str::trim).filter(|u| !u.is_empty()) {
        Some(u) => format!("{body} {u}/h"),
        None => format!("{body}/h"),
    }
}

/// The time on, with its part of the covered time: «30m (50 %)».
pub fn format_on(on_ms: u64, covered_ms: u64) -> String {
    let d = format_duration(on_ms);
    if covered_ms == 0 {
        return d;
    }
    let pct = (on_ms as f64 * 100.0 / covered_ms as f64).round() as u64;
    format!("{d} ({pct} %)")
}

/// All the texts of the measures of one trace, between markers `dt_ms` apart.
/// An on/off trace shows the values at the markers, the time on and the
/// switches; the rest is «—».
pub fn measure_texts(
    m: &Measures,
    unit: Option<&str>,
    decimals: Option<i64>,
    dt_ms: u64,
) -> MeasureTexts {
    let txt = |v: Option<f64>, f: &dyn Fn(f64) -> String| v.map(f).unwrap_or(MISSING.into());
    let reading = |v: f64| format_reading(v, decimals, unit);
    let numeric = !m.boolean;
    let only_numeric = |v: Option<f64>| v.filter(|_| numeric);
    let (from_to_decimals, from_to_unit) = if m.boolean {
        (None, None)
    } else {
        (decimals, unit)
    };
    MeasureTexts {
        dt: format_duration(dt_ms),
        from: txt(m.value_from, &|v| {
            format_reading(v, from_to_decimals, from_to_unit)
        }),
        to: txt(m.value_to, &|v| {
            format_reading(v, from_to_decimals, from_to_unit)
        }),
        delta: txt(only_numeric(m.delta), &|v| signed(reading(v), v)),
        min: txt(only_numeric(m.min), &reading),
        max: txt(only_numeric(m.max), &reading),
        mean: txt(only_numeric(m.mean), &reading),
        integral: txt(only_numeric(m.integral_h), &|v| {
            format_integral(v, unit.unwrap_or(""))
        }),
        slope: txt(only_numeric(m.slope_per_h), &|v| {
            format_slope(v, decimals, unit)
        }),
        on: m
            .on_ms
            .filter(|_| m.boolean)
            .map(|on| format_on(on, m.covered_ms))
            .unwrap_or(MISSING.into()),
        switches: m
            .switches
            .filter(|_| m.boolean)
            .map(|n| n.to_string())
            .unwrap_or(MISSING.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Deserialize)]
    struct Fixture {
        format: FormatCases,
    }

    #[derive(Deserialize)]
    struct FormatCases {
        reading: Vec<ReadingCase>,
        duration: Vec<DurationCase>,
        integral: Vec<IntegralCase>,
        slope: Vec<SlopeCase>,
        on: Vec<OnCase>,
        texts: Vec<TextsCase>,
    }

    #[derive(Deserialize)]
    struct ReadingCase {
        value: f64,
        decimals: Option<i64>,
        unit: Option<String>,
        text: String,
    }

    #[derive(Deserialize)]
    struct DurationCase {
        ms: u64,
        text: String,
    }

    #[derive(Deserialize)]
    struct IntegralCase {
        integral_h: f64,
        unit: String,
        text: String,
    }

    #[derive(Deserialize)]
    struct SlopeCase {
        slope_per_h: f64,
        decimals: Option<i64>,
        unit: Option<String>,
        text: String,
    }

    #[derive(Deserialize)]
    struct OnCase {
        on_ms: u64,
        covered_ms: u64,
        text: String,
    }

    #[derive(Deserialize)]
    struct TextsCase {
        name: String,
        measures: Measures,
        unit: Option<String>,
        decimals: Option<i64>,
        dt_ms: u64,
        texts: MeasureTexts,
    }

    fn fixture() -> Fixture {
        serde_json::from_str(include_str!(
            "../../../../tests/fixtures/trend-measures.json"
        ))
        .unwrap()
    }

    #[test]
    fn the_readings_of_the_fixture() {
        for k in fixture().format.reading {
            assert_eq!(
                format_reading(k.value, k.decimals, k.unit.as_deref()),
                k.text,
                "{} {:?} {:?}",
                k.value,
                k.decimals,
                k.unit
            );
        }
    }

    #[test]
    fn the_durations_of_the_fixture() {
        for k in fixture().format.duration {
            assert_eq!(format_duration(k.ms), k.text, "{} ms", k.ms);
        }
    }

    #[test]
    fn the_integrals_of_the_fixture() {
        for k in fixture().format.integral {
            assert_eq!(
                format_integral(k.integral_h, &k.unit),
                k.text,
                "{} {}",
                k.integral_h,
                k.unit
            );
        }
    }

    #[test]
    fn the_slopes_of_the_fixture() {
        for k in fixture().format.slope {
            assert_eq!(
                format_slope(k.slope_per_h, k.decimals, k.unit.as_deref()),
                k.text,
                "{} {:?}",
                k.slope_per_h,
                k.unit
            );
        }
    }

    #[test]
    fn the_times_on_of_the_fixture() {
        for k in fixture().format.on {
            assert_eq!(format_on(k.on_ms, k.covered_ms), k.text);
        }
    }

    #[test]
    fn the_texts_of_the_fixture() {
        for k in fixture().format.texts {
            assert_eq!(
                measure_texts(&k.measures, k.unit.as_deref(), k.decimals, k.dt_ms),
                k.texts,
                "{}",
                k.name
            );
        }
    }

    #[test]
    fn format_value_is_the_fmt_value_of_the_trend() {
        assert_eq!(format_value(5.0), "5");
        assert_eq!(format_value(-12.0), "-12");
        assert_eq!(format_value(0.375), "0.38");
        assert_eq!(format_value(1234.56), "1235");
    }
}
