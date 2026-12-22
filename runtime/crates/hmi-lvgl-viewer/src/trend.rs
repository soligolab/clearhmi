//! Il trend del pannello, disegnato come lo disegna il web (30-09-2026).
//!
//! Il maintainer, dopo aver cambiato stile della linea e sfondo di un trend sul
//! WP630: «prendi l'oggetto trend LVGL e completalo di tutte le funzioni».
//! Fino a quel giorno il trend LVGL era un `lv_chart` che onorava il colore
//! delle tracce e il range Y — nient'altro. E non poteva fare molto di più:
//! `lv_chart` ha **uno** stile di linea per tutte le serie, niente
//! riempimenti, niente bande, niente soglie, niente etichette degli assi, e
//! coordinate `i16` — un valore 0,37 finiva disegnato come 0.
//!
//! Qui il grafico si disegna in proprio, **con tiny-skia** (arriva già con
//! resvg, nessuna dipendenza nuova), su un buffer che `lvgl_render` copia in un
//! `lv_canvas`. Le scritte non passano da tiny-skia, che non ha testo: questo
//! modulo dice **cosa** scrivere e **dove** ([`Testo`]), e `lvgl_render` lo
//! scrive con etichette LVGL figlie del canvas, nel font del pannello.
//!
//! Il riferimento è `editor/src/canvas/TrendCanvas.tsx`, passo per passo:
//! stessi margini, stesse divisioni della griglia, stessi colori di ripiego,
//! stesse formule per le scale. Dove il pannello fa diversamente è per il
//! dito al posto del mouse, ed è detto dove succede ([`Stato::premi`]).
//!
//! Tutto ciò che decide qualcosa è puro e provato senza display: layout,
//! scale, formato di data e ora, tocchi. L'unica cosa che richiede LVGL è
//! misurare un testo, e la si riceve come funzione.

use std::collections::HashSet;

use hmi_core::trend_gesture as gesture;
use hmi_core::trend_grid::{
    trend_grid, trend_own_axis, TrendGridInput, TrendTick, TREND_ZERO_COLOR,
};
use hmi_core::trend_markers::{MarkerState, Side};
use hmi_core::trend_measures::format_reading;

use resvg::tiny_skia::{
    self, FillRule, LineJoin, Paint, PathBuilder, Pixmap, PixmapPaint, Rect, Stroke, StrokeDash,
    Transform,
};

pub type Rgb = (u8, u8, u8);

/// `PALETTE` di `TrendCanvas.tsx`.
pub const TAVOLOZZA: [Rgb; 6] = [
    (59, 130, 246),
    (34, 197, 94),
    (234, 179, 8),
    (239, 68, 68),
    (168, 85, 247),
    (6, 182, 212),
];

/// `TREND_FRAME_DEFAULT`: la cornice senza `axis_color`.
const CORNICE: Rgb = (0x33, 0x41, 0x55);
const AMBRA: Rgb = (0xf5, 0x9e, 0x0b);
const ROSSO: Rgb = (0xef, 0x44, 0x44);
const BLU: Rgb = (0x3b, 0x82, 0xf6);
/// `BAD_QUALITY_COLOR` of `TrendCanvas.tsx` (test of the rc.29, 23-11-2026):
/// neutral, since red belongs to alarms, and brighter than the grey of «waiting
/// for samples».
pub const BAD_QUALITY_COLOR: Rgb = (0xe2, 0xe8, 0xf0);
/// The grey of «waiting for samples» and «no tag configured».
const MESSAGE_GREY: Rgb = (0x47, 0x55, 0x69);
/// The measure markers (phase T5): the two of the pair, the others, and the
/// shade of the interval between the pair. The same as `MARKER_COLOR`,
/// `MARKER_OTHER_COLOR` and `MARKER_SPAN_FILL` of `TrendCanvas.tsx`.
pub const MARKER_COLOR: Rgb = (0xf5, 0x9e, 0x0b);
pub const MARKER_OTHER_COLOR: Rgb = (0x94, 0xa3, 0xb8);
const MARKER_SPAN_ALPHA: f32 = 0.08;

/// N2 of the project object style: a painted background is light. The same
/// rule as `surfaceIsLight` of `theme.ts`, through `surface_is_light`.
pub(crate) fn superficie_chiara(sfondo: Rgb) -> bool {
    let hex = format!("#{:02x}{:02x}{:02x}", sfondo.0, sfondo.1, sfondo.2);
    crate::lvgl_render::surface_is_light(Some(&hex))
}

/// The inks of the texts of the trend on its background (N2). On a dark
/// background the colours of before; on a light one a dark counterpart.
/// Twin of `trendInks` in `editor/src/canvas/chartInks.ts`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Inchiostri {
    pub bad_quality: Rgb,
    pub legenda: Rgb,
    pub legenda_nascosta: Rgb,
    pub campione_nascosto: Rgb,
    pub valore_corrente: Rgb,
    /// The axis labels without `axis_color` on a light background; on a
    /// dark one `Config::assi_predefinito` stays.
    pub assi_chiaro: Rgb,
}

pub(crate) fn inchiostri(chiaro: bool) -> Inchiostri {
    if chiaro {
        Inchiostri {
            bad_quality: (0x0f, 0x17, 0x2a),
            legenda: (0x0f, 0x17, 0x2a),
            legenda_nascosta: (0x94, 0xa3, 0xb8),
            campione_nascosto: (0xcb, 0xd5, 0xe1),
            valore_corrente: (0x47, 0x55, 0x69),
            assi_chiaro: (0x47, 0x55, 0x69),
        }
    } else {
        Inchiostri {
            bad_quality: BAD_QUALITY_COLOR,
            legenda: (0xcb, 0xd5, 0xe1),
            legenda_nascosta: (0x47, 0x55, 0x69),
            campione_nascosto: CORNICE,
            valore_corrente: (0x94, 0xa3, 0xb8),
            assi_chiaro: (0x47, 0x55, 0x69),
        }
    }
}

// ── Configurazione ──────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Tratto {
    Pieno,
    Tratteggio,
    Punti,
}

impl Tratto {
    pub fn da(s: Option<&str>) -> Tratto {
        match s {
            Some("dashed") => Tratto::Tratteggio,
            Some("dotted") => Tratto::Punti,
            _ => Tratto::Pieno,
        }
    }
    /// `DASH_MAP` di `TrendCanvas.tsx`.
    fn schema(self) -> Option<Vec<f32>> {
        match self {
            Tratto::Pieno => None,
            Tratto::Tratteggio => Some(vec![6.0, 3.0]),
            Tratto::Punti => Some(vec![1.0, 3.0]),
        }
    }
}

