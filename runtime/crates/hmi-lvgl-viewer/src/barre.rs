//! Il grafico a barre del pannello, disegnato come lo disegna il web
//! (30-09-2026, Fase 3 del piano `docs/archive/2026-09-30-predefiniti-espliciti.md`).
//!
//! Fino a quel giorno era una `lv_bar` per serie: solo verticale (l'orizzontale
//! non si disegnava affatto), niente impilato, niente tacche, soglie, legenda,
//! niente assi, e l'aspetto del tema. Qui si porta `SvgCanvas.tsx` (ramo
//! `bar_chart`) passo per passo: stessi margini, stesse scale (Q28: per serie
//! quando affiancate, condivisa quando impilate), stessi colori. Le forme vanno
//! in un pixmap tiny-skia, i testi escono come [`Testo`] e li scrive
//! `lvgl_render` con etichette LVGL — stesso schema di `trend.rs`.
//!
//! Since phase B1 of the trend and bar chart plan (12-12-2026) the positions
//! come from the layout shared with the web (`hmi_core::bar_layout`, twin of
//! `barChart/barLayout.ts`, cases in `tests/fixtures/bar-layout.json`). Here
//! only the drawing: shapes in the pixmap, texts as [`Testo`]. Since phase B2
//! the layout gets the width of the texts from `lvgl_render` (the font of the
//! panel), so that no text is cut. Since phase B3 the layout gives the
//! shared round scale and the grid (style, width, minor lines); here the
//! grid colour (`grid_color`) and the colour of the tick numbers
//! (`axis_color`). Since phase B5 the legend has a position, an order, the
//! columns and the values; a hidden series (a tap on its entry) has a grey
//! entry. Since phase B6 a bar whose value is not known (Bad, never received,
//! older than `stale_after_s`) is grey and dashed, with «?»; a negative value
//! takes `negative_color`; `bar_track` draws the track of each bar.

use resvg::tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Rect, Stroke, StrokeDash, Transform};

use crate::trend::{Orizz, Rgb, Testo, Vert, TAVOLOZZA};
use hmi_core::bar_layout as bl;

#[derive(Debug, Clone, PartialEq)]
pub struct Serie {
    pub etichetta: String,
    pub colore: Option<Rgb>,
    /// `negative_color` (phase B6): absent, `colore`.
    pub colore_negativo: Option<Rgb>,
    pub min: Option<f64>,
    pub max: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub w: u32,
    pub h: u32,
    pub serie: Vec<Serie>,
    pub orizzontale: bool,
    pub impilato: bool,
    pub gap: f64,
    pub valori: bool,
    pub etichette: bool,
    pub soglie: bool,
    pub legenda: bool,
    /// `bar_ticks`; absent: none with the scale per series, from the length
    /// of the axis with the shared scale (phase B3).
    pub tacche: Option<u32>,
    /// `bar_scale: shared` (phase B3).
    pub shared_scale: bool,
    /// The grid (phase B3): `grid_style`, `grid_line_width`,
    /// `grid_major_every`, `zero_line`.
    pub grid_style: bl::GridStyle,
    pub grid_width: Option<f64>,
    pub grid_major_every: Option<f64>,
    pub zero_line: bool,
    /// `axis_color`: the numbers of the ticks. `grid_color`: the grid.
    pub axis_color: Rgb,
    pub grid_color: Rgb,
    pub decimali: usize,
    pub unita: String,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub warn_low: Option<f64>,
    pub warn_high: Option<f64>,
    pub alarm_low: Option<f64>,
    pub alarm_high: Option<f64>,
    pub sfondo: Rgb,
    pub titolo_y: Option<String>,
    /// Il corpo del testo del grafico (21-10-2026). Un campo solo, scelta del
    /// maintainer: valori, etichette e titolo dell'asse lo usano tale e quale,
    /// tacche e legenda passano da `corpo_secondario` (un punto meno). Col 10
    /// di prima escono i 10 e i 9 di prima.
    pub corpo: u16,
    /// Phase B4: `bar_label_angle` (45 or 90; other values are 0) and
    /// `bar_values_vertical`. Vertical charts only.
    pub angolo_nomi: Option<f64>,
    pub valori_verticali: bool,
    /// Phase B5: `bar_legend_position`, `bar_legend_order`,
    /// `bar_legend_columns`, `bar_legend_values`.
    pub legend_position: Option<bl::LegendPosition>,
    pub legend_order: Option<bl::LegendOrder>,
    pub legend_columns: Option<f64>,
    pub legend_values: bool,
    /// The series hidden with a tap on the legend (phase B5): state of the
    /// panel, not of the project.
    pub hidden: Vec<usize>,
    /// Phase B6: `bar_sort` and `bar_track`, side by side only.
    pub sort: Option<bl::BarSort>,
    pub track: bool,
    /// Phase B6: the quality of each bar. `segno_bad`: Bad and never received
    /// count (not with `bad_value_style: "none"`); `stale_after_s`: a value
    /// older than this counts too.
    pub segno_bad: bool,
    pub stale_after_s: Option<f64>,
    /// The series whose value is not known now: state of the panel, written
    /// by `lvgl_render` at each frame.
    pub bad: Vec<usize>,
    /// N3: the corner radius of the box (`corner_radius`, absent = 4).
    pub raggio: f32,
}

