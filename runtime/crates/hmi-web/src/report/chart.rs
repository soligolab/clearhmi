//! The chart of a report section, as drawing operations (15-12-2026, plan
//! docs/archive/2026-12-15-report-a-sezioni.md, phase R2).
//!
//! Pure: from the data table of a chart block to lines, rectangles and texts
//! in the coordinates of a box, with y up as in a PDF page. The PDF writer
//! turns each operation into PDF operators; the tests read the operations.
//!
//! The data table has the start of each interval in the first column and one
//! tag in each of the others. A chart has at most 8 series: the caller cuts a
//! table with more tags with `split`.

use super::dati::{Cella, Tabella};
use hmi_core::ReportChartKind;

pub type Rgb = (u8, u8, u8);

/// The colours of the series, dark enough for white paper.
pub const SERIES_COLORS: [Rgb; 8] = [
    (0x25, 0x63, 0xeb),
    (0xd9, 0x77, 0x06),
    (0x16, 0xa3, 0x4a),
    (0x7c, 0x3a, 0xed),
    (0xdb, 0x27, 0x77),
    (0x0d, 0x94, 0x88),
    (0xea, 0x58, 0x0c),
    (0x47, 0x55, 0x69),
];
pub const MAX_SERIES: usize = SERIES_COLORS.len();

const GRID: Rgb = (0xd4, 0xd4, 0xd8);
const AXIS: Rgb = (0x52, 0x52, 0x5b);
const TEXT: Rgb = (0x3f, 0x3f, 0x46);
const LABEL_PT: f64 = 8.0;
/// The width of a character of Helvetica, as the PDF writer estimates it.
const CHAR_EM: f64 = 0.52;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Op {
    /// An open path through the points.
    Line {
        points: Vec<(f64, f64)>,
        color: Rgb,
        width: f64,
    },
    /// A filled rectangle; `y` is its bottom.
    Rect {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        color: Rgb,
    },
    /// A text; `y` is its baseline.
    Text {
        x: f64,
        y: f64,
        text: String,
        size: f64,
        color: Rgb,
        align: Align,
    },
}

/// The tables of the charts of one block: at most `MAX_SERIES` tags each.
pub fn split(t: &Tabella) -> Vec<Tabella> {
    let series = t.colonne.len().saturating_sub(1);
    if series <= MAX_SERIES {
        return vec![t.clone()];
    }
    let all: Vec<usize> = (1..t.colonne.len()).collect();
    all.chunks(MAX_SERIES)
        .map(|group| {
            let cols = || std::iter::once(0).chain(group.iter().copied());
            Tabella {
                titolo: t.titolo.clone(),
                colonne: cols().map(|i| t.colonne[i].clone()).collect(),
                righe: t
                    .righe
                    .iter()
                    .map(|r| {
                        cols()
                            .map(|i| r.get(i).cloned().unwrap_or(Cella::Vuota))
                            .collect()
                    })
                    .collect(),
            }
        })
        .collect()
}

/// A scale that holds `lo..hi` with round steps: the bottom, the step and
/// the number of steps (3 to 6).
pub fn nice_scale(lo: f64, hi: f64) -> (f64, f64, usize) {
    let (lo, hi) = if hi > lo {
        (lo, hi)
    } else {
        (lo - 1.0, lo + 1.0)
    };
    let raw = (hi - lo) / 4.0;
    let mag = 10f64.powf(raw.log10().floor());
    let step = [1.0, 2.0, 2.5, 5.0, 10.0]
        .iter()
        .map(|m| m * mag)
        .find(|s| *s >= raw)
        .unwrap_or(10.0 * mag);
    let bottom = (lo / step).floor() * step;
    let steps = (((hi - bottom) / step) - 1e-9).ceil().max(1.0) as usize;
    (bottom, step, steps)
}

/// A tick value, with only the decimals that the step needs.
fn tick_text(v: f64, step: f64, comma: bool) -> String {
    let decimals = if step >= 1.0 {
        0
    } else {
        (-step.log10().floor()) as usize
            + usize::from(step / 10f64.powf(step.log10().floor()) == 2.5)
    };
    let v = if v.abs() < step / 1e6 { 0.0 } else { v };
    let s = format!("{v:.decimals$}");
    if comma {
        s.replace('.', ",")
    } else {
        s
    }
}

fn value(c: Option<&Cella>) -> Option<f64> {
    match c {
        Some(Cella::Numero(v, _)) if v.is_finite() => Some(*v),
        _ => None,
    }
}

