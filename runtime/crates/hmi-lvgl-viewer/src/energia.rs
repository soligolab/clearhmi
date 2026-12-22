//! The object «Energy» (`energy_view`) on the LVGL panel: the state of the
//! operator, the layout and the drawing (plan
//! `docs/plans/2026-12-15-energy-view-lvgl.md`, phases E3 and E4).
//!
//! The web draws it with CSS (`editor/src/components/EnergyView.tsx`).
//! The numbers come from the shared model (`hmi_core::energy_view_model`, the
//! same fixture as the web). The geometry is of this file only: the two
//! engines are compared with snapshots.
//!
//! The parts, from the top:
//! 1. the path of the node on the left, Day / Month / Year on the right;
//! 2. ◀, the title of the period, ▶ and «Today»;
//! 3. the tiles of the totals;
//! 4. the bars of the period, stacked by child, with the period before as
//!    a dashed outline;
//! 5. the breakdown by consumer. A tap on a row with children goes down.
//!
//! The flow is not here: it waits for its own plan (the seed
//! `2026-12-06-flusso-energia-stili-e-simbolo`).
//!
//! The drawing is pure: a `Pixmap` and a list of texts. The viewer copies the
//! pixels into the canvas and writes the texts as labels (`lvgl_render.rs`),
//! as it does for the trend and the bar chart.

use hmi_core::data_ora::{formatta, Componenti};
use hmi_core::energy_view_model as model;
use hmi_core::energy_view_model::{Civil, Period};
use hmi_core::project::EnergyConfig;
use hmi_core::testi_sistema::{testo as sistema, Testo as Voce};
use resvg::tiny_skia::{
    Color, FillRule, Paint, PathBuilder, Pixmap, Rect, Stroke, StrokeDash, Transform,
};

use crate::trend::{Orizz, Rett, Rgb, Testo, Vert};

const PAD: f32 = 8.0;
const GAP: f32 = 6.0;
/// The height of the buttons and of a row of the breakdown: what a finger needs.
pub const LATO: f32 = 36.0;
/// Under this width the bars go over the breakdown, as on the web.
const NARROW_W: f32 = 560.0;
/// A move up to this distance is still a tap.
const TAP_PX: f32 = 8.0;

const BORDER: Rgb = (0x33, 0x41, 0x55);
const TEXT: Rgb = (0xe2, 0xe8, 0xf0);
const SUBTLE: Rgb = (0x94, 0xa3, 0xb8);
const DIM: Rgb = (0x47, 0x55, 0x69);
const BUTTON: Rgb = (0x33, 0x41, 0x55);
const SELECTED: Rgb = (0x25, 0x63, 0xeb);
const TILE: Rgb = (0x0f, 0x17, 0x2a);

/// The inks of what is drawn on the surface under the object (N2 of the
/// project object style): on a dark surface the constants above, on a light
/// one a dark counterpart. The buttons keep theirs: they paint their own
/// fill. Twin of `energyInks` in `editor/src/canvas/chartInks.ts`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Inchiostri {
    pub testo: Rgb,
    pub tenue: Rgb,
    pub tessera: Rgb,
    pub bordo_tessera: Rgb,
}

pub(crate) fn inchiostri(chiaro: bool) -> Inchiostri {
    if chiaro {
        Inchiostri {
            testo: (0x0f, 0x17, 0x2a),
            tenue: (0x47, 0x55, 0x69),
            tessera: (0xf1, 0xf5, 0xf9),
            bordo_tessera: (0xcb, 0xd5, 0xe1),
        }
    } else {
        Inchiostri {
            testo: TEXT,
            tenue: SUBTLE,
            tessera: TILE,
            bordo_tessera: BORDER,
        }
    }
}

/// What the project says of the object.
#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub w: u32,
    pub h: u32,
    /// `energy_node`; absent is the house.
    pub nodo: String,
    pub periodo: Period,
    pub totali: bool,
    pub ripartizione: bool,
    /// `font_size`, 12 when absent.
    pub corpo: u16,
    pub lingua: String,
}

/// What the runtime answered for the period in view.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Dati {
    pub serie: Option<model::Series>,
    pub prima: Option<model::Series>,
    pub ripartizione: Option<model::Breakdown>,
    pub riepilogo: Option<model::Summary>,
    /// The first answer came: before it the object draws no «no data».
    pub arrivati: bool,
}

/// What a tap does.
#[derive(Debug, Clone, PartialEq)]
pub enum Azione {
    Periodo(Period),
    Prima,
    Dopo,
    Oggi,
    /// Go to this node: up from the path, down from a row.
    Nodo(String),
    /// Fix the value of this bar, or free it.
    Barra(usize),
}

/// The state of the operator.
#[derive(Debug, Clone, PartialEq)]
pub struct Stato {
    pub nodo: String,
    pub periodo: Period,
    /// The start of the period in view.
    pub data: Civil,
    /// The period follows today: at midnight it moves by itself.
    pub segue_oggi: bool,
    /// The bar with the value fixed.
    pub barra: Option<usize>,
    /// The scroll of the breakdown, in px.
    pub scorri: f32,
    /// The finger down: its y and the scroll at that time.
    giu: Option<(f32, f32)>,
    ultimo: (f32, f32),
    mosso: bool,
    in_lista: bool,
    max_scorri: f32,
}

impl Stato {
    pub fn nuovo(cfg: &Config, oggi: Civil) -> Stato {
        Stato {
            nodo: cfg.nodo.clone(),
            periodo: cfg.periodo,
            data: model::start_of(cfg.periodo, oggi),
            segue_oggi: true,
            barra: None,
            scorri: 0.0,
            giu: None,
            ultimo: (0.0, 0.0),
            mosso: false,
            in_lista: false,
            max_scorri: 0.0,
        }
    }