const BORDO: Rgb = (0x33, 0x41, 0x55);

/// N3: the (outer, inner) radii of the box. The inner fill sits 1 px inside
/// the border, so its radius is 1 px smaller (`rx` of the web rect with its
/// 1 px stroke). `None` = 4 and 3, as before.
pub fn raggi(corner_radius: Option<f64>) -> (f32, f32) {
    let r = corner_radius.map(|r| r as f32).unwrap_or(4.0).max(0.0);
    (r, (r - 1.0).max(0.0))
}
const ETICHETTA: Rgb = (0x94, 0xa3, 0xb8);
const VALORE: Rgb = (0xe2, 0xe8, 0xf0);
const SU_BARRA: Rgb = (0x0f, 0x17, 0x2a);
const AVVISO: Rgb = (0xf5, 0x9e, 0x0b);
const ALLARME: Rgb = (0xef, 0x44, 0x44);
/// A hidden series (phase B5): its swatch and its texts in the legend. The
/// web has the same (`BAR_COLORS.hiddenSwatch`, `hiddenText`).
const NASCOSTA_CAMPIONE: Rgb = (0x33, 0x41, 0x55);
const NASCOSTA_TESTO: Rgb = (0x47, 0x55, 0x69);
/// A value not known (phase B6): the fill of the bar (at `BINARIO_ALFA`),
/// its dashed border and «?». The web has the same (`BAR_COLORS.unknown*`).
const IGNOTO_RIEMPIMENTO: Rgb = (0x64, 0x74, 0x8b);
const IGNOTO_BORDO: Rgb = (0x94, 0xa3, 0xb8);
const IGNOTO_TESTO: Rgb = (0x94, 0xa3, 0xb8);
/// The track of a bar (`bar_track`, phase B6): the colour of the series at
/// this opacity (`BAR_TRACK_OPACITY` on the web).
const BINARIO_ALFA: f32 = 0.15;

/// The inks of the texts on the background of the chart (N2 of the project
/// object style): on a dark background the constants above, on a light one a
/// dark counterpart. The text on a bar (`SU_BARRA`) does not change. Twin of
/// `barInks` in `editor/src/canvas/chartInks.ts`. The tick numbers take
/// `Config::axis_color`, which `lvgl_render` chooses with the same rule.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Inchiostri {
    pub valore: Rgb,
    pub etichetta: Rgb,
    pub tacca_predefinita: Rgb,
    pub nascosta_testo: Rgb,
    pub nascosta_campione: Rgb,
    pub ignoto_testo: Rgb,
}

pub(crate) fn inchiostri(chiaro: bool) -> Inchiostri {
    if chiaro {
        Inchiostri {
            valore: (0x0f, 0x17, 0x2a),
            etichetta: (0x47, 0x55, 0x69),
            tacca_predefinita: (0x47, 0x55, 0x69),
            nascosta_testo: (0x94, 0xa3, 0xb8),
            nascosta_campione: (0xcb, 0xd5, 0xe1),
            ignoto_testo: (0x47, 0x55, 0x69),
        }
    } else {
        Inchiostri {
            valore: VALORE,
            etichetta: ETICHETTA,
            tacca_predefinita: (0x64, 0x74, 0x8b),
            nascosta_testo: NASCOSTA_TESTO,
            nascosta_campione: NASCOSTA_CAMPIONE,
            ignoto_testo: IGNOTO_TESTO,
        }
    }
}

fn paint(c: Rgb, a: f32) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8(c.0, c.1, c.2, (a * 255.0).round() as u8);
    p.anti_alias = true;
    p
}

fn rett(px: &mut Pixmap, x: f64, y: f64, w: f64, h: f64, c: Rgb, raggio: f32) {
    rett_alfa(px, x, y, w, h, c, raggio, 1.0);
}