/// Draws the chart of `t` in the box with its bottom-left corner in
/// `(x, y)`. The title is not here: the page writes it as for a table.
pub fn draw(
    t: &Tabella,
    kind: ReportChartKind,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    comma: bool,
) -> Vec<Op> {
    let mut ops = Vec::new();
    let series = t.colonne.len().saturating_sub(1).min(MAX_SERIES);
    let n = t.righe.len();
    let values: Vec<Vec<Option<f64>>> = (1..=series)
        .map(|c| t.righe.iter().map(|r| value(r.get(c))).collect())
        .collect();
    let all: Vec<f64> = values.iter().flatten().flatten().copied().collect();

    // The legend, at the bottom: as many rows as it needs.
    let legend_row = 12.0;
    let mut legend: Vec<(f64, usize, usize)> = Vec::new(); // x, row, series
    let (mut lx, mut row) = (0.0, 0usize);
    for s in 0..series {
        let wide = 14.0 + t.colonne[s + 1].chars().count() as f64 * LABEL_PT * CHAR_EM + 14.0;
        if lx > 0.0 && lx + wide > w {
            lx = 0.0;
            row += 1;
        }
        legend.push((lx, row, s));
        lx += wide;
    }
    let legend_h = if series == 0 {
        0.0
    } else {
        (row + 1) as f64 * legend_row + 4.0
    };
    let rows = row + 1;
    for (lx, r, s) in &legend {
        let ly = y + (rows - 1 - r) as f64 * legend_row;
        ops.push(Op::Rect {
            x: x + lx,
            y: ly + 1.0,
            w: 8.0,
            h: 6.0,
            color: SERIES_COLORS[*s],
        });
        ops.push(Op::Text {
            x: x + lx + 12.0,
            y: ly + 1.0,
            text: t.colonne[s + 1].clone(),
            size: LABEL_PT,
            color: TEXT,
            align: Align::Left,
        });
    }

    // The plot area.
    let (lo, hi) = all
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| {
            (a.min(*v), b.max(*v))
        });
    let (lo, hi) = if all.is_empty() { (0.0, 1.0) } else { (lo, hi) };
    // The bars start from 0.
    let (lo, hi) = if kind == ReportChartKind::Bars {
        (lo.min(0.0), hi.max(0.0))
    } else {
        (lo, hi)
    };
    let (bottom, step, steps) = nice_scale(lo, hi);
    let top = bottom + step * steps as f64;
    let widest = (0..=steps)
        .map(|i| {
            tick_text(bottom + step * i as f64, step, comma)
                .chars()
                .count()
        })
        .max()
        .unwrap_or(1) as f64;
    let left = widest * LABEL_PT * CHAR_EM + 8.0;
    let (px, py) = (x + left, y + legend_h + LABEL_PT + 8.0);
    let (pw, ph) = ((w - left).max(10.0), (y + h - 4.0 - py).max(10.0));
    let y_of = |v: f64| py + (v - bottom) / (top - bottom) * ph;

    for i in 0..=steps {
        let v = bottom + step * i as f64;
        let gy = y_of(v);
        ops.push(Op::Line {
            points: vec![(px, gy), (px + pw, gy)],
            color: if i == 0 { AXIS } else { GRID },
            width: 0.5,
        });
        ops.push(Op::Text {
            x: px - 4.0,
            y: gy - LABEL_PT * 0.35,
            text: tick_text(v, step, comma),
            size: LABEL_PT,
            color: TEXT,
            align: Align::Right,
        });
    }
    if n == 0 {
        return ops;
    }

    // The labels of the intervals: as many as fit, the first always. When
    // every interval is in the same day the labels show only the time.
    let slot = pw / n as f64;
    let full: Vec<&str> = t
        .righe
        .iter()
        .map(|r| match r.first() {
            Some(Cella::Testo(s)) => s.as_str(),
            _ => "",
        })
        .collect();
    let day = |s: &str| s.rsplit_once(' ').map(|(d, _)| d.to_string());
    let same_day =
        full.len() > 1 && day(full[0]).is_some() && full.iter().all(|s| day(s) == day(full[0]));
    let labels: Vec<&str> = full
        .iter()
        .map(|s| {
            if same_day {
                s.rsplit_once(' ').map(|x| x.1).unwrap_or(s)
            } else {
                s
            }
        })
        .collect();
    let longest = labels.iter().map(|s| s.chars().count()).max().unwrap_or(1) as f64;
    let every = ((longest * LABEL_PT * CHAR_EM + 10.0) / slot)
        .ceil()
        .max(1.0) as usize;
    for (i, s) in labels.iter().enumerate() {
        if i % every != 0 || s.is_empty() {
            continue;
        }
        // A label must not go out of the box, on the left or on the right.
        let half = s.chars().count() as f64 * LABEL_PT * CHAR_EM / 2.0;
        let cx = (px + slot * (i as f64 + 0.5)).clamp(x + half, (px + pw - half).max(x + half));
        ops.push(Op::Text {
            x: cx,
            y: py - LABEL_PT - 3.0,
            text: s.to_string(),
            size: LABEL_PT,
            color: TEXT,
            align: Align::Center,
        });
    }

    match kind {
        ReportChartKind::Bars => {
            let group = slot * 0.8;
            let bar = group / series.max(1) as f64;
            let zero = y_of(0.0f64.clamp(bottom, top));
            for (s, vals) in values.iter().enumerate() {
                for (i, v) in vals.iter().enumerate() {
                    let Some(v) = v else { continue };
                    let vy = y_of(*v);
                    ops.push(Op::Rect {
                        x: px + slot * i as f64 + slot * 0.1 + bar * s as f64,
                        y: vy.min(zero),
                        w: (bar - 0.5).max(0.5),
                        h: (vy - zero).abs(),
                        color: SERIES_COLORS[s],
                    });
                }
            }
        }
        ReportChartKind::Line => {
            for (s, vals) in values.iter().enumerate() {
                // An interval without a value breaks the line: no value is
                // invented between two that are far.
                let mut run: Vec<(f64, f64)> = Vec::new();
                let flush = |run: &mut Vec<(f64, f64)>, ops: &mut Vec<Op>| {
                    match run.len() {
                        0 => {}
                        // A point alone: a short dash, or it is not seen.
                        1 => ops.push(Op::Line {
                            points: vec![(run[0].0 - 1.5, run[0].1), (run[0].0 + 1.5, run[0].1)],
                            color: SERIES_COLORS[s],
                            width: 2.4,
                        }),
                        _ => ops.push(Op::Line {
                            points: std::mem::take(run),
                            color: SERIES_COLORS[s],
                            width: 1.2,
                        }),
                    }
                    run.clear();
                };
                for (i, v) in vals.iter().enumerate() {
                    match v {
                        Some(v) => run.push((px + slot * (i as f64 + 0.5), y_of(*v))),
                        None => flush(&mut run, &mut ops),
                    }
                }
                flush(&mut run, &mut ops);
            }
        }
    }
    ops
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(series: usize, rows: usize, hole: Option<usize>) -> Tabella {
        Tabella {
            titolo: "Chart".into(),
            colonne: std::iter::once("From".to_string())
                .chain((0..series).map(|s| format!("tag{s}")))
                .collect(),
            righe: (0..rows)
                .map(|i| {
                    std::iter::once(Cella::Testo(format!("{i:02}:00")))
                        .chain((0..series).map(|s| {
                            if hole == Some(i) {
                                Cella::Vuota
                            } else {
                                Cella::Numero(10.0 + s as f64 * 5.0 + i as f64, 1)
                            }
                        }))
                        .collect()
                })
                .collect(),
        }
    }

    fn inside(ops: &[Op], x: f64, y: f64, w: f64, h: f64) {
        let ok = |px: f64, py: f64| {
            px >= x - 0.5 && px <= x + w + 0.5 && py >= y - 0.5 && py <= y + h + 0.5
        };
        for op in ops {
            match op {
                Op::Line { points, .. } => assert!(points.iter().all(|p| ok(p.0, p.1)), "{op:?}"),
                Op::Rect {
                    x: rx,
                    y: ry,
                    w: rw,
                    h: rh,
                    ..
                } => {
                    assert!(ok(*rx, *ry) && ok(rx + rw, ry + rh), "{op:?}")
                }
                Op::Text { x: tx, y: ty, .. } => assert!(ok(*tx, *ty), "{op:?}"),
            }
        }
    }

    #[test]
    fn the_scale_has_round_steps_and_holds_the_values() {
        assert_eq!(nice_scale(0.0, 100.0), (0.0, 25.0, 4));
        assert_eq!(nice_scale(17.0, 24.1), (16.0, 2.0, 5));
        let (b, s, n) = nice_scale(-1500.0, 3000.0);
        assert!(
            b <= -1500.0 && b + s * n as f64 >= 3000.0 && (3..=6).contains(&n),
            "{b} {s} {n}"
        );
        // All the values equal: the scale still has a height.
        let (b, s, n) = nice_scale(5.0, 5.0);
        assert!(b <= 5.0 && b + s * n as f64 >= 5.0 && s > 0.0);
        assert_eq!(tick_text(2.5, 0.5, true), "2,5");
        assert_eq!(tick_text(20.0, 2.0, true), "20");
        assert_eq!(tick_text(0.25, 0.25, false), "0.25");
    }

    #[test]
    fn a_line_chart_has_one_line_for_each_series_inside_the_box() {
        let t = table(3, 24, None);
        let ops = draw(&t, ReportChartKind::Line, 36.0, 100.0, 770.0, 190.0, true);
        inside(&ops, 36.0, 100.0, 770.0, 190.0);
        let lines: Vec<_> = ops
            .iter()
            .filter(|o| matches!(o, Op::Line { width, .. } if *width > 1.0))
            .collect();
        assert_eq!(lines.len(), 3);
        assert!(
            matches!(lines[0], Op::Line { points, color, .. } if points.len() == 24 && *color == SERIES_COLORS[0])
        );
        // The legend names every tag; the first interval has its label.
        for name in ["tag0", "tag1", "tag2", "00:00"] {
            assert!(
                ops.iter()
                    .any(|o| matches!(o, Op::Text { text, .. } if text == name)),
                "{name}"
            );
        }
    }

    #[test]
    fn an_interval_without_a_value_breaks_the_line() {
        let t = table(1, 10, Some(4));
        let ops = draw(&t, ReportChartKind::Line, 0.0, 0.0, 500.0, 180.0, false);
        let lengths: Vec<usize> = ops
            .iter()
            .filter_map(|o| match o {
                Op::Line { points, width, .. } if *width > 1.0 => Some(points.len()),
                _ => None,
            })
            .collect();
        assert_eq!(lengths, [4, 5]);
    }

    #[test]
    fn the_bars_start_from_zero_and_stay_in_their_slot() {
        let t = table(2, 7, None);
        let ops = draw(&t, ReportChartKind::Bars, 0.0, 0.0, 500.0, 180.0, false);
        inside(&ops, 0.0, 0.0, 500.0, 180.0);
        let bars: Vec<(f64, f64, f64)> = ops
            .iter()
            .filter_map(|o| match o {
                Op::Rect { x, y, h, w, .. } if *w > 8.5 || *h > 6.5 => Some((*x, *y, *h)),
                _ => None,
            })
            .collect();
        assert_eq!(bars.len(), 14);
        // All the bars stand on the same line: the zero of the scale.
        assert!(
            bars.iter().all(|b| (b.1 - bars[0].1).abs() < 1e-6),
            "{bars:?}"
        );
        assert!(ops
            .iter()
            .any(|o| matches!(o, Op::Text { text, .. } if text == "0")));
    }

    #[test]
    fn a_chart_with_more_than_eight_tags_is_cut_in_more_charts() {
        let parts = split(&table(19, 3, None));
        assert_eq!(
            parts
                .iter()
                .map(|p| p.colonne.len() - 1)
                .collect::<Vec<_>>(),
            [8, 8, 3]
        );
        assert_eq!(parts[2].colonne, ["From", "tag16", "tag17", "tag18"]);
        assert_eq!(
            parts[2].righe[1][1],
            Cella::Numero(10.0 + 16.0 * 5.0 + 1.0, 1)
        );
        assert_eq!(split(&table(8, 3, None)).len(), 1);
    }

    /// The labels of a real report have the date: in one day only the time
    /// stays, and no label starts before the left edge of the box.
    #[test]
    fn the_labels_drop_the_date_inside_one_day_and_stay_in_the_box() {
        let mut t = table(1, 480, None);
        for (i, r) in t.righe.iter_mut().enumerate() {
            r[0] = Cella::Testo(format!("15/12/2026 {:02}:{:02}", 12 + i / 60, i % 60));
        }
        let ops = draw(&t, ReportChartKind::Line, 36.0, 0.0, 770.0, 200.0, false);
        let labels: Vec<(&str, f64)> = ops
            .iter()
            .filter_map(|o| match o {
                Op::Text {
                    text,
                    x,
                    align: Align::Center,
                    ..
                } => Some((text.as_str(), *x)),
                _ => None,
            })
            .collect();
        assert_eq!(labels[0].0, "12:00");
        assert!(labels
            .iter()
            .all(|(s, x)| x - s.len() as f64 * LABEL_PT * CHAR_EM / 2.0 >= 36.0 - 0.01));
        // The labels do not overlap.
        for w in labels.windows(2) {
            assert!(w[1].1 - w[0].1 >= 5.0 * LABEL_PT * CHAR_EM, "{w:?}");
        }
        // Over two days the date stays.
        t.righe[479][0] = Cella::Testo("16/12/2026 00:00".into());
        let ops = draw(&t, ReportChartKind::Line, 36.0, 0.0, 770.0, 200.0, false);
        assert!(ops
            .iter()
            .any(|o| matches!(o, Op::Text { text, .. } if text == "15/12/2026 12:00")));
    }

    #[test]
    fn an_empty_chart_draws_its_scale_and_nothing_else() {
        let ops = draw(
            &table(2, 0, None),
            ReportChartKind::Line,
            0.0,
            0.0,
            400.0,
            150.0,
            false,
        );
        assert!(!ops.is_empty());
        assert!(!ops
            .iter()
            .any(|o| matches!(o, Op::Line { width, .. } if *width > 1.0)));
    }
}
