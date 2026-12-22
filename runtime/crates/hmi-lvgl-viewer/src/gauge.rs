//! The gauge of the panel, drawn as the web draws it (phase 1 of
//! `docs/archive/2026-12-12-revisione-gauge.md`, 13-12-2026).
//!
//! Before, the panel used an `lv_meter`: it rounded the scale, the value, the
//! zones and the setpoint to integers (a 49–51 Hz gauge moved only on 49, 50
//! or 51), drew on a square of side `min(w, h)`, ignored `show_value`, the
//! ticks of the thresholds and `bg_color`, and drew the zones at full opacity.
//!
//! Now the positions come from the layout shared with the web
//! (`hmi_core::gauge_layout`, twin of `gauge/gaugeLayout.ts`, cases in
//! `tests/fixtures/gauge-layout.json`). Here only the drawing: the shapes in a
//! tiny-skia pixmap, the texts as [`Testo`] that `lvgl_render` writes with LVGL
//! labels, as for the bar chart (`barre.rs`). Phase 2 adds the drawing fields
//! (in the layout) and the needle that moves (`GaugeVivo` in `lvgl_render`).

use hmi_core::gauge_layout as gl;
use resvg::tiny_skia::{FillRule, LineCap, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform};

use crate::lvgl_render::parse_hex_color;
use crate::trend::{Orizz, Rgb, Testo, Vert};

/// The gauge of the project without its live values: the value and the
/// setpoint go in at each drawing.
#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub input: gl::Input,
    /// `bg_color`: a rectangle with corners of 4 px under the gauge, as
    /// `bgLayer` on the web. `None`: transparent.
    pub sfondo: Option<Rgb>,
    /// The px of canvas around the box of the object (`margin`): the shapes
    /// that go out of the box are drawn, as the SVG of the web does not cut
    /// them. The pixmap is `w + 2·margin` × `h + 2·margin`.
    pub margin: f32,
}

fn paint(c: Rgb, alfa: f32) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8(c.0, c.1, c.2, (alfa.clamp(0.0, 1.0) * 255.0).round() as u8);
    p.anti_alias = true;
    p
}

fn cap(c: gl::Cap) -> LineCap {
    match c {
        gl::Cap::Round => LineCap::Round,
        gl::Cap::Butt => LineCap::Butt,
    }
}

/// A point of a circle at an angle in degrees from north, clockwise.
fn punto(cx: f64, cy: f64, r: f64, a: f64) -> (f32, f32) {
    let rad = a.to_radians();
    ((cx + r * rad.sin()) as f32, (cy - r * rad.cos()) as f32)
}

/// An arc as cubic Bézier curves, each at most 45°: the error is less than
/// 0.01 % of the radius.
fn arco(pb: &mut PathBuilder, cx: f64, cy: f64, r: f64, start: f64, end: f64) {
    let n = ((end - start) / 45.0).ceil().max(1.0) as usize;
    let passo = (end - start) / n as f64;
    let k = 4.0 / 3.0 * (passo.to_radians() / 4.0).tan() * r;
    let (x0, y0) = punto(cx, cy, r, start);
    pb.move_to(x0, y0);
    for s in 0..n {
        let a0 = start + passo * s as f64;
        let a1 = a0 + passo;
        let (x0, y0) = punto(cx, cy, r, a0);
        let (x3, y3) = punto(cx, cy, r, a1);
        // The tangent of a clockwise arc at the angle a is (cos a, sin a).
        let (t0x, t0y) = (a0.to_radians().cos() * k, a0.to_radians().sin() * k);
        let (t1x, t1y) = (a1.to_radians().cos() * k, a1.to_radians().sin() * k);
        pb.cubic_to(
            x0 + t0x as f32,
            y0 + t0y as f32,
            x3 - t1x as f32,
            y3 - t1y as f32,
            x3,
            y3,
        );
    }
}

fn tratto(
    px: &mut Pixmap,
    pb: PathBuilder,
    c: Rgb,
    alfa: f32,
    larghezza: f64,
    estremi: gl::Cap,
    t: Transform,
) {
    let st = Stroke {
        width: larghezza as f32,
        line_cap: cap(estremi),
        ..Default::default()
    };
    if let Some(p) = pb.finish() {
        px.stroke_path(&p, &paint(c, alfa), &st, t, None);
    }
}