    /// The day changed: a period that follows today moves. `true` when the
    /// period in view is a new one.
    pub fn segui(&mut self, oggi: Civil) -> bool {
        let s = model::start_of(self.periodo, oggi);
        if self.segue_oggi && s != self.data {
            self.data = s;
            self.barra = None;
            return true;
        }
        false
    }

    /// The period in view holds today: its data still grow.
    pub fn corrente(&self, oggi: Civil) -> bool {
        self.data == model::start_of(self.periodo, oggi)
    }

    /// The period in view, the one after and the one before: `[da, a)` is the
    /// period, `[prima, da)` the period before.
    pub fn intervallo(&self) -> (Civil, Civil, Civil) {
        (
            self.data,
            model::shift(self.periodo, self.data, 1),
            model::shift(self.periodo, self.data, -1),
        )
    }

    pub fn premi(&mut self, x: f32, y: f32, scena: &Scena) {
        self.giu = Some((y, self.scorri));
        self.ultimo = (x, y);
        self.mosso = false;
        self.in_lista = scena.lista.is_some_and(|r| dentro(&r, x, y));
        self.max_scorri = scena.max_scorri;
    }

    /// The finger moves. `true` when the breakdown scrolled.
    pub fn trascina(&mut self, x: f32, y: f32) -> bool {
        self.ultimo = (x, y);
        let Some((y0, s0)) = self.giu else {
            return false;
        };
        if (y - y0).abs() > TAP_PX {
            self.mosso = true;
        }
        if !self.mosso || !self.in_lista {
            return false;
        }
        let prima = self.scorri;
        self.scorri = (s0 - (y - y0)).clamp(0.0, self.max_scorri);
        self.scorri != prima
    }

    pub fn annulla(&mut self) {
        self.giu = None;
    }

    /// The finger lifts: the action of a tap, or nothing after a drag.
    pub fn rilascia(&mut self, scena: &Scena) -> Option<Azione> {
        self.giu.take()?;
        if self.mosso {
            return None;
        }
        let (x, y) = self.ultimo;
        scena
            .tasti
            .iter()
            .find(|(r, _)| dentro(r, x, y))
            .map(|(_, a)| a.clone())
    }

    /// Does the action. `true` when the data in view change and must be
    /// asked again.
    pub fn applica(&mut self, a: Azione, oggi: Civil) -> bool {
        match a {
            Azione::Barra(i) => {
                self.barra = if self.barra == Some(i) { None } else { Some(i) };
                false
            }
            Azione::Periodo(p) => {
                if p == self.periodo {
                    return false;
                }
                let at = if self.segue_oggi { oggi } else { self.data };
                self.periodo = p;
                self.data = model::start_of(p, at);
                self.dopo_il_cambio(oggi)
            }
            Azione::Prima => {
                self.data = model::shift(self.periodo, self.data, -1);
                self.dopo_il_cambio(oggi)
            }
            Azione::Dopo => {
                if self.corrente(oggi) {
                    return false;
                }
                self.data = model::shift(self.periodo, self.data, 1);
                self.dopo_il_cambio(oggi)
            }
            Azione::Oggi => {
                if self.corrente(oggi) {
                    return false;
                }
                self.data = model::start_of(self.periodo, oggi);
                self.dopo_il_cambio(oggi)
            }
            Azione::Nodo(id) => {
                if id == self.nodo {
                    return false;
                }
                self.nodo = id;
                self.scorri = 0.0;
                self.barra = None;
                true
            }
        }
    }

    fn dopo_il_cambio(&mut self, oggi: Civil) -> bool {
        self.segue_oggi = self.corrente(oggi);
        self.barra = None;
        true
    }
}

/// What the drawing leaves to the viewer: the texts, and where a finger hits.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Scena {
    pub testi: Vec<Testo>,
    pub tasti: Vec<(Rett, Azione)>,
    /// The area of the breakdown: a drag in it scrolls the rows.
    pub lista: Option<Rett>,
    pub max_scorri: f32,
}

fn dentro(r: &Rett, x: f32, y: f32) -> bool {
    x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h
}

/// `#rrggbb` of the shared model.
fn hex(s: &str) -> Rgb {
    let n = u32::from_str_radix(s.trim_start_matches('#'), 16).unwrap_or(0x64748b);
    ((n >> 16) as u8, (n >> 8) as u8, n as u8)
}

fn paint(c: Rgb, a: f32) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(Color::from_rgba8(c.0, c.1, c.2, (a * 255.0).round() as u8));
    p.anti_alias = true;
    p
}

fn pieno(px: &mut Pixmap, r: Rett, c: Rgb, a: f32) {
    if let Some(rc) = Rect::from_xywh(r.x, r.y, r.w, r.h) {
        px.fill_rect(rc, &paint(c, a), Transform::identity(), None);
    }
}

/// The outline of a rectangle, 1 px; dashed for the period before.
fn contorno(px: &mut Pixmap, r: Rett, c: Rgb, dashed: bool) {
    let Some(rc) = Rect::from_xywh(r.x + 0.5, r.y + 0.5, r.w - 1.0, r.h - 1.0) else {
        return;
    };
    let path = PathBuilder::from_rect(rc);
    let stroke = Stroke {
        width: 1.0,
        dash: if dashed {
            StrokeDash::new(vec![3.0, 3.0], 0.0)
        } else {
            None
        },
        ..Default::default()
    };
    px.stroke_path(&path, &paint(c, 1.0), &stroke, Transform::identity(), None);
}