/// A rectangle with rounded corners, `alfa` its opacity.
#[allow(clippy::too_many_arguments)]
fn rett_alfa(px: &mut Pixmap, x: f64, y: f64, w: f64, h: f64, c: Rgb, raggio: f32, alfa: f32) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    if raggio <= 0.0 {
        if let Some(r) = Rect::from_xywh(x as f32, y as f32, w as f32, h as f32) {
            px.fill_rect(r, &paint(c, alfa), Transform::identity(), None);
        }
        return;
    }
    let (x, y, w, h) = (x as f32, y as f32, w as f32, h as f32);
    let r = raggio.min(w / 2.0).min(h / 2.0);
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
    if let Some(p) = pb.finish() {
        px.fill_path(
            &p,
            &paint(c, alfa),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
}

/// The dashed border of a bar not known (phase B6), inside its box: 1 px,
/// 4 on and 3 off, as on the web.
fn bordo_tratteggiato(px: &mut Pixmap, r: &bl::Rect, c: Rgb) {
    let (x, y) = (r.x as f32 + 0.5, r.y as f32 + 0.5);
    let (w, h) = ((r.w as f32 - 1.0).max(0.0), (r.h as f32 - 1.0).max(0.0));
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let mut pb = PathBuilder::new();
    pb.move_to(x, y);
    pb.line_to(x + w, y);
    pb.line_to(x + w, y + h);
    pb.line_to(x, y + h);
    pb.close();
    let st = Stroke {
        width: 1.0,
        dash: StrokeDash::new(vec![4.0, 3.0], 0.0),
        ..Default::default()
    };
    if let Some(p) = pb.finish() {
        px.stroke_path(&p, &paint(c, 1.0), &st, Transform::identity(), None);
    }
}

fn linea(px: &mut Pixmap, l: &bl::Line, c: Rgb, tratteggio: Option<Vec<f32>>) {
    let mut pb = PathBuilder::new();
    pb.move_to(l.x0 as f32, l.y0 as f32);
    pb.line_to(l.x1 as f32, l.y1 as f32);
    let mut st = Stroke {
        width: 1.0,
        ..Default::default()
    };
    if let Some(d) = tratteggio {
        st.dash = StrokeDash::new(d, 0.0);
    }
    if let Some(p) = pb.finish() {
        px.stroke_path(&p, &paint(c, 1.0), &st, Transform::identity(), None);
    }
}

/// A line of the grid: its width, its dash pattern, and the alpha (the minor
/// lines are at 50 %).
fn grid_line(px: &mut Pixmap, l: &bl::Line, c: Rgb, width: f64, dash: &[f64], alpha: f32) {
    let mut pb = PathBuilder::new();
    pb.move_to(l.x0 as f32, l.y0 as f32);
    pb.line_to(l.x1 as f32, l.y1 as f32);
    let mut st = Stroke {
        width: width as f32,
        ..Default::default()
    };
    if !dash.is_empty() {
        st.dash = StrokeDash::new(dash.iter().map(|d| *d as f32).collect(), 0.0);
    }
    if let Some(p) = pb.finish() {
        px.stroke_path(&p, &paint(c, alpha), &st, Transform::identity(), None);
    }
}

/// A text of the layout as an LVGL label: the layout gives the baseline,
/// here the label hangs from the bottom of its line. A turned text (phase
/// B4) comes as its centre: the label is centred there and turns around it,
/// like the Y title. `tick` is the colour of the tick numbers (`axis_color`).
fn testo(sc: &mut Vec<Testo>, t: &bl::Text, tick: Rgb, ink: &Inchiostri) {
    let colore = match t.role {
        bl::TextRole::Value => ink.valore,
        bl::TextRole::OnBar => SU_BARRA,
        bl::TextRole::Label | bl::TextRole::Legend => ink.etichetta,
        bl::TextRole::LegendHidden => ink.nascosta_testo,
        bl::TextRole::Unknown => ink.ignoto_testo,
        bl::TextRole::Tick => tick,
    };
    let px = t.size.round().max(1.0) as u16;
    if let Some(a) = t.angle {
        sc.push(Testo {
            x: t.x as f32,
            y: t.y as f32,
            testo: t.text.clone(),
            colore,
            px,
            orizz: Orizz::Centro,
            vert: Vert::Mezzo,
            angolo: a as f32,
            grassetto: false,
        });
        return;
    }
    sc.push(Testo {
        x: t.x as f32,
        y: (t.y + 2.0) as f32,
        testo: t.text.clone(),
        colore,
        px,
        orizz: match t.anchor {
            bl::Anchor::Start => Orizz::Sx,
            bl::Anchor::Middle => Orizz::Centro,
            bl::Anchor::End => Orizz::Dx,
        },
        vert: Vert::Basso,
        angolo: 0.0,
        grassetto: false,
    });
}

/// The input of the shared layout (`hmi_core::bar_layout`, phase B1 of the
/// trend and bar chart plan): the same function the web uses.
fn ingresso(cfg: &Config, valori: &[f64]) -> bl::Input {
    bl::Input {
        w: cfg.w as f64,
        h: cfg.h as f64,
        series: cfg
            .serie
            .iter()
            .map(|s| bl::LayoutSeries {
                label: s.etichetta.clone(),
                min: s.min,
                max: s.max,
            })
            .collect(),
        values: valori.to_vec(),
        horizontal: cfg.orizzontale,
        stacked: cfg.impilato,
        gap: cfg.gap,
        show_values: cfg.valori,
        show_labels: cfg.etichette,
        show_thresholds: cfg.soglie,
        show_legend: cfg.legenda,
        ticks: cfg.tacche,
        shared_scale: cfg.shared_scale,
        grid_style: cfg.grid_style,
        grid_width: cfg.grid_width,
        grid_major_every: cfg.grid_major_every,
        zero_line: cfg.zero_line,
        decimals: cfg.decimali,
        unit: cfg.unita.clone(),
        min: cfg.min,
        max: cfg.max,
        warn_low: cfg.warn_low,
        warn_high: cfg.warn_high,
        alarm_low: cfg.alarm_low,
        alarm_high: cfg.alarm_high,
        y_title: cfg.titolo_y.clone().unwrap_or_default(),
        font_size: cfg.corpo as f64,
        label_angle: cfg.angolo_nomi,
        values_vertical: cfg.valori_verticali,
        legend_position: cfg.legend_position,
        legend_order: cfg.legend_order,
        legend_columns: cfg.legend_columns,
        legend_values: cfg.legend_values,
        hidden: cfg.hidden.clone(),
        bad: cfg.bad.clone(),
        sort: cfg.sort,
        track: cfg.track,
    }
}

/// The width in px of a text at a size in px: the panel measures with its
/// font, the tests with the estimate of the shared cases.
pub type Misura<'a> = &'a dyn Fn(&str, f64) -> f64;

/// The layout of the chart with these values.
pub fn disposizione(cfg: &Config, valori: &[f64], misura: Misura) -> bl::Layout {
    bl::layout(&ingresso(cfg, valori), misura)
}

/// Disegna il grafico in `px` (`cfg.w`×`cfg.h`, origine = angolo dell'oggetto)
/// coi `valori` delle serie, e restituisce i testi da scrivere. Le posizioni
/// vengono dalla disposizione comune col web (`hmi_core::bar_layout`).
pub fn disegna(cfg: &Config, valori: &[f64], px: &mut Pixmap, misura: Misura) -> Vec<Testo> {
    let (w, h) = (cfg.w as f64, cfg.h as f64);
    let mut out = Vec::new();
    px.fill(resvg::tiny_skia::Color::TRANSPARENT);
    // Il riquadro: sfondo, angoli `raggio` (4 di solito), bordo #334155.
    let (r_fuori, r_dentro) = raggi(Some(cfg.raggio as f64));
    rett(px, 0.0, 0.0, w, h, BORDO, r_fuori);
    rett(px, 1.0, 1.0, w - 2.0, h - 2.0, cfg.sfondo, r_dentro);

    let d = disposizione(cfg, valori, misura);
    let colore = |i: usize| {
        cfg.serie
            .get(i)
            .and_then(|s| s.colore)
            .unwrap_or(TAVOLOZZA[i % TAVOLOZZA.len()])
    };
    // The grid under the axes (phase B3): before, the grid line of the
    // tick at 0 covered the axis.
    for g in &d.grid {
        let alpha = if g.minor { 0.5 } else { 1.0 };
        grid_line(
            px,
            &g.line,
            cfg.grid_color,
            d.grid_width,
            &d.grid_dash,
            alpha,
        );
    }
    for a in &d.axes {
        linea(px, a, BORDO, None);
    }
    let tick = cfg.axis_color;
    // N2: the texts follow the background of the chart.
    let ink = inchiostri(crate::trend::superficie_chiara(cfg.sfondo));
    for t in &d.ticks {
        testo(&mut out, t, tick, &ink);
    }
    // `negative_color` (phase B6): absent, the colour of the series.
    let colore_negativo = |i: usize| {
        cfg.serie
            .get(i)
            .and_then(|s| s.colore_negativo)
            .unwrap_or(colore(i))
    };
    for b in &d.bars {
        if let Some(t) = &b.track {
            rett_alfa(
                px,
                t.x,
                t.y,
                t.w,
                t.h,
                colore(b.index),
                b.radius as f32,
                BINARIO_ALFA,
            );
        }
        let r = &b.rect;
        if b.bad {
            rett_alfa(
                px,
                r.x,
                r.y,
                r.w,
                r.h,
                IGNOTO_RIEMPIMENTO,
                b.radius as f32,
                BINARIO_ALFA,
            );
            bordo_tratteggiato(px, r, IGNOTO_BORDO);
        } else {
            let c = if b.negative {
                colore_negativo(b.index)
            } else {
                colore(b.index)
            };
            rett(px, r.x, r.y, r.w, r.h, c, b.radius as f32);
        }
        if let Some(t) = &b.value {
            testo(&mut out, t, tick, &ink);
        }
        if let Some(t) = &b.label {
            testo(&mut out, t, tick, &ink);
        }
    }
    for s in &d.thresholds {
        let c = match s.kind {
            bl::ThresholdKind::Warn => AVVISO,
            bl::ThresholdKind::Alarm => ALLARME,
        };
        linea(px, &s.line, c, Some(vec![4.0, 2.0]));
    }
    for l in &d.legend {
        let r = &l.swatch;
        let c = if l.hidden {
            ink.nascosta_campione
        } else {
            colore(l.index)
        };
        rett(px, r.x, r.y, r.w, r.h, c, 1.0);
        for t in [&l.text, &l.value].into_iter().flatten() {
            testo(&mut out, t, tick, &ink);
        }
    }
    if let Some(t) = &d.legend_more {
        testo(&mut out, t, tick, &ink);
    }
    if let Some(t) = &d.unknown_mark {
        testo(&mut out, t, tick, &ink);
    }
    out
}

/// Il centro del titolo dell'asse Y (`bar_y_label`), relativo all'oggetto,
/// e il suo testo, accorciato all'altezza del grafico (fase B2), dalla
/// disposizione comune: lo scrive `lvgl_render` con un'etichetta ruotata di
/// −90°. Non dipende dai valori.
pub fn centro_titolo(cfg: &Config, misura: Misura) -> Option<(f32, f32, String)> {
    disposizione(cfg, &[], misura)
        .y_title
        .map(|p| (p.x as f32, p.y as f32, p.text))
}

#[cfg(test)]
mod tests {
    use super::*;
    use hmi_core::bar_layout::estimate_width as stima;

    fn serie(e: &str) -> Serie {
        Serie {
            etichetta: e.into(),
            colore: Some((255, 0, 0)),
            colore_negativo: None,
            min: None,
            max: None,
        }
    }

    fn cfg() -> Config {
        Config {
            w: 240,
            h: 180,
            serie: vec![serie("A"), serie("B")],
            orizzontale: false,
            impilato: false,
            gap: 0.2,
            valori: true,
            etichette: true,
            soglie: true,
            legenda: false,
            tacche: None,
            shared_scale: false,
            grid_style: bl::GridStyle::Lines,
            grid_width: None,
            grid_major_every: None,
            zero_line: true,
            axis_color: (0x64, 0x74, 0x8b),
            grid_color: (0x1e, 0x29, 0x3b),
            decimali: 1,
            unita: String::new(),
            min: None,
            max: None,
            warn_low: None,
            warn_high: None,
            alarm_low: None,
            alarm_high: None,
            sfondo: (0x0f, 0x17, 0x2a),
            titolo_y: None,
            corpo: 10,
            angolo_nomi: None,
            valori_verticali: false,
            legend_position: None,
            legend_order: None,
            legend_columns: None,
            legend_values: false,
            hidden: Vec::new(),
            sort: None,
            track: false,
            segno_bad: true,
            stale_after_s: None,
            bad: Vec::new(),
            raggio: 4.0,
        }
    }

    fn rosso(px: &Pixmap, x: u32, y: u32) -> bool {
        let p = px.pixel(x, y).unwrap().demultiply();
        p.red() > 200 && p.green() < 60
    }

    #[test]
    fn le_barre_verticali_sono_alte_quanto_il_valore() {
        let c = cfg();
        let mut px = Pixmap::new(240, 180).unwrap();
        let t = disegna(&c, &[50.0, 100.0], &mut px, &stima);
        // plot_h = 180 - 20 - 28 = 132; la serie A a metà: 66 px dal fondo.
        let asse = 20.0 + 132.0;
        let bx = 8.0 + (112.0 - 89.6) / 2.0 + 10.0;
        assert!(rosso(&px, bx as u32, (asse - 30.0) as u32));
        assert!(!rosso(&px, bx as u32, (asse - 100.0) as u32));
        assert!(t.iter().any(|x| x.testo == "50.0"));
        assert!(t.iter().any(|x| x.testo == "A"));
    }

    #[test]
    fn l_orizzontale_si_disegna() {
        // Prima su LVGL non si disegnava affatto.
        let mut c = cfg();
        c.orizzontale = true;
        let mut px = Pixmap::new(240, 180).unwrap();
        let t = disegna(&c, &[100.0, 0.0], &mut px, &stima);
        // pad_l = 8 + 42; la serie A piena fino a 50 + plot_w.
        assert!(rosso(&px, 150, 20 + 38));
        assert!(t.iter().any(|x| x.testo == "A" && x.orizz == Orizz::Sx));
    }

    #[test]
    fn impilato_somma_e_scala_condivisa_con_tacche() {
        let mut c = cfg();
        c.impilato = true;
        c.tacche = Some(3);
        let mut px = Pixmap::new(240, 180).unwrap();
        let t = disegna(&c, &[30.0, 70.0], &mut px, &stima);
        // Scala 0..100 (il totale): tacche 0, 50, 100.
        for v in ["0.0", "50", "100"] {
            assert!(t.iter().any(|x| x.testo == v), "{v}: {t:?}");
        }
    }

    #[test]
    fn niente_tacche_ne_soglie_se_le_scale_sono_diverse() {
        let mut c = cfg();
        c.tacche = Some(3);
        c.warn_high = Some(50.0);
        c.serie[1].max = Some(10.0);
        let mut px = Pixmap::new(240, 180).unwrap();
        let t = disegna(&c, &[1.0, 1.0], &mut px, &stima);
        assert!(!t.iter().any(|x| x.testo == "50"));
    }

    #[test]
    fn la_legenda_segue_il_corpo() {
        // Phase B1: with the font 14 the rows of the legend are 17 px apart
        // (minor font 13 + 4). They were 13 px apart, and the texts overlapped.
        let mut c = cfg();
        c.legenda = true;
        c.corpo = 14;
        c.serie = vec![serie("A"), serie("B"), serie("C")];
        let mut px = Pixmap::new(240, 180).unwrap();
        let t = disegna(&c, &[1.0, 2.0, 3.0], &mut px, &stima);
        let riga = |e: &str| t.iter().find(|x| x.testo == e && x.px == 13).unwrap().y;
        assert_eq!(riga("C") - riga("A"), 17.0);
    }

    #[test]
    fn la_legenda_lunga_finisce_con_piu_k() {
        // Phase B2: the legend takes at most 35 % of the height. At 180 px,
        // 4 rows of 13 px: 7 names and «+5» for the other five.
        let mut c = cfg();
        c.legenda = true;
        c.etichette = false;
        c.serie = (1..=12).map(|k| serie(&format!("S{k}"))).collect();
        let mut px = Pixmap::new(240, 180).unwrap();
        let t = disegna(&c, &[1.0; 12], &mut px, &stima);
        assert!(t.iter().any(|x| x.testo == "S7"));
        assert!(!t.iter().any(|x| x.testo == "S8"));
        assert!(t.iter().any(|x| x.testo == "+5"));
    }

    #[test]
    fn il_valore_della_barra_piena_non_copre_la_barra() {
        // Phase B2: over the bar, in the band above the plot (baseline 17 px,
        // the label hangs 2 px lower). It was at 30 px, on the bar.
        let c = cfg();
        let mut px = Pixmap::new(240, 180).unwrap();
        let t = disegna(&c, &[50.0, 100.0], &mut px, &stima);
        let v = t.iter().find(|x| x.testo == "100.0").unwrap();
        assert_eq!(v.y, 19.0);
        assert_eq!(v.colore, VALORE);
    }

    #[test]
    fn n2_the_texts_follow_the_background_of_the_chart() {
        // N2 of the project object style: on the dark default the inks of
        // before; on a light background the dark counterparts. Web twin:
        // `barInks` in `editor/src/canvas/chartInks.test.ts`.
        let colore_di = |sfondo: Rgb, testo: &str| {
            let mut c = cfg();
            c.sfondo = sfondo;
            let mut px = Pixmap::new(240, 180).unwrap();
            let t = disegna(&c, &[50.0, 100.0], &mut px, &stima);
            t.iter().find(|x| x.testo == testo).unwrap().colore
        };
        assert_eq!(colore_di((0x0f, 0x17, 0x2a), "100.0"), VALORE);
        assert_eq!(colore_di((0x0f, 0x17, 0x2a), "A"), ETICHETTA);
        assert_eq!(colore_di((0xff, 0xff, 0xff), "100.0"), (0x0f, 0x17, 0x2a));
        assert_eq!(colore_di((0xff, 0xff, 0xff), "A"), (0x47, 0x55, 0x69));
        assert_eq!(inchiostri(false).tacca_predefinita, (0x64, 0x74, 0x8b));
        assert_eq!(inchiostri(true).tacca_predefinita, (0x47, 0x55, 0x69));
    }

    /// The columns of the row `y` (±1) where the grid colour (pure green
    /// in these tests) shows.
    fn colonne_verdi(px: &Pixmap, y: f64, x0: f64, x1: f64) -> usize {
        (x0.ceil() as u32 + 1..x1.floor() as u32)
            .filter(|&x| {
                (y as u32 - 1..=y as u32 + 1).any(|yy| {
                    let p = px.pixel(x, yy).unwrap().demultiply();
                    p.green() > 120 && p.red() < 60 && p.alpha() > 0
                })
            })
            .count()
    }

    #[test]
    fn la_griglia_a_punti_lascia_dei_vuoti() {
        // Phase B3: the shared scale 0..100 (the union of the series) gives
        // the ticks 0, 50 and 100. The line at 50 is in `grid_color`: solid
        // with `lines`, about one column in three with `dots`.
        let mut c = cfg();
        c.shared_scale = true;
        c.grid_color = (0, 255, 0);
        for s in &mut c.serie {
            s.min = Some(0.0);
            s.max = Some(100.0);
        }
        let d = disposizione(&c, &[10.0, 10.0], &stima);
        let t = d.ticks.iter().map(|t| t.text.as_str()).collect::<Vec<_>>();
        assert_eq!(t, ["0", "50", "100"]);
        let y = d.plot.y + d.plot.h / 2.0;
        let (x0, x1) = (d.plot.x, d.plot.x + d.plot.w);
        let mut px = Pixmap::new(240, 180).unwrap();
        disegna(&c, &[10.0, 10.0], &mut px, &stima);
        let piene = colonne_verdi(&px, y, x0, x1);
        assert!(piene as f64 > 0.9 * (x1 - x0 - 2.0), "{piene}");
        c.grid_style = bl::GridStyle::Dots;
        disegna(&c, &[10.0, 10.0], &mut px, &stima);
        let punti = colonne_verdi(&px, y, x0, x1);
        assert!(punti * 2 < piene && punti * 5 > piene, "{punti} of {piene}");
    }

    #[test]
    fn i_numeri_delle_tacche_prendono_axis_color() {
        let mut c = cfg();
        c.shared_scale = true;
        c.axis_color = (1, 2, 3);
        let mut px = Pixmap::new(240, 180).unwrap();
        let t = disegna(&c, &[10.0, 60.0], &mut px, &stima);
        let tacche: Vec<_> = t.iter().filter(|x| x.colore == (1, 2, 3)).collect();
        assert!(tacche.len() >= 3, "{t:?}");
    }

    #[test]
    fn a_turned_text_comes_as_its_centre_with_the_angle() {
        // Phase B4: the layout gives the centre of a turned text; the label
        // is centred there (no 2 px of the baseline) and turns around it.
        let mut c = cfg();
        c.serie = vec![serie("Heat pump"), serie("Garage")];
        c.angolo_nomi = Some(90.0);
        c.valori_verticali = true;
        let valori = [30.0, 70.0];
        let mut px = Pixmap::new(c.w, c.h).unwrap();
        let t = disegna(&c, &valori, &mut px, &stima);
        let d = disposizione(&c, &valori, &stima);
        let l = d.bars[0].label.as_ref().unwrap();
        let nome = t.iter().find(|x| x.testo == "Heat pump").unwrap();
        assert_eq!(nome.angolo, 90.0);
        assert_eq!((nome.orizz, nome.vert), (Orizz::Centro, Vert::Mezzo));
        assert_eq!((nome.x, nome.y), (l.x as f32, l.y as f32));
        let valore = t.iter().find(|x| x.testo == "30.0").unwrap();
        assert_eq!(valore.angolo, 90.0);
        // A straight text keeps the baseline and no angle.
        c.angolo_nomi = None;
        c.valori_verticali = false;
        let t = disegna(&c, &valori, &mut px, &stima);
        assert!(t.iter().all(|x| x.angolo == 0.0 && x.vert == Vert::Basso));
    }

    #[test]
    fn a_hidden_series_has_no_bar_and_a_grey_entry() {
        // Phase B5: the hidden series B keeps its name under the column, but
        // has no bar and no value; its entry and its value are grey.
        let mut c = cfg();
        c.legenda = true;
        c.legend_values = true;
        c.hidden = vec![1];
        let mut px = Pixmap::new(240, 180).unwrap();
        let t = disegna(&c, &[50.0, 100.0], &mut px, &stima);
        let d = disposizione(&c, &[50.0, 100.0], &stima);
        assert_eq!(d.bars[1].rect.h, 0.0);
        assert!(!t.iter().any(|x| x.testo == "100.0" && x.colore == VALORE));
        let grigi: Vec<_> = t.iter().filter(|x| x.colore == NASCOSTA_TESTO).collect();
        assert_eq!(grigi.len(), 2, "{t:?}");
        assert!(grigi.iter().any(|x| x.testo == "B"));
        assert!(grigi.iter().any(|x| x.testo == "100.0"));
        // The swatch of B is the grey one, not the red of the series.
        let sw = &d.legend[1].swatch;
        let p = px
            .pixel((sw.x + 4.0) as u32, (sw.y + 4.0) as u32)
            .unwrap()
            .demultiply();
        assert_eq!(
            (p.red(), p.green(), p.blue()),
            (
                NASCOSTA_CAMPIONE.0,
                NASCOSTA_CAMPIONE.1,
                NASCOSTA_CAMPIONE.2
            )
        );
    }

    #[test]
    fn a_bar_not_known_is_grey_as_long_as_its_track_with_a_question_mark() {
        // Phase B6: B is Bad. Its bar goes from the bottom to the top of the
        // plot, without the red of the series, and «?» takes its value.
        let mut c = cfg();
        c.bad = vec![1];
        let mut px = Pixmap::new(240, 180).unwrap();
        let t = disegna(&c, &[50.0, 30.0], &mut px, &stima);
        let d = disposizione(&c, &[50.0, 30.0], &stima);
        let r = &d.bars[1].rect;
        assert!(d.bars[1].bad);
        assert_eq!((r.y, r.h), (d.plot.y, d.plot.h));
        assert!(
            t.iter().any(|x| x.testo == "?" && x.colore == IGNOTO_TESTO),
            "{t:?}"
        );
        assert!(!t.iter().any(|x| x.testo == "30.0"));
        let p = px
            .pixel((r.x + r.w / 2.0) as u32, (r.y + r.h / 2.0) as u32)
            .unwrap()
            .demultiply();
        assert_ne!((p.red(), p.green(), p.blue()), (255, 0, 0));
    }

    #[test]
    fn a_negative_value_takes_its_colour_and_the_track_shows() {
        // Phase B6: A is under 0 and has a blue `negative_color`; the track
        // of B is the red of B, faint, over the end of its bar.
        let mut c = cfg();
        c.serie[0].colore_negativo = Some((0, 0, 255));
        c.serie[0].min = Some(-100.0);
        c.serie[1].min = Some(-100.0);
        c.track = true;
        let mut px = Pixmap::new(240, 180).unwrap();
        disegna(&c, &[-50.0, 20.0], &mut px, &stima);
        let d = disposizione(&c, &[-50.0, 20.0], &stima);
        let centro = |r: &bl::Rect, y: f64| {
            let p = px
                .pixel((r.x + r.w / 2.0) as u32, y as u32)
                .unwrap()
                .demultiply();
            (p.red(), p.green(), p.blue())
        };
        let a = &d.bars[0].rect;
        assert!(d.bars[0].negative);
        assert_eq!(centro(a, a.y + a.h / 2.0), (0, 0, 255));
        let b = &d.bars[1];
        let tr = b.track.expect("the track of B");
        let sopra = centro(&tr, tr.y + 4.0);
        let fondo = c.sfondo;
        assert_ne!(sopra, fondo, "the track is over the background");
        assert!(sopra.0 > fondo.0, "the track has some red: {sopra:?}");
    }

    #[test]
    fn the_legend_at_the_right_takes_its_band() {
        // Phase B5: one column at the right of the plot; the plot gets
        // narrower by the width of the legend.
        let mut c = cfg();
        c.legenda = true;
        let piatto = disposizione(&c, &[1.0, 2.0], &stima).plot;
        c.legend_position = Some(bl::LegendPosition::Right);
        let d = disposizione(&c, &[1.0, 2.0], &stima);
        assert!(d.plot.w < piatto.w);
        assert!(d.legend.iter().all(|l| l.swatch.x > d.plot.x + d.plot.w));
        assert_eq!(d.legend[1].swatch.y - d.legend[0].swatch.y, 13.0);
    }

    #[test]
    fn il_titolo_sta_a_meta_del_grafico() {
        // From the shared layout: plot_h = 180 - 20 - 28 = 132, centre 20 + 66.
        // Since phase B2 the title has its band on the left, 10 + 4 px wide.
        let mut c = cfg();
        c.titolo_y = Some("kW".into());
        assert_eq!(centro_titolo(&c, &stima), Some((7.0, 86.0, "kW".into())));
        c.titolo_y = None;
        assert_eq!(centro_titolo(&c, &stima), None);
    }

    /// N3: `corner_radius` gives the radii of the box; absent = 4 and 3.
    #[test]
    fn n3_i_raggi_del_riquadro() {
        assert_eq!(raggi(None), (4.0, 3.0));
        assert_eq!(raggi(Some(0.0)), (0.0, 0.0));
        assert_eq!(raggi(Some(12.0)), (12.0, 11.0));
        assert_eq!(raggi(Some(-2.0)), (0.0, 0.0));
    }

    /// N3: with 0 the corner pixel is the border, with 12 it stays clear.
    #[test]
    fn n3_gli_angoli_seguono_il_raggio() {
        let angolo = |r: f32| {
            let c = Config { raggio: r, ..cfg() };
            let mut px = Pixmap::new(240, 180).unwrap();
            disegna(&c, &[50.0, 100.0], &mut px, &stima);
            px.pixel(1, 1).unwrap().alpha()
        };
        assert_eq!(angolo(0.0), 255);
        assert_eq!(angolo(12.0), 0);
    }
}