fn riempi(px: &mut Pixmap, pb: PathBuilder, c: Rgb, t: Transform) {
    if let Some(p) = pb.finish() {
        px.fill_path(&p, &paint(c, 1.0), FillRule::Winding, t, None);
    }
}

/// A rectangle with corners of radius `r`, as an SVG `<rect rx>`.
fn rettangolo(x: f32, y: f32, w: f32, h: f32, r: f32) -> PathBuilder {
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.quad_to(x + w, y, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.quad_to(x + w, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.quad_to(x, y + h, x, y + h - r);
    pb.line_to(x, y + r);
    pb.quad_to(x, y, x + r, y);
    pb.close();
    pb
}

/// The background with corners of 4 px, as `bgLayer(…, 4)` on the web.
fn sfondo(px: &mut Pixmap, w: f32, h: f32, c: Rgb, t: Transform) {
    let r = 4.0f32.min(w / 2.0).min(h / 2.0);
    let pb = rettangolo(0.0, 0.0, w, h, r);
    if r <= 0.0 {
        if let Some(rc) = Rect::from_xywh(0.0, 0.0, w, h) {
            px.fill_rect(rc, &paint(c, 1.0), t, None);
        }
        return;
    }
    riempi(px, pb, c, t);
}

/// A text of the layout as an LVGL label. The layout gives the baseline; the
/// label hangs from the bottom of its line, which is the descent of the font
/// (0.236 of the size for DejaVu) under the baseline.
fn testo(t: &gl::Text, m: f32) -> Option<Testo> {
    Some(Testo {
        x: t.x as f32 + m,
        y: (t.y + t.size * 0.236) as f32 + m,
        testo: t.text.clone(),
        colore: parse_hex_color(&t.color)?,
        px: t.size.round().clamp(6.0, 200.0) as u16,
        orizz: match t.anchor {
            gl::Anchor::Start => Orizz::Sx,
            gl::Anchor::Middle => Orizz::Centro,
            gl::Anchor::End => Orizz::Dx,
        },
        vert: Vert::Basso,
        angolo: 0.0,
        grassetto: t.bold,
    })
}

/// The live values of one drawing.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LiveValues {
    pub value: Option<f64>,
    pub setpoint: Option<f64>,
    /// Where the needle is while it moves to `value`; `None`: at `value`.
    pub needle: Option<f64>,
}

/// The width in px of a text at a size in px.
pub type Measure<'a> = &'a dyn Fn(&str, f64) -> f64;

/// The layout with these live values.
pub fn disposizione(cfg: &Config, v: LiveValues, measure: Measure) -> gl::Layout {
    let mut i = cfg.input.clone();
    i.value = v.value.filter(|x| x.is_finite());
    i.setpoint = v.setpoint.filter(|x| x.is_finite());
    i.needle_value = v.needle.filter(|x| x.is_finite());
    gl::layout(&i, measure)
}

/// The px that the shapes of the gauge go out of its box, at most, for any
/// value: the panel makes its canvas larger by this on each side. It looks
/// at the layouts of nine values in the scale, one over and one under it.
pub fn margin(input: &gl::Input, measure: Measure) -> f32 {
    let (min, max) = (input.min, input.max);
    let span = if (max - min).is_finite() && max != min {
        max - min
    } else {
        1.0
    };
    let mut values: Vec<f64> = (0..=8).map(|k| min + span * k as f64 / 8.0).collect();
    values.push(max + span.abs() + 1.0);
    values.push(min - span.abs() - 1.0);
    let (mut x0, mut y0, mut x1, mut y1) = (0.0f64, 0.0f64, input.w, input.h);
    let mut add = |x: f64, y: f64, half: f64| {
        x0 = x0.min(x - half);
        y0 = y0.min(y - half);
        x1 = x1.max(x + half);
        y1 = y1.max(y + half);
    };
    for v in values {
        let mut i = input.clone();
        i.value = Some(v);
        i.setpoint = Some(min + span / 2.0);
        for s in gl::layout(&i, measure).shapes {
            match s {
                gl::Shape::Arc {
                    cx,
                    cy,
                    r,
                    start,
                    end,
                    width,
                    ..
                } => {
                    // The ends and a point every 5°: the box of the arc.
                    let n = ((end - start) / 5.0).ceil().max(1.0) as usize;
                    for k in 0..=n {
                        let a = start + (end - start) * k as f64 / n as f64;
                        let (x, y) = punto(cx, cy, r, a);
                        add(x as f64, y as f64, width / 2.0);
                    }
                }
                gl::Shape::Line {
                    x1: a,
                    y1: b,
                    x2: c,
                    y2: d,
                    width,
                    ..
                } => {
                    add(a, b, width / 2.0);
                    add(c, d, width / 2.0);
                }
                gl::Shape::Circle { cx, cy, r, .. } => add(cx, cy, r),
                gl::Shape::Polygon { points, .. } => {
                    for p in points.chunks_exact(2) {
                        add(p[0], p[1], 0.0);
                    }
                }
                gl::Shape::Rect {
                    x,
                    y,
                    w,
                    h,
                    stroke_width,
                    ..
                } => {
                    add(x, y, stroke_width / 2.0);
                    add(x + w, y + h, stroke_width / 2.0);
                }
            }
        }
    }
    let out = (-x0).max(-y0).max(x1 - input.w).max(y1 - input.h);
    // One px more for the anti-aliasing; never more than 200.
    (out.max(0.0) + 1.0).ceil().min(200.0) as f32
}

/// Draws the gauge in `px` (the size of the object and `margin` px on each
/// side) and gives the texts to write, relative to the corner of `px`. A
/// colour that is not `#rrggbb` is not drawn.
pub fn disegna(cfg: &Config, v: LiveValues, measure: Measure, px: &mut Pixmap) -> Vec<Testo> {
    px.fill(resvg::tiny_skia::Color::TRANSPARENT);
    let m = cfg.margin;
    let t = Transform::from_translate(m, m);
    if let Some(c) = cfg.sfondo {
        sfondo(px, cfg.input.w as f32, cfg.input.h as f32, c, t);
    }
    let d = disposizione(cfg, v, measure);
    for s in &d.shapes {
        match s {
            gl::Shape::Arc {
                cx,
                cy,
                r,
                start,
                end,
                width,
                color,
                opacity,
                cap,
                ..
            } => {
                let Some(c) = parse_hex_color(color) else {
                    continue;
                };
                let mut pb = PathBuilder::new();
                arco(&mut pb, *cx, *cy, *r, *start, *end);
                tratto(px, pb, c, *opacity as f32, *width, *cap, t);
            }
            gl::Shape::Line {
                x1,
                y1,
                x2,
                y2,
                width,
                color,
                cap,
                ..
            } => {
                let Some(c) = parse_hex_color(color) else {
                    continue;
                };
                let mut pb = PathBuilder::new();
                pb.move_to(*x1 as f32, *y1 as f32);
                pb.line_to(*x2 as f32, *y2 as f32);
                tratto(px, pb, c, 1.0, *width, *cap, t);
            }
            gl::Shape::Circle {
                cx, cy, r, color, ..
            } => {
                let Some(c) = parse_hex_color(color) else {
                    continue;
                };
                if let Some(p) = PathBuilder::from_circle(*cx as f32, *cy as f32, *r as f32) {
                    px.fill_path(&p, &paint(c, 1.0), FillRule::Winding, t, None);
                }
            }
            gl::Shape::Polygon { points, color, .. } => {
                let Some(c) = parse_hex_color(color) else {
                    continue;
                };
                let mut pb = PathBuilder::new();
                for (k, p) in points.chunks_exact(2).enumerate() {
                    if k == 0 {
                        pb.move_to(p[0] as f32, p[1] as f32);
                    } else {
                        pb.line_to(p[0] as f32, p[1] as f32);
                    }
                }
                pb.close();
                riempi(px, pb, c, t);
            }
            gl::Shape::Rect {
                x,
                y,
                w,
                h,
                rx,
                color,
                stroke,
                stroke_width,
                ..
            } => {
                // The fill, then the border over it, half in and half out of
                // the edge, as SVG does.
                let (x, y, w, h) = (*x as f32, *y as f32, *w as f32, *h as f32);
                let r = (*rx as f32).min(w / 2.0).min(h / 2.0).max(0.0);
                let Some(p) = rettangolo(x, y, w, h, r).finish() else {
                    continue;
                };
                if let Some(c) = parse_hex_color(color) {
                    px.fill_path(&p, &paint(c, 1.0), FillRule::Winding, t, None);
                }
                if let Some(c) = parse_hex_color(stroke).filter(|_| *stroke_width > 0.0) {
                    let st = Stroke {
                        width: *stroke_width as f32,
                        ..Default::default()
                    };
                    px.stroke_path(&p, &paint(c, 1.0), &st, t, None);
                }
            }
        }
    }
    d.texts.iter().filter_map(|x| testo(x, m)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const EST: Measure = &hmi_core::bar_layout::estimate_width;

    fn vv(value: Option<f64>, setpoint: Option<f64>) -> LiveValues {
        LiveValues {
            value,
            setpoint,
            needle: None,
        }
    }

    fn cfg() -> Config {
        Config {
            input: gl::Input {
                w: 160.0,
                h: 140.0,
                min: 0.0,
                max: 100.0,
                needle_color: "#e2e8f0".into(),
                value_color: "#e2e8f0".into(),
                unit: Some("bar".into()),
                ..Default::default()
            },
            sfondo: None,
            margin: 0.0,
        }
    }

    fn colore(px: &Pixmap, x: f32, y: f32) -> (u8, u8, u8, u8) {
        let p = px
            .pixel(x.round() as u32, y.round() as u32)
            .unwrap()
            .demultiply();
        (p.red(), p.green(), p.blue(), p.alpha())
    }

    #[test]
    fn the_arcs_and_the_needle_are_where_the_layout_says() {
        let c = cfg();
        let mut px = Pixmap::new(160, 140).unwrap();
        let t = disegna(&c, vv(Some(50.3), None), EST, &mut px);
        let d = disposizione(&c, vv(Some(50.3), None), EST);
        // The value arc at the top of the circle (0°), in the colour of the fill.
        let (x, y) = punto(d.cx, d.cy, d.r, 0.0);
        assert_eq!(colore(&px, x, y), (0x22, 0xc5, 0x5e, 255));
        // The track after the value (90°, right).
        let (x, y) = punto(d.cx, d.cy, d.r, 90.0);
        assert_eq!(colore(&px, x, y), (0x33, 0x41, 0x55, 255));
        // The needle at 0.5 of its length, a bit after north: 50.3 is not 50.
        let a = -135.0 + 0.503 * 270.0;
        let (x, y) = punto(d.cx, d.cy, d.r * 0.5, a);
        assert_eq!(colore(&px, x, y), (0xe2, 0xe8, 0xf0, 255));
        assert!(t.iter().any(|x| x.testo == "50.3" && x.grassetto));
        assert!(t.iter().any(|x| x.testo == "bar" && !x.grassetto));
        assert!(t.iter().any(|x| x.testo == "0") && t.iter().any(|x| x.testo == "100"));
    }

    #[test]
    fn a_value_not_known_has_no_needle_and_a_question_mark() {
        let c = cfg();
        let mut px = Pixmap::new(160, 140).unwrap();
        let t = disegna(&c, vv(None, None), EST, &mut px);
        let d = disposizione(&c, vv(None, None), EST);
        let (x, y) = punto(d.cx, d.cy, d.r * 0.5, -135.0);
        assert_eq!(colore(&px, x, y).3, 0, "no needle at the start");
        let (x, y) = punto(d.cx, d.cy, d.r, 0.0);
        assert_eq!(colore(&px, x, y), (0x33, 0x41, 0x55, 255), "only the track");
        assert!(t.iter().any(|x| x.testo == "?"));
        assert_eq!(
            disegna(
                &c,
                vv(Some(f64::NAN), None),
                EST,
                &mut Pixmap::new(160, 140).unwrap()
            ),
            t
        );
    }

    #[test]
    fn show_value_false_has_no_value_and_no_unit() {
        let mut c = cfg();
        c.input.show_value = Some(false);
        let t = disegna(
            &c,
            vv(Some(20.0), None),
            EST,
            &mut Pixmap::new(160, 140).unwrap(),
        );
        assert!(!t.iter().any(|x| x.testo == "20.0" || x.testo == "bar"));
    }

    #[test]
    fn the_zones_are_at_0_55_and_the_background_is_drawn() {
        let mut c = cfg();
        c.input.zones = vec![gl::Zone {
            from: 60.0,
            to: 100.0,
            color: "#ef4444".into(),
        }];
        c.sfondo = Some((0x0f, 0x17, 0x2a));
        let mut px = Pixmap::new(160, 140).unwrap();
        disegna(&c, vv(Some(10.0), None), EST, &mut px);
        let d = disposizione(&c, vv(Some(10.0), None), EST);
        // Over the track #334155, the red at 0.55.
        let (x, y) = punto(d.cx, d.cy, d.r, 100.0);
        let p = colore(&px, x, y);
        let atteso = |a: u8, b: u8| (a as f32 * 0.45 + b as f32 * 0.55).round() as i32;
        assert!((p.0 as i32 - atteso(0x33, 0xef)).abs() <= 2, "{p:?}");
        assert!((p.1 as i32 - atteso(0x41, 0x44)).abs() <= 2, "{p:?}");
        // The background in a corner.
        assert_eq!(colore(&px, 6.0, 6.0), (0x0f, 0x17, 0x2a, 255));
    }

    #[test]
    fn the_thresholds_colour_the_arc_and_have_their_ticks() {
        let mut c = cfg();
        c.input.warn_high = Some(70.0);
        c.input.alarm_high = Some(90.0);
        let mut px = Pixmap::new(160, 140).unwrap();
        disegna(&c, vv(Some(95.0), None), EST, &mut px);
        let d = disposizione(&c, vv(Some(95.0), None), EST);
        let (x, y) = punto(d.cx, d.cy, d.r, 0.0);
        assert_eq!(colore(&px, x, y), (0xef, 0x44, 0x44, 255));
        assert!(
            d.shapes
                .iter()
                .filter(|s| s.role() == gl::ShapeRole::Threshold)
                .count()
                == 2
        );
    }
    #[test]
    fn the_drawing_fields_change_the_pixels() {
        let mut c = cfg();
        c.input.track_thickness = Some(20.0);
        c.input.track_cap = Some(hmi_core::gauge_style::CapName::Flat);
        c.input.track_color = Some("#1e293b".into());
        c.input.dial_color = Some("#0b1220".into());
        c.input.needle_shape = Some(hmi_core::gauge_style::NeedleShape::None);
        c.input.hub_size = Some(0.0);
        let mut px = Pixmap::new(160, 140).unwrap();
        disegna(&c, vv(Some(10.0), None), EST, &mut px);
        let d = disposizione(&c, vv(Some(10.0), None), EST);
        // The track is 20 px wide: 8 px out of the radius it is still there.
        let (x, y) = punto(d.cx, d.cy, d.r + 8.0, 90.0);
        assert_eq!(colore(&px, x, y), (0x1e, 0x29, 0x3b, 255));
        // No needle and no hub: the centre is the dial.
        assert_eq!(
            colore(&px, d.cx as f32, d.cy as f32),
            (0x0b, 0x12, 0x20, 255)
        );
    }

    #[test]
    fn the_needle_on_its_way_is_drawn_where_it_is() {
        let c = cfg();
        let mut px = Pixmap::new(160, 140).unwrap();
        let v = LiveValues {
            value: Some(80.0),
            setpoint: None,
            needle: Some(30.0),
        };
        let t = disegna(&c, v, EST, &mut px);
        let d = disposizione(&c, v, EST);
        let (x, y) = punto(d.cx, d.cy, d.r * 0.5, -135.0 + 0.3 * 270.0);
        assert_eq!(colore(&px, x, y), (0xe2, 0xe8, 0xf0, 255));
        assert!(t.iter().any(|x| x.testo == "80.0"));
    }

    #[test]
    fn the_margin_holds_what_goes_out_of_the_box() {
        // The classic geometry of 160×140: a value over the scale puts its
        // mark a little under the box.
        let c = cfg();
        let m = margin(&c.input, EST);
        assert!((2.0..10.0).contains(&m), "{m}");
        // A dial of 220×190: its disc goes 23 px under the box.
        let mut big = cfg();
        big.input.w = 220.0;
        big.input.h = 190.0;
        big.input.dial_color = Some("#1e293b".into());
        big.input.bezel_color = Some("#64748b".into());
        big.input.bezel_width = Some(3.0);
        let m2 = margin(&big.input, EST);
        assert!((25.0..40.0).contains(&m2), "{m2}");
        // Drawn with its margin, the bottom of the bezel is in the pixmap.
        big.margin = m2;
        let side = |v: f64| (v + 2.0 * m2 as f64) as u32;
        let mut px = Pixmap::new(side(220.0), side(190.0)).unwrap();
        disegna(&big, vv(Some(10.0), None), EST, &mut px);
        let d = disposizione(&big, vv(Some(10.0), None), EST);
        let bottom = d.cy + d.r + 5.0 + 4.0 + 1.5;
        assert_eq!(
            colore(&px, d.cx as f32 + m2, bottom as f32 + m2),
            (0x64, 0x74, 0x8b, 255)
        );
    }

    #[test]
    fn the_instrument_draws_its_window() {
        let mut c = cfg();
        c.input.style = Some("instrument".into());
        c.input.w = 200.0;
        c.input.h = 200.0;
        c.input.max = 120.0;
        c.input.warn_high = Some(70.0);
        c.input.unit = Some("bar".into());
        c.input.dark_page = Some(true);
        let d = disposizione(&c, vv(Some(78.0), None), EST);
        let Some(gl::Shape::Rect { x, y, h, .. }) =
            d.shapes.iter().find(|s| s.role() == gl::ShapeRole::Window)
        else {
            panic!("no window");
        };
        let mut px = Pixmap::new(200, 200).unwrap();
        disegna(&c, vv(Some(78.0), None), EST, &mut px);
        // The border on the left side is the yellow of the threshold.
        let (r, g, b, _) = colore(&px, *x as f32 - 0.5, (*y + *h / 2.0) as f32);
        assert!(r > 180 && g > 140 && b < 60, "{r} {g} {b}");
    }

    #[test]
    fn the_isa_box_is_empty_in_warning_and_full_in_alarm() {
        let mut c = cfg();
        c.input.style = Some("isa".into());
        c.input.w = 170.0;
        c.input.h = 140.0;
        c.input.warn_high = Some(70.0);
        c.input.alarm_high = Some(90.0);
        c.input.dark_page = Some(true);
        let draw = |value: f64| {
            let d = disposizione(&c, vv(Some(value), None), EST);
            let Some(gl::Shape::Rect { x, y, w, h, .. }) = d
                .shapes
                .iter()
                .find(|s| s.role() == gl::ShapeRole::Window)
                .cloned()
            else {
                panic!("no box");
            };
            let mut px = Pixmap::new(170, 140).unwrap();
            disegna(&c, vv(Some(value), None), EST, &mut px);
            let mid = (y + h / 2.0) as f32;
            (
                colore(&px, x as f32 - 0.5, mid),
                colore(&px, (x + w / 2.0) as f32, mid),
            )
        };
        // Warning: a yellow border, nothing inside («none» is not drawn).
        let (border, inside) = draw(78.0);
        assert!(
            border.0 > 180 && border.1 > 140 && border.2 < 60,
            "{border:?}"
        );
        assert_eq!(inside.3, 0, "{inside:?}");
        // Alarm: full red.
        let (_, inside) = draw(95.0);
        assert_eq!(inside, (0xef, 0x44, 0x44, 255));
    }
}