/// ◀ or ▶ in a button: drawn, because the glyph is not in every font.
fn freccia(px: &mut Pixmap, r: Rett, verso: f32, c: Rgb) {
    let (cx, cy) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
    let k = r.h / 18.0;
    let mut pb = PathBuilder::new();
    pb.move_to(cx - 3.0 * k * verso, cy);
    pb.line_to(cx + 3.0 * k * verso, cy - 4.0 * k);
    pb.line_to(cx + 3.0 * k * verso, cy + 4.0 * k);
    pb.close();
    if let Some(p) = pb.finish() {
        px.fill_path(
            &p,
            &paint(c, 1.0),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
}

/// A text cut with «…» to `max` px.
fn taglia(t: &str, corpo: u16, max: f32, misura: &dyn Fn(&str, u16) -> f32) -> String {
    if misura(t, corpo) <= max {
        return t.to_string();
    }
    let mut s: Vec<char> = t.chars().collect();
    while !s.is_empty() {
        s.pop();
        let c: String = s.iter().collect::<String>() + "…";
        if misura(&c, corpo) <= max {
            return c;
        }
    }
    String::new()
}

fn componenti(c: Civil) -> Componenti {
    Componenti {
        anno: c.year,
        mese: c.month,
        giorno: c.day,
        ore: 0,
        minuti: 0,
        secondi: 0,
        giorno_settimana: 0,
    }
}

/// The title of a period: «6 dic 2026», «dicembre 2026», «2026».
pub fn titolo_periodo(periodo: Period, data: Civil, lingua: &str) -> String {
    let c = componenti(data);
    match periodo {
        Period::Day => format!("{} {}", data.day, formatta(&c, "%b %Y", lingua)),
        Period::Month => formatta(&c, "%B %Y", lingua),
        Period::Year => data.year.to_string(),
    }
}

/// The label under a bar: the hour, the day, the first letter of the month.
/// `parti` gives hour, day and month of an instant in the panel time.
fn etichetta_barra(periodo: Period, parti: (u32, u32, u32), lingua: &str) -> String {
    let (ora, giorno, mese) = parti;
    match periodo {
        Period::Day => ora.to_string(),
        Period::Month => giorno.to_string(),
        Period::Year => mese_di(mese, "%B", lingua)
            .chars()
            .next()
            .map(|c| c.to_uppercase().collect())
            .unwrap_or_default(),
    }
}

fn mese_di(mese: u32, modello: &str, lingua: &str) -> String {
    let c = componenti(Civil {
        year: 2000,
        month: mese.clamp(1, 12),
        day: 1,
    });
    formatta(&c, modello, lingua)
}

/// The words of the fixed bar: «14:00», «6 dic», «dicembre».
fn nome_barra(periodo: Period, parti: (u32, u32, u32), lingua: &str) -> String {
    let (ora, giorno, mese) = parti;
    match periodo {
        Period::Day => format!("{ora}:00"),
        Period::Month => format!("{giorno} {}", mese_di(mese, "%b", lingua)),
        Period::Year => mese_di(mese, "%B", lingua),
    }
}

struct Penna<'a> {
    px: &'a mut Pixmap,
    sc: Scena,
}

impl Penna<'_> {
    #[allow(clippy::too_many_arguments)]
    fn testo(&mut self, x: f32, y: f32, t: String, c: Rgb, corpo: u16, o: Orizz, bold: bool) {
        self.sc.testi.push(Testo {
            x,
            y,
            testo: t,
            colore: c,
            px: corpo,
            orizz: o,
            vert: Vert::Mezzo,
            angolo: 0.0,
            grassetto: bold,
        });
    }

    /// A button with a text. `azione`: `None` draws it dim and takes no tap.
    fn tasto(&mut self, r: Rett, t: &str, corpo: u16, scelto: bool, azione: Option<Azione>) {
        let attivo = azione.is_some() || scelto;
        pieno(
            self.px,
            r,
            if scelto { SELECTED } else { BUTTON },
            if attivo { 1.0 } else { 0.45 },
        );
        let c = if attivo { TEXT } else { DIM };
        self.testo(
            r.x + r.w / 2.0,
            r.y + r.h / 2.0,
            t.to_string(),
            c,
            corpo,
            Orizz::Centro,
            false,
        );
        if let Some(a) = azione {
            self.sc.tasti.push((r, a));
        }
    }
}