/// Una traccia, già risolta dal formato nuovo o da quello legacy.
#[derive(Debug, Clone, PartialEq)]
pub struct Traccia {
    pub tag: String,
    pub nome: String,
    pub colore: Rgb,
    pub spessore: f32,
    pub tratto: Tratto,
    pub riempi: bool,
    pub opacita_riempimento: f32,
    pub smussa: bool,
    pub scala_propria: bool,
    /// Visibilità **di partenza**: l'operatore la cambia toccando la legenda.
    pub nascosta: bool,
    /// The unit and the decimals of the tag, for the readings (phase T3).
    pub unit: Option<String>,
    pub decimals: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum OrdineData {
    Gma,
    Mga,
    Amg,
}

/// `TrendDateTimeConfig` di `TrendCanvas.tsx`, con gli stessi default.
#[derive(Debug, Clone, PartialEq)]
pub struct FormatoOra {
    pub ordine: OrdineData,
    pub separatore: String,
    pub h12: bool,
    pub secondi: bool,
    pub anno: bool,
    pub due_righe: bool,
    pub sempre_data: bool,
}

impl Default for FormatoOra {
    fn default() -> Self {
        FormatoOra {
            ordine: OrdineData::Gma,
            separatore: "/".into(),
            h12: false,
            secondi: false,
            anno: false,
            due_righe: true,
            sempre_data: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub w: u32,
    pub h: u32,
    pub tracce: Vec<Traccia>,
    pub finestra_s: f64,
    pub y_min: Option<f64>,
    pub y_max: Option<f64>,
    pub formato: FormatoOra,
    pub soglie: bool,
    pub warn_low: Option<f64>,
    pub warn_high: Option<f64>,
    pub alarm_low: Option<f64>,
    pub alarm_high: Option<f64>,
    pub marcatori: bool,
    pub log: bool,
    pub unita: Option<String>,
    pub sfondo: Rgb,
    /// Cornice ed etichette degli assi: `axis_color`, se c'è.
    pub assi: Option<Rgb>,
    /// Le etichette senza `axis_color` (il colore predefinito del tipo).
    pub assi_predefinito: Rgb,
    pub griglia: Rgb,
    /// The grid of the bar chart, phase G1 (`hmi_core::trend_grid`):
    /// `grid_style`, `grid_line_width`, `grid_major_every`, `zero_line`.
    /// `None`: the lines at the ticks, 1 px, solid, no zero line.
    pub grid_style: Option<String>,
    pub grid_width: Option<f64>,
    pub grid_major_every: Option<f64>,
    pub zero_line: Option<bool>,
    pub passo_pan_s: Option<f64>,
    /// `trend_button_pct`: the side of the buttons in % of the shorter side
    /// ([`gesture::button_side`]). `None`: 10 %.
    pub pulsanti_pct: Option<f64>,
    /// `trend_max_markers` as it is in the object (phase T5); the rules of
    /// `hmi_core::trend_markers::max_markers` keep it in 2..6.
    pub max_markers: Option<f64>,
    pub lingua: String,
    /// Il corpo del testo del grafico (21-10-2026): numeri degli assi,
    /// etichette del tempo, legenda; il riquadro di lettura e il tooltip
    /// stanno un punto sopra. La cornice — messaggio «nessun dato», lettere
    /// dei cursori, pulsanti — non lo segue: non e' testo dell'utente.
    pub corpo: u16,
    /// N3: the corner radius of the box (`corner_radius`). 0 = the square
    /// box of before; the canvas clips its corners with the same radius.
    pub raggio: f32,
}

impl Config {
    fn n(&self) -> usize {
        self.tracce.len()
    }
    /// Il range Y fisso vale solo con entrambi i limiti e non entrambi zero —
    /// `autoFit` di `TrendCanvas.tsx`.
    fn range_fisso(&self, zoom_y: Option<(f64, f64)>) -> Option<(f64, f64)> {
        if let Some(z) = zoom_y {
            return Some(z);
        }
        match (self.y_min, self.y_max) {
            (Some(lo), Some(hi)) if lo != 0.0 || hi != 0.0 => Some((lo, hi)),
            _ => None,
        }
    }
    fn passo_pan_ms(&self) -> u64 {
        (self.passo_pan_s.unwrap_or(self.finestra_s * 0.25) * 1000.0)
            .round()
            .max(1000.0) as u64
    }
}

// ── Dati ────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Campione {
    pub ts: u64,
    /// `None`: un campione che non è un numero — la penna si alza.
    pub v: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Secchio {
    pub ts: u64,
    pub min: f64,
    pub max: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Marcatore {
    pub ts: u64,
    pub colore: Rgb,
    pub messaggio: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Dati {
    /// Una per traccia, in ordine di tempo.
    pub serie: Vec<Vec<Campione>>,
    /// La banda min/max per traccia, solo quando i dati arrivano a secchi.
    pub bande: Vec<Vec<Secchio>>,
    pub allarmi: Vec<Marcatore>,
    /// Per trace: the LIVE quality is Bad (test of the rc.29, 23-11-2026). It
    /// comes from the tag snapshot, not from the history: `ancora` prolongs a
    /// Bad sample to now and buckets carry no quality, so the history alone
    /// drew a Bad tag as a valid flat line.
    pub live_bad: Vec<bool>,
}

impl Dati {
    fn is_bad(&self, i: usize) -> bool {
        self.live_bad.get(i).copied().unwrap_or(false)
    }
}

// ── Stato dell'operatore ────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq)]
pub struct Stato {
    pub nascoste: HashSet<usize>,
    /// What the trend shows: the live window, the window moved with ◀/▶, and
    /// the zooms on top (`hmi_core::trend_gesture::View`, the same stack as the
    /// web; plan 2026-12-10, T2).
    pub vista: gesture::View,
    /// The pan in progress, in pixels: the viewer moves the cached background
    /// by this much, and asks for the new range at the release.
    pub pan_px: Option<f32>,
    /// Il gesto in corso: la macchina comune col web
    /// (`hmi_core::trend_gesture`, piano 2026-12-10, T1).
    pub gesto: gesture::State,
    /// La lettura di passaggio: la x del dito che legge.
    pub lettura: Option<f32>,
    /// Il riquadro dello zoom mentre si seleziona: x0, y0, x1, y1, and whether
    /// it takes the values too (`with_y` of the machine).
    pub selezione: Option<(f32, f32, f32, f32, bool)>,
    /// The context of the gesture taken when the finger goes down: the moves
    /// have no scene, but the machine needs the plot (the zoom box with Y).
    contesto_giu: gesture::Context,
    /// La finestra dei valori fissata (10-12-2026, il maintainer: «se premo in
    /// un punto si mostra la finestra e rimane in quel punto»): un istante, così
    /// scorre coi dati.
    pub pin: Option<u64>,
    /// A schermo intero (18-10-2026): il trend copre tutto il display, e in
    /// basso compaiono i preset di tempo, come nella vista espansa del web.
    pub espanso: bool,
    /// La finestra della diretta scelta con un preset; `None` = quella del
    /// progetto (`window_s`).
    pub preset_s: Option<f64>,
    /// The measure markers of the full screen (phase T5): a tap on the plot
    /// puts one, a tap on one removes it. They go when the trend goes back
    /// to its box, as on the web when the expanded view closes.
    pub markers: MarkerState,
    /// The measures of the pair, with their interval: the viewer writes them
    /// when the poller answers.
    pub measures: Option<((u64, u64), crate::client::MeasuresAnswer)>,
    /// The list of the traces, open (test of the 15-12-2026): a legend too
    /// long for its row is one entry, and a tap on it opens this list at full
    /// screen. While it is open it takes every touch.
    pub menu: Option<MenuTracce>,
}

/// The open list of the traces: how far it is scrolled, and the finger on it.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MenuTracce {
    /// The scroll of the rows, in px.
    pub scorri: f32,
    /// The finger down: its y and the scroll at that time.
    giu: Option<(f32, f32)>,
    /// The last place of the finger.
    ultimo: (f32, f32),
    /// The finger moved more than a tap: it scrolls, and the lift toggles nothing.
    mosso: bool,
    /// The most the rows scroll, from the scene when the finger went down.
    max: f32,
}

/// The height of a row of the list of the traces: what a finger needs, as
/// `TOUCH_MIN` of the web.
pub const MENU_ROW_H: f32 = 44.0;
const MENU_PX: u16 = 14;

/// I preset della vista espansa: gli stessi del web (`TrendExpanded.tsx`),
/// tranne «tutto» e «personalizzato», che vogliono un calendario. `0` = la
/// finestra del progetto.
pub const PRESET_S: [u32; 5] = [0, 3_600, 8 * 3_600, 24 * 3_600, 7 * 86_400];

/// Il più forte di due esiti: un rilascio può fare più cose insieme.
fn piu_forte(a: Esito, b: Esito) -> Esito {
    let peso = |e: Esito| match e {
        Esito::Niente => 0,
        Esito::Ridisegna => 1,
        Esito::NuovoIntervallo => 2,
        Esito::Espandi => 3,
    };
    if peso(b) > peso(a) {
        b
    } else {
        a
    }
}

impl Stato {
    pub fn nuovo(cfg: &Config) -> Stato {
        Stato {
            nascoste: cfg
                .tracce
                .iter()
                .enumerate()
                .filter(|(_, t)| t.nascosta)
                .map(|(i, _)| i)
                .collect(),
            vista: gesture::View::default(),
            pan_px: None,
            gesto: gesture::State::default(),
            lettura: None,
            selezione: None,
            contesto_giu: gesture::Context::default(),
            pin: None,
            espanso: false,
            preset_s: None,
            markers: MarkerState::default(),
            measures: None,
            menu: None,
        }
    }

    /// The interval of the measures that the trend wants now: only at full
    /// screen, with a pair of markers at two different instants.
    pub fn measures_wanted(&self) -> Option<(u64, u64)> {
        if !self.espanso {
            return None;
        }
        self.markers.range().map(|r| (r.from_ms, r.to_ms))
    }

    /// La finestra della diretta, in ms: il preset scelto o quella del progetto.
    pub fn finestra_ms(&self, cfg: &Config) -> u64 {
        (self.preset_s.unwrap_or(cfg.finestra_s) * 1000.0) as u64
    }

    /// L'intervallo di tempo da mostrare e da chiedere allo storico.
    pub fn intervallo(&self, cfg: &Config, ora_ms: u64) -> (u64, u64) {
        let r = self.vista.range(self.finestra_ms(cfg), ora_ms);
        (r.from_ms, r.to_ms)
    }

    pub fn in_diretta(&self) -> bool {
        self.vista.is_live()
    }

    /// One operation on the view: `true` if the range changed.
    fn cambia_vista(&mut self, op: gesture::ViewOp, cfg: &Config, ora_ms: u64) -> bool {
        let v = self.vista.apply(&op, self.finestra_ms(cfg), ora_ms);
        let cambiata = v != self.vista;
        self.vista = v;
        cambiata
    }

    /// Il dito è appoggiato.
    pub fn dito_giu(&self) -> bool {
        self.gesto.down()
    }

    /// The one marker of the full screen: it shows the values at its time, as
    /// the pinned window does in the box. With two the band has the measures.
    pub fn sole_marker(&self) -> Option<u64> {
        match (self.espanso, self.markers.markers.as_slice()) {
            (true, [m]) => Some(m.ts.max(0.0) as u64),
            _ => None,
        }
    }

    /// Something is drawn over the background (`disegna_dito`): the viewer
    /// keeps a copy of the background to draw it again without the plot.
    pub fn sopra_il_fondo(&self) -> bool {
        self.dito_giu() || self.pin.is_some() || self.sole_marker().is_some() || self.menu.is_some()
    }

    /// A touch on the open list of the traces. `None`: the list is closed.
    fn tocco_menu(&mut self, x: f32, y: f32, giu: bool, scena: Option<&Scena>) -> Option<bool> {
        let m = self.menu.as_mut()?;
        if giu {
            m.giu = Some((y, m.scorri));
            m.mosso = false;
            m.max = scena
                .and_then(|s| s.menu.as_ref())
                .map_or(0.0, |v| v.max_scorri);
        }
        m.ultimo = (x, y);
        let Some((y0, s0)) = m.giu else {
            return Some(false);
        };
        if (y - y0).abs() > gesture::MOVE_THRESHOLD_PX as f32 {
            m.mosso = true;
        }
        if !m.mosso {
            return Some(giu);
        }
        let prima = m.scorri;
        m.scorri = (s0 - (y - y0)).clamp(0.0, m.max);
        Some(m.scorri != prima)
    }

    /// The finger lifts from the open list: a tap toggles a trace, turns all
    /// on or off, or (outside the list) closes it.
    fn rilascia_menu(&mut self, cfg: &Config, scena: &Scena) -> Option<Esito> {
        let m = self.menu.as_mut()?;
        let era_giu = m.giu.take().is_some();
        if !era_giu || m.mosso {
            return Some(Esito::Ridisegna);
        }
        let (x, y) = m.ultimo;
        let dentro = |r: &Rett| x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h;
        let Some(v) = scena.menu.as_ref() else {
            self.menu = None;
            return Some(Esito::Ridisegna);
        };
        if dentro(&v.tutte) {
            self.nascoste.clear();
        } else if dentro(&v.nessuna) {
            self.nascoste = (0..cfg.n()).collect();
        } else if let Some((_, i)) = v.righe.iter().find(|(r, _)| dentro(r)) {
            if !self.nascoste.remove(i) {
                self.nascoste.insert(*i);
            }
        } else if !dentro(&v.pannello) {
            self.menu = None;
        }
        Some(Esito::Ridisegna)
    }

    /// Il contesto del gesto. Without a scene (the moves) it is the one taken
    /// when the finger went down; the release takes it again from the scene:
    /// the plot, the legend, the buttons and the finger margin.
    fn contesto(&self, scena: Option<&Scena>) -> gesture::Context {
        let mut c = gesture::Context {
            zoomed: !self.vista.zooms.is_empty(),
            pan_enabled: true,
            // At full screen a tap puts a marker (phase T5), as in the
            // expanded view of the web.
            markers_mode: self.espanso,
            ..Default::default()
        };
        let Some(sc) = scena else {
            return gesture::Context {
                zoomed: c.zoomed,
                pan_enabled: c.pan_enabled,
                ..self.contesto_giu.clone()
            };
        };
        // The finger margin around the pinned line is the side of the buttons
        // (collaudo of the dev.42, 11-12-2026).
        c.finger_margin_px = Some(sc.lato as f64);
        let r = |r: &Rett| gesture::Rect {
            x: r.x as f64,
            y: r.y as f64,
            w: r.w as f64,
            h: r.h as f64,
        };
        c.legend_menu = sc.menu_legenda.as_ref().map(r);
        c.legend = sc
            .legenda
            .iter()
            .map(|(rt, i)| gesture::LegendEntry {
                rect: r(rt),
                index: *i,
            })
            .collect();
        c.buttons = sc
            .pulsanti
            .iter()
            .enumerate()
            .map(|(id, (rt, _))| gesture::Button {
                rect: r(rt),
                id: id as u32,
            })
            .collect();
        if let Some(d) = sc.dominio {
            c.plot = gesture::Rect {
                x: d.sx as f64,
                y: d.alto as f64,
                w: d.plot_w as f64,
                h: d.plot_h as f64,
            };
            c.pin_x = self
                .pin
                .map(|ts| d.x_di(ts) as f64)
                .filter(|x| *x >= c.plot.x && *x <= c.plot.x + c.plot.w);
            if self.espanso {
                c.marker_xs = self
                    .markers
                    .markers
                    .iter()
                    .map(|m| d.x_di(m.ts.max(0.0) as u64) as f64)
                    .collect();
            }
        }
        c
    }

    fn passo(
        &mut self,
        e: gesture::Event,
        scena: Option<&Scena>,
        cfg: Option<&Config>,
        ora_ms: u64,
    ) -> (bool, Esito) {
        let (stato, effetti) = gesture::step(&self.gesto, &e, &self.contesto(scena));
        self.gesto = stato;
        let mut dito = false;
        let mut esito = Esito::Niente;
        for f in effetti {
            match f {
                gesture::Effect::Read { x } => {
                    dito |= self.lettura != Some(x as f32);
                    self.lettura = Some(x as f32);
                }
                gesture::Effect::ReadEnd => {
                    dito |= self.lettura.is_some();
                    self.lettura = None;
                }
                gesture::Effect::SelectBox {
                    x0,
                    y0,
                    x1,
                    y1,
                    with_y,
                } => {
                    self.selezione = Some((x0 as f32, y0 as f32, x1 as f32, y1 as f32, with_y));
                    dito = true;
                }
                gesture::Effect::SelectEnd => {
                    dito |= self.selezione.is_some();
                    self.selezione = None;
                }
                gesture::Effect::Zoom {
                    x0,
                    y0,
                    x1,
                    y1,
                    with_y,
                } => {
                    if let Some(sc) = scena {
                        esito = piu_forte(
                            esito,
                            self.zoom(sc, x0 as f32, y0 as f32, x1 as f32, y1 as f32, with_y),
                        );
                    }
                }
                gesture::Effect::Pin { x } => {
                    if let Some(d) = scena.and_then(|sc| sc.dominio) {
                        self.pin = Some(d.ts_di(x as f32));
                        esito = piu_forte(esito, Esito::Ridisegna);
                    }
                }
                gesture::Effect::Unpin => {
                    self.pin = None;
                    esito = piu_forte(esito, Esito::Ridisegna);
                }
                gesture::Effect::Legend { index } => {
                    if !self.nascoste.remove(&index) {
                        self.nascoste.insert(index);
                    }
                    esito = piu_forte(esito, Esito::Ridisegna);
                }
                gesture::Effect::LegendMenu => {
                    // The list opens at full screen: there it has the room
                    // for rows as tall as a finger.
                    if let Some(cfg) = cfg {
                        let e = if self.espanso {
                            Esito::Ridisegna
                        } else {
                            self.pulsante(cfg, Pulsante::Espandi, ora_ms)
                        };
                        self.menu = Some(MenuTracce::default());
                        esito = piu_forte(esito, e);
                    }
                }
                gesture::Effect::Button { id } => {
                    if let (Some(sc), Some(cfg)) = (scena, cfg) {
                        if let Some((_, p)) = sc.pulsanti.get(id as usize) {
                            esito = piu_forte(esito, self.pulsante(cfg, *p, ora_ms));
                        }
                    }
                }
                // The pan inside a zoom (T2): the viewer moves the cached
                // background while the finger is down, and the release asks
                // for the new range.
                gesture::Effect::PanPreview { dx } => {
                    self.pan_px = Some(dx as f32);
                    dito = true;
                }
                gesture::Effect::PanCommit { dx } => {
                    self.pan_px = None;
                    dito = true;
                    if let (Some(d), Some(cfg)) = (scena.and_then(|sc| sc.dominio), cfg) {
                        let r = self.vista.range(self.finestra_ms(cfg), ora_ms);
                        let delta_ms =
                            gesture::pan_delta_ms(dx, d.plot_w as f64, r.to_ms - r.from_ms);
                        if self.cambia_vista(gesture::ViewOp::Pan { delta_ms }, cfg, ora_ms) {
                            esito = piu_forte(esito, Esito::NuovoIntervallo);
                        }
                    }
                }
                gesture::Effect::PanCancel => {
                    self.pan_px = None;
                    dito = true;
                }
                // The measure markers (phase T5).
                gesture::Effect::Marker { x } => {
                    if let (Some(d), Some(cfg)) = (scena.and_then(|sc| sc.dominio), cfg) {
                        self.markers = self.markers.add(d.ts_di(x as f32) as f64, cfg.max_markers);
                        esito = piu_forte(esito, Esito::Ridisegna);
                    }
                }
                gesture::Effect::MarkerRemove { index } => {
                    if let Some(m) = self.markers.markers.get(index) {
                        self.markers = self.markers.remove(m.n);
                        esito = piu_forte(esito, Esito::Ridisegna);
                    }
                }
            }
        }
        if dito && esito == Esito::Niente {
            esito = Esito::Ridisegna;
        }
        (dito, esito)
    }

    /// Il dito si appoggia.
    ///
    /// Sul web il mouse ha due gesti — passarci sopra legge i valori,
    /// trascinare seleziona uno zoom — e il dito ne ha uno solo. Qui:
    /// **trascinare legge** (il gesto che serve di più su un pannello), e
    /// **tenere fermo mezzo secondo e poi trascinare seleziona uno zoom**. Un
    /// tocco ferma la finestra dei valori (10-12-2026).
    pub fn premi(&mut self, x: f32, y: f32, scena: &Scena, ora_ms: u64) {
        if self.tocco_menu(x, y, true, Some(scena)).is_some() {
            return;
        }
        let e = gesture::Event::Down {
            x: x as f64,
            y: y as f64,
            t: ora_ms,
            kind: gesture::PointerKind::Finger,
            shift: false,
        };
        self.contesto_giu = self.contesto(Some(scena));
        self.passo(e, None, None, ora_ms);
    }

    /// Il dito si muove. `true` se c'è da ridisegnare il dito.
    pub fn trascina(&mut self, x: f32, y: f32, ora_ms: u64) -> bool {
        if let Some(cambia) = self.tocco_menu(x, y, false, None) {
            return cambia;
        }
        let e = gesture::Event::Move {
            x: x as f64,
            y: y as f64,
            t: ora_ms,
        };
        self.passo(e, None, None, ora_ms).0
    }

    /// Il tempo passa col dito fermo: dopo mezzo secondo diventa una selezione.
    /// `true` se c'è da ridisegnare il dito.
    pub fn tieni(&mut self, ora_ms: u64) -> bool {
        if self.menu.is_some() {
            return false;
        }
        self.passo(gesture::Event::Tick { t: ora_ms }, None, None, ora_ms)
            .0
    }

    /// Il dito scivola via o il gesto si perde: niente zoom e niente finestra.
    pub fn annulla(&mut self) {
        if let Some(m) = self.menu.as_mut() {
            m.giu = None;
            return;
        }
        self.passo(gesture::Event::Cancel, None, None, 0);
    }

    /// Il dito si alza. Dice cosa è cambiato.
    pub fn rilascia(&mut self, cfg: &Config, scena: &Scena, ora_ms: u64) -> Esito {
        if let Some(e) = self.rilascia_menu(cfg, scena) {
            return e;
        }
        let e = gesture::Event::Up {
            x: self.gesto.x,
            y: self.gesto.y,
            t: ora_ms,
        };
        self.passo(e, Some(scena), Some(cfg), ora_ms).1
    }

    fn zoom(&mut self, scena: &Scena, x0: f32, y0: f32, x1: f32, y1: f32, con_y: bool) -> Esito {
        let Some(d) = scena.dominio else {
            return Esito::Ridisegna;
        };
        let (a, b) = (d.ts_di(x0), d.ts_di(x1));
        let (da, a_) = (a.min(b), a.max(b));
        if a_ <= da + 100 {
            return Esito::Ridisegna;
        }
        let y = if con_y && d.y_invertibile {
            let inv =
                |py: f32| d.y_lo + ((d.alto + d.plot_h - py) / d.plot_h) as f64 * (d.y_hi - d.y_lo);
            let (v1, v2) = (inv(y0), inv(y1));
            Some((v1.min(v2), v1.max(v2)))
        } else {
            None
        };
        let range = gesture::TimeRange::new(da, a_, y);
        self.vista = self.vista.apply(&gesture::ViewOp::Zoom { range }, 0, 0);
        Esito::NuovoIntervallo
    }

    fn pulsante(&mut self, cfg: &Config, p: Pulsante, ora_ms: u64) -> Esito {
        // Il passo dei ◀/▶ segue la finestra del preset (un quarto, come
        // `passo_pan_ms`), a meno che il progetto non ne dichiari uno.
        let passo = match (cfg.passo_pan_s, self.preset_s) {
            (None, Some(s)) => ((s * 250.0).round() as u64).max(1000),
            _ => cfg.passo_pan_ms(),
        };
        let op = match p {
            Pulsante::Espandi => {
                self.espanso = !self.espanso;
                // A tap at full screen puts a marker: a pinned window from the
                // box would stay there with no way to remove it. The markers
                // belong to the full screen (phase T5).
                self.pin = None;
                if !self.espanso {
                    self.markers = MarkerState::default();
                    self.measures = None;
                }
                if !self.espanso && self.preset_s.is_some() {
                    // Tornando al riquadro si torna alla finestra del progetto.
                    self.preset_s = None;
                    self.vista = gesture::View::default();
                }
                return Esito::Espandi;
            }
            Pulsante::Preset(s) => {
                // A preset clears the zooms and ◀/▶.
                self.preset_s = (s > 0).then_some(s as f64);
                self.vista = gesture::View::default();
                return Esito::NuovoIntervallo;
            }
            Pulsante::MarkerFrom | Pulsante::MarkerTo => {
                let side = if p == Pulsante::MarkerFrom {
                    Side::From
                } else {
                    Side::To
                };
                self.markers = self.markers.cycle(side);
                return Esito::Ridisegna;
            }
            Pulsante::ClearMarkers => {
                self.markers = MarkerState::default();
                return Esito::Ridisegna;
            }
            Pulsante::Ripristina => gesture::ViewOp::Reset,
            Pulsante::ZoomBack => gesture::ViewOp::ZoomBack,
            Pulsante::Indietro => gesture::ViewOp::StepBack { step_ms: passo },
            Pulsante::Avanti => gesture::ViewOp::StepForward { step_ms: passo },
        };
        if self.cambia_vista(op, cfg, ora_ms) {
            Esito::NuovoIntervallo
        } else {
            Esito::Niente
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Esito {
    Niente,
    Ridisegna,
    /// Cambia l'intervallo: i dati vanno richiesti di nuovo.
    NuovoIntervallo,
    /// Entra o esce dallo schermo intero: cambia la misura del riquadro, e con
    /// un preset anche l'intervallo.
    Espandi,
}

// ── Scena: quello che il disegno lascia a chi scrive i testi e ai tocchi ────

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rett {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rett {
    /// Il rettangolo che contiene tutti e due.
    pub fn unione(self, o: Rett) -> Rett {
        let (x0, y0) = (self.x.min(o.x), self.y.min(o.y));
        let (x1, y1) = (
            (self.x + self.w).max(o.x + o.w),
            (self.y + self.h).max(o.y + o.h),
        );
        Rett {
            x: x0,
            y: y0,
            w: x1 - x0,
            h: y1 - y0,
        }
    }

    fn allarga(self, m: f32) -> Rett {
        Rett {
            x: self.x - m,
            y: self.y - m,
            w: self.w + 2.0 * m,
            h: self.h + 2.0 * m,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pulsante {
    Indietro,
    Avanti,
    Ripristina,
    /// ↶: back to the zoom before (T2).
    ZoomBack,
    /// ⤢ / ⤡: schermo intero e ritorno.
    Espandi,
    /// Un preset di tempo della vista espansa (secondi, `0` = del progetto).
    Preset(u32),
    /// «from» and «to» of the measures (phase T5): the panel has no menus,
    /// so each tap goes to the next marker.
    MarkerFrom,
    MarkerTo,
    /// «Clear markers».
    ClearMarkers,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Orizz {
    Sx,
    Centro,
    Dx,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Vert {
    Alto,
    Mezzo,
    Basso,
}

/// Una scritta: il punto d'aggancio e come si allinea a quel punto, come
/// `textAlign`/`textBaseline` del canvas web.
#[derive(Debug, Clone, PartialEq)]
pub struct Testo {
    pub x: f32,
    pub y: f32,
    pub testo: String,
    pub colore: Rgb,
    pub px: u16,
    pub orizz: Orizz,
    pub vert: Vert,
    /// A turned text (bar chart, phase B4): the angle in degrees,
    /// counterclockwise, around the anchor point. 0: not turned.
    pub angolo: f32,
    /// A bold text (the value of the gauge, phase 1 of the gauge plan).
    pub grassetto: bool,
}

/// La mappatura dell'ultimo disegno, per tradurre un tocco in tempo e valore.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dominio {
    pub t_min: u64,
    pub t_span: u64,
    pub sx: f32,
    pub plot_w: f32,
    pub alto: f32,
    pub plot_h: f32,
    pub y_lo: f64,
    pub y_hi: f64,
    /// Lo zoom in verticale vale solo sulla scala condivisa lineare.
    pub y_invertibile: bool,
}

impl Dominio {
    /// La x di un istante.
    pub fn x_di(&self, ts: u64) -> f32 {
        self.sx + ((ts as f64 - self.t_min as f64) / self.t_span as f64) as f32 * self.plot_w
    }

    /// L'istante di una x, dentro il grafico.
    pub fn ts_di(&self, x: f32) -> u64 {
        let f = ((x - self.sx) / self.plot_w).clamp(0.0, 1.0) as f64;
        (self.t_min as f64 + f * self.t_span as f64) as u64
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Scena {
    pub testi: Vec<Testo>,
    pub legenda: Vec<(Rett, usize)>,
    /// The entry «Traces n/m», drawn in place of a legend too long for its row.
    pub menu_legenda: Option<Rett>,
    /// The open list of the traces: where a finger hits it.
    pub menu: Option<MenuScena>,
    pub pulsanti: Vec<(Rett, Pulsante)>,
    /// The side of the buttons ([`gesture::button_side`]): also the finger
    /// margin around the pinned line.
    pub lato: f32,
    pub dominio: Option<Dominio>,
    /// Le scale dell'ultimo fondo: servono a [`disegna_dito`], che non lo rifà.
    scale: Vec<(usize, Scala)>,
    condivisa: Option<Scala>,
}

/// The open list of the traces, as drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct MenuScena {
    pub pannello: Rett,
    pub tutte: Rett,
    pub nessuna: Rett,
    /// The rows in view, with the index of their trace.
    pub righe: Vec<(Rett, usize)>,
    pub max_scorri: f32,
}

// ── Formato dei numeri e delle ore ──────────────────────────────────────────

/// `Number.prototype.toFixed` di JavaScript: la metà si arrotonda lontano da
/// zero (32,5 → «33»), mentre `format!("{:.0}")` di Rust la porta al pari
/// («32»). Una tacca che dice un numero diverso dal web è una divergenza vera.
pub fn to_fixed(v: f64, d: usize) -> String {
    hmi_core::trend_measures::to_fixed(v, d)
}

/// `fmtValue` di `TrendCanvas.tsx`, shared with the web since phase T3
/// (`hmi_core::trend_measures::format_value`).
pub fn fmt_valore(v: f64) -> String {
    hmi_core::trend_measures::format_value(v)
}

/// `fmtOffset` di `TrendCanvas.tsx`: «45s», «12m», «2h05m».
pub fn fmt_scostamento(ms: u64) -> String {
    let tot_min = (ms as f64 / 60000.0).round() as u64;
    if tot_min < 1 {
        return format!("{}s", (ms as f64 / 1000.0).round() as u64);
    }
    if tot_min < 60 {
        return format!("{tot_min}m");
    }
    let (h, m) = (tot_min / 60, tot_min % 60);
    if m == 0 {
        format!("{h}h")
    } else {
        format!("{h}h{m:02}m")
    }
}

/// Un istante nell'ora del pannello.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OraLocale {
    pub anno: i32,
    pub mese: u32,
    pub giorno: u32,
    pub ora: u32,
    pub minuto: u32,
    pub secondo: u32,
}

/// L'ora locale del pannello, dal fuso di sistema.
pub fn ora_locale(ts_ms: u64) -> OraLocale {
    let t = (ts_ms / 1000) as libc::time_t;
    // SAFETY: `localtime_r` scrive solo nella struct che le si passa.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    unsafe {
        libc::localtime_r(&t, &mut tm);
    }
    OraLocale {
        anno: tm.tm_year + 1900,
        mese: (tm.tm_mon + 1) as u32,
        giorno: tm.tm_mday as u32,
        ora: tm.tm_hour as u32,
        minuto: tm.tm_min as u32,
        secondo: tm.tm_sec as u32,
    }
}

/// `fmtDateTimeParts` di `TrendCanvas.tsx`: una riga, o due (data sopra, ora
/// sotto) quando si mostra la data e `due_righe` è acceso.
pub fn fmt_data_ora(o: OraLocale, span_ms: u64, f: &FormatoOra) -> (String, Option<String>) {
    let (ore, suffisso) = if f.h12 {
        let s = if o.ora >= 12 { " PM" } else { " AM" };
        let h = o.ora % 12;
        ((if h == 0 { 12 } else { h }).to_string(), s)
    } else {
        (format!("{:02}", o.ora), "")
    };
    let sec = if f.secondi {
        format!(":{:02}", o.secondo)
    } else {
        String::new()
    };
    let ora = format!("{ore}:{:02}{sec}{suffisso}", o.minuto);
    if !(f.sempre_data || span_ms > 86_400_000) {
        return (ora, None);
    }
    let (g, m, a) = (
        format!("{:02}", o.giorno),
        format!("{:02}", o.mese),
        o.anno.to_string(),
    );
    // «ymd» senza anno non ha senso: diventa «mdy», come sul web.
    let ordine = if !f.anno && f.ordine == OrdineData::Amg {
        OrdineData::Mga
    } else {
        f.ordine
    };
    let campi: Vec<&str> = match (ordine, f.anno) {
        (OrdineData::Amg, _) => vec![&a, &m, &g],
        (OrdineData::Gma, true) => vec![&g, &m, &a],
        (OrdineData::Gma, false) => vec![&g, &m],
        (OrdineData::Mga, true) => vec![&m, &g, &a],
        (OrdineData::Mga, false) => vec![&m, &g],
    };
    let data = campi.join(&f.separatore);
    if f.due_righe {
        (data, Some(ora))
    } else {
        (format!("{data} {ora}"), None)
    }
}

// ── Scale ───────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq)]
struct Scala {
    lo: f64,
    hi: f64,
    log: bool,
}

impl Scala {
    /// Dal minimo e massimo visti: senza dati 0..1, piatta ±0,5 — come sul web.
    fn da_estremi(lo: f64, hi: f64) -> (f64, f64) {
        let (mut lo, mut hi) = (lo, hi);
        if !lo.is_finite() || !hi.is_finite() {
            lo = 0.0;
            hi = 1.0;
        }
        if lo == hi {
            lo -= 0.5;
            hi += 0.5;
        }
        (lo, hi)
    }
    /// Frazione dal basso (0) all'alto (1).
    fn frazione(&self, v: f64) -> f64 {
        if self.log {
            let (l_lo, l_hi) = (self.lo.log10(), self.hi.log10());
            (v.max(self.lo).log10() - l_lo) / (l_hi - l_lo).max(1e-9)
        } else {
            (v - self.lo) / (self.hi - self.lo).max(1e-9)
        }
    }
}

fn estremi<'a>(
    campioni: impl Iterator<Item = &'a Campione>,
    secchi: impl Iterator<Item = &'a Secchio>,
) -> (f64, f64) {
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for c in campioni {
        if let Some(v) = c.v {
            lo = lo.min(v);
            hi = hi.max(v);
        }
    }
    // La banda entra nel dominio, o i picchi uscirebbero dal grafico.
    for s in secchi {
        lo = lo.min(s.min);
        hi = hi.max(s.max);
    }
    (lo, hi)
}

// ── Disegno ─────────────────────────────────────────────────────────────────

fn colore(c: Rgb, a: f32) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8(c.0, c.1, c.2, (a.clamp(0.0, 1.0) * 255.0).round() as u8);
    p.anti_alias = true;
    p
}

fn tratto(w: f32, schema: Option<Vec<f32>>) -> Stroke {
    let mut s = Stroke {
        width: w,
        line_join: LineJoin::Round,
        ..Default::default()
    };
    if let Some(d) = schema {
        s.dash = StrokeDash::new(d, 0.0);
    }
    s
}

#[allow(clippy::too_many_arguments)]
fn linea(px: &mut Pixmap, x0: f32, y0: f32, x1: f32, y1: f32, c: Rgb, a: f32, st: &Stroke) {
    let mut pb = PathBuilder::new();
    pb.move_to(x0, y0);
    pb.line_to(x1, y1);
    if let Some(p) = pb.finish() {
        px.stroke_path(&p, &colore(c, a), st, Transform::identity(), None);
    }
}

fn rett_pieno(px: &mut Pixmap, r: Rett, c: Rgb, a: f32) {
    if let Some(rr) = Rect::from_xywh(r.x, r.y, r.w, r.h) {
        px.fill_rect(rr, &colore(c, a), Transform::identity(), None);
    }
}

/// A rectangle with rounded corners of radius `raggio` (clamped to half the
/// shorter side). `None` for an empty rectangle.
pub(crate) fn percorso_tondo(r: Rett, raggio: f32) -> Option<tiny_skia::Path> {
    if r.w <= 0.0 || r.h <= 0.0 {
        return None;
    }
    let k = raggio.max(0.0).min(r.w / 2.0).min(r.h / 2.0);
    let (x, y, w, h) = (r.x, r.y, r.w, r.h);
    let mut pb = PathBuilder::new();
    pb.move_to(x + k, y);
    pb.line_to(x + w - k, y);
    pb.quad_to(x + w, y, x + w, y + k);
    pb.line_to(x + w, y + h - k);
    pb.quad_to(x + w, y + h, x + w - k, y + h);
    pb.line_to(x + k, y + h);
    pb.quad_to(x, y + h, x, y + h - k);
    pb.line_to(x, y + k);
    pb.quad_to(x, y, x + k, y);
    pb.close();
    pb.finish()
}

fn rett_bordo(px: &mut Pixmap, r: Rett, c: Rgb, a: f32) {
    if let Some(rr) = Rect::from_xywh(r.x, r.y, r.w, r.h) {
        let p = PathBuilder::from_rect(rr);
        px.stroke_path(
            &p,
            &colore(c, a),
            &tratto(1.0, None),
            Transform::identity(),
            None,
        );
    }
}

/// `tracePoints` di `TrendCanvas.tsx`: la smussatura è cosmetica (curve
/// quadratiche sui punti medi), non ricampiona i valori.
fn traccia_punti(pb: &mut PathBuilder, pts: &[(f32, f32)], smussa: bool) {
    pb.move_to(pts[0].0, pts[0].1);
    if !smussa || pts.len() < 3 {
        for p in &pts[1..] {
            pb.line_to(p.0, p.1);
        }
        return;
    }
    for i in 1..pts.len() - 1 {
        let mx = (pts[i].0 + pts[i + 1].0) / 2.0;
        let my = (pts[i].1 + pts[i + 1].1) / 2.0;
        pb.quad_to(pts[i].0, pts[i].1, mx, my);
    }
    let l = pts[pts.len() - 1];
    pb.line_to(l.0, l.1);
}

/// Spezza una serie in tratti continui, alzando la penna sui campioni che non
/// sono numeri (`buildRuns`).
fn tratti(
    punti: &[Campione],
    x_at: impl Fn(u64) -> f32,
    y_at: impl Fn(f64) -> f32,
) -> Vec<Vec<(f32, f32)>> {
    let mut out = Vec::new();
    let mut cur = Vec::new();
    for c in punti {
        match c.v {
            Some(v) => cur.push((x_at(c.ts), y_at(v))),
            None => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Disegna il trend in `px` (grande `cfg.w`×`cfg.h`) e dice cosa scrivere:
/// il fondo e poi il dito, come [`disegna_fondo`] seguito da [`disegna_dito`].
///
/// `misura(testo, px)` è la larghezza di un testo nel font del pannello: serve
/// alla legenda e al riquadro dei valori, che si dimensionano sul testo.
/// `fuso` converte un istante nell'ora del pannello. Il viewer chiama le due
/// parti separate; questa resta per le prove.
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub fn disegna(
    cfg: &Config,
    dati: &Dati,
    stato: &Stato,
    ora_ms: u64,
    sfondo_img: Option<&Pixmap>,
    px: &mut Pixmap,
    misura: &dyn Fn(&str, u16) -> f32,
    fuso: &dyn Fn(u64) -> OraLocale,
) -> Scena {
    let mut sc = disegna_fondo(cfg, dati, stato, ora_ms, sfondo_img, px, misura, fuso);
    disegna_dito(cfg, dati, stato, &mut sc, px, misura, fuso);
    sc
}

/// Tutto il trend tranne il dito: sfondo, griglia, assi, tracce, legenda,
/// pulsanti. È la parte cara (34 ms per 976×264 sul Tiny TY, 12-11-2026), e
/// mentre il dito scorre non cambia: chi disegna la tiene da parte e rifà
/// solo [`disegna_dito`] sopra.
#[allow(clippy::too_many_arguments)]
pub fn disegna_fondo(
    cfg: &Config,
    dati: &Dati,
    stato: &Stato,
    ora_ms: u64,
    sfondo_img: Option<&Pixmap>,
    px: &mut Pixmap,
    misura: &dyn Fn(&str, u16) -> f32,
    fuso: &dyn Fn(u64) -> OraLocale,
) -> Scena {
    let (w, h) = (cfg.w as f32, cfg.h as f32);
    let mut sc = Scena::default();
    // N2: the texts follow the background of the trend.
    let chiaro = superficie_chiara(cfg.sfondo);
    let ink = inchiostri(chiaro);
    let testo = |sc: &mut Scena, x: f32, y: f32, t: String, c: Rgb, px_: u16, o: Orizz, v: Vert| {
        sc.testi.push(Testo {
            x,
            y,
            testo: t,
            colore: c,
            px: px_,
            orizz: o,
            vert: v,
            angolo: 0.0,
            grassetto: false,
        })
    };

    // Sfondo e cornice.
    px.fill(tiny_skia::Color::from_rgba8(
        cfg.sfondo.0,
        cfg.sfondo.1,
        cfg.sfondo.2,
        255,
    ));
    if let Some(img) = sfondo_img {
        px.draw_pixmap(
            0,
            0,
            img.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }
    let cornice = Rett {
        x: 0.5,
        y: 0.5,
        w: w - 1.0,
        h: h - 1.0,
    };
    if cfg.raggio > 0.0 {
        // N3: the frame follows the rounded corners (`roundRect` on the web).
        if let Some(p) = percorso_tondo(cornice, cfg.raggio - 0.5) {
            px.stroke_path(
                &p,
                &colore(cfg.assi.unwrap_or(CORNICE), 1.0),
                &tratto(1.0, None),
                Transform::identity(),
                None,
            );
        }
    } else {
        rett_bordo(px, cornice, cfg.assi.unwrap_or(CORNICE), 1.0);
    }

    let pan = stato.vista.zooms.is_empty();
    let n = cfg.n();
    // ⤢ is always there, top right: the plot starts under its row, so it
    // never covers the top number of the axis (plan
    // 2026-12-13-quattro-semi-in-una-sessione, part 1). Same rule as the web.
    let (alto, legenda_y) = {
        let lato = gesture::button_side(w as f64, h as f64, cfg.pulsanti_pct);
        let (t, l) = gesture::plot_top(n > 1, true, lato, cfg.corpo as f64);
        (t as f32, l as f32)
    };
    let basso_base = 18.0 + if pan { 14.0 } else { 0.0 };
    let proprie: Vec<usize> = (0..n)
        .filter(|i| cfg.tracce[*i].scala_propria && !stato.nascoste.contains(i))
        .collect();
    const COL_W: f32 = 40.0;
    let sx = 6.0 + proprie.len() as f32 * COL_W;
    let plot_w = w - sx - 48.0;
    let (t_min, t_max) = stato.intervallo(cfg, ora_ms);
    let t_span = t_max.saturating_sub(t_min).max(1);

    // I pulsanti del web (DOM sopra il canvas): qui li disegna il canvas.
    pulsanti(cfg, stato, px, &mut sc, w, h, pan);

    // Counted on drawable samples (`v` is `None` for Bad ones, `dati_trend`),
    // not on all of them: an all-Bad series anchored by `ancora` has two
    // samples and nothing to draw (test of the rc.29, 23-11-2026).
    let con_dati = dati
        .serie
        .iter()
        .any(|s| s.iter().filter(|c| c.v.is_some()).nth(1).is_some());
    if !con_dati {
        let bad = (0..n).any(|i| dati.is_bad(i));
        let (voce, c) = if cfg.tracce.is_empty() {
            (hmi_core::testi_sistema::Testo::TrendNessunTag, MESSAGE_GREY)
        } else if bad {
            (
                hmi_core::testi_sistema::Testo::TrendBadQuality,
                ink.bad_quality,
            )
        } else {
            (hmi_core::testi_sistema::Testo::TrendInAttesa, MESSAGE_GREY)
        };
        testo(
            &mut sc,
            w / 2.0,
            h / 2.0,
            hmi_core::testi_sistema::testo(voce, &cfg.lingua).into(),
            c,
            11,
            Orizz::Centro,
            Vert::Basso,
        );
        return sc;
    }

    // Scala condivisa: solo le tracce visibili senza scala propria.
    let condivise: Vec<usize> = (0..n)
        .filter(|i| !proprie.contains(i) && !stato.nascoste.contains(i))
        .collect();
    let zoom_y = stato.vista.top().and_then(|z| z.y());
    let (y_lo, y_hi) = match cfg.range_fisso(zoom_y) {
        Some((lo, hi)) => Scala::da_estremi(lo, hi),
        None => {
            let (lo, hi) = estremi(
                condivise
                    .iter()
                    .flat_map(|i| dati.serie.get(*i).into_iter().flatten()),
                condivise
                    .iter()
                    .flat_map(|i| dati.bande.get(*i).into_iter().flatten()),
            );
            Scala::da_estremi(lo, hi)
        }
    };
    let usa_log = cfg.log && y_lo > 0.0 && y_hi > y_lo;
    // Phase G1: round numbers. A scale from the values moves out to a
    // multiple of the step; a fixed scale or a Y zoom stays exact.
    let griglia = trend_grid(&TrendGridInput {
        lo: y_lo,
        hi: y_hi,
        exact: cfg.range_fisso(zoom_y).is_some(),
        log: usa_log,
        shared: !condivise.is_empty(),
        grid_style: cfg.grid_style.clone(),
        grid_width: cfg.grid_width,
        grid_major_every: cfg.grid_major_every,
        zero_line: cfg.zero_line,
    });
    let (y_lo, y_hi) = if !condivise.is_empty() && !usa_log {
        (griglia.lo, griglia.hi)
    } else {
        (y_lo, y_hi)
    };
    let condivisa = Scala {
        lo: y_lo,
        hi: y_hi,
        log: usa_log,
    };
    // Own scales: from the values of the trace, with round numbers (G1).
    let scale_proprie: Vec<(usize, Scala, Vec<TrendTick>)> = proprie
        .iter()
        .map(|i| {
            let (lo, hi) = estremi(
                dati.serie.get(*i).into_iter().flatten(),
                dati.bande.get(*i).into_iter().flatten(),
            );
            let (lo, hi) = Scala::da_estremi(lo, hi);
            let own = trend_own_axis(lo, hi);
            (
                *i,
                Scala {
                    lo: own.lo,
                    hi: own.hi,
                    log: false,
                },
                own.ticks,
            )
        })
        .collect();
    let scala_di = |i: usize| {
        scale_proprie
            .iter()
            .find(|(j, _, _)| *j == i)
            .map(|(_, s, _)| *s)
            .unwrap_or(condivisa)
    };

    let mostra_data = cfg.formato.sempre_data || t_span > 86_400_000;
    // La seconda riga dell'etichetta del tempo: un corpo piu' uno di respiro.
    // Col 10 di prima fa gli 11 di prima (22-10-2026) — ma a corpo 20 la data
    // non finisce piu' sopra l'ora.
    let riga_h = cfg.corpo as f32 + 1.0;
    let basso = basso_base
        + if mostra_data && cfg.formato.due_righe {
            riga_h
        } else {
            0.0
        };
    // The band of the measures at full screen (phase T5): it comes with the
    // first marker. The time labels stay under the plot, the band goes under
    // them and above the bottom row of buttons.
    let banda = if stato.espanso {
        measures_band_height(cfg, stato, sc.lato, h)
    } else {
        0.0
    };
    let etichette_h = basso - if pan { 14.0 } else { 0.0 };
    let plot_h = if banda > 0.0 {
        (h - alto - etichette_h - banda - sc.lato - 8.0).max(20.0)
    } else {
        h - alto - basso
    };
    let x_at = |ts: u64| sx + ((ts as f64 - t_min as f64) / t_span as f64) as f32 * plot_w;
    let y_con = |s: Scala| move |v: f64| alto + plot_h - s.frazione(v) as f32 * plot_h;
    sc.dominio = Some(Dominio {
        t_min,
        t_span,
        sx,
        plot_w,
        alto,
        plot_h,
        y_lo,
        y_hi,
        y_invertibile: !condivise.is_empty() && !usa_log,
    });

    // The grid (phase G1): the horizontal lines on the round numbers, the
    // vertical ones on the 4 divisions of the time; a minor line has the grid
    // colour at 50 %.
    let st_griglia = tratto(
        griglia.width as f32,
        (!griglia.dash.is_empty()).then(|| griglia.dash.iter().map(|d| *d as f32).collect()),
    );
    for l in &griglia.horizontal {
        let y = alto + plot_h * (1.0 - l.f as f32);
        let a = if l.minor { 0.5 } else { 1.0 };
        linea(px, sx, y, sx + plot_w, y, cfg.griglia, a, &st_griglia);
    }
    for l in &griglia.vertical {
        let x = sx + plot_w * l.f as f32;
        let a = if l.minor { 0.5 } else { 1.0 };
        linea(px, x, alto, x, alto + plot_h, cfg.griglia, a, &st_griglia);
    }
    if let Some(z) = griglia.zero {
        let y = alto + plot_h * (1.0 - z as f32);
        linea(
            px,
            sx,
            y,
            sx + plot_w,
            y,
            TREND_ZERO_COLOR,
            1.0,
            &tratto(1.0, None),
        );
    }

    let col_assi = cfg.assi.unwrap_or(if chiaro {
        ink.assi_chiaro
    } else {
        cfg.assi_predefinito
    });
    // Asse Y condiviso, a destra — solo se qualcuno lo usa. The unit goes
    // with the top number; the log scale has no text from the grid.
    let in_cima = griglia.ticks.len().saturating_sub(1);
    for (k, tk) in griglia.ticks.iter().enumerate() {
        let y = alto + plot_h * (1.0 - tk.f as f32);
        let mut t = tk.text.clone().unwrap_or_else(|| fmt_valore(tk.value));
        if k == in_cima {
            if let Some(u) = cfg.unita.as_deref().filter(|u| !u.is_empty()) {
                t = format!("{t} {u}");
            }
        }
        testo(
            &mut sc,
            sx + plot_w + 4.0,
            y,
            t,
            col_assi,
            cfg.corpo,
            Orizz::Sx,
            Vert::Mezzo,
        );
    }
    // Una colonna a sinistra per ogni traccia con scala propria, nel suo
    // colore, con i suoi numeri tondi alle loro altezze.
    for (col, (i, _, ticks)) in scale_proprie.iter().enumerate() {
        let x_dx = 6.0 + (col as f32 + 1.0) * COL_W - 4.0;
        for tk in ticks {
            testo(
                &mut sc,
                x_dx,
                alto + plot_h * (1.0 - tk.f as f32),
                tk.text.clone().unwrap_or_else(|| fmt_valore(tk.value)),
                cfg.tracce[*i].colore,
                cfg.corpo,
                Orizz::Dx,
                Vert::Mezzo,
            );
        }
    }
    // Asse dei tempi.
    for i in 0..=4 {
        let ts = t_min + t_span * i / 4;
        let x = sx + plot_w * i as f32 / 4.0;
        let o = match i {
            0 => Orizz::Sx,
            4 => Orizz::Dx,
            _ => Orizz::Centro,
        };
        let (r1, r2) = fmt_data_ora(fuso(ts), t_span, &cfg.formato);
        testo(
            &mut sc,
            x,
            alto + plot_h + 3.0,
            r1,
            col_assi,
            cfg.corpo,
            o,
            Vert::Alto,
        );
        if let Some(r2) = r2 {
            testo(
                &mut sc,
                x,
                alto + plot_h + 3.0 + riga_h,
                r2,
                col_assi,
                cfg.corpo,
                o,
                Vert::Alto,
            );
        }
    }

    // Soglie di avviso e d'allarme, sulla scala condivisa.
    if cfg.soglie && !condivise.is_empty() {
        let st = tratto(1.0, Some(vec![5.0, 4.0]));
        let y_at = y_con(condivisa);
        for (v, c) in [
            (cfg.warn_low, AMBRA),
            (cfg.warn_high, AMBRA),
            (cfg.alarm_low, ROSSO),
            (cfg.alarm_high, ROSSO),
        ] {
            let Some(v) = v else { continue };
            let y = y_at(v);
            if y < alto || y > alto + plot_h {
                continue;
            }
            linea(px, sx, y, sx + plot_w, y, c, 1.0, &st);
        }
    }

    // Tutto ciò che sta nell'area del grafico si ritaglia lì dentro: un
    // campione appena fuori finestra non deve sporcare gli assi.
    let maschera = {
        let mut m = tiny_skia::Mask::new(cfg.w, cfg.h);
        if let (Some(m), Some(r)) = (
            m.as_mut(),
            Rect::from_xywh(sx, alto, plot_w.max(1.0), plot_h.max(1.0)),
        ) {
            m.fill_path(
                &PathBuilder::from_rect(r),
                FillRule::Winding,
                true,
                Transform::identity(),
            );
        }
        m
    };
    let maschera = maschera.as_ref();

    // Banda min/max dei dati a secchi.
    for (i, secchi) in dati.bande.iter().enumerate() {
        if secchi.len() < 2 || stato.nascoste.contains(&i) || i >= n {
            continue;
        }
        let y_at = y_con(scala_di(i));
        let mut pb = PathBuilder::new();
        pb.move_to(x_at(secchi[0].ts), y_at(secchi[0].max));
        for s in &secchi[1..] {
            pb.line_to(x_at(s.ts), y_at(s.max));
        }
        for s in secchi.iter().rev() {
            pb.line_to(x_at(s.ts), y_at(s.min));
        }
        pb.close();
        if let Some(p) = pb.finish() {
            px.fill_path(
                &p,
                &colore(cfg.tracce[i].colore, 0.16),
                FillRule::Winding,
                Transform::identity(),
                maschera,
            );
        }
    }

    // Le linee, con riempimento sotto se chiesto.
    for (i, punti) in dati.serie.iter().enumerate() {
        if punti.is_empty() || stato.nascoste.contains(&i) || i >= n {
            continue;
        }
        let tr = &cfg.tracce[i];
        let runs = tratti(punti, x_at, y_con(scala_di(i)));
        if tr.riempi {
            for run in runs.iter().filter(|r| r.len() >= 2) {
                let mut pb = PathBuilder::new();
                traccia_punti(&mut pb, run, tr.smussa);
                pb.line_to(run[run.len() - 1].0, alto + plot_h);
                pb.line_to(run[0].0, alto + plot_h);
                pb.close();
                if let Some(p) = pb.finish() {
                    px.fill_path(
                        &p,
                        &colore(tr.colore, tr.opacita_riempimento),
                        FillRule::Winding,
                        Transform::identity(),
                        maschera,
                    );
                }
            }
        }
        let st = tratto(tr.spessore, tr.tratto.schema());
        for run in runs.iter().filter(|r| r.len() >= 2) {
            let mut pb = PathBuilder::new();
            traccia_punti(&mut pb, run, tr.smussa);
            if let Some(p) = pb.finish() {
                px.stroke_path(
                    &p,
                    &colore(tr.colore, 1.0),
                    &st,
                    Transform::identity(),
                    maschera,
                );
            }
        }
    }

    // Marcatori degli allarmi: una verticale tratteggiata e un triangolo in alto.
    if cfg.marcatori {
        let st = tratto(1.0, Some(vec![2.0, 3.0]));
        for m in &dati.allarmi {
            if m.ts < t_min || m.ts > t_max {
                continue;
            }
            let x = x_at(m.ts);
            linea(px, x, alto, x, alto + plot_h, m.colore, 0.55, &st);
            let mut pb = PathBuilder::new();
            pb.move_to(x - 4.0, alto);
            pb.line_to(x + 4.0, alto);
            pb.line_to(x, alto + 6.0);
            pb.close();
            if let Some(p) = pb.finish() {
                px.fill_path(
                    &p,
                    &colore(m.colore, 1.0),
                    FillRule::Winding,
                    Transform::identity(),
                    None,
                );
            }
        }
    }

    // The measure markers (phase T5): the two of the pair amber, the others
    // grey, the interval between the pair shaded. As in `TrendCanvas.tsx`.
    if stato.espanso && !stato.markers.markers.is_empty() {
        let ms = &stato.markers;
        let pair = |n: u32| ms.from == Some(n) || ms.to == Some(n);
        if let Some(r) = ms.range() {
            let x0 = x_at(r.from_ms).max(sx);
            let x1 = x_at(r.to_ms).min(sx + plot_w);
            if x1 > x0 {
                rett_pieno(
                    px,
                    Rett {
                        x: x0,
                        y: alto,
                        w: x1 - x0,
                        h: plot_h,
                    },
                    MARKER_COLOR,
                    MARKER_SPAN_ALPHA,
                );
            }
        }
        let st = tratto(1.0, Some(vec![5.0, 3.0]));
        let corpo = cfg.corpo;
        for m in &ms.markers {
            let x = x_at(m.ts.max(0.0) as u64);
            if x < sx || x > sx + plot_w {
                continue;
            }
            let c = if pair(m.n) {
                MARKER_COLOR
            } else {
                MARKER_OTHER_COLOR
            };
            linea(px, x, alto, x, alto + plot_h, c, 1.0, &st);
            let label = format!("M{}", m.n);
            let lw = misura(&label, corpo) + 8.0;
            rett_pieno(
                px,
                Rett {
                    x: x - lw / 2.0,
                    y: alto + 1.0,
                    w: lw,
                    h: corpo as f32 + 4.0,
                },
                (0x0f, 0x17, 0x2a),
                0.88,
            );
            sc.testi.push(Testo {
                x,
                y: alto + 3.0,
                testo: label,
                colore: c,
                px: corpo,
                orizz: Orizz::Centro,
                vert: Vert::Alto,
                angolo: 0.0,
                grassetto: true,
            });
        }
    }

    // Legenda, con più di una traccia: si tocca per nascondere o mostrare.
    // The row goes from the left edge to the buttons of the top row. A legend
    // too long for it is one entry that opens the list of the traces (test of
    // the 15-12-2026: 13 traces, the first in view, the others under ⤢).
    let legenda_in_riga = n > 1 && {
        let larghezze: Vec<f64> = cfg
            .tracce
            .iter()
            .enumerate()
            .map(|(i, tr)| {
                let mut lw = misura(&tr.nome, cfg.corpo);
                if dati.is_bad(i) {
                    lw += 4.0 + misura(&bad_mark(cfg), cfg.corpo);
                }
                lw as f64
            })
            .collect();
        let fine = sc
            .pulsanti
            .iter()
            .filter(|(r, _)| r.y < alto)
            .map(|(r, _)| r.x)
            .fold(w, f32::min);
        gesture::legend_fits(&larghezze, (fine - 8.0 - (sx + 2.0)) as f64)
    };
    if n > 1 && !legenda_in_riga {
        let tx = marker_texts(&cfg.lingua);
        let label = format!("{} {}/{}", tx.traces, n - stato.nascoste.len().min(n), n);
        let r = Rett {
            x: sx + 2.0,
            y: gesture::BUTTON_TOP_PX as f32,
            w: misura(&label, BAND_PX) + 16.0,
            h: sc.lato,
        };
        band_button(px, r);
        band_text(
            &mut sc,
            r.x + r.w / 2.0,
            r.y + r.h / 2.0,
            label,
            BAND_TEXT,
            Orizz::Centro,
            false,
        );
        sc.menu_legenda = Some(r);
    }
    if legenda_in_riga {
        let mut cx = sx + 2.0;
        let cy = legenda_y;
        for (i, tr) in cfg.tracce.iter().enumerate() {
            let nascosta = stato.nascoste.contains(&i);
            rett_pieno(
                px,
                Rett {
                    x: cx,
                    y: cy - 4.0,
                    w: 8.0,
                    h: 8.0,
                },
                if nascosta {
                    ink.campione_nascosto
                } else {
                    tr.colore
                },
                1.0,
            );
            let c = if nascosta {
                ink.legenda_nascosta
            } else {
                ink.legenda
            };
            testo(
                &mut sc,
                cx + 12.0,
                cy,
                tr.nome.clone(),
                c,
                cfg.corpo,
                Orizz::Sx,
                Vert::Mezzo,
            );
            // Misurato col corpo con cui e' stato DISEGNATO (22-10-2026): da
            // questa larghezza dipendono sia l'avanzamento fra una voce e
            // l'altra sia il rettangolo che riceve il dito. Era rimasta a 10
            // fisso: col corpo di oggi coincide, ma alzandolo le voci si
            // sovrapponevano e il tocco finiva sulla traccia sbagliata.
            let mut lw = misura(&tr.nome, cfg.corpo);
            // A Bad trace says so next to its name; the other traces keep
            // their colours (test of the rc.29, 23-11-2026).
            if dati.is_bad(i) {
                let mark = bad_mark(cfg);
                let mw = misura(&mark, cfg.corpo);
                testo(
                    &mut sc,
                    cx + 12.0 + lw + 4.0,
                    cy,
                    mark,
                    ink.bad_quality,
                    cfg.corpo,
                    Orizz::Sx,
                    Vert::Mezzo,
                );
                lw += 4.0 + mw;
            }
            let riga = 14.0_f32.max(cfg.corpo as f32 + 3.0);
            sc.legenda.push((
                Rett {
                    x: cx,
                    y: cy - riga / 2.0,
                    w: 12.0 + lw,
                    h: riga,
                },
                i,
            ));
            cx += 12.0 + lw + 12.0;
        }
    }

    if stato.espanso {
        if banda > 0.0 {
            let y0 = alto + plot_h + etichette_h;
            measures_band(cfg, stato, &mut sc, px, y0, banda, ora_ms, misura, fuso);
        } else {
            markers_hint(cfg, &mut sc, px, sx, plot_w, alto, misura);
        }
    }

    sc.scale = scale_proprie.into_iter().map(|(i, s, _)| (i, s)).collect();
    sc.condivisa = Some(condivisa);
    sc
}

// ── The measures between two markers (phase T5) ────────────────────────────

/// The size of the texts of the band of the measures: the 12 px of the table
/// of the web (`TrendMeasuresPanel.tsx`).
const BAND_PX: u16 = 12;
const BAND_ROW_H: f32 = BAND_PX as f32 + 6.0;
/// The band takes at most this part of the screen, as on the web.
const BAND_MAX_FRACTION: f32 = 0.4;
const BAND_TEXT: Rgb = (0xe2, 0xe8, 0xf0);
const BAND_SUBTLE: Rgb = (0x94, 0xa3, 0xb8);
const BAND_HEAD: Rgb = (0x64, 0x74, 0x8b);

/// The words of the markers and of the measures. They are the texts of
/// `trendExpanded.*` in `editor/src/i18n/{it,en}.json`, which the web
/// shows: a test checks that the two say the same thing. Italian for «it»,
/// English for the other languages.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MarkerTexts {
    pub markers: &'static str,
    /// `{{max}}` is the maximum number of markers.
    pub hint: &'static str,
    pub same: &'static str,
    pub from: &'static str,
    pub to: &'static str,
    pub clear: &'static str,
    pub loading: &'static str,
    pub unavailable: &'static str,
    pub error: &'static str,
    pub col_trace: &'static str,
    pub col_min: &'static str,
    pub col_max: &'static str,
    pub col_mean: &'static str,
    pub col_integral: &'static str,
    pub col_slope: &'static str,
    pub col_on: &'static str,
    pub col_switches: &'static str,
    /// The entry of a long legend, «Traces 9/13», and the top of its list.
    pub traces: &'static str,
    pub all: &'static str,
    pub none: &'static str,
}

pub fn marker_texts(lingua: &str) -> MarkerTexts {
    if lingua.starts_with("it") {
        MarkerTexts {
            markers: "Marker",
            hint: "Tocca il grafico: un marker mostra i valori, due le misure (al massimo {{max}}). Un tocco su un marker lo toglie.",
            same: "Scegli due marker in istanti diversi.",
            from: "da",
            to: "a",
            clear: "Pulisci marker",
            loading: "Calcolo le misure…",
            unavailable: "Il gateway non calcola le misure: serve una versione più recente.",
            error: "Le misure non sono arrivate.",
            col_trace: "Traccia",
            col_min: "Min",
            col_max: "Max",
            col_mean: "Media",
            col_integral: "Integrale",
            col_slope: "Pendenza",
            col_on: "Acceso",
            col_switches: "Commutazioni",
            traces: "Tracce",
            all: "Tutte",
            none: "Nessuna",
        }
    } else {
        MarkerTexts {
            markers: "Markers",
            hint: "Tap the chart: one marker shows the values, two show the measures (at most {{max}}). A tap on a marker removes it.",
            same: "Select two markers at different times.",
            from: "from",
            to: "to",
            clear: "Clear markers",
            loading: "Calculating the measures…",
            unavailable: "The gateway does not calculate the measures: it needs a newer version.",
            error: "The measures did not arrive.",
            col_trace: "Trace",
            col_min: "Min",
            col_max: "Max",
            col_mean: "Mean",
            col_integral: "Integral",
            col_slope: "Slope",
            col_on: "On",
            col_switches: "Switches",
            traces: "Traces",
            all: "All",
            none: "None",
        }
    }
}

/// A column of the table of the measures, in the order of the web.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeasureCol {
    Trace,
    From,
    To,
    Delta,
    Min,
    Max,
    Mean,
    Integral,
    Slope,
    On,
    Switches,
}

/// The columns that fit in `available` px (decision of the maintainer,
/// 13-12-2026). Trace, Δ, Mean and Integral (and On and Switches with an
/// on/off trace) always stay. When the table is too wide, the slope goes
/// first, then the values at the two markers, then min and max.
pub fn measure_columns(
    width: &dyn Fn(MeasureCol) -> f32,
    available: f32,
    boolean: bool,
) -> Vec<MeasureCol> {
    use MeasureCol::*;
    let mut cols = vec![Trace, From, To, Delta, Min, Max, Mean, Integral, Slope];
    if boolean {
        cols.extend([On, Switches]);
    }
    for drop in [&[Slope][..], &[From, To], &[Min, Max]] {
        if cols.iter().map(|c| width(*c)).sum::<f32>() <= available {
            break;
        }
        cols.retain(|c| !drop.contains(c));
    }
    cols
}

/// The traces of the table: the visible ones with a tag.
fn measure_rows(cfg: &Config, stato: &Stato) -> Vec<usize> {
    (0..cfg.n())
        .filter(|i| !stato.nascoste.contains(i) && !cfg.tracce[*i].tag.trim().is_empty())
        .collect()
}

/// The height of the band: 0 without markers; the row of the buttons with
/// one marker; with two or more, also the header and a row for each trace.
pub fn measures_band_height(cfg: &Config, stato: &Stato, lato: f32, h: f32) -> f32 {
    let n = stato.markers.markers.len();
    if n == 0 {
        return 0.0;
    }
    let mut b = lato + 8.0;
    if n >= 2 {
        b += (1 + measure_rows(cfg, stato).len()) as f32 * BAND_ROW_H;
    }
    b.min(h * BAND_MAX_FRACTION)
}

/// «14:32:05», with the day before it when it is not today (panel time).
fn marker_time(ts: u64, ora_ms: u64, fuso: &dyn Fn(u64) -> OraLocale) -> String {
    let (o, oggi) = (fuso(ts), fuso(ora_ms));
    let hms = format!("{:02}:{:02}:{:02}", o.ora, o.minuto, o.secondo);
    if (o.anno, o.mese, o.giorno) == (oggi.anno, oggi.mese, oggi.giorno) {
        hms
    } else {
        format!("{:02}/{:02} {hms}", o.giorno, o.mese)
    }
}

/// A drawn button of the band, as those of the trend.
fn band_button(px: &mut Pixmap, r: Rett) {
    rett_pieno(px, r, (0x1e, 0x29, 0x3b), 0.7);
    rett_bordo(
        px,
        Rett {
            x: r.x + 0.5,
            y: r.y + 0.5,
            w: r.w - 1.0,
            h: r.h - 1.0,
        },
        CORNICE,
        0.7,
    );
}

#[allow(clippy::too_many_arguments)]
fn band_text(sc: &mut Scena, x: f32, y: f32, t: String, c: Rgb, o: Orizz, bold: bool) {
    sc.testi.push(Testo {
        x,
        y,
        testo: t,
        colore: c,
        px: BAND_PX,
        orizz: o,
        vert: Vert::Mezzo,
        angolo: 0.0,
        grassetto: bold,
    });
}

/// «(Invalid data)»: what a Bad trace says after its name.
fn bad_mark(cfg: &Config) -> String {
    format!(
        "({})",
        hmi_core::testi_sistema::testo(
            hmi_core::testi_sistema::Testo::TrendBadQuality,
            &cfg.lingua
        )
    )
}

/// The band of the measures at full screen, from `y0` for `alto_banda` px:
/// the row with «from», «to» and «Clear markers», then the table of the
/// visible traces or a note.
#[allow(clippy::too_many_arguments)]
fn measures_band(
    cfg: &Config,
    stato: &Stato,
    sc: &mut Scena,
    px: &mut Pixmap,
    y0: f32,
    alto_banda: f32,
    ora_ms: u64,
    misura: &dyn Fn(&str, u16) -> f32,
    fuso: &dyn Fn(u64) -> OraLocale,
) {
    let w = cfg.w as f32;
    let tx = marker_texts(&cfg.lingua);
    let ms = &stato.markers;
    let lato = sc.lato;
    linea(
        px,
        4.0,
        y0 + 0.5,
        w - 4.0,
        y0 + 0.5,
        (0x1e, 0x29, 0x3b),
        1.0,
        &tratto(1.0, None),
    );
    let (ry, cy) = (y0 + 4.0, y0 + 4.0 + lato / 2.0);
    band_text(
        sc,
        8.0,
        cy,
        tx.markers.into(),
        MARKER_COLOR,
        Orizz::Sx,
        true,
    );
    let mut x = 8.0 + misura(tx.markers, BAND_PX) + 12.0;

    // «Clear markers» on the right.
    let cw = misura(tx.clear, BAND_PX) + 20.0;
    let clear = Rett {
        x: w - 6.0 - cw,
        y: ry,
        w: cw,
        h: lato,
    };
    band_button(px, clear);
    band_text(
        sc,
        clear.x + cw / 2.0,
        cy,
        tx.clear.into(),
        BAND_SUBTLE,
        Orizz::Centro,
        false,
    );
    sc.pulsanti.push((clear, Pulsante::ClearMarkers));

    let max = hmi_core::trend_markers::max_markers(cfg.max_markers);
    if ms.markers.len() < 2 {
        let hint = tx.hint.replace("{{max}}", &max.to_string());
        band_text(sc, x, cy, hint, BAND_SUBTLE, Orizz::Sx, false);
        return;
    }
    for (side, word, p) in [
        (ms.from, tx.from, Pulsante::MarkerFrom),
        (ms.to, tx.to, Pulsante::MarkerTo),
    ] {
        let Some(m) = side.and_then(|n| ms.markers.iter().find(|m| m.n == n)) else {
            continue;
        };
        let t = format!(
            "{word} M{} · {}",
            m.n,
            marker_time(m.ts.max(0.0) as u64, ora_ms, fuso)
        );
        let bw = misura(&t, BAND_PX) + 20.0;
        let r = Rett {
            x,
            y: ry,
            w: bw,
            h: lato,
        };
        band_button(px, r);
        band_text(sc, x + bw / 2.0, cy, t, BAND_TEXT, Orizz::Centro, false);
        sc.pulsanti.push((r, p));
        x += bw + 6.0;
    }
    let range = ms.range();
    if let Some(r) = range {
        let t = format!(
            "M{} → M{} · Δt {}",
            r.first.n,
            r.second.n,
            hmi_core::trend_measures::format_duration(r.to_ms - r.from_ms)
        );
        if x + misura(&t, BAND_PX) + 8.0 < clear.x {
            band_text(sc, x + 6.0, cy, t, BAND_TEXT, Orizz::Sx, false);
        }
    }

    // The note, or the table.
    let ty = ry + lato + 4.0;
    let note = |sc: &mut Scena, t: &str| {
        band_text(
            sc,
            8.0,
            ty + BAND_ROW_H / 2.0,
            t.into(),
            BAND_SUBTLE,
            Orizz::Sx,
            false,
        )
    };
    let Some(r) = range else {
        note(sc, tx.same);
        return;
    };
    let measures = match &stato.measures {
        Some((k, a)) if *k == (r.from_ms, r.to_ms) => a,
        _ => {
            note(sc, tx.loading);
            return;
        }
    };
    let measures = match measures {
        crate::client::MeasuresAnswer::Ready(m) => m,
        crate::client::MeasuresAnswer::Unavailable => {
            note(sc, tx.unavailable);
            return;
        }
        crate::client::MeasuresAnswer::Error => {
            note(sc, tx.error);
            return;
        }
    };
    let dt = r.to_ms - r.from_ms;
    let rows: Vec<(usize, Option<hmi_core::trend_measures::Measures>)> = measure_rows(cfg, stato)
        .into_iter()
        .map(|i| {
            let tag = &cfg.tracce[i].tag;
            (i, measures.iter().find(|m| &m.tag == tag).cloned())
        })
        .collect();
    let boolean = rows
        .iter()
        .any(|(_, m)| m.as_ref().is_some_and(|m| m.boolean));
    let texts: Vec<Option<hmi_core::trend_measures::MeasureTexts>> = rows
        .iter()
        .map(|(i, m)| {
            let tr = &cfg.tracce[*i];
            m.as_ref().map(|m| {
                hmi_core::trend_measures::measure_texts(m, tr.unit.as_deref(), tr.decimals, dt)
            })
        })
        .collect();
    let head = |c: MeasureCol| -> String {
        match c {
            MeasureCol::Trace => tx.col_trace.into(),
            MeasureCol::From => format!("M{}", r.first.n),
            MeasureCol::To => format!("M{}", r.second.n),
            MeasureCol::Delta => "Δ".into(),
            MeasureCol::Min => tx.col_min.into(),
            MeasureCol::Max => tx.col_max.into(),
            MeasureCol::Mean => tx.col_mean.into(),
            MeasureCol::Integral => tx.col_integral.into(),
            MeasureCol::Slope => tx.col_slope.into(),
            MeasureCol::On => tx.col_on.into(),
            MeasureCol::Switches => tx.col_switches.into(),
        }
    };
    let cell = |k: usize, c: MeasureCol| -> String {
        let (i, _) = rows[k];
        let Some(t) = &texts[k] else {
            return if c == MeasureCol::Trace {
                cfg.tracce[i].nome.clone()
            } else {
                hmi_core::trend_measures::MISSING.into()
            };
        };
        match c {
            MeasureCol::Trace => cfg.tracce[i].nome.clone(),
            MeasureCol::From => t.from.clone(),
            MeasureCol::To => t.to.clone(),
            MeasureCol::Delta => t.delta.clone(),
            MeasureCol::Min => t.min.clone(),
            MeasureCol::Max => t.max.clone(),
            MeasureCol::Mean => t.mean.clone(),
            MeasureCol::Integral => t.integral.clone(),
            MeasureCol::Slope => t.slope.clone(),
            MeasureCol::On => t.on.clone(),
            MeasureCol::Switches => t.switches.clone(),
        }
    };
    // The square of the colour goes before the name of the trace.
    let width = |c: MeasureCol| -> f32 {
        let extra = if c == MeasureCol::Trace { 14.0 } else { 0.0 };
        let cells = (0..rows.len()).map(|k| misura(&cell(k, c), BAND_PX));
        cells.fold(misura(&head(c), BAND_PX), f32::max) + extra + 16.0
    };
    let cols = measure_columns(&width, w - 16.0, boolean);
    let fine = y0 + alto_banda;
    let mut y = ty;
    let mut xc = 8.0;
    for c in &cols {
        let cw = width(*c);
        let (xt, o) = if *c == MeasureCol::Trace {
            (xc, Orizz::Sx)
        } else {
            (xc + cw - 8.0, Orizz::Dx)
        };
        band_text(sc, xt, y + BAND_ROW_H / 2.0, head(*c), BAND_HEAD, o, true);
        xc += cw;
    }
    y += BAND_ROW_H;
    for (k, (trace, _)) in rows.iter().enumerate() {
        if y + BAND_ROW_H > fine + 0.5 {
            break;
        }
        let mut xc = 8.0;
        for c in &cols {
            let cw = width(*c);
            if *c == MeasureCol::Trace {
                rett_pieno(
                    px,
                    Rett {
                        x: xc,
                        y: y + BAND_ROW_H / 2.0 - 4.0,
                        w: 8.0,
                        h: 8.0,
                    },
                    cfg.tracce[*trace].colore,
                    1.0,
                );
                band_text(
                    sc,
                    xc + 14.0,
                    y + BAND_ROW_H / 2.0,
                    cell(k, *c),
                    BAND_TEXT,
                    Orizz::Sx,
                    false,
                );
            } else {
                band_text(
                    sc,
                    xc + cw - 8.0,
                    y + BAND_ROW_H / 2.0,
                    cell(k, *c),
                    BAND_TEXT,
                    Orizz::Dx,
                    false,
                );
            }
            xc += cw;
        }
        y += BAND_ROW_H;
    }
}

/// The help at full screen without markers (decision of the maintainer,
/// 13-12-2026: the plot keeps its height). One small line at the top of the
/// plot, on a dark box. The bottom row has no room: the time labels are
/// there, under the presets.
#[allow(clippy::too_many_arguments)]
fn markers_hint(
    cfg: &Config,
    sc: &mut Scena,
    px: &mut Pixmap,
    sx: f32,
    plot_w: f32,
    alto: f32,
    misura: &dyn Fn(&str, u16) -> f32,
) {
    const PX: u16 = 10;
    let max = hmi_core::trend_markers::max_markers(cfg.max_markers);
    let hint = marker_texts(&cfg.lingua)
        .hint
        .replace("{{max}}", &max.to_string());
    let lw = misura(&hint, PX);
    if lw + 12.0 > plot_w {
        return;
    }
    let cx = sx + plot_w / 2.0;
    rett_pieno(
        px,
        Rett {
            x: cx - lw / 2.0 - 6.0,
            y: alto + 2.0,
            w: lw + 12.0,
            h: PX as f32 + 6.0,
        },
        (0x0f, 0x17, 0x2a),
        0.8,
    );
    sc.testi.push(Testo {
        x: cx,
        y: alto + 5.0,
        testo: hint,
        colore: BAND_SUBTLE,
        px: PX,
        orizz: Orizz::Centro,
        vert: Vert::Alto,
        angolo: 0.0,
        grassetto: false,
    });
}

/// Il dito sul grafico sopra un fondo già disegnato: il mirino col riquadro dei
/// valori, o il rettangolo dello zoom; senza dito, il valore corrente di una
/// traccia sola. Aggiunge i suoi testi a `sc` e dice dove ha disegnato, per
/// rifare solo quel pezzo (`None` = nessun pixel toccato).
#[allow(clippy::too_many_arguments)]
pub fn disegna_dito(
    cfg: &Config,
    dati: &Dati,
    stato: &Stato,
    sc: &mut Scena,
    px: &mut Pixmap,
    misura: &dyn Fn(&str, u16) -> f32,
    fuso: &dyn Fn(u64) -> OraLocale,
) -> Option<Rett> {
    let dito = disegna_lettura(cfg, dati, stato, sc, px, misura, fuso);
    let menu = disegna_menu(cfg, dati, stato, sc, px, misura);
    match (dito, menu) {
        (Some(a), Some(b)) => Some(a.unione(b)),
        (a, b) => a.or(b),
    }
}

/// The open list of the traces, over everything: «All» and «None» at the
/// top, then one row for each trace (`MENU_ROW_H`), with the square of its
/// colour full when the trace is on. Only whole rows are drawn: the texts are
/// labels over the canvas, and nothing clips them.
fn disegna_menu(
    cfg: &Config,
    dati: &Dati,
    stato: &Stato,
    sc: &mut Scena,
    px: &mut Pixmap,
    misura: &dyn Fn(&str, u16) -> f32,
) -> Option<Rett> {
    sc.menu = None;
    let m = stato.menu.as_ref()?;
    let (w, h) = (cfg.w as f32, cfg.h as f32);
    let tx = marker_texts(&cfg.lingua);
    let n = cfg.n();
    let (x, y) = match sc.menu_legenda {
        Some(r) => (r.x, r.y + r.h + 2.0),
        None => (8.0, gesture::BUTTON_TOP_PX as f32 + sc.lato + 2.0),
    };
    let nomi = cfg.tracce.iter().map(|t| misura(&t.nome, MENU_PX));
    let larga = nomi.fold(0.0f32, f32::max) + 14.0 + 3.0 * 12.0 + 8.0;
    let pw = larga.max(240.0).min(w - x - 4.0);
    let ph = (MENU_ROW_H * (1 + n) as f32).min(h - y - 4.0);
    let pannello = Rett { x, y, w: pw, h: ph };
    rett_pieno(px, pannello, (0x0f, 0x17, 0x2a), 1.0);
    rett_bordo(
        px,
        Rett {
            x: x + 0.5,
            y: y + 0.5,
            w: pw - 1.0,
            h: ph - 1.0,
        },
        CORNICE,
        1.0,
    );
    // The texts of the background are labels over the canvas: under the
    // list they would show through it. The background is drawn again when
    // the list closes.
    for t in sc.testi.iter_mut() {
        if t.x >= x - 30.0 && t.x <= x + pw + 30.0 && t.y >= y - 4.0 && t.y <= y + ph + 4.0 {
            t.testo.clear();
        }
    }
    let scritta = |sc: &mut Scena, x: f32, y: f32, t: String, c: Rgb, o: Orizz| {
        sc.testi.push(Testo {
            x,
            y,
            testo: t,
            colore: c,
            px: MENU_PX,
            orizz: o,
            vert: Vert::Mezzo,
            angolo: 0.0,
            grassetto: false,
        });
    };
    let meta = (pw - 3.0 * 6.0) / 2.0;
    let tasto = |i: f32| Rett {
        x: x + 6.0 + i * (meta + 6.0),
        y: y + 5.0,
        w: meta,
        h: MENU_ROW_H - 10.0,
    };
    let (tutte, nessuna) = (tasto(0.0), tasto(1.0));
    for (r, t) in [(tutte, tx.all), (nessuna, tx.none)] {
        band_button(px, r);
        scritta(
            sc,
            r.x + r.w / 2.0,
            r.y + r.h / 2.0,
            t.into(),
            BAND_TEXT,
            Orizz::Centro,
        );
    }
    let (alto, basso) = (y + MENU_ROW_H, y + ph);
    let max_scorri = (n as f32 * MENU_ROW_H - (basso - alto)).max(0.0);
    let scorri = m.scorri.clamp(0.0, max_scorri);
    let mut righe = Vec::new();
    for (i, tr) in cfg.tracce.iter().enumerate() {
        let ry = alto + i as f32 * MENU_ROW_H - scorri;
        if ry < alto - 0.5 || ry + MENU_ROW_H > basso + 0.5 {
            continue;
        }
        let nascosta = stato.nascoste.contains(&i);
        let cy = ry + MENU_ROW_H / 2.0;
        linea(
            px,
            x + 1.0,
            ry + 0.5,
            x + pw - 1.0,
            ry + 0.5,
            (0x1e, 0x29, 0x3b),
            1.0,
            &tratto(1.0, None),
        );
        let q = Rett {
            x: x + 12.0,
            y: cy - 7.0,
            w: 14.0,
            h: 14.0,
        };
        if nascosta {
            rett_bordo(px, q, (0x47, 0x55, 0x69), 1.0);
        } else {
            rett_pieno(px, q, tr.colore, 1.0);
        }
        let c = if nascosta {
            (0x64, 0x74, 0x8b)
        } else {
            BAND_TEXT
        };
        let mut nome = tr.nome.clone();
        if dati.is_bad(i) {
            nome = format!("{nome} {}", bad_mark(cfg));
        }
        scritta(sc, q.x + q.w + 12.0, cy, nome, c, Orizz::Sx);
        righe.push((
            Rett {
                x,
                y: ry,
                w: pw,
                h: MENU_ROW_H,
            },
            i,
        ));
    }
    // The part of the rows in view, on the right edge.
    if max_scorri > 0.0 {
        let corsa = basso - alto;
        let lunga = corsa * corsa / (n as f32 * MENU_ROW_H);
        rett_pieno(
            px,
            Rett {
                x: x + pw - 4.0,
                y: alto + (corsa - lunga) * scorri / max_scorri,
                w: 3.0,
                h: lunga,
            },
            (0x64, 0x74, 0x8b),
            1.0,
        );
    }
    sc.menu = Some(MenuScena {
        pannello,
        tutte,
        nessuna,
        righe,
        max_scorri,
    });
    Some(pannello)
}

#[allow(clippy::too_many_arguments)]
fn disegna_lettura(
    cfg: &Config,
    dati: &Dati,
    stato: &Stato,
    sc: &mut Scena,
    px: &mut Pixmap,
    misura: &dyn Fn(&str, u16) -> f32,
    fuso: &dyn Fn(u64) -> OraLocale,
) -> Option<Rett> {
    let d = sc.dominio?;
    let condivisa = sc.condivisa?;
    let (sx, plot_w, alto, plot_h) = (d.sx, d.plot_w, d.alto, d.plot_h);
    let (t_min, t_span) = (d.t_min, d.t_span);
    let scale = sc.scale.clone();
    let scala_di = |i: usize| {
        scale
            .iter()
            .find(|(j, _)| *j == i)
            .map(|(_, s)| *s)
            .unwrap_or(condivisa)
    };
    let x_at = |ts: u64| sx + ((ts as f64 - t_min as f64) / t_span as f64) as f32 * plot_w;
    let y_con = |s: Scala| move |v: f64| alto + plot_h - s.frazione(v) as f32 * plot_h;
    let n = cfg.n();

    let mut toccato = None;
    if let Some((sx0, sy0, sx1, sy1, alta)) = stato.selezione {
        let x0 = sx.max(sx0.min(sx1));
        let x1 = (sx + plot_w).min(sx0.max(sx1));
        let (ry0, ry1) = (sy0.min(sy1), sy0.max(sy1));
        let y0 = if alta { alto.max(ry0) } else { alto };
        let y1 = if alta {
            (alto + plot_h).min(ry1)
        } else {
            alto + plot_h
        };
        if x1 > x0 && y1 > y0 {
            let r = Rett {
                x: x0,
                y: y0,
                w: x1 - x0,
                h: y1 - y0,
            };
            rett_pieno(px, r, BLU, 0.18);
            rett_bordo(
                px,
                Rett {
                    x: x0 + 0.5,
                    y: y0 + 0.5,
                    w: r.w - 1.0,
                    h: r.h - 1.0,
                },
                BLU,
                1.0,
            );
            toccato = Some(r);
        }
    }
    // La lettura di passaggio vince; senza, la finestra fissata, con la linea
    // piena perché si legga come ferma.
    let lettura = match (stato.lettura, stato.pin.or(stato.sole_marker())) {
        (Some(x), _) => Some((x, None)),
        (None, Some(ts)) => Some((x_at(ts), Some(ts))),
        _ => None,
    };
    if let Some((x, fissa)) = lettura.filter(|(x, _)| *x >= sx && *x <= sx + plot_w) {
        let r = leggi(
            cfg, dati, stato, px, sc, x, fissa, t_min, t_span, x_at, &scala_di, y_con, misura, fuso,
        );
        toccato = match (toccato, r) {
            (Some(a), Some(b)) => Some(a.unione(b)),
            (a, b) => a.or(b),
        };
    } else if !stato.dito_giu() && n == 1 {
        // Il valore corrente in alto a destra, con una traccia sola. A Bad
        // trace shows the warning in place of its number (test of the rc.29,
        // 23-11-2026): with buckets the line is still drawn, and this is the sign.
        // N2: its ink follows the background of the trend.
        let ink = inchiostri(superficie_chiara(cfg.sfondo));
        let voce = if dati.is_bad(0) {
            Some((
                hmi_core::testi_sistema::testo(
                    hmi_core::testi_sistema::Testo::TrendBadQuality,
                    &cfg.lingua,
                )
                .to_string(),
                ink.bad_quality,
            ))
        } else {
            dati.serie
                .first()
                .and_then(|s| s.last())
                .and_then(|c| c.v)
                .map(|v| {
                    // The unit and the decimals of the tag (phase T3).
                    let tr = cfg.tracce.first();
                    let text = format_reading(
                        v,
                        tr.and_then(|t| t.decimals),
                        tr.and_then(|t| t.unit.as_deref()),
                    );
                    (text, ink.valore_corrente)
                })
        };
        if let Some((t, colore)) = voce {
            sc.testi.push(Testo {
                x: sx + plot_w - 4.0,
                y: alto + 4.0,
                testo: t,
                colore,
                px: cfg.corpo + 1,
                orizz: Orizz::Dx,
                vert: Vert::Alto,
                angolo: 0.0,
                grassetto: false,
            });
        }
    }
    // L'antialiasing sborda di un pixel.
    toccato.map(|r| r.allarga(2.0))
}

/// Il mirino e il riquadro dei valori sotto il dito — il passaggio del mouse
/// del web.
#[allow(clippy::too_many_arguments)]
fn leggi<Y: Fn(f64) -> f32>(
    cfg: &Config,
    dati: &Dati,
    stato: &Stato,
    px: &mut Pixmap,
    sc: &mut Scena,
    x: f32,
    fissa: Option<u64>,
    t_min: u64,
    t_span: u64,
    x_at: impl Fn(u64) -> f32,
    scala_di: &dyn Fn(usize) -> Scala,
    y_con: impl Fn(Scala) -> Y,
    misura: &dyn Fn(&str, u16) -> f32,
    fuso: &dyn Fn(u64) -> OraLocale,
) -> Option<Rett> {
    let d = sc.dominio?;
    let mut toccato = Rett {
        x: x - 1.0,
        y: d.alto,
        w: 2.0,
        h: d.plot_h,
    };
    let (colore_linea, trattini) = match fissa {
        Some(_) => ((0x94, 0xa3, 0xb8), None),
        None => ((0x47, 0x55, 0x69), Some(vec![3.0, 3.0])),
    };
    linea(
        px,
        x,
        d.alto,
        x,
        d.alto + d.plot_h,
        colore_linea,
        1.0,
        &tratto(1.0, trattini),
    );
    let ts = match fissa {
        Some(ts) => ts as f64,
        None => t_min as f64 + ((x - d.sx) / d.plot_w) as f64 * t_span as f64,
    };
    let mut righe: Vec<(String, Rgb)> = Vec::new();
    let (r1, r2) = fmt_data_ora(fuso(ts.max(0.0) as u64), t_span, &cfg.formato);
    righe.push((r1, (0x94, 0xa3, 0xb8)));
    if let Some(r2) = r2 {
        righe.push((r2, (0x94, 0xa3, 0xb8)));
    }
    let mut colpi = 0;
    for (i, punti) in dati.serie.iter().enumerate() {
        if punti.is_empty() || stato.nascoste.contains(&i) || i >= cfg.n() {
            continue;
        }
        let Some(best) = punti.iter().min_by(|a, b| {
            (a.ts as f64 - ts)
                .abs()
                .partial_cmp(&(b.ts as f64 - ts).abs())
                .unwrap_or(std::cmp::Ordering::Equal)
        }) else {
            continue;
        };
        let Some(v) = best.v else { continue };
        let tr = &cfg.tracce[i];
        let y = y_con(scala_di(i))(v);
        toccato = toccato.unione(Rett {
            x: x_at(best.ts) - 3.0,
            y: y - 3.0,
            w: 6.0,
            h: 6.0,
        });
        if let Some(c) = PathBuilder::from_circle(x_at(best.ts), y, 3.0) {
            px.fill_path(
                &c,
                &colore(tr.colore, 1.0),
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
        righe.push((
            format!(
                "{}: {}",
                tr.nome,
                format_reading(v, tr.decimals, tr.unit.as_deref())
            ),
            tr.colore,
        ));
        colpi += 1;
    }
    if cfg.marcatori {
        for m in &dati.allarmi {
            if (x_at(m.ts) - x).abs() < 5.0 {
                righe.push((format!("⚠ {}", m.messaggio), m.colore));
            }
        }
    }
    if colpi == 0 {
        return Some(toccato);
    }
    let riga = 14.0;
    let corpo = cfg.corpo + 1;
    let bw = righe
        .iter()
        .map(|(t, _)| misura(t, corpo))
        .fold(0.0, f32::max)
        + 16.0;
    let bh = righe.len() as f32 * riga + 8.0;
    let mut bx = x + 8.0;
    if bx + bw > d.sx + d.plot_w {
        bx = x - bw - 8.0;
    }
    let by = (d.alto + 8.0)
        .min(d.alto + d.plot_h - bh - 2.0)
        .max(d.alto + 2.0);
    rett_pieno(
        px,
        Rett {
            x: bx,
            y: by,
            w: bw,
            h: bh,
        },
        (0x0f, 0x17, 0x2a),
        0xee as f32 / 255.0,
    );
    rett_bordo(
        px,
        Rett {
            x: bx + 0.5,
            y: by + 0.5,
            w: bw - 1.0,
            h: bh - 1.0,
        },
        CORNICE,
        1.0,
    );
    for (k, (t, c)) in righe.into_iter().enumerate() {
        sc.testi.push(Testo {
            x: bx + 8.0,
            y: by + 4.0 + k as f32 * riga,
            testo: t,
            colore: c,
            px: corpo,
            orizz: Orizz::Sx,
            vert: Vert::Alto,
            angolo: 0.0,
            grassetto: false,
        });
    }
    Some(toccato.unione(Rett {
        x: bx,
        y: by,
        w: bw,
        h: bh,
    }))
}

/// ◀ ▶ e lo scostamento in basso, ⟲ in alto quando c'è uno zoom: gli stessi
/// posti e colori dei pulsanti del web.
fn pulsanti(
    cfg: &Config,
    stato: &Stato,
    px: &mut Pixmap,
    sc: &mut Scena,
    w: f32,
    h: f32,
    pan: bool,
) {
    let (bg, bordo, fg) = ((0x1e, 0x29, 0x3b), CORNICE, (0x64, 0x74, 0x8b));
    // The side grows with the trend (collaudo of the dev.42, 11-12-2026: the
    // buttons of 18 × 16 px were too small for a finger). The drawn icons
    // grow with it: `k` is 1 at the old side.
    let lato = gesture::button_side(w as f64, h as f64, cfg.pulsanti_pct) as f32;
    sc.lato = lato;
    let (bw, bh) = (lato, lato);
    let k = lato / 18.0;
    let segno = 1.4 * k;
    let tasto = |px: &mut Pixmap, r: Rett, attivo: bool| {
        let a = if attivo { 0.7 } else { 0.4 };
        rett_pieno(px, r, bg, a);
        rett_bordo(
            px,
            Rett {
                x: r.x + 0.5,
                y: r.y + 0.5,
                w: r.w - 1.0,
                h: r.h - 1.0,
            },
            bordo,
            a,
        );
    };
    let freccia = |px: &mut Pixmap, r: Rett, verso: f32, c: Rgb, a: f32| {
        let (cx, cy) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        let mut pb = PathBuilder::new();
        pb.move_to(cx - 3.0 * k * verso, cy);
        pb.line_to(cx + 3.0 * k * verso, cy - 4.0 * k);
        pb.line_to(cx + 3.0 * k * verso, cy + 4.0 * k);
        pb.close();
        if let Some(p) = pb.finish() {
            px.fill_path(
                &p,
                &colore(c, a),
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    };
    // ⤢ in alto a destra, sempre: quattro angoli disegnati (il glifo non è in
    // tutti i font). Da espanso gli angoli puntano verso il centro.
    let espandi = Rett {
        x: w - 4.0 - bw,
        y: gesture::BUTTON_TOP_PX as f32,
        w: bw,
        h: bh,
    };
    tasto(px, espandi, true);
    {
        let (x0, y0, x1, y1) = (
            espandi.x + 4.0 * k,
            espandi.y + 4.0 * k,
            espandi.x + espandi.w - 4.0 * k,
            espandi.y + espandi.h - 4.0 * k,
        );
        let l = 3.5 * k;
        let dentro = stato.espanso;
        let mut pb = PathBuilder::new();
        for (cx, cy, sx, sy) in [
            (x0, y0, 1.0, 1.0),
            (x1, y0, -1.0, 1.0),
            (x0, y1, 1.0, -1.0),
            (x1, y1, -1.0, -1.0),
        ] {
            let (cx, cy) = if dentro {
                (cx + sx * l, cy + sy * l)
            } else {
                (cx, cy)
            };
            let (dx, dy) = if dentro {
                (-sx * l, -sy * l)
            } else {
                (sx * l, sy * l)
            };
            pb.move_to(cx + dx, cy);
            pb.line_to(cx, cy);
            pb.line_to(cx, cy + dy);
        }
        if let Some(p) = pb.finish() {
            px.stroke_path(
                &p,
                &colore(fg, 1.0),
                &tratto(segno, None),
                Transform::identity(),
                None,
            );
        }
    }
    sc.pulsanti.push((espandi, Pulsante::Espandi));

    // I preset, solo a schermo intero: in basso al centro, fra ◀ e ▶.
    if stato.espanso {
        let en = cfg.lingua.starts_with("en");
        let nomi: [&str; 5] = if en {
            ["Live", "1h", "8h", "24h", "7d"]
        } else {
            ["Diretta", "1h", "8h", "24h", "7g"]
        };
        let (pw, gap) = (44.0f32.max(lato * 1.6), 4.0);
        let tot = PRESET_S.len() as f32 * pw + (PRESET_S.len() - 1) as f32 * gap;
        let mut x = (w - tot) / 2.0;
        for (i, s) in PRESET_S.iter().enumerate() {
            let r = Rett {
                x,
                y: h - 4.0 - bh,
                w: pw,
                h: bh,
            };
            let scelto = match stato.preset_s {
                None => *s == 0,
                Some(p) => (p - *s as f64).abs() < 0.5,
            } && stato.vista.is_live();
            if scelto {
                rett_pieno(px, r, (0x1e, 0x3a, 0x5f), 1.0);
                rett_bordo(
                    px,
                    Rett {
                        x: r.x + 0.5,
                        y: r.y + 0.5,
                        w: r.w - 1.0,
                        h: r.h - 1.0,
                    },
                    (0x3b, 0x82, 0xf6),
                    1.0,
                );
            } else {
                tasto(px, r, true);
            }
            sc.testi.push(Testo {
                x: r.x + r.w / 2.0,
                y: r.y + r.h / 2.0,
                testo: nomi[i].to_string(),
                colore: if scelto { (0xe2, 0xe8, 0xf0) } else { fg },
                px: 10,
                orizz: Orizz::Centro,
                vert: Vert::Mezzo,
                angolo: 0.0,
                grassetto: false,
            });
            sc.pulsanti.push((r, Pulsante::Preset(*s)));
            x += pw + gap;
        }
    }

    if pan {
        let indietro = Rett {
            x: 4.0,
            y: h - 4.0 - bh,
            w: bw,
            h: bh,
        };
        tasto(px, indietro, true);
        freccia(px, indietro, 1.0, fg, 1.0);
        sc.pulsanti.push((indietro, Pulsante::Indietro));
        let spostato = match stato.vista.base {
            gesture::ViewBase::Back { back_ms, .. } => Some(back_ms),
            _ => None,
        };
        let avanti = Rett {
            x: w - 4.0 - bw,
            y: h - 4.0 - bh,
            w: bw,
            h: bh,
        };
        tasto(px, avanti, spostato.is_some());
        freccia(
            px,
            avanti,
            -1.0,
            if spostato.is_some() { fg } else { CORNICE },
            1.0,
        );
        sc.pulsanti.push((avanti, Pulsante::Avanti));
        if let Some(ms) = spostato.filter(|_| !stato.espanso) {
            sc.testi.push(Testo {
                x: w / 2.0,
                y: h - 4.0 - bh / 2.0,
                testo: format!("-{}", fmt_scostamento(ms)),
                colore: fg,
                px: 10,
                orizz: Orizz::Centro,
                vert: Vert::Mezzo,
                angolo: 0.0,
                grassetto: false,
            });
        }
    }
    // ⟲ when the view is not live (also after ◀, T2): back to the present.
    if !stato.vista.is_live() {
        // ⟲: un arco con la punta, disegnato — il glifo non è in tutti i font.
        // A sinistra di ⤢, che sta sempre nell'angolo.
        let r = Rett {
            x: w - 8.0 - 2.0 * bw,
            y: 4.0,
            w: bw,
            h: bh,
        };
        tasto(px, r, true);
        let (cx, cy, rr) = (r.x + r.w / 2.0, r.y + r.h / 2.0, 4.5 * k);
        let mut pb = PathBuilder::new();
        let passi = 12;
        for k in 0..=passi {
            let a = std::f32::consts::PI * (0.35 + 1.5 * k as f32 / passi as f32);
            let (x, y) = (cx + rr * a.cos(), cy - rr * a.sin());
            if k == 0 {
                pb.move_to(x, y);
            } else {
                pb.line_to(x, y);
            }
        }
        if let Some(p) = pb.finish() {
            px.stroke_path(
                &p,
                &colore(fg, 1.0),
                &tratto(segno, None),
                Transform::identity(),
                None,
            );
        }
        let a = std::f32::consts::PI * 0.35;
        let (x, y) = (cx + rr * a.cos(), cy - rr * a.sin());
        let mut pb = PathBuilder::new();
        pb.move_to(x + 2.5 * k, y - 1.5 * k);
        pb.line_to(x, y);
        pb.line_to(x - 2.5 * k, y - 2.5 * k);
        if let Some(p) = pb.finish() {
            px.stroke_path(
                &p,
                &colore(fg, 1.0),
                &tratto(segno, None),
                Transform::identity(),
                None,
            );
        }
        sc.pulsanti.push((r, Pulsante::Ripristina));
    }
    // ↶ with a zoom (T2): back to the zoom before. Left of ⟲; drawn, as ⟲: an
    // arch over the top with the head down on the left.
    if !stato.vista.zooms.is_empty() {
        let r = Rett {
            x: w - 12.0 - 3.0 * bw,
            y: 4.0,
            w: bw,
            h: bh,
        };
        tasto(px, r, true);
        let (cx, cy, rr) = (r.x + r.w / 2.0, r.y + r.h / 2.0 + k, 4.5 * k);
        let mut pb = PathBuilder::new();
        let passi = 12;
        for k in 0..=passi {
            let a = std::f32::consts::PI * (-0.25 + 1.25 * k as f32 / passi as f32);
            let (x, y) = (cx + rr * a.cos(), cy - rr * a.sin());
            if k == 0 {
                pb.move_to(x, y);
            } else {
                pb.line_to(x, y);
            }
        }
        let (x, y) = (cx - rr, cy);
        pb.move_to(x - 2.5 * k, y - 0.5 * k);
        pb.line_to(x, y + 2.5 * k);
        pb.line_to(x + 2.5 * k, y - 0.5 * k);
        if let Some(p) = pb.finish() {
            px.stroke_path(
                &p,
                &colore(fg, 1.0),
                &tratto(segno, None),
                Transform::identity(),
                None,
            );
        }
        sc.pulsanti.push((r, Pulsante::ZoomBack));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn traccia(tag: &str, colore: Rgb) -> Traccia {
        Traccia {
            tag: tag.into(),
            nome: tag.into(),
            colore,
            spessore: 1.5,
            tratto: Tratto::Pieno,
            riempi: false,
            opacita_riempimento: 0.15,
            smussa: false,
            scala_propria: false,
            nascosta: false,
            unit: None,
            decimals: None,
        }
    }

    fn cfg(tracce: Vec<Traccia>) -> Config {
        Config {
            w: 360,
            h: 180,
            tracce,
            finestra_s: 60.0,
            y_min: None,
            y_max: None,
            formato: FormatoOra::default(),
            soglie: false,
            warn_low: None,
            warn_high: None,
            alarm_low: None,
            alarm_high: None,
            marcatori: false,
            log: false,
            unita: None,
            sfondo: (0x0f, 0x17, 0x2a),
            assi: None,
            assi_predefinito: (0x64, 0x74, 0x8b),
            griglia: (0x1e, 0x29, 0x3b),
            grid_style: None,
            grid_width: None,
            grid_major_every: None,
            zero_line: None,
            passo_pan_s: None,
            pulsanti_pct: None,
            max_markers: None,
            lingua: "it".into(),
            corpo: 10,
            raggio: 0.0,
        }
    }

    fn misura(t: &str, _px: u16) -> f32 {
        t.chars().count() as f32 * 6.0
    }

    fn utc(ts: u64) -> OraLocale {
        let s = ts / 1000;
        OraLocale {
            anno: 2026,
            mese: 9,
            giorno: 30,
            ora: ((s / 3600) % 24) as u32,
            minuto: ((s / 60) % 60) as u32,
            secondo: (s % 60) as u32,
        }
    }

    fn rampa(da: u64, n: u64, passo: u64, v0: f64) -> Vec<Campione> {
        (0..n)
            .map(|i| Campione {
                ts: da + i * passo,
                v: Some(v0 + i as f64),
            })
            .collect()
    }

    fn pixel(px: &Pixmap, x: u32, y: u32) -> (u8, u8, u8) {
        let p = px.pixel(x, y).unwrap().demultiply();
        (p.red(), p.green(), p.blue())
    }

    const ORA: u64 = 1_000_000_000;

    #[test]
    fn i_numeri_come_sul_web() {
        assert_eq!(fmt_valore(5.0), "5");
        assert_eq!(fmt_valore(-12.0), "-12");
        assert_eq!(fmt_valore(0.375), "0.38");
        assert_eq!(fmt_valore(1234.56), "1235");
        // La metà lontano da zero, come `toFixed`: «33», non «32».
        assert_eq!(to_fixed(32.5, 0), "33");
        assert_eq!(to_fixed(0.125, 2), "0.13");
        assert_eq!(fmt_scostamento(25_000), "25s");
        // Come `Math.round` del web: 45 s sono già «1m».
        assert_eq!(fmt_scostamento(45_000), "1m");
        assert_eq!(fmt_scostamento(12 * 60_000), "12m");
        assert_eq!(fmt_scostamento(125 * 60_000), "2h05m");
        assert_eq!(fmt_scostamento(120 * 60_000), "2h");
    }

    #[test]
    fn data_e_ora_seguono_la_configurazione() {
        let o = OraLocale {
            anno: 2026,
            mese: 9,
            giorno: 3,
            ora: 14,
            minuto: 5,
            secondo: 9,
        };
        let f = FormatoOra::default();
        // Finestra corta: solo l'ora.
        assert_eq!(fmt_data_ora(o, 60_000, &f), ("14:05".into(), None));
        // Oltre le 24 ore compare la data, sopra l'ora.
        assert_eq!(
            fmt_data_ora(o, 90_000_000, &f),
            ("03/09".into(), Some("14:05".into()))
        );
        let f2 = FormatoOra {
            h12: true,
            secondi: true,
            anno: true,
            due_righe: false,
            sempre_data: true,
            ordine: OrdineData::Amg,
            separatore: "-".into(),
        };
        assert_eq!(
            fmt_data_ora(o, 60_000, &f2),
            ("2026-09-03 2:05:09 PM".into(), None)
        );
        // «ymd» senza anno diventa «mdy», come sul web.
        let f3 = FormatoOra {
            ordine: OrdineData::Amg,
            sempre_data: true,
            due_righe: false,
            ..FormatoOra::default()
        };
        assert_eq!(fmt_data_ora(o, 60_000, &f3).0, "09/03 14:05");
    }

    /// Schermo intero e preset (18-10-2026): ⤢ c'è sempre, i preset solo da
    /// espanso; un preset cambia la finestra della diretta; tornando al
    /// riquadro si torna alla finestra del progetto.
    #[test]
    fn espandi_e_preset() {
        let mut px = Pixmap::new(360, 180).unwrap();
        let c = cfg(vec![traccia("a", BLU)]);
        let mut st = Stato::nuovo(&c);
        let sc = disegna(&c, &Dati::default(), &st, ORA, None, &mut px, &misura, &utc);
        assert!(!sc
            .pulsanti
            .iter()
            .any(|(_, p)| matches!(p, Pulsante::Preset(_))));
        assert_eq!(tocca(&mut st, &c, &sc, Pulsante::Espandi), Esito::Espandi);
        assert!(st.espanso);

        let sc = disegna(&c, &Dati::default(), &st, ORA, None, &mut px, &misura, &utc);
        assert_eq!(
            sc.pulsanti
                .iter()
                .filter(|(_, p)| matches!(p, Pulsante::Preset(_)))
                .count(),
            PRESET_S.len()
        );
        assert_eq!(
            tocca(&mut st, &c, &sc, Pulsante::Preset(8 * 3_600)),
            Esito::NuovoIntervallo
        );
        assert_eq!(st.intervallo(&c, ORA), (ORA - 8 * 3_600_000, ORA));

        let sc = disegna(&c, &Dati::default(), &st, ORA, None, &mut px, &misura, &utc);
        assert_eq!(tocca(&mut st, &c, &sc, Pulsante::Espandi), Esito::Espandi);
        assert!(!st.espanso);
        assert_eq!(st.preset_s, None);
        assert_eq!(
            st.intervallo(&c, ORA),
            (ORA - (c.finestra_s * 1000.0) as u64, ORA)
        );
    }

    #[test]
    fn senza_tracce_o_senza_dati_lo_dice() {
        let mut px = Pixmap::new(360, 180).unwrap();
        let c = cfg(vec![]);
        let sc = disegna(
            &c,
            &Dati::default(),
            &Stato::nuovo(&c),
            ORA,
            None,
            &mut px,
            &misura,
            &utc,
        );
        assert!(sc.testi.iter().any(|t| t.testo == "Tag non configurato"));
        let c = cfg(vec![traccia("a", BLU)]);
        let sc = disegna(
            &c,
            &Dati {
                serie: vec![vec![]],
                ..Default::default()
            },
            &Stato::nuovo(&c),
            ORA,
            None,
            &mut px,
            &misura,
            &utc,
        );
        assert!(sc.testi.iter().any(|t| t.testo.starts_with("In attesa")));
    }

    // The trend and a Bad tag (test of the rc.29 on the WP630, 23-11-2026):
    // `ancora` brings a Bad tag as two Bad samples, which `dati_trend` turns
    // into `v: None`. Web twin: `editor/tests/trendQuality.test.tsx`.
    fn anchored_bad() -> Vec<Campione> {
        vec![
            Campione {
                ts: ORA - 60_000,
                v: None,
            },
            Campione { ts: ORA, v: None },
        ]
    }

    #[test]
    fn bad_quality_without_drawable_samples_says_so_not_waiting() {
        let c = cfg(vec![traccia("a", BLU)]);
        let mut px = Pixmap::new(360, 180).unwrap();
        let mut dati = Dati {
            serie: vec![anchored_bad()],
            live_bad: vec![true],
            ..Default::default()
        };
        let sc = disegna(
            &c,
            &dati,
            &Stato::nuovo(&c),
            ORA,
            None,
            &mut px,
            &misura,
            &utc,
        );
        assert!(
            sc.dominio.is_none(),
            "nothing to draw: the message, not an empty chart"
        );
        let t: Vec<_> = sc
            .testi
            .iter()
            .map(|t| (t.testo.as_str(), t.colore))
            .collect();
        assert_eq!(t, vec![("Dato non valido", BAD_QUALITY_COLOR)]);
        // Two samples, none drawable, live Good: still waiting.
        dati.live_bad = vec![false];
        let sc = disegna(
            &c,
            &dati,
            &Stato::nuovo(&c),
            ORA,
            None,
            &mut px,
            &misura,
            &utc,
        );
        assert!(sc.testi.iter().any(|t| t.testo.starts_with("In attesa")));
    }

    #[test]
    fn bad_quality_with_data_replaces_the_number_in_the_badge() {
        // Buckets: the line stays drawn (they carry no quality), the badge warns.
        // Thick, so the antialiasing leaves pixels of the exact colour.
        let c = cfg(vec![Traccia {
            spessore: 4.0,
            ..traccia("a", (255, 0, 0))
        }]);
        let mut px = Pixmap::new(360, 180).unwrap();
        let dati = Dati {
            serie: vec![rampa(ORA - 50_000, 10, 5000, 0.0)],
            live_bad: vec![true],
            ..Default::default()
        };
        let sc = disegna(
            &c,
            &dati,
            &Stato::nuovo(&c),
            ORA,
            None,
            &mut px,
            &misura,
            &utc,
        );
        assert!(sc.dominio.is_some());
        let badge: Vec<_> = sc
            .testi
            .iter()
            // The badge is one point above the axis labels.
            .filter(|t| t.px == c.corpo + 1)
            .map(|t| (t.testo.as_str(), t.colore))
            .collect();
        assert_eq!(badge, vec![("Dato non valido", BAD_QUALITY_COLOR)]);
        let d = sc.dominio.unwrap();
        let rossi = (d.sx as u32..(d.sx + d.plot_w) as u32)
            .flat_map(|x| (d.alto as u32..(d.alto + d.plot_h) as u32).map(move |y| (x, y)))
            .filter(|(x, y)| pixel(&px, *x, *y) == (255, 0, 0))
            .count();
        assert!(rossi > 0, "the line is still drawn");
    }

    #[test]
    fn bad_quality_on_one_trace_leaves_the_others_drawn_and_coloured() {
        let spessa = |tag: &str, c: Rgb| Traccia {
            spessore: 4.0,
            ..traccia(tag, c)
        };
        let c = cfg(vec![spessa("good", BLU), spessa("bad", (255, 0, 0))]);
        let mut px = Pixmap::new(360, 180).unwrap();
        let dati = Dati {
            serie: vec![rampa(ORA - 50_000, 10, 5000, 0.0), anchored_bad()],
            live_bad: vec![false, true],
            ..Default::default()
        };
        let sc = disegna(
            &c,
            &dati,
            &Stato::nuovo(&c),
            ORA,
            None,
            &mut px,
            &misura,
            &utc,
        );
        let d = sc
            .dominio
            .expect("the Good trace is drawable: the chart is drawn");
        let colore_di = |c: Rgb| {
            (d.sx as u32..(d.sx + d.plot_w) as u32)
                .flat_map(|x| (d.alto as u32..(d.alto + d.plot_h) as u32).map(move |y| (x, y)))
                .filter(|(x, y)| pixel(&px, *x, *y) == c)
                .count()
        };
        assert!(colore_di(BLU) > 0, "the Good trace keeps its colour");
        assert_eq!(colore_di((255, 0, 0)), 0, "the Bad trace has no line");
        // Only the Bad trace is marked, next to its name, inside its touch box.
        let marks: Vec<_> = sc
            .testi
            .iter()
            .filter(|t| t.testo == "(Dato non valido)")
            .collect();
        assert_eq!(marks.len(), 1);
        assert_eq!(marks[0].colore, BAD_QUALITY_COLOR);
        let (r, i) = sc.legenda[1];
        assert_eq!(i, 1);
        assert!(marks[0].x > r.x && marks[0].x < r.x + r.w);
        assert!(sc
            .testi
            .iter()
            .any(|t| t.testo == "good" && t.colore == (0xcb, 0xd5, 0xe1)));
        assert!(
            !sc.testi.iter().any(|t| t.testo == "Dato non valido"),
            "no centre message"
        );
    }

    #[test]
    fn n2_the_texts_follow_the_background_of_the_trend() {
        // N2 of the project object style: on the dark default the inks of
        // before; on a light background the dark counterparts. Web twin:
        // `trendInks` in `editor/src/canvas/chartInks.test.ts`.
        let disegna_su = |sfondo: Rgb| {
            let mut c = cfg(vec![traccia("good", BLU), traccia("bad", (255, 0, 0))]);
            c.sfondo = sfondo;
            let mut px = Pixmap::new(360, 180).unwrap();
            let dati = Dati {
                serie: vec![rampa(ORA - 50_000, 10, 5000, 0.0), anchored_bad()],
                live_bad: vec![false, true],
                ..Default::default()
            };
            disegna(
                &c,
                &dati,
                &Stato::nuovo(&c),
                ORA,
                None,
                &mut px,
                &misura,
                &utc,
            )
        };
        let colore = |sc: &Scena, testo: &str| {
            sc.testi
                .iter()
                .find(|t| t.testo == testo)
                .map(|t| t.colore)
                .unwrap()
        };
        let scuro = disegna_su((0x0f, 0x17, 0x2a));
        assert_eq!(colore(&scuro, "good"), (0xcb, 0xd5, 0xe1));
        assert_eq!(colore(&scuro, "(Dato non valido)"), BAD_QUALITY_COLOR);
        let chiaro = disegna_su((0xff, 0xff, 0xff));
        assert_eq!(colore(&chiaro, "good"), (0x0f, 0x17, 0x2a));
        assert_eq!(colore(&chiaro, "(Dato non valido)"), (0x0f, 0x17, 0x2a));
        assert_eq!(inchiostri(false).valore_corrente, (0x94, 0xa3, 0xb8));
        assert_eq!(inchiostri(true).valore_corrente, (0x47, 0x55, 0x69));
    }

    #[test]
    fn lo_sfondo_e_la_linea_hanno_i_colori_del_progetto() {
        // Il difetto del WP630: sfondo e stile della linea non cambiavano.
        let mut c = cfg(vec![Traccia {
            spessore: 4.0,
            ..traccia("a", (255, 0, 0))
        }]);
        c.sfondo = (0x20, 0x40, 0x10);
        c.y_min = Some(0.0);
        c.y_max = Some(100.0);
        let dati = Dati {
            serie: vec![vec![
                Campione {
                    ts: ORA - 60_000,
                    v: Some(50.0),
                },
                Campione {
                    ts: ORA,
                    v: Some(50.0),
                },
            ]],
            ..Default::default()
        };
        let mut px = Pixmap::new(360, 180).unwrap();
        let sc = disegna(
            &c,
            &dati,
            &Stato::nuovo(&c),
            ORA,
            None,
            &mut px,
            &misura,
            &utc,
        );
        assert_eq!(pixel(&px, 150, 30), (0x20, 0x40, 0x10));
        let d = sc.dominio.unwrap();
        let y = (d.alto + d.plot_h / 2.0) as u32;
        assert_eq!(pixel(&px, 150, y), (255, 0, 0));
    }

    #[test]
    fn il_tratteggio_lascia_buchi_e_il_pieno_no() {
        let conta = |t: Tratto| {
            let mut c = cfg(vec![Traccia {
                tratto: t,
                spessore: 2.0,
                ..traccia("a", (255, 0, 0))
            }]);
            c.y_min = Some(0.0);
            c.y_max = Some(100.0);
            let dati = Dati {
                serie: vec![vec![
                    Campione {
                        ts: ORA - 60_000,
                        v: Some(50.0),
                    },
                    Campione {
                        ts: ORA,
                        v: Some(50.0),
                    },
                ]],
                ..Default::default()
            };
            let mut px = Pixmap::new(360, 180).unwrap();
            let sc = disegna(
                &c,
                &dati,
                &Stato::nuovo(&c),
                ORA,
                None,
                &mut px,
                &misura,
                &utc,
            );
            let d = sc.dominio.unwrap();
            let y = (d.alto + d.plot_h / 2.0) as u32;
            (d.sx as u32 + 2..(d.sx + d.plot_w) as u32 - 2)
                .filter(|x| pixel(&px, *x, y).0 > 200)
                .count() as f32
                / (d.plot_w - 4.0)
        };
        assert!(conta(Tratto::Pieno) > 0.95);
        let t = conta(Tratto::Tratteggio);
        assert!(t > 0.5 && t < 0.8, "{t}");
        assert!(conta(Tratto::Punti) < 0.45);
    }

    #[test]
    fn il_riempimento_colora_sotto_la_curva() {
        let mut c = cfg(vec![Traccia {
            riempi: true,
            opacita_riempimento: 1.0,
            ..traccia("a", (255, 0, 0))
        }]);
        c.y_min = Some(0.0);
        c.y_max = Some(100.0);
        let dati = Dati {
            serie: vec![vec![
                Campione {
                    ts: ORA - 60_000,
                    v: Some(50.0),
                },
                Campione {
                    ts: ORA,
                    v: Some(50.0),
                },
            ]],
            ..Default::default()
        };
        let mut px = Pixmap::new(360, 180).unwrap();
        let sc = disegna(
            &c,
            &dati,
            &Stato::nuovo(&c),
            ORA,
            None,
            &mut px,
            &misura,
            &utc,
        );
        let d = sc.dominio.unwrap();
        let sotto = (d.alto + d.plot_h * 0.8) as u32;
        let sopra = (d.alto + d.plot_h * 0.2) as u32;
        assert_eq!(pixel(&px, 150, sotto), (255, 0, 0));
        assert_ne!(pixel(&px, 150, sopra), (255, 0, 0));
    }

    #[test]
    fn i_valori_decimali_non_si_arrotondano_all_intero() {
        // `lv_chart` aveva coordinate i16: 0,2 e 0,8 finivano entrambi a 0 o 1.
        let c = cfg(vec![traccia("a", BLU)]);
        let dati = Dati {
            serie: vec![vec![
                Campione {
                    ts: ORA - 60_000,
                    v: Some(0.2),
                },
                Campione {
                    ts: ORA,
                    v: Some(0.8),
                },
            ]],
            ..Default::default()
        };
        let mut px = Pixmap::new(360, 180).unwrap();
        let sc = disegna(
            &c,
            &dati,
            &Stato::nuovo(&c),
            ORA,
            None,
            &mut px,
            &misura,
            &utc,
        );
        let d = sc.dominio.unwrap();
        assert_eq!((d.y_lo, d.y_hi), (0.2, 0.8));
        assert!(sc.testi.iter().any(|t| t.testo == "0.80"));
    }

    #[test]
    fn scala_propria_ha_la_sua_colonna_e_l_unita_sta_in_cima() {
        let mut c = cfg(vec![
            traccia("a", BLU),
            Traccia {
                scala_propria: true,
                ..traccia("b", (255, 0, 0))
            },
        ]);
        c.unita = Some("°C".into());
        let dati = Dati {
            serie: vec![
                rampa(ORA - 50_000, 10, 5000, 0.0),
                rampa(ORA - 50_000, 10, 5000, 200.0),
            ],
            ..Default::default()
        };
        let mut px = Pixmap::new(360, 180).unwrap();
        let sc = disegna(
            &c,
            &dati,
            &Stato::nuovo(&c),
            ORA,
            None,
            &mut px,
            &misura,
            &utc,
        );
        assert_eq!(sc.dominio.unwrap().sx, 46.0);
        // Round numbers since phase G1: 0..9 goes to 0..10 with the step 2.5,
        // and the own scale 200..209 to 200..210.
        assert!(sc.testi.iter().any(|t| t.testo == "10.0 °C"));
        assert!(sc
            .testi
            .iter()
            .any(|t| t.testo == "210.0" && t.colore == (255, 0, 0)));
    }

    #[test]
    fn la_legenda_si_tocca_e_nasconde_la_traccia() {
        let c = cfg(vec![traccia("a", BLU), traccia("b", (255, 0, 0))]);
        let mut st = Stato::nuovo(&c);
        let dati = Dati {
            serie: vec![
                rampa(ORA - 50_000, 10, 5000, 0.0),
                rampa(ORA - 50_000, 10, 5000, 100.0),
            ],
            ..Default::default()
        };
        let mut px = Pixmap::new(360, 180).unwrap();
        let sc = disegna(&c, &dati, &st, ORA, None, &mut px, &misura, &utc);
        let (r, i) = sc.legenda[1];
        assert_eq!(i, 1);
        st.premi(r.x + 3.0, r.y + 5.0, &sc, ORA);
        assert_eq!(st.rilascia(&c, &sc, ORA), Esito::Ridisegna);
        assert!(st.nascoste.contains(&1));
        // Nascosta, non conta più per la scala condivisa.
        let sc = disegna(&c, &dati, &st, ORA, None, &mut px, &misura, &utc);
        // 0..9, rounded out to the step 2.5 (phase G1).
        assert_eq!(sc.dominio.unwrap().y_hi, 10.0);
    }

    /// Phase G1: `zero_line` draws a line at the zero, and `grid_style:
    /// dashed` leaves gaps in the grid lines.
    #[test]
    fn the_zero_line_and_the_dashed_grid() {
        // −10..29 goes to −10..30: the ticks −10, 0, 10, 20, 30, the zero at 1/4.
        let dati = Dati {
            serie: vec![rampa(ORA - 50_000, 40, 1250, -10.0)],
            ..Default::default()
        };
        let draw = |c: &Config| {
            let mut px = Pixmap::new(360, 180).unwrap();
            let sc = disegna(
                c,
                &dati,
                &Stato::nuovo(c),
                ORA,
                None,
                &mut px,
                &misura,
                &utc,
            );
            (px, sc.dominio.unwrap())
        };
        let base = cfg(vec![traccia("a", BLU)]);
        let (px0, d) = draw(&base);
        assert_eq!((d.y_lo, d.y_hi), (-10.0, 30.0));
        // A row of pixels, from 60 % to 95 % of the plot: the trace is far.
        let row = |px: &Pixmap, f: f32| -> Vec<u32> {
            // A line of 1 px at y = n.5 covers the row n.
            let y = (d.alto + d.plot_h * (1.0 - f)).floor() as u32;
            let (x0, x1) = (
                (d.sx + d.plot_w * 0.6) as u32,
                (d.sx + d.plot_w * 0.95) as u32,
            );
            (x0..x1)
                .map(|x| {
                    let p = px.pixel(x, y).unwrap();
                    u32::from_be_bytes([p.red(), p.green(), p.blue(), 255])
                })
                .collect()
        };
        let zero = Config {
            zero_line: Some(true),
            ..base.clone()
        };
        let (px1, _) = draw(&zero);
        assert_ne!(row(&px0, 0.25), row(&px1, 0.25), "no zero line");
        // The grid line at 10 (f = 0.5): solid, then dashed with gaps.
        let dashed = Config {
            grid_style: Some("dashed".into()),
            ..base.clone()
        };
        let (px2, _) = draw(&dashed);
        let bg = {
            let p = px0.pixel(2, 90).unwrap();
            u32::from_be_bytes([p.red(), p.green(), p.blue(), 255])
        };
        let lit = |r: Vec<u32>| r.iter().filter(|p| **p != bg).count();
        let (solid, gaps) = (lit(row(&px0, 0.5)), lit(row(&px2, 0.5)));
        assert!(gaps > 0 && gaps < solid, "solid {solid}, dashed {gaps}");
    }

    #[test]
    fn la_visibilita_di_partenza_viene_dal_progetto() {
        let c = cfg(vec![
            traccia("a", BLU),
            Traccia {
                nascosta: true,
                ..traccia("b", BLU)
            },
        ]);
        assert!(Stato::nuovo(&c).nascoste.contains(&1));
    }

    #[test]
    fn indietro_e_avanti_spostano_la_finestra() {
        let c = cfg(vec![traccia("a", BLU)]);
        let mut st = Stato::nuovo(&c);
        let mut px = Pixmap::new(360, 180).unwrap();
        let sc = disegna(&c, &Dati::default(), &st, ORA, None, &mut px, &misura, &utc);
        let (ind, _) = sc
            .pulsanti
            .iter()
            .find(|(_, p)| *p == Pulsante::Indietro)
            .unwrap();
        st.premi(ind.x + 2.0, ind.y + 2.0, &sc, ORA);
        assert_eq!(st.rilascia(&c, &sc, ORA), Esito::NuovoIntervallo);
        // Il passo di default è un quarto della finestra.
        assert_eq!(
            st.intervallo(&c, ORA),
            (ORA - 15_000 - 60_000, ORA - 15_000)
        );
        let sc = disegna(&c, &Dati::default(), &st, ORA, None, &mut px, &misura, &utc);
        assert!(sc.testi.iter().any(|t| t.testo == "-15s"));
        let (av, _) = sc
            .pulsanti
            .iter()
            .find(|(_, p)| *p == Pulsante::Avanti)
            .unwrap();
        st.premi(av.x + 2.0, av.y + 2.0, &sc, ORA);
        st.rilascia(&c, &sc, ORA);
        assert!(st.in_diretta());
    }

    #[test]
    fn trascinare_legge_i_valori_e_non_zooma() {
        let c = cfg(vec![traccia("a", BLU)]);
        let mut st = Stato::nuovo(&c);
        let dati = Dati {
            serie: vec![rampa(ORA - 55_000, 12, 5000, 0.0)],
            ..Default::default()
        };
        let mut px = Pixmap::new(360, 180).unwrap();
        st.premi(100.0, 80.0, &Scena::default(), ORA);
        st.trascina(160.0, 80.0, ORA + 50);
        let sc = disegna(&c, &dati, &st, ORA, None, &mut px, &misura, &utc);
        assert!(
            sc.testi.iter().any(|t| t.testo.starts_with("a: ")),
            "{:?}",
            sc.testi
        );
        assert_eq!(st.rilascia(&c, &sc, ORA), Esito::Ridisegna);
        assert!(st.in_diretta());
        // The window stays where the finger lifts (10-12-2026).
        assert!(st.pin.is_some());
        let sc = disegna(&c, &dati, &st, ORA, None, &mut px, &misura, &utc);
        assert!(sc.testi.iter().any(|t| t.testo.starts_with("a: ")));
    }

    #[test]
    fn a_tap_pins_the_window_and_a_tap_on_the_line_closes_it() {
        let c = cfg(vec![traccia("a", BLU)]);
        let mut st = Stato::nuovo(&c);
        let dati = Dati {
            serie: vec![rampa(ORA - 55_000, 12, 5000, 0.0)],
            ..Default::default()
        };
        let mut px = Pixmap::new(360, 180).unwrap();
        let sc = disegna(&c, &dati, &st, ORA, None, &mut px, &misura, &utc);
        let d = sc.dominio.unwrap();
        let x = d.sx + d.plot_w * 0.5;
        st.premi(x, 80.0, &sc, ORA);
        assert_eq!(st.rilascia(&c, &sc, ORA + 100), Esito::Ridisegna);
        assert!(st.pin.is_some());
        let sc = disegna(&c, &dati, &st, ORA, None, &mut px, &misura, &utc);
        assert!(sc.testi.iter().any(|t| t.testo.starts_with("a: ")));
        // A tap far away moves it.
        let prima = st.pin;
        st.premi(d.sx + d.plot_w * 0.2, 80.0, &sc, ORA + 200);
        st.rilascia(&c, &sc, ORA + 250);
        assert!(st.pin.is_some() && st.pin != prima);
        // A tap on the line (within 10 px) closes it.
        let lx = d.x_di(st.pin.unwrap());
        st.premi(lx + 6.0, 80.0, &sc, ORA + 300);
        assert_eq!(st.rilascia(&c, &sc, ORA + 350), Esito::Ridisegna);
        assert_eq!(st.pin, None);
        let sc = disegna(&c, &dati, &st, ORA, None, &mut px, &misura, &utc);
        assert!(!sc.testi.iter().any(|t| t.testo.starts_with("a: ")));
    }

    /// Phase T3: the values window uses the decimals and the unit of the tag.
    #[test]
    fn the_pinned_window_uses_the_unit_and_the_decimals_of_the_tag() {
        let c = cfg(vec![Traccia {
            unit: Some("W".into()),
            decimals: Some(1),
            ..traccia("a", BLU)
        }]);
        let mut st = Stato::nuovo(&c);
        let dati = Dati {
            serie: vec![rampa(ORA - 55_000, 12, 5000, 0.24)],
            ..Default::default()
        };
        st.pin = Some(ORA - 20_000);
        let mut px = Pixmap::new(360, 180).unwrap();
        let sc = disegna(&c, &dati, &st, ORA, None, &mut px, &misura, &utc);
        assert!(
            sc.testi.iter().any(|t| t.testo == "a: 7.2 W"),
            "{:?}",
            sc.testi.iter().map(|t| &t.testo).collect::<Vec<_>>()
        );
    }

    /// Phase T3: the current value uses the decimals and the unit of the tag.
    #[test]
    fn the_current_value_uses_the_unit_and_the_decimals_of_the_tag() {
        let c = cfg(vec![Traccia {
            unit: Some("°C".into()),
            decimals: Some(1),
            ..traccia("a", BLU)
        }]);
        let dati = Dati {
            serie: vec![rampa(ORA - 50_000, 10, 5000, 12.437)],
            ..Default::default()
        };
        let mut px = Pixmap::new(360, 180).unwrap();
        let sc = disegna(
            &c,
            &dati,
            &Stato::nuovo(&c),
            ORA,
            None,
            &mut px,
            &misura,
            &utc,
        );
        let badge: Vec<_> = sc
            .testi
            .iter()
            .filter(|t| t.px == c.corpo + 1)
            .map(|t| t.testo.as_str())
            .collect();
        assert_eq!(badge, vec!["21.4 °C"]);
    }

    #[test]
    fn the_pinned_window_touches_only_its_zone() {
        // With a pinned window and no finger, the viewer redraws the window over
        // a copy of the background, as it does for the finger.
        let c = cfg(vec![traccia("a", BLU)]);
        let mut st = Stato::nuovo(&c);
        let dati = Dati {
            serie: vec![rampa(ORA - 55_000, 12, 5000, 0.0)],
            ..Default::default()
        };
        st.pin = Some(ORA - 20_000);
        let mut px = Pixmap::new(360, 180).unwrap();
        let mut sc = disegna_fondo(&c, &dati, &st, ORA, None, &mut px, &misura, &utc);
        let fondo = px.clone();
        let n = sc.testi.len();
        let r = disegna_dito(&c, &dati, &st, &mut sc, &mut px, &misura, &utc).unwrap();
        assert!(sc.testi[n..].iter().any(|t| t.testo.starts_with("a: ")));
        for y in 0..180u32 {
            for x in 0..360u32 {
                if pixel(&px, x, y) != pixel(&fondo, x, y) {
                    let (xf, yf) = (x as f32, y as f32);
                    assert!(
                        xf >= r.x && xf < r.x + r.w && yf >= r.y && yf < r.y + r.h,
                        "({x},{y}) outside {r:?}"
                    );
                }
            }
        }
        let mut intero = Pixmap::new(360, 180).unwrap();
        disegna(&c, &dati, &st, ORA, None, &mut intero, &misura, &utc);
        assert_eq!(intero.data(), px.data());
    }

    #[test]
    fn il_dito_tocca_solo_la_sua_zona() {
        // Il viewer rifà il dito sopra una copia del fondo: fuori dalla zona
        // che dice, i pixel devono restare quelli del fondo.
        let c = cfg(vec![traccia("a", BLU)]);
        let mut st = Stato::nuovo(&c);
        let dati = Dati {
            serie: vec![rampa(ORA - 55_000, 12, 5000, 0.0)],
            ..Default::default()
        };
        let mut px = Pixmap::new(360, 180).unwrap();
        st.premi(160.0, 80.0, &Scena::default(), ORA);
        let mut sc = disegna_fondo(&c, &dati, &st, ORA, None, &mut px, &misura, &utc);
        let fondo = px.clone();
        let n = sc.testi.len();
        let r = disegna_dito(&c, &dati, &st, &mut sc, &mut px, &misura, &utc).unwrap();
        assert!(sc.testi[n..].iter().any(|t| t.testo.starts_with("a: ")));
        let mut diversi = 0;
        for y in 0..180u32 {
            for x in 0..360u32 {
                if pixel(&px, x, y) != pixel(&fondo, x, y) {
                    diversi += 1;
                    let (xf, yf) = (x as f32, y as f32);
                    assert!(
                        xf >= r.x && xf < r.x + r.w && yf >= r.y && yf < r.y + r.h,
                        "({x},{y}) fuori da {r:?}"
                    );
                }
            }
        }
        assert!(diversi > 0);
        // E fondo + dito è proprio il disegno intero.
        let mut intero = Pixmap::new(360, 180).unwrap();
        disegna(&c, &dati, &st, ORA, None, &mut intero, &misura, &utc);
        assert_eq!(intero.data(), px.data());
    }

    #[test]
    fn tenere_fermo_e_poi_trascinare_fa_lo_zoom() {
        let c = cfg(vec![traccia("a", BLU)]);
        let mut st = Stato::nuovo(&c);
        let dati = Dati {
            serie: vec![rampa(ORA - 55_000, 12, 5000, 0.0)],
            ..Default::default()
        };
        let mut px = Pixmap::new(360, 180).unwrap();
        let sc = disegna(&c, &dati, &st, ORA, None, &mut px, &misura, &utc);
        let d = sc.dominio.unwrap();
        st.premi(d.sx + d.plot_w * 0.25, 80.0, &sc, ORA);
        st.trascina(d.sx + d.plot_w * 0.25, 80.0, ORA + gesture::HOLD_MS);
        st.trascina(d.sx + d.plot_w * 0.75, 82.0, ORA + gesture::HOLD_MS + 100);
        assert_eq!(st.rilascia(&c, &sc, ORA), Esito::NuovoIntervallo);
        let z = *st.vista.top().unwrap();
        assert_eq!((z.from_ms, z.to_ms), (ORA - 45_000, ORA - 15_000));
        assert_eq!(z.y(), None);
        // Con lo zoom: niente ◀/▶, c'è ⟲ che torna in diretta.
        let sc = disegna(&c, &dati, &st, ORA, None, &mut px, &misura, &utc);
        assert!(!sc.pulsanti.iter().any(|(_, p)| *p == Pulsante::Indietro));
        tocca(&mut st, &c, &sc, Pulsante::Ripristina);
        assert!(st.in_diretta());
    }

    #[test]
    fn the_buttons_grow_with_the_trend_and_with_its_percent() {
        // Collaudo of the dev.42 (11-12-2026): 18 × 16 px were too small for a
        // finger. 360 × 180 at 10 %: 18 px, so the minimum, 28 px.
        let mut c = cfg(vec![traccia("a", BLU)]);
        let mut st = Stato::nuovo(&c);
        let dati = Dati {
            serie: vec![rampa(ORA - 55_000, 12, 5000, 0.0)],
            ..Default::default()
        };
        let mut px = Pixmap::new(360, 180).unwrap();
        let sc = disegna(&c, &dati, &st, ORA, None, &mut px, &misura, &utc);
        let lato = |sc: &Scena, p: Pulsante| {
            let (r, _) = *sc.pulsanti.iter().find(|(_, q)| *q == p).expect("pulsante");
            (r.w, r.h)
        };
        assert_eq!(sc.lato, 28.0);
        assert_eq!(lato(&sc, Pulsante::Espandi), (28.0, 28.0));
        assert_eq!(lato(&sc, Pulsante::Indietro), (28.0, 28.0));
        // 20 % of 180 is 36 px; ⟲ and ↶ after a zoom have the same side.
        c.pulsanti_pct = Some(20.0);
        let sc = disegna(&c, &dati, &st, ORA, None, &mut px, &misura, &utc);
        assert_eq!(lato(&sc, Pulsante::Espandi), (36.0, 36.0));
        let d = sc.dominio.unwrap();
        zoom_col_dito(
            &mut st,
            &c,
            &sc,
            d.sx + d.plot_w * 0.25,
            d.sx + d.plot_w * 0.75,
        );
        let sc = disegna(&c, &dati, &st, ORA, None, &mut px, &misura, &utc);
        assert_eq!(lato(&sc, Pulsante::ZoomBack), (36.0, 36.0));
        assert_eq!(lato(&sc, Pulsante::Ripristina), (36.0, 36.0));
        // The three in a row, from the right, without overlap.
        let x = |p: Pulsante| sc.pulsanti.iter().find(|(_, q)| *q == p).unwrap().0.x;
        assert!(x(Pulsante::ZoomBack) + 36.0 <= x(Pulsante::Ripristina));
        assert!(x(Pulsante::Ripristina) + 36.0 <= x(Pulsante::Espandi));
    }

    #[test]
    fn the_top_number_of_the_axis_starts_under_the_buttons() {
        // Plan 2026-12-13-quattro-semi-in-una-sessione, part 1: on the web
        // «⬇ CSV» covered the top number; here ⤢ is always in the corner, and
        // the plot starts under its row, as on the web.
        for pct in [None, Some(20.0)] {
            let mut c = cfg(vec![traccia("a", BLU), traccia("b", (255, 0, 0))]);
            c.unita = Some("°C".into());
            c.pulsanti_pct = pct;
            let dati = Dati {
                serie: vec![
                    rampa(ORA - 50_000, 10, 5000, 0.0),
                    rampa(ORA - 50_000, 10, 5000, 0.0),
                ],
                ..Default::default()
            };
            let mut px = Pixmap::new(360, 180).unwrap();
            let sc = disegna(
                &c,
                &dati,
                &Stato::nuovo(&c),
                ORA,
                None,
                &mut px,
                &misura,
                &utc,
            );
            let (espandi, _) = *sc
                .pulsanti
                .iter()
                .find(|(_, q)| *q == Pulsante::Espandi)
                .unwrap();
            let top = sc
                .testi
                .iter()
                .find(|t| t.testo == "10.0 °C")
                .expect("top number");
            assert!(
                top.y - c.corpo as f32 / 2.0 > espandi.y + espandi.h,
                "{pct:?}: number at {} under a button ending at {}",
                top.y,
                espandi.y + espandi.h
            );
            assert_eq!(sc.dominio.unwrap().alto, top.y);
        }
    }

    #[test]
    fn a_finger_closes_the_window_within_the_side_of_the_buttons() {
        let c = cfg(vec![traccia("a", BLU)]);
        let mut st = Stato::nuovo(&c);
        let dati = Dati {
            serie: vec![rampa(ORA - 55_000, 12, 5000, 0.0)],
            ..Default::default()
        };
        let mut px = Pixmap::new(360, 180).unwrap();
        let sc = disegna(&c, &dati, &st, ORA, None, &mut px, &misura, &utc);
        let d = sc.dominio.unwrap();
        st.premi(d.sx + d.plot_w * 0.5, 80.0, &sc, ORA);
        st.rilascia(&c, &sc, ORA + 100);
        let sc = disegna(&c, &dati, &st, ORA, None, &mut px, &misura, &utc);
        // 20 px away: until the dev.42 (10 px) this moved the window.
        let lx = d.x_di(st.pin.unwrap());
        st.premi(lx + 20.0, 80.0, &sc, ORA + 200);
        st.rilascia(&c, &sc, ORA + 250);
        assert_eq!(st.pin, None);
    }

    #[test]
    fn a_finger_zoom_takes_y_only_past_a_quarter_of_the_plot() {
        let c = cfg(vec![traccia("a", BLU)]);
        let mut st = Stato::nuovo(&c);
        let dati = Dati {
            serie: vec![rampa(ORA - 55_000, 12, 5000, 0.0)],
            ..Default::default()
        };
        let mut px = Pixmap::new(360, 180).unwrap();
        let sc = disegna(&c, &dati, &st, ORA, None, &mut px, &misura, &utc);
        let d = sc.dominio.unwrap();
        let (x0, x1) = (d.sx + d.plot_w * 0.25, d.sx + d.plot_w * 0.75);
        let y0 = d.alto + d.plot_h * 0.3;
        // A box a fifth of the plot high: in time only, and drawn as tall as
        // the plot.
        st.premi(x0, y0, &sc, ORA);
        st.tieni(ORA + gesture::HOLD_MS);
        st.trascina(x1, y0 + d.plot_h * 0.2, ORA + gesture::HOLD_MS + 100);
        assert_eq!(st.selezione.map(|s| s.4), Some(false));
        st.rilascia(&c, &sc, ORA + gesture::HOLD_MS + 150);
        assert_eq!(st.vista.top().unwrap().y(), None);
        // Past a quarter: the box takes the values too.
        let mut st = Stato::nuovo(&c);
        st.premi(x0, y0, &sc, ORA);
        st.tieni(ORA + gesture::HOLD_MS);
        st.trascina(x1, y0 + d.plot_h * 0.4, ORA + gesture::HOLD_MS + 100);
        assert_eq!(st.selezione.map(|s| s.4), Some(true));
    }

    /// Tap the button `p` of the scene.
    fn tocca(st: &mut Stato, c: &Config, sc: &Scena, p: Pulsante) -> Esito {
        let (r, _) = *sc.pulsanti.iter().find(|(_, q)| *q == p).expect("pulsante");
        st.premi(r.x + r.w / 2.0, r.y + r.h / 2.0, sc, ORA);
        st.rilascia(c, sc, ORA)
    }

    /// Hold the finger 500 ms at `x0`, then drag to `x1`: a zoom box.
    fn zoom_col_dito(st: &mut Stato, c: &Config, sc: &Scena, x0: f32, x1: f32) -> Esito {
        st.premi(x0, 80.0, sc, ORA);
        st.tieni(ORA + gesture::HOLD_MS);
        st.trascina(x1, 82.0, ORA + gesture::HOLD_MS + 100);
        st.rilascia(c, sc, ORA + gesture::HOLD_MS + 150)
    }

    #[test]
    fn two_zooms_and_two_backs_come_back_to_live() {
        let c = cfg(vec![traccia("a", BLU)]);
        let mut st = Stato::nuovo(&c);
        let dati = Dati {
            serie: vec![rampa(ORA - 55_000, 12, 5000, 0.0)],
            ..Default::default()
        };
        let mut px = Pixmap::new(360, 180).unwrap();
        let sc = disegna(&c, &dati, &st, ORA, None, &mut px, &misura, &utc);
        let d = sc.dominio.unwrap();
        assert!(!sc.pulsanti.iter().any(|(_, p)| *p == Pulsante::ZoomBack));
        let (x0, x1) = (d.sx + d.plot_w * 0.25, d.sx + d.plot_w * 0.75);
        assert_eq!(
            zoom_col_dito(&mut st, &c, &sc, x0, x1),
            Esito::NuovoIntervallo
        );
        let primo = st.intervallo(&c, ORA);
        // Inside the zoom, the hold still makes a zoom box (a plain drag pans).
        let sc = disegna(&c, &dati, &st, ORA, None, &mut px, &misura, &utc);
        assert!(sc.pulsanti.iter().any(|(_, p)| *p == Pulsante::ZoomBack));
        assert_eq!(
            zoom_col_dito(&mut st, &c, &sc, x0, x1),
            Esito::NuovoIntervallo
        );
        let secondo = st.intervallo(&c, ORA);
        assert!(secondo.0 > primo.0 && secondo.1 < primo.1);
        assert_eq!(st.vista.zooms.len(), 2);
        // ↶ ↶: the first zoom, then live.
        let sc = disegna(&c, &dati, &st, ORA, None, &mut px, &misura, &utc);
        assert_eq!(
            tocca(&mut st, &c, &sc, Pulsante::ZoomBack),
            Esito::NuovoIntervallo
        );
        assert_eq!(st.intervallo(&c, ORA), primo);
        let sc = disegna(&c, &dati, &st, ORA, None, &mut px, &misura, &utc);
        assert_eq!(
            tocca(&mut st, &c, &sc, Pulsante::ZoomBack),
            Esito::NuovoIntervallo
        );
        assert!(st.in_diretta());
        let sc = disegna(&c, &dati, &st, ORA, None, &mut px, &misura, &utc);
        assert!(!sc
            .pulsanti
            .iter()
            .any(|(_, p)| matches!(p, Pulsante::ZoomBack | Pulsante::Ripristina)));
    }

    #[test]
    fn a_drag_in_a_zoom_pans_and_stops_at_now() {
        let c = cfg(vec![traccia("a", BLU)]);
        let mut st = Stato::nuovo(&c);
        let dati = Dati {
            serie: vec![rampa(ORA - 55_000, 12, 5000, 0.0)],
            ..Default::default()
        };
        let mut px = Pixmap::new(360, 180).unwrap();
        let sc = disegna(&c, &dati, &st, ORA, None, &mut px, &misura, &utc);
        let d = sc.dominio.unwrap();
        let (x0, x1) = (d.sx + d.plot_w * 0.25, d.sx + d.plot_w * 0.5);
        zoom_col_dito(&mut st, &c, &sc, x0, x1);
        let zoom = st.intervallo(&c, ORA);
        let sc = disegna(&c, &dati, &st, ORA, None, &mut px, &misura, &utc);
        // A drag to the left: the preview in pixels, then a later range.
        st.premi(d.sx + d.plot_w * 0.6, 80.0, &sc, ORA);
        assert!(st.trascina(d.sx + d.plot_w * 0.4, 80.0, ORA + 50));
        assert!((st.pan_px.unwrap() + d.plot_w * 0.2).abs() < 0.01);
        assert_eq!(st.lettura, None);
        assert_eq!(st.rilascia(&c, &sc, ORA + 100), Esito::NuovoIntervallo);
        assert_eq!(st.pan_px, None);
        let mosso = st.intervallo(&c, ORA);
        assert!(mosso.0 > zoom.0);
        assert_eq!(mosso.1 - mosso.0, zoom.1 - zoom.0);
        // Far to the left: it stops at now, with the same span.
        for _ in 0..3 {
            let sc = disegna(&c, &dati, &st, ORA, None, &mut px, &misura, &utc);
            st.premi(d.sx + d.plot_w, 80.0, &sc, ORA);
            st.trascina(d.sx, 80.0, ORA + 50);
            st.rilascia(&c, &sc, ORA + 100);
        }
        let fine = st.intervallo(&c, ORA + 100);
        assert_eq!(fine.1, ORA + 100);
        assert_eq!(fine.1 - fine.0, zoom.1 - zoom.0);
        // A cancelled pan leaves the range as it was.
        let sc = disegna(&c, &dati, &st, ORA, None, &mut px, &misura, &utc);
        st.premi(d.sx + d.plot_w * 0.3, 80.0, &sc, ORA);
        st.trascina(d.sx + d.plot_w * 0.6, 80.0, ORA + 50);
        st.annulla();
        assert_eq!(st.pan_px, None);
        assert_eq!(st.intervallo(&c, ORA + 100), fine);
        let _ = sc;
    }

    #[test]
    fn back_back_zoom_reset_goes_to_the_present() {
        let c = cfg(vec![traccia("a", BLU)]);
        let mut st = Stato::nuovo(&c);
        let dati = Dati {
            serie: vec![rampa(ORA - 55_000, 12, 5000, 0.0)],
            ..Default::default()
        };
        let mut px = Pixmap::new(360, 180).unwrap();
        for _ in 0..2 {
            let sc = disegna(&c, &dati, &st, ORA, None, &mut px, &misura, &utc);
            assert_eq!(
                tocca(&mut st, &c, &sc, Pulsante::Indietro),
                Esito::NuovoIntervallo
            );
        }
        assert!(!st.in_diretta());
        // ⟲ shows after ◀ too.
        let sc = disegna(&c, &dati, &st, ORA, None, &mut px, &misura, &utc);
        assert!(sc.pulsanti.iter().any(|(_, p)| *p == Pulsante::Ripristina));
        let d = sc.dominio.unwrap();
        zoom_col_dito(
            &mut st,
            &c,
            &sc,
            d.sx + d.plot_w * 0.2,
            d.sx + d.plot_w * 0.6,
        );
        assert_eq!(st.vista.zooms.len(), 1);
        let sc = disegna(&c, &dati, &st, ORA, None, &mut px, &misura, &utc);
        assert_eq!(
            tocca(&mut st, &c, &sc, Pulsante::Ripristina),
            Esito::NuovoIntervallo
        );
        assert!(st.in_diretta());
        assert_eq!(
            st.intervallo(&c, ORA),
            (ORA - (c.finestra_s * 1000.0) as u64, ORA)
        );
    }

    #[test]
    fn la_scala_log_mette_le_decadi_sulle_tacche() {
        let mut c = cfg(vec![traccia("a", BLU)]);
        c.log = true;
        c.y_min = Some(1.0);
        c.y_max = Some(10000.0);
        let dati = Dati {
            serie: vec![rampa(ORA - 50_000, 10, 5000, 1.0)],
            ..Default::default()
        };
        let mut px = Pixmap::new(360, 180).unwrap();
        let sc = disegna(
            &c,
            &dati,
            &Stato::nuovo(&c),
            ORA,
            None,
            &mut px,
            &misura,
            &utc,
        );
        for v in ["10000", "1000", "100", "10", "1"] {
            assert!(sc.testi.iter().any(|t| t.testo == v), "{v}: {:?}", sc.testi);
        }
    }

    #[test]
    fn le_soglie_si_vedono_nel_loro_colore() {
        let mut c = cfg(vec![traccia("a", BLU)]);
        c.soglie = true;
        c.alarm_high = Some(75.0);
        c.y_min = Some(0.0);
        c.y_max = Some(100.0);
        let dati = Dati {
            serie: vec![vec![
                Campione {
                    ts: ORA - 60_000,
                    v: Some(10.0),
                },
                Campione {
                    ts: ORA,
                    v: Some(10.0),
                },
            ]],
            ..Default::default()
        };
        let mut px = Pixmap::new(360, 180).unwrap();
        let sc = disegna(
            &c,
            &dati,
            &Stato::nuovo(&c),
            ORA,
            None,
            &mut px,
            &misura,
            &utc,
        );
        let d = sc.dominio.unwrap();
        // Una linea da 1 px su una coordinata intera si divide fra due righe
        // (antialiasing, come nel canvas del web): si guardano entrambe.
        let y = (d.alto + d.plot_h * 0.25).floor() as u32;
        let rossi = (d.sx as u32..(d.sx + d.plot_w) as u32).filter(|x| {
            [y - 1, y].iter().any(|yy| {
                let p = pixel(&px, *x, *yy);
                p.0 as i32 > p.1 as i32 + 40 && p.0 as i32 > p.2 as i32 + 20
            })
        });
        assert!(rossi.count() > 50);
    }

    // ── Phase T5: the measure markers at full screen ──

    /// A trend at full screen, 800 × 480, with two traces and data.
    fn a_schermo_intero() -> (Config, Stato, Dati) {
        let mut c = cfg(vec![traccia("a", BLU), traccia("b", ROSSO)]);
        c.w = 800;
        c.h = 480;
        c.tracce[0].unit = Some("W".into());
        let mut st = Stato::nuovo(&c);
        st.espanso = true;
        let dati = Dati {
            serie: vec![
                rampa(ORA - 55_000, 12, 5000, 0.0),
                rampa(ORA - 55_000, 12, 5000, 10.0),
            ],
            ..Default::default()
        };
        (c, st, dati)
    }

    fn tap(st: &mut Stato, c: &Config, sc: &Scena, x: f32, y: f32) -> Esito {
        st.premi(x, y, sc, ORA);
        st.rilascia(c, sc, ORA)
    }

    #[test]
    fn at_full_screen_a_tap_puts_a_marker_and_a_tap_on_it_removes_it() {
        let (c, mut st, dati) = a_schermo_intero();
        let mut px = Pixmap::new(800, 480).unwrap();
        let sc = disegna(&c, &dati, &st, ORA, None, &mut px, &misura, &utc);
        let d = sc.dominio.unwrap();
        let y = d.alto + d.plot_h / 2.0;
        assert_eq!(
            tap(&mut st, &c, &sc, d.sx + d.plot_w * 0.3, y),
            Esito::Ridisegna
        );
        assert_eq!(st.markers.markers.len(), 1);
        assert_eq!(st.pin, None, "at full screen a tap is a marker, not a pin");
        // The band comes with the first marker: the plot gets shorter.
        let sc = disegna(&c, &dati, &st, ORA, None, &mut px, &misura, &utc);
        let d1 = sc.dominio.unwrap();
        assert!(d1.plot_h < d.plot_h);
        assert!(sc
            .pulsanti
            .iter()
            .any(|(_, p)| *p == Pulsante::ClearMarkers));
        assert!(!sc.pulsanti.iter().any(|(_, p)| *p == Pulsante::MarkerFrom));
        let x = d1.x_di(st.markers.markers[0].ts as u64);
        tap(&mut st, &c, &sc, x + 3.0, d1.alto + d1.plot_h / 2.0);
        assert!(st.markers.markers.is_empty());
    }

    #[test]
    fn in_the_box_a_tap_still_pins_the_values() {
        let (c, mut st, dati) = a_schermo_intero();
        st.espanso = false;
        let mut px = Pixmap::new(800, 480).unwrap();
        let sc = disegna(&c, &dati, &st, ORA, None, &mut px, &misura, &utc);
        let d = sc.dominio.unwrap();
        tap(
            &mut st,
            &c,
            &sc,
            d.sx + d.plot_w * 0.3,
            d.alto + d.plot_h / 2.0,
        );
        assert!(st.markers.markers.is_empty());
        assert!(st.pin.is_some());
        assert_eq!(st.measures_wanted(), None);
    }

    #[test]
    fn two_markers_give_from_to_the_table_and_the_interval_of_the_measures() {
        let (c, mut st, dati) = a_schermo_intero();
        let mut px = Pixmap::new(800, 480).unwrap();
        let sc = disegna(&c, &dati, &st, ORA, None, &mut px, &misura, &utc);
        let d = sc.dominio.unwrap();
        let y = d.alto + d.plot_h / 2.0;
        tap(&mut st, &c, &sc, d.sx + d.plot_w * 0.6, y);
        let sc = disegna(&c, &dati, &st, ORA, None, &mut px, &misura, &utc);
        let d = sc.dominio.unwrap();
        tap(
            &mut st,
            &c,
            &sc,
            d.sx + d.plot_w * 0.2,
            d.alto + d.plot_h / 2.0,
        );
        let r = st.markers.range().expect("a pair");
        assert!(r.from_ms < r.to_ms);
        assert_eq!(st.measures_wanted(), Some((r.from_ms, r.to_ms)));

        // Before the answer: «Calcolo le misure…».
        let sc = disegna(&c, &dati, &st, ORA, None, &mut px, &misura, &utc);
        assert!(sc.testi.iter().any(|t| t.testo == "Calcolo le misure…"));
        // M2 is the earlier one: the measures go from the earlier to the later.
        assert!(sc
            .testi
            .iter()
            .any(|t| t.testo.starts_with("M2 → M1 · Δt ")));

        // The answer: one row for each visible trace, with the unit.
        let m = |tag: &str| hmi_core::trend_measures::Measures {
            tag: tag.into(),
            samples: 5,
            covered_ms: r.to_ms - r.from_ms,
            value_from: Some(2.0),
            value_to: Some(6.0),
            delta: Some(4.0),
            min: Some(2.0),
            max: Some(6.0),
            mean: Some(4.0),
            integral_h: Some(1.0),
            slope_per_h: Some(100.0),
            ..Default::default()
        };
        st.measures = Some((
            (r.from_ms, r.to_ms),
            crate::client::MeasuresAnswer::Ready(vec![m("a"), m("b")]),
        ));
        let sc = disegna(&c, &dati, &st, ORA, None, &mut px, &misura, &utc);
        for head in ["Traccia", "Δ", "Media", "Integrale"] {
            assert!(sc.testi.iter().any(|t| t.testo == head), "{head}");
        }
        assert!(
            sc.testi.iter().any(|t| t.testo == "4 W"),
            "the mean with its unit"
        );

        // «da» goes to the next marker; «Pulisci marker» clears them.
        assert_eq!(st.markers.from, Some(1));
        tocca(&mut st, &c, &sc, Pulsante::MarkerFrom);
        assert_eq!(st.markers.from, Some(2));
        assert_eq!(st.measures_wanted(), None, "the same marker twice");
        let sc = disegna(&c, &dati, &st, ORA, None, &mut px, &misura, &utc);
        assert!(sc
            .testi
            .iter()
            .any(|t| t.testo == "Scegli due marker in istanti diversi."));
        tocca(&mut st, &c, &sc, Pulsante::ClearMarkers);
        assert!(st.markers.markers.is_empty());
    }

    #[test]
    fn the_markers_go_when_the_trend_goes_back_to_its_box() {
        let (c, mut st, dati) = a_schermo_intero();
        let mut px = Pixmap::new(800, 480).unwrap();
        let sc = disegna(&c, &dati, &st, ORA, None, &mut px, &misura, &utc);
        let d = sc.dominio.unwrap();
        tap(&mut st, &c, &sc, d.sx + d.plot_w * 0.5, d.alto + 10.0);
        assert_eq!(st.markers.markers.len(), 1);
        let sc = disegna(&c, &dati, &st, ORA, None, &mut px, &misura, &utc);
        assert_eq!(tocca(&mut st, &c, &sc, Pulsante::Espandi), Esito::Espandi);
        assert!(st.markers.markers.is_empty());
    }

    #[test]
    fn without_markers_the_help_is_on_the_plot_and_the_plot_keeps_its_height() {
        let (c, st, dati) = a_schermo_intero();
        let mut px = Pixmap::new(800, 480).unwrap();
        let sc = disegna(&c, &dati, &st, ORA, None, &mut px, &misura, &utc);
        assert!(sc
            .testi
            .iter()
            .any(|t| t.testo.starts_with("Tocca il grafico")));
        let mut box_ = st.clone();
        box_.espanso = false;
        let sc_box = disegna(&c, &dati, &box_, ORA, None, &mut px, &misura, &utc);
        assert_eq!(sc.dominio.unwrap().plot_h, sc_box.dominio.unwrap().plot_h);
    }

    #[test]
    fn the_columns_go_in_the_order_the_maintainer_chose() {
        use MeasureCol::*;
        let w = |_: MeasureCol| 100.0;
        assert_eq!(measure_columns(&w, 1000.0, false).len(), 9);
        assert!(!measure_columns(&w, 850.0, false).contains(&Slope));
        assert_eq!(
            measure_columns(&w, 650.0, false),
            vec![Trace, Delta, Min, Max, Mean, Integral]
        );
        assert_eq!(
            measure_columns(&w, 300.0, false),
            vec![Trace, Delta, Mean, Integral]
        );
        assert_eq!(
            measure_columns(&w, 600.0, true),
            vec![Trace, Delta, Mean, Integral, On, Switches]
        );
    }

    /// The words of the panel are those of the web (`trendExpanded.*` in the
    /// language files of the IDE).
    #[test]
    fn the_marker_texts_are_those_of_the_web() {
        for (lang, json) in [
            ("it", include_str!("../../../../editor/src/i18n/it.json")),
            ("en", include_str!("../../../../editor/src/i18n/en.json")),
        ] {
            let v: serde_json::Value = serde_json::from_str(json).unwrap();
            let e = &v["trendExpanded"];
            let t = marker_texts(lang);
            for (key, ours) in [
                ("markers", t.markers),
                ("markersHint", t.hint),
                ("markersSame", t.same),
                ("markerFrom", t.from),
                ("markerTo", t.to),
                ("clearMarkers", t.clear),
                ("measuresLoading", t.loading),
                ("measuresUnavailable", t.unavailable),
                ("measuresError", t.error),
                ("colTrace", t.col_trace),
                ("colMin", t.col_min),
                ("colMax", t.col_max),
                ("colMean", t.col_mean),
                ("colIntegral", t.col_integral),
                ("colSlope", t.col_slope),
                ("colOn", t.col_on),
                ("colSwitches", t.col_switches),
            ] {
                assert_eq!(e[key].as_str(), Some(ours), "{lang}.{key}");
            }
            // The list of the traces (`trendCanvas.*`).
            let e = &v["trendCanvas"];
            assert_eq!(e["seriesAll"].as_str(), Some(t.all), "{lang}");
            assert_eq!(e["seriesNone"].as_str(), Some(t.none), "{lang}");
            assert!(e["seriesMenu"].as_str().unwrap().starts_with(t.traces));
        }
    }

    // ── Test of the 15-12-2026 on a panel: the marker that goes, the legend ──

    /// A finger on a panel moves more than 8 px in a tap. At full screen the
    /// lift left nothing: «il marker+pop-up sparisce appena tolgo il dito».
    #[test]
    fn at_full_screen_a_tap_that_moves_still_puts_a_marker_with_its_values() {
        let (c, mut st, dati) = a_schermo_intero();
        let mut px = Pixmap::new(800, 480).unwrap();
        let sc = disegna(&c, &dati, &st, ORA, None, &mut px, &misura, &utc);
        let d = sc.dominio.unwrap();
        let (x, y) = (d.sx + d.plot_w * 0.3, d.alto + d.plot_h / 2.0);
        st.premi(x, y, &sc, ORA);
        st.trascina(x + 12.0, y + 3.0, ORA + 40);
        assert_eq!(st.rilascia(&c, &sc, ORA + 80), Esito::Ridisegna);
        assert_eq!(st.markers.markers.len(), 1);
        assert!(st.sole_marker().is_some() && st.sopra_il_fondo());
        // One marker shows the values at its time, with the finger lifted.
        let sc = disegna(&c, &dati, &st, ORA, None, &mut px, &misura, &utc);
        assert!(
            sc.testi
                .iter()
                .any(|t| t.testo.starts_with("a: ") && t.testo.ends_with(" W")),
            "{:?}",
            sc.testi.iter().map(|t| &t.testo).collect::<Vec<_>>()
        );
        // With two markers the band has the measures, and the window goes.
        let d = sc.dominio.unwrap();
        tap(
            &mut st,
            &c,
            &sc,
            d.sx + d.plot_w * 0.7,
            d.alto + d.plot_h / 2.0,
        );
        assert_eq!(st.sole_marker(), None);
        let sc = disegna(&c, &dati, &st, ORA, None, &mut px, &misura, &utc);
        assert!(!sc.testi.iter().any(|t| t.testo.starts_with("a: ")));
    }

    fn tredici() -> (Config, Stato, Dati) {
        let tracce = (1..=13)
            .map(|i| traccia(&format!("consumer number {i}"), BLU))
            .collect();
        let mut c = cfg(tracce);
        c.w = 800;
        c.h = 480;
        let st = Stato::nuovo(&c);
        let dati = Dati {
            serie: (0..13)
                .map(|i| rampa(ORA - 55_000, 12, 5000, i as f64))
                .collect(),
            ..Default::default()
        };
        (c, st, dati)
    }

    /// 13 traces (the Energy page): the legend ran under ⤢ and off the chart.
    #[test]
    fn a_legend_too_long_is_one_entry_that_opens_the_list_at_full_screen() {
        let (c, mut st, dati) = tredici();
        let mut px = Pixmap::new(800, 480).unwrap();
        let sc = disegna(&c, &dati, &st, ORA, None, &mut px, &misura, &utc);
        assert!(sc.legenda.is_empty());
        let voce = sc.menu_legenda.expect("the entry of the long legend");
        assert!(sc.testi.iter().any(|t| t.testo == "Tracce 13/13"));
        let espandi = sc
            .pulsanti
            .iter()
            .find(|(_, p)| *p == Pulsante::Espandi)
            .unwrap()
            .0;
        assert!(voce.x + voce.w < espandi.x, "the entry stays left of ⤢");
        assert_eq!(voce.h, sc.lato);
        // In the box a tap on it goes to full screen, with the list open.
        let e = tap(
            &mut st,
            &c,
            &sc,
            voce.x + voce.w / 2.0,
            voce.y + voce.h / 2.0,
        );
        assert_eq!(e, Esito::Espandi);
        assert!(st.espanso && st.menu.is_some() && st.sopra_il_fondo());

        let sc = disegna(&c, &dati, &st, ORA, None, &mut px, &misura, &utc);
        let m = sc.menu.clone().expect("the open list");
        assert!(m.max_scorri > 0.0, "13 rows of 44 px do not fit in 480 px");
        assert!(m.righe.iter().all(|(r, _)| r.h == MENU_ROW_H));
        assert_eq!(m.righe[0].1, 0);
        // A tap on a row turns its trace off; the list stays open.
        let (r, i) = m.righe[2];
        assert_eq!(
            tap(&mut st, &c, &sc, r.x + 40.0, r.y + 20.0),
            Esito::Ridisegna
        );
        assert!(st.nascoste.contains(&i) && st.menu.is_some());
        assert!(
            st.markers.markers.is_empty(),
            "the list takes the tap, not the plot"
        );
        // «Nessuna» and «Tutte».
        tap(&mut st, &c, &sc, m.nessuna.x + 5.0, m.nessuna.y + 5.0);
        assert_eq!(st.nascoste.len(), 13);
        let sc = disegna(&c, &dati, &st, ORA, None, &mut px, &misura, &utc);
        assert!(sc.testi.iter().any(|t| t.testo == "Tracce 0/13"));
        tap(&mut st, &c, &sc, m.tutte.x + 5.0, m.tutte.y + 5.0);
        assert!(st.nascoste.is_empty());
        // A drag scrolls the rows and toggles nothing.
        let (r, _) = m.righe[3];
        st.premi(r.x + 40.0, r.y + 20.0, &sc, ORA);
        assert!(st.trascina(r.x + 40.0, r.y + 20.0 - 2.0 * MENU_ROW_H, ORA));
        assert_eq!(st.rilascia(&c, &sc, ORA), Esito::Ridisegna);
        assert!(st.nascoste.is_empty());
        assert_eq!(st.menu.unwrap().scorri, 2.0 * MENU_ROW_H);
        let sc = disegna(&c, &dati, &st, ORA, None, &mut px, &misura, &utc);
        assert_eq!(sc.menu.as_ref().unwrap().righe[0].1, 2);
        // A tap outside closes the list.
        tap(&mut st, &c, &sc, 780.0, 400.0);
        assert_eq!(st.menu, None);
        assert!(st.markers.markers.is_empty());
    }

    #[test]
    fn a_short_legend_stays_a_row() {
        let (c, st, dati) = a_schermo_intero();
        let mut px = Pixmap::new(800, 480).unwrap();
        let sc = disegna(&c, &dati, &st, ORA, None, &mut px, &misura, &utc);
        assert_eq!(sc.legenda.len(), 2);
        assert_eq!(sc.menu_legenda, None);
    }

    /// N3: the rounded path stays in its box and clamps the radius.
    #[test]
    fn n3_percorso_tondo() {
        let r = Rett {
            x: 0.5,
            y: 0.5,
            w: 99.0,
            h: 39.0,
        };
        let p = percorso_tondo(r, 100.0).expect("path");
        let b = p.bounds();
        assert!((b.left() - 0.5).abs() < 1e-3 && (b.right() - 99.5).abs() < 1e-3);
        assert!((b.top() - 0.5).abs() < 1e-3 && (b.bottom() - 39.5).abs() < 1e-3);
        assert!(percorso_tondo(
            Rett {
                x: 0.0,
                y: 0.0,
                w: 0.0,
                h: 10.0
            },
            4.0
        )
        .is_none());
    }

    /// N3: without a radius the frame is square, with 12 its corner is
    /// background (the canvas is cut there by LVGL).
    #[test]
    fn n3_la_cornice_segue_il_raggio() {
        let angolo = |raggio: f32| {
            let c = Config {
                raggio,
                ..cfg(vec![])
            };
            let mut px = Pixmap::new(c.w, c.h).unwrap();
            let stato = Stato::nuovo(&c);
            disegna_fondo(
                &c,
                &Dati::default(),
                &stato,
                0,
                None,
                &mut px,
                &misura,
                &utc,
            );
            let p = px.pixel(0, 0).unwrap();
            (p.red(), p.green(), p.blue())
        };
        assert_ne!(
            angolo(0.0),
            (0x0f, 0x17, 0x2a),
            "the square frame covers the corner"
        );
        assert_eq!(angolo(12.0), (0x0f, 0x17, 0x2a));
    }
}