/// Draws the object. `oggi` is the date of the panel; `parti` gives hour, day
/// and month of an instant in the panel time (the labels of the bars).
#[allow(clippy::too_many_arguments)]
pub fn disegna(
    cfg: &Config,
    stato: &Stato,
    dati: &Dati,
    energia: Option<&EnergyConfig>,
    oggi: Civil,
    px: &mut Pixmap,
    misura: &dyn Fn(&str, u16) -> f32,
    parti: &dyn Fn(i64) -> (u32, u32, u32),
) -> Scena {
    let (w, h) = (cfg.w as f32, cfg.h as f32);
    let lingua = cfg.lingua.as_str();
    let fs = cfg.corpo.max(8);
    let piccolo = ((fs as f32) * 0.8).round().max(8.0) as u16;
    let grande = ((fs as f32) * 1.25).round() as u16;
    let parola = |v: Voce| sistema(v, lingua).to_string();

    // No background and no frame, as on the web: the page shows through.
    px.fill(Color::TRANSPARENT);
    // N2: so the page decides the inks of the texts on it.
    let ink = inchiostri(crate::lvgl_render::surface_is_light(None));
    let mut p = Penna {
        px,
        sc: Scena::default(),
    };

    // ── Row 1: the path on the left, Day / Month / Year on the right ──
    let mut y = PAD;
    let mut fine = w - PAD;
    for (per, voce) in [
        (Period::Year, Voce::EnergyYear),
        (Period::Month, Voce::EnergyMonth),
        (Period::Day, Voce::EnergyDay),
    ] {
        let t = parola(voce);
        let bw = (misura(&t, fs) + 20.0).max(LATO);
        let r = Rett {
            x: fine - bw,
            y,
            w: bw,
            h: LATO,
        };
        let scelto = stato.periodo == per;
        p.tasto(r, &t, fs, scelto, (!scelto).then_some(Azione::Periodo(per)));
        fine = r.x - 4.0;
    }
    let casa = parola(Voce::EnergyHouse);
    let via = model::path_to(energia, &stato.nodo);
    let mut x = PAD;
    for (i, id) in via.iter().enumerate() {
        let ultimo = i + 1 == via.len();
        let nome = model::node_name(energia, id, &casa);
        let libero = fine - x - 8.0;
        if libero < 24.0 {
            break;
        }
        let nome = taglia(&nome, fs, libero, misura);
        let tw = misura(&nome, fs);
        p.testo(
            x,
            y + LATO / 2.0,
            nome,
            if ultimo { ink.testo } else { ink.tenue },
            fs,
            Orizz::Sx,
            ultimo,
        );
        if !ultimo {
            p.sc.tasti.push((
                Rett {
                    x: x - 4.0,
                    y,
                    w: tw + 8.0,
                    h: LATO,
                },
                Azione::Nodo(id.clone()),
            ));
            let sep = "›";
            let sw = misura(sep, fs);
            p.testo(
                x + tw + 6.0,
                y + LATO / 2.0,
                sep.to_string(),
                DIM,
                fs,
                Orizz::Sx,
                false,
            );
            x += tw + 12.0 + sw;
        }
    }

    // ── Row 2: ◀, the title, ▶, «Today» ──
    y += LATO + GAP;
    let corrente = stato.corrente(oggi);
    let indietro = Rett {
        x: PAD,
        y,
        w: LATO,
        h: LATO,
    };
    pieno(p.px, indietro, BUTTON, 1.0);
    freccia(p.px, indietro, 1.0, TEXT);
    p.sc.tasti.push((indietro, Azione::Prima));
    let t_oggi = parola(Voce::EnergyToday);
    let ow = (misura(&t_oggi, fs) + 20.0).max(LATO);
    let r_oggi = Rett {
        x: w - PAD - ow,
        y,
        w: ow,
        h: LATO,
    };
    p.tasto(
        r_oggi,
        &t_oggi,
        fs,
        false,
        (!corrente).then_some(Azione::Oggi),
    );
    let avanti = Rett {
        x: r_oggi.x - 4.0 - LATO,
        y,
        w: LATO,
        h: LATO,
    };
    pieno(p.px, avanti, BUTTON, if corrente { 0.45 } else { 1.0 });
    freccia(p.px, avanti, -1.0, if corrente { DIM } else { TEXT });
    if !corrente {
        p.sc.tasti.push((avanti, Azione::Dopo));
    }
    let titolo = titolo_periodo(stato.periodo, stato.data, lingua);
    p.testo(
        (indietro.x + indietro.w + avanti.x) / 2.0,
        y + LATO / 2.0,
        titolo,
        ink.testo,
        grande,
        Orizz::Centro,
        true,
    );
    y += LATO + GAP;

    // ── The tiles of the totals ──
    if cfg.totali {
        let mut tessere: Vec<(String, String)> = Vec::new();
        match (&dati.riepilogo, stato.nodo == model::HOUSE) {
            (Some(s), true) => {
                tessere.push((
                    parola(Voce::EnergyConsumption),
                    model::kwh_text(Some(s.house)),
                ));
                for (voce, v) in [
                    (Voce::EnergyImport, s.grid_import),
                    (Voce::EnergyExport, s.grid_export),
                    (Voce::EnergyProduction, s.production),
                    (Voce::EnergySelfConsumption, s.self_consumption),
                ] {
                    if v.is_some() {
                        tessere.push((parola(voce), model::kwh_text(v)));
                    }
                }
                if s.self_sufficiency_pct.is_some() {
                    tessere.push((
                        parola(Voce::EnergySelfSufficiency),
                        model::pct_text(s.self_sufficiency_pct),
                    ));
                }
            }
            _ => {
                if let Some(b) = &dati.ripartizione {
                    tessere.push((
                        parola(Voce::EnergyConsumption),
                        model::kwh_text(Some(b.kwh_in)),
                    ));
                }
            }
        }
        if !tessere.is_empty() {
            let libero = w - 2.0 * PAD;
            let per_riga =
                (((libero + GAP) / (110.0 + GAP)).floor() as usize).clamp(1, tessere.len());
            let th = piccolo as f32 + grande as f32 + 14.0;
            for riga in tessere.chunks(per_riga) {
                let tw = (libero - GAP * (riga.len() - 1) as f32) / riga.len() as f32;
                for (i, (nome, valore)) in riga.iter().enumerate() {
                    let r = Rett {
                        x: PAD + i as f32 * (tw + GAP),
                        y,
                        w: tw,
                        h: th,
                    };
                    pieno(p.px, r, ink.tessera, 1.0);
                    contorno(p.px, r, ink.bordo_tessera, false);
                    let nome = taglia(nome, piccolo, tw - 12.0, misura);
                    p.testo(
                        r.x + 6.0,
                        r.y + 5.0 + piccolo as f32 / 2.0,
                        nome,
                        ink.tenue,
                        piccolo,
                        Orizz::Sx,
                        false,
                    );
                    p.testo(
                        r.x + 6.0,
                        r.y + th - 5.0 - grande as f32 / 2.0,
                        valore.clone(),
                        ink.testo,
                        grande,
                        Orizz::Sx,
                        true,
                    );
                }
                y += th + GAP;
            }
        }
    }

    // ── The body: the bars and the breakdown ──
    let corpo = Rett {
        x: PAD,
        y,
        w: w - 2.0 * PAD,
        h: (h - PAD - y).max(0.0),
    };
    let Some(serie) = dati.serie.as_ref().filter(|s| !s.buckets.is_empty()) else {
        if dati.arrivati {
            p.testo(
                corpo.x + corpo.w / 2.0,
                corpo.y + corpo.h / 2.0,
                parola(Voce::EnergyNone),
                ink.tenue,
                fs,
                Orizz::Centro,
                false,
            );
        }
        return p.sc;
    };
    let righe = dati
        .ripartizione
        .as_ref()
        .map(|b| model::breakdown_rows(b, &parola(Voce::EnergyUnattributed)))
        .unwrap_or_default();
    let con_lista = cfg.ripartizione && !righe.is_empty();
    let (r_barre, r_lista) = if !con_lista {
        (corpo, None)
    } else if w < NARROW_W {
        let bh = ((corpo.h - GAP) * 0.55).round();
        (
            Rett { h: bh, ..corpo },
            Some(Rett {
                y: corpo.y + bh + GAP,
                h: corpo.h - bh - GAP,
                ..corpo
            }),
        )
    } else {
        let bw = ((corpo.w - GAP) * 0.6).round();
        (
            Rett { w: bw, ..corpo },
            Some(Rett {
                x: corpo.x + bw + GAP,
                w: corpo.w - bw - GAP,
                ..corpo
            }),
        )
    };

    // The bars.
    let barre = model::bars_of(
        serie,
        dati.prima.as_ref(),
        &parola(Voce::EnergyUnattributed),
    );
    let max = model::scale_max(&barre);
    let testa = fs as f32 + 6.0;
    let piede = piccolo as f32 + 6.0;
    let plot = Rett {
        x: r_barre.x,
        y: r_barre.y + testa,
        w: r_barre.w,
        h: (r_barre.h - testa - piede).max(1.0),
    };
    p.testo(
        plot.x,
        r_barre.y + testa / 2.0,
        model::kwh_text(Some(max)),
        ink.tenue,
        piccolo,
        Orizz::Sx,
        false,
    );
    let n = barre.len();
    let passo = plot.w / n as f32;
    let larga = (passo * 0.7).max(2.0).min(passo);
    let alta = |kwh: f64| ((kwh / max) as f32 * plot.h).max(0.0);
    let ogni = ((n as f32 * fs as f32 * 1.6 / plot.w).ceil() as usize).max(1);
    pieno(
        p.px,
        Rett {
            x: plot.x,
            y: plot.y + plot.h,
            w: plot.w,
            h: 1.0,
        },
        BORDER,
        1.0,
    );
    let fissa = stato.barra.filter(|i| *i < n);
    for (i, b) in barre.iter().enumerate() {
        let colonna = Rett {
            x: plot.x + i as f32 * passo,
            y: plot.y,
            w: passo,
            h: plot.h + piede,
        };
        if fissa == Some(i) {
            pieno(
                p.px,
                Rett {
                    h: plot.h,
                    ..colonna
                },
                ink.testo,
                0.08,
            );
        }
        let x0 = colonna.x + (passo - larga) / 2.0;
        let mut su = plot.y + plot.h;
        for parte in &b.parts {
            let ph = alta(parte.kwh);
            if ph <= 0.0 {
                continue;
            }
            su -= ph;
            pieno(
                p.px,
                Rett {
                    x: x0,
                    y: su,
                    w: larga,
                    h: ph,
                },
                hex(&parte.color),
                1.0,
            );
        }
        if let Some(prev) = b.previous.filter(|v| *v > 0.0) {
            let ph = alta(prev).max(2.0);
            contorno(
                p.px,
                Rett {
                    x: x0 - 1.0,
                    y: plot.y + plot.h - ph,
                    w: larga + 2.0,
                    h: ph,
                },
                ink.tenue,
                true,
            );
        }
        if i % ogni == 0 {
            p.testo(
                colonna.x + passo / 2.0,
                plot.y + plot.h + piede / 2.0 + 1.0,
                etichetta_barra(stato.periodo, parti(b.start), lingua),
                ink.tenue,
                piccolo,
                Orizz::Centro,
                false,
            );
        }
        p.sc.tasti.push((colonna, Azione::Barra(i)));
    }
    // On the right of the scale: the fixed bar, or the legend of the outline.
    if let Some(b) = fissa.map(|i| &barre[i]) {
        let t = format!(
            "{}: {}",
            nome_barra(stato.periodo, parti(b.start), lingua),
            model::kwh_text(Some(b.total))
        );
        p.testo(
            plot.x + plot.w,
            r_barre.y + testa / 2.0,
            t,
            ink.testo,
            fs,
            Orizz::Dx,
            true,
        );
    } else if dati.prima.is_some() {
        let t = parola(Voce::EnergyPrevious);
        let tw = misura(&t, piccolo);
        p.testo(
            plot.x + plot.w,
            r_barre.y + testa / 2.0,
            t,
            ink.tenue,
            piccolo,
            Orizz::Dx,
            false,
        );
        contorno(
            p.px,
            Rett {
                x: plot.x + plot.w - tw - 18.0,
                y: r_barre.y + testa / 2.0 - 4.0,
                w: 12.0,
                h: 8.0,
            },
            ink.tenue,
            true,
        );
    }

    // The breakdown: only whole rows, because nothing clips a label.
    if let Some(l) = r_lista {
        let max_scorri = (righe.len() as f32 * LATO - l.h).max(0.0);
        let scorri = stato.scorri.clamp(0.0, max_scorri);
        p.sc.lista = Some(l);
        p.sc.max_scorri = max_scorri;
        for (i, r) in righe.iter().enumerate() {
            let ry = l.y + i as f32 * LATO - scorri;
            if ry < l.y - 0.5 || ry + LATO > l.y + l.h + 0.5 {
                continue;
            }
            let cy = ry + LATO / 2.0 - 2.0;
            pieno(
                p.px,
                Rett {
                    x: l.x + 2.0,
                    y: cy - 5.0,
                    w: 10.0,
                    h: 10.0,
                },
                hex(&r.color),
                1.0,
            );
            let scende = model::can_descend(energia, &r.id);
            let valore = format!(
                "{} · {}",
                model::kwh_text(Some(r.kwh)),
                model::pct_text(Some(r.pct))
            );
            let vw = misura(&valore, fs);
            p.testo(l.x + l.w - 4.0, cy, valore, ink.tenue, fs, Orizz::Dx, false);
            let mut nome = r.name.clone();
            if scende {
                nome.push_str(" ›");
            }
            let nome = taglia(&nome, fs, l.w - 18.0 - vw - 14.0, misura);
            p.testo(l.x + 18.0, cy, nome, ink.testo, fs, Orizz::Sx, false);
            let bar = Rett {
                x: l.x + 2.0,
                y: ry + LATO - 6.0,
                w: l.w - 4.0,
                h: 3.0,
            };
            pieno(p.px, bar, BORDER, 1.0);
            pieno(
                p.px,
                Rett {
                    w: (bar.w * (r.pct as f32 / 100.0)).clamp(0.0, bar.w),
                    ..bar
                },
                hex(&r.color),
                1.0,
            );
            if scende {
                p.sc.tasti.push((
                    Rett {
                        x: l.x,
                        y: ry,
                        w: l.w,
                        h: LATO,
                    },
                    Azione::Nodo(r.id.clone()),
                ));
            }
        }
        if max_scorri > 0.0 {
            let lunga = l.h * l.h / (righe.len() as f32 * LATO);
            pieno(
                p.px,
                Rett {
                    x: l.x + l.w - 2.0,
                    y: l.y + (l.h - lunga) * scorri / max_scorri,
                    w: 2.0,
                    h: lunga,
                },
                DIM,
                1.0,
            );
        }
    }
    p.sc
}

// ── The panel time ──────────────────────────────────────────────────────────

/// The date of the panel now.
pub fn oggi_locale() -> Civil {
    use chrono::Datelike;
    let o = chrono::Local::now();
    Civil {
        year: o.year(),
        month: o.month(),
        day: o.day(),
    }
}

/// Hour, day and month of an instant, in the panel time.
pub fn parti_locali(ms: i64) -> (u32, u32, u32) {
    let o = crate::trend::ora_locale(ms.max(0) as u64);
    (o.ora, o.giorno, o.mese)
}

/// Midnight of a date in the panel time, in ms. `mktime` finds by itself if
/// the summer time is on: a day has 23, 24 or 25 hours.
pub fn ms_di(c: Civil) -> u64 {
    // SAFETY: `mktime` reads and normalises only the struct it gets.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    tm.tm_year = c.year - 1900;
    tm.tm_mon = c.month as i32 - 1;
    tm.tm_mday = c.day as i32;
    tm.tm_isdst = -1;
    let t = unsafe { libc::mktime(&mut tm) };
    (t.max(0) as u64) * 1000
}

#[cfg(test)]
mod tests {
    use super::*;
    use hmi_core::project::EnergyNode;

    const H: i64 = 3_600_000;
    const OGGI: Civil = Civil {
        year: 2026,
        month: 12,
        day: 15,
    };

    fn misura(t: &str, px: u16) -> f32 {
        t.chars().count() as f32 * px as f32 * 0.55
    }

    /// The instants of the tests are hours from 0: hour, day 15, December.
    fn parti(ms: i64) -> (u32, u32, u32) {
        (((ms / H) % 24) as u32, 15, 12)
    }

    fn cfg(w: u32, h: u32) -> Config {
        Config {
            w,
            h,
            nodo: model::HOUSE.into(),
            periodo: Period::Day,
            totali: true,
            ripartizione: true,
            corpo: 12,
            lingua: "en".into(),
        }
    }

    fn nodo(id: &str, name: &str, children: Vec<EnergyNode>) -> EnergyNode {
        EnergyNode {
            id: id.into(),
            name: name.into(),
            power_tag: None,
            counter_tag: None,
            children,
        }
    }

    fn energia() -> EnergyConfig {
        EnergyConfig {
            consumers: vec![
                nodo(
                    "room",
                    "Room",
                    vec![
                        nodo("heater", "Heater", vec![]),
                        nodo("lamp", "Lamp", vec![]),
                    ],
                ),
                nodo("tv", "TV", vec![]),
            ],
            ..Default::default()
        }
    }

    fn dati(figli: usize) -> Dati {
        let b = |k: f64| -> Vec<model::Bucket> {
            (0..24)
                .map(|i| model::Bucket {
                    start_ms: i * H,
                    kwh_in: k * (1 + i % 5) as f64,
                })
                .collect()
        };
        let nomi = [
            "room", "tv", "c3", "c4", "c5", "c6", "c7", "c8", "c9", "c10", "c11", "c12",
        ];
        Dati {
            serie: Some(model::Series {
                node: "house".into(),
                buckets: b(1.0),
                children: Some(
                    nomi[..figli]
                        .iter()
                        .map(|id| model::ChildSeries {
                            id: id.to_string(),
                            name: id.to_uppercase(),
                            buckets: b(0.5 / figli as f64),
                        })
                        .collect(),
                ),
                unattributed: Some(b(0.5)),
            }),
            prima: Some(model::Series {
                node: "house".into(),
                buckets: b(0.8),
                ..Default::default()
            }),
            ripartizione: Some(model::Breakdown {
                kwh_in: 60.0,
                children: nomi[..figli]
                    .iter()
                    .enumerate()
                    .map(|(i, id)| model::ChildEnergy {
                        id: id.to_string(),
                        name: id.to_uppercase(),
                        kwh: 30.0 / figli as f64 + i as f64 * 0.1,
                    })
                    .collect(),
                unattributed: Some(30.0),
            }),
            riepilogo: Some(model::Summary {
                house: 60.0,
                grid_import: Some(40.0),
                grid_export: Some(5.0),
                production: Some(25.0),
                self_consumption: Some(20.0),
                self_sufficiency_pct: Some(33.3),
            }),
            arrivati: true,
        }
    }

    fn scena(c: &Config, st: &Stato, d: &Dati) -> Scena {
        let mut px = Pixmap::new(c.w, c.h).unwrap();
        let e = energia();
        disegna(c, st, d, Some(&e), OGGI, &mut px, &misura, &parti)
    }

    fn ha(sc: &Scena, t: &str) -> bool {
        sc.testi.iter().any(|x| x.testo == t)
    }

    fn tocca(st: &mut Stato, sc: &Scena, a: &Azione) -> Option<Azione> {
        let (r, _) = sc.tasti.iter().find(|(_, x)| x == a).expect("the button");
        st.premi(r.x + r.w / 2.0, r.y + r.h / 2.0, sc);
        st.rilascia(sc)
    }

    #[test]
    fn the_wide_object_has_all_its_parts_inside_the_box() {
        let c = cfg(820, 590);
        let st = Stato::nuovo(&c, OGGI);
        let sc = scena(&c, &st, &dati(2));
        for t in ["House", "Day", "Month", "Year", "Today", "15 Dec 2026"] {
            assert!(
                ha(&sc, t),
                "{t}: {:?}",
                sc.testi.iter().map(|x| &x.testo).collect::<Vec<_>>()
            );
        }
        // Six tiles, with the words of the shared texts and the shared numbers.
        for t in [
            "Consumption",
            "60.0 kWh",
            "Import",
            "Export",
            "Production",
            "Self-sufficiency",
            "33 %",
        ] {
            assert!(ha(&sc, t), "{t}");
        }
        // 24 bars, each with a place for a finger; the legend of the outline.
        assert_eq!(
            sc.tasti
                .iter()
                .filter(|(_, a)| matches!(a, Azione::Barra(_)))
                .count(),
            24
        );
        assert!(ha(&sc, "Previous period"));
        // The breakdown: «ROOM» goes down, «TV» does not, «Not attributed» is last.
        assert!(ha(&sc, "ROOM ›") && ha(&sc, "TV") && ha(&sc, "Not attributed"));
        assert!(sc.tasti.contains(&(
            sc.tasti
                .iter()
                .find(|(_, a)| *a == Azione::Nodo("room".into()))
                .unwrap()
                .0,
            Azione::Nodo("room".into())
        )));
        assert!(!sc
            .tasti
            .iter()
            .any(|(_, a)| *a == Azione::Nodo("tv".into())));
        // Everything a finger hits is inside the box, and tall enough.
        for (r, a) in &sc.tasti {
            assert!(
                r.x >= 0.0 && r.y >= 0.0 && r.x + r.w <= 820.5 && r.y + r.h <= 590.5,
                "{a:?} {r:?}"
            );
            if !matches!(a, Azione::Barra(_)) {
                assert!(r.h >= LATO, "{a:?}");
            }
        }
        // In the wide box the breakdown is on the right of the bars.
        let l = sc.lista.unwrap();
        let barra = sc
            .tasti
            .iter()
            .find(|(_, a)| *a == Azione::Barra(23))
            .unwrap()
            .0;
        assert!(l.x >= barra.x + barra.w);
    }

    #[test]
    fn the_narrow_object_puts_the_breakdown_under_the_bars() {
        let c = cfg(400, 544);
        let st = Stato::nuovo(&c, OGGI);
        let sc = scena(&c, &st, &dati(2));
        let l = sc.lista.unwrap();
        let barra = sc
            .tasti
            .iter()
            .find(|(_, a)| *a == Azione::Barra(0))
            .unwrap()
            .0;
        assert!(l.y >= barra.y + barra.h - 0.5);
        assert!((l.w - 384.0).abs() < 0.5);
        // The tiles go on more rows: all six are there.
        assert!(ha(&sc, "Self-sufficiency"));
    }

    #[test]
    fn the_period_buttons_and_the_arrows_move_on_the_calendar() {
        let c = cfg(820, 590);
        let mut st = Stato::nuovo(&c, OGGI);
        let d = dati(2);
        let sc = scena(&c, &st, &d);
        // On the current period ▶ and «Today» take no tap.
        assert!(!sc
            .tasti
            .iter()
            .any(|(_, a)| matches!(a, Azione::Dopo | Azione::Oggi)));
        let a = tocca(&mut st, &sc, &Azione::Prima).unwrap();
        assert!(st.applica(a, OGGI));
        assert_eq!(
            st.data,
            Civil {
                year: 2026,
                month: 12,
                day: 14
            }
        );
        assert!(!st.segue_oggi);
        let sc = scena(&c, &st, &d);
        assert!(ha(&sc, "14 Dec 2026"));
        // The month of that day, then back and forward.
        let a = tocca(&mut st, &sc, &Azione::Periodo(Period::Month)).unwrap();
        assert!(st.applica(a, OGGI));
        assert_eq!(
            st.data,
            Civil {
                year: 2026,
                month: 12,
                day: 1
            }
        );
        assert!(st.segue_oggi, "December holds today");
        assert!(st.applica(Azione::Prima, OGGI));
        let sc = scena(&c, &st, &d);
        assert!(ha(&sc, "November 2026"));
        let a = tocca(&mut st, &sc, &Azione::Oggi).unwrap();
        assert!(st.applica(a, OGGI));
        assert!(st.corrente(OGGI) && st.segue_oggi);
        // Past the current period ▶ does nothing.
        assert!(!st.applica(Azione::Dopo, OGGI));
        // The year.
        assert!(st.applica(Azione::Periodo(Period::Year), OGGI));
        let sc = scena(&c, &st, &d);
        assert!(ha(&sc, "2026"));
        let (da, a, prima) = st.intervallo();
        assert_eq!((da.year, a.year, prima.year), (2026, 2027, 2025));
    }

    #[test]
    fn a_period_that_follows_today_moves_at_midnight() {
        let c = cfg(820, 590);
        let mut st = Stato::nuovo(&c, OGGI);
        let domani = Civil { day: 16, ..OGGI };
        assert!(st.segui(domani));
        assert_eq!(st.data, domani);
        // A period chosen by the operator stays.
        st.applica(Azione::Prima, domani);
        assert!(!st.segui(Civil { day: 17, ..OGGI }));
    }

    #[test]
    fn a_tap_on_a_row_goes_down_and_the_path_goes_up() {
        let c = cfg(820, 590);
        let mut st = Stato::nuovo(&c, OGGI);
        let d = dati(2);
        let sc = scena(&c, &st, &d);
        let a = tocca(&mut st, &sc, &Azione::Nodo("room".into())).unwrap();
        assert!(st.applica(a, OGGI));
        assert_eq!(st.nodo, "room");
        let sc = scena(&c, &st, &d);
        assert!(ha(&sc, "House") && ha(&sc, "Room"));
        // Under a group only «Consumption» stays in the tiles.
        assert!(ha(&sc, "Consumption") && !ha(&sc, "Import"));
        let a = tocca(&mut st, &sc, &Azione::Nodo("house".into())).unwrap();
        assert!(st.applica(a, OGGI));
        assert_eq!(st.nodo, "house");
    }

    #[test]
    fn a_tap_on_a_bar_fixes_its_value_until_the_next_tap() {
        let c = cfg(820, 590);
        let mut st = Stato::nuovo(&c, OGGI);
        let d = dati(2);
        let sc = scena(&c, &st, &d);
        let a = tocca(&mut st, &sc, &Azione::Barra(14)).unwrap();
        assert!(!st.applica(a, OGGI), "no new data for a fixed bar");
        let sc = scena(&c, &st, &d);
        // Hour 14 has 1 × (1 + 14 % 5) = 5 kWh.
        assert!(ha(&sc, "14:00: 5.00 kWh"));
        assert!(!ha(&sc, "Previous period"));
        let a = tocca(&mut st, &sc, &Azione::Barra(14)).unwrap();
        st.applica(a, OGGI);
        assert_eq!(st.barra, None);
    }

    #[test]
    fn a_long_breakdown_scrolls_with_the_finger_and_a_drag_is_not_a_tap() {
        let c = cfg(820, 420);
        let mut st = Stato::nuovo(&c, OGGI);
        let d = dati(12);
        let sc = scena(&c, &st, &d);
        let l = sc.lista.unwrap();
        assert!(sc.max_scorri > 0.0);
        let prime = sc.testi.len();
        st.premi(l.x + 30.0, l.y + l.h - 10.0, &sc);
        assert!(st.trascina(l.x + 30.0, l.y + l.h - 10.0 - 2.0 * LATO));
        assert_eq!(st.rilascia(&sc), None);
        assert_eq!(st.scorri, 2.0 * LATO);
        let sc2 = scena(&c, &st, &d);
        assert_eq!(sc2.testi.len(), prime, "the same number of whole rows");
        // A drag over the bars scrolls nothing.
        let b = sc
            .tasti
            .iter()
            .find(|(_, a)| *a == Azione::Barra(3))
            .unwrap()
            .0;
        st.premi(b.x + 2.0, b.y + 10.0, &sc);
        assert!(!st.trascina(b.x + 2.0, b.y + 80.0));
        assert_eq!(st.rilascia(&sc), None);
    }

    #[test]
    fn without_data_the_object_says_so_after_the_first_answer() {
        let c = cfg(820, 590);
        let st = Stato::nuovo(&c, OGGI);
        let sc = scena(&c, &st, &Dati::default());
        assert!(!ha(&sc, "No energy data"));
        let sc = scena(
            &c,
            &st,
            &Dati {
                arrivati: true,
                ..Default::default()
            },
        );
        assert!(ha(&sc, "No energy data"));
        // The header stays: the operator can go to another period.
        assert!(sc.tasti.iter().any(|(_, a)| *a == Azione::Prima));
    }

    #[test]
    fn n2_the_inks_follow_the_surface() {
        // N2 of the project object style: the object paints no background,
        // so the page decides. The test thread has no page: dark, as before.
        // Web twin: `energyInks` in `editor/src/canvas/chartInks.test.ts`.
        let c = cfg(820, 590);
        let st = Stato::nuovo(&c, OGGI);
        let sc = scena(
            &c,
            &st,
            &Dati {
                arrivati: true,
                ..Default::default()
            },
        );
        let nessuno = sc.testi.iter().find(|x| x.testo == "No energy data");
        assert_eq!(nessuno.map(|t| t.colore), Some(SUBTLE));
        assert_eq!(inchiostri(false).testo, TEXT);
        assert_eq!(inchiostri(false).tessera, TILE);
        let chiaro = inchiostri(true);
        assert_eq!(chiaro.testo, (0x0f, 0x17, 0x2a));
        assert_eq!(chiaro.tenue, (0x47, 0x55, 0x69));
        assert_eq!(chiaro.tessera, (0xf1, 0xf5, 0xf9));
        assert_eq!(chiaro.bordo_tessera, (0xcb, 0xd5, 0xe1));
    }

    #[test]
    fn midnight_of_a_date_is_a_day_of_the_panel() {
        let a = ms_di(Civil {
            year: 2026,
            month: 12,
            day: 15,
        });
        let b = ms_di(Civil {
            year: 2026,
            month: 12,
            day: 16,
        });
        assert_eq!(b - a, 24 * H as u64);
        assert_eq!(parti_locali(a as i64), (0, 15, 12));
    }
}
