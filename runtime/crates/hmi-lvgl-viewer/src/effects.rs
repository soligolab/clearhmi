//! Effetti che non dipendono dal *valore* di un tag ma da **come sta** il tag:
//! lampeggia, è fermo da troppo tempo, la sua qualità è cattiva, c'è un allarme
//! sopra.
//!
//! Non è estetica. Un allarme che nel browser lampeggia, sul pannello era
//! fermo; e un dato aggiornato un secondo fa non si distingueva da uno fermo da
//! mezz'ora. Su uno SCADA quella è la differenza fra «il valore è quello» e «il
//! valore *era* quello» — cioè fra un impianto che si guarda e uno di cui ci si
//! fida a torto.
//!
//! Qui sta solo la logica pura, senza LVGL: si prova con `cargo test` su
//! qualunque macchina, e le chiamate C stanno in `lvgl_render.rs`. La semantica
//! è quella del web (`SvgCanvas.tsx`, blocco «F4»), non una seconda inventata
//! qui: dove il web sceglie un valore — mezzo periodo acceso, 0.15 da spento,
//! 0.55 da attenuato — questo modulo usa lo stesso.

use crate::client::{AlarmStateLite, TagSnapshot, TagSnapshotValue};
use crate::model::SynopticObject;
use hmi_core::tag::{TagQuality, TagValue};
use std::collections::HashMap;

/// Opacità della fase "spenta" del lampeggio: `opacity: 0.15` nei keyframes
/// `sws-obj-blink` del web. Non zero — un oggetto che sparisce del tutto
/// sembra un difetto di disegno, non un allarme.
pub const OPA_LAMPEGGIO_SPENTO: u8 = 38; // 0.15 × 255

/// Opacità di un oggetto attenuato perché il dato è vecchio o di qualità
/// cattiva: `opacity: 0.55` sul web.
pub const OPA_ATTENUATO: u8 = 140; // 0.55 × 255

/// Quanto "scolora" il filtro grigio: `filter: grayscale(0.9)` sul web.
pub const FILTRO_GRIGIO_OPA: u8 = 230; // 0.9 × 255

/// Periodo di lampeggio quando l'oggetto non lo dichiara — `?? 800` sul web.
pub const BLINK_MS_DEFAULT: u32 = 800;

/// Perché un oggetto lampeggia.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Lampeggio {
    Mai,
    Sempre,
    /// Finché il tag indicato è "vero".
    SeTag(String),
    /// Finché sul tag principale dell'oggetto c'è un allarme non riconosciuto.
    SeAllarme,
}

/// Legge `blink_mode`/`blink_tag`. Un `blink_mode: tag` senza `blink_tag` vale
/// `Mai`: dichiarare la modalità e non il tag è un progetto incompleto, e far
/// lampeggiare l'oggetto "per sempre" sarebbe la lettura peggiore delle due.
pub fn lampeggio_di(obj: &SynopticObject) -> Lampeggio {
    match obj.blink_mode.as_deref() {
        Some("always") => Lampeggio::Sempre,
        Some("alarm") => Lampeggio::SeAllarme,
        Some("tag") => match obj.blink_tag.as_deref().filter(|t| !t.is_empty()) {
            Some(t) => Lampeggio::SeTag(t.to_string()),
            None => Lampeggio::Mai,
        },
        _ => Lampeggio::Mai,
    }
}

/// L'allarme che conta per un tag, se ce n'è uno attivo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AllarmeSuTag {
    pub severita: String,
    pub riconosciuto: bool,
}

/// Fra più allarmi attivi sullo stesso tag vince quello **non** riconosciuto:
/// è la regola di `alarmByTag` in `SvgCanvas.tsx`, e ha senso perché un
/// allarme già visto non deve zittire quello che nessuno ha ancora guardato.
pub fn allarme_su_tag(alarms: &HashMap<String, AlarmStateLite>, tag: &str) -> Option<AllarmeSuTag> {
    let mut scelto: Option<AllarmeSuTag> = None;
    for a in alarms.values() {
        if !a.active || a.def.tag.is_empty() || a.def.tag != tag {
            continue;
        }
        let candidato = AllarmeSuTag {
            severita: a.severita(),
            riconosciuto: a.acknowledged,
        };
        match &scelto {
            None => scelto = Some(candidato),
            Some(p) if p.riconosciuto && !candidato.riconosciuto => scelto = Some(candidato),
            _ => {}
        }
    }
    scelto
}

/// Un valore tag è "vero"? Stessa scala del web: bool com'è, numero diverso da
/// zero, stringa non vuota di soli spazi.
fn verita(v: &TagValue) -> bool {
    match v {
        TagValue::Bool(b) => *b,
        TagValue::Int(i) => *i != 0,
        TagValue::Float(f) => *f != 0.0,
        TagValue::Str(s) => !s.trim().is_empty(),
        // Fase 1b: un array o una struttura non ha un valore di
        // verità — «c'è» non vuol dire «acceso». Falso, come un
        // valore assente.
        TagValue::Array(_) | TagValue::Struct(_) => false,
    }
}

/// In questo istante l'oggetto deve lampeggiare?
pub fn deve_lampeggiare(
    l: &Lampeggio,
    tag_principale: Option<&str>,
    tags: &TagSnapshot,
    alarms: &HashMap<String, AlarmStateLite>,
) -> bool {
    match l {
        Lampeggio::Mai => false,
        Lampeggio::Sempre => true,
        Lampeggio::SeTag(t) => tags.get(t).map(|tv| verita(&tv.value)).unwrap_or(false),
        Lampeggio::SeAllarme => tag_principale
            .and_then(|t| allarme_su_tag(alarms, t))
            .map(|a| !a.riconosciuto)
            .unwrap_or(false),
    }
}

/// Fase dell'onda quadra: `true` = metà "piena".
///
/// Il web usa `step-start` con un solo keyframe al 50%, cioè un'onda quadra
/// netta — non una dissolvenza. Riprodurla con l'aritmetica invece che con
/// `lv_anim` costa niente e ha un vantaggio: tutti gli oggetti che lampeggiano
/// allo stesso ritmo restano **in fase**, perché guardano lo stesso orologio
/// invece di ognuno il proprio istante di creazione. Un gruppo di allarmi che
/// pulsa insieme si legge; uno che pulsa a caso sembra un guasto del pannello.
pub fn fase_accesa(now_ms: u64, rate_ms: u32) -> bool {
    let periodo = rate_ms.max(2) as u64; // sotto i 2 ms la metà sarebbe 0
    (now_ms % periodo) < periodo / 2
}

/// Il dato è fermo da più di `stale_after_s`?
///
/// `ts == 0` significa "non lo so" (server che non manda il timestamp, o valore
/// mai arrivato) e vale **non stantio**: dichiarare vecchio un dato di cui non
/// si conosce l'età sarebbe un allarme inventato, e su un pannello di impianto
/// gli allarmi inventati costano quanto quelli mancati.
pub fn stantio(stale_after_s: Option<f64>, ts: u64, now_ms: u64) -> bool {
    let Some(s) = stale_after_s else { return false };
    // `!(s > 0.0)` e non `s <= 0.0`, e non è una svista: con `s` **NaN** il
    // primo è vero e il secondo è falso. Scritto come vuole clippy, un
    // `stale_after_s` NaN — che arriva da un YAML scritto a mano o da un
    // binding — supererebbe la guardia, e `(NaN * 1000.0) as u64` vale 0:
    // ogni valore risulterebbe stantio, cioè esattamente l'allarme inventato
    // che il commento qui sopra dice di non voler produrre.
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    if !(s > 0.0) || ts == 0 {
        return false;
    }
    now_ms.saturating_sub(ts) > (s * 1000.0) as u64
}

/// L'oggetto va attenuato? Vero se il dato è vecchio, oppure se la sua qualità
/// è cattiva e l'oggetto ha chiesto `bad_value_style: gray`.
///
/// Prende i pezzi e non l'oggetto synottico perché il chiamante che conta —
/// `update_effects`, a ogni frame — non ha più l'oggetto sottomano, solo quello
/// che ne ha conservato. Passargli i pezzi è l'unico modo perché esista **una**
/// implementazione invece di due che possono divergere.
pub fn attenuato(
    stale_after_s: Option<f64>,
    bad_gray: bool,
    tv: Option<&TagSnapshotValue>,
    now_ms: u64,
) -> bool {
    let Some(tv) = tv else { return false };
    stantio(stale_after_s, tv.ts, now_ms) || (bad_gray && matches!(tv.quality, TagQuality::Bad))
}

/// Lo stile «non aggiornato» di un oggetto con effetti: `(grigio, opacità
/// abbassata)`.
///
/// Con la fascia «Dati in ritardo» accesa (09-11-2026) **tutti** gli oggetti
/// diventano grigi, non solo quelli col dato vecchio. L'opacità invece la
/// abbassa il velo sopra la pagina, una volta sola per tutti
/// (`lvgl_ritardo.rs`): abbassarla anche qui farebbe di un oggetto già stantio
/// un oggetto al 30 %, mentre sul web lo stesso stile scrive `opacity: 0.55`
/// una volta e basta.
pub fn non_aggiornato(attenuato: bool, in_ritardo: bool) -> (bool, bool) {
    (attenuato || in_ritardo, attenuato && !in_ritardo)
}

/// Colore del pallino di qualità. Stessi valori di `qualityColor` sul web, e
/// stesso ordine di precedenza: il colore dichiarato dall'oggetto vince.
pub fn colore_qualita(
    q: &TagQuality,
    buono: Option<&str>,
    cattivo: Option<&str>,
    incerto: Option<&str>,
) -> (u8, u8, u8) {
    let scelto = match q {
        TagQuality::Good => buono.unwrap_or("#22c55e"),
        TagQuality::Bad => cattivo.unwrap_or("#ef4444"),
        _ => incerto.unwrap_or("#eab308"),
    };
    crate::lvgl_render::parse_hex_color(scelto).unwrap_or((148, 163, 184))
}

/// Colore del bordo d'allarme per severità — le stesse tre tinte di
/// `SEV_COLOR` in `editor/src/alarmSeverity.ts`.
pub fn colore_severita(sev: &str) -> (u8, u8, u8) {
    match sev {
        "Critical" => (239, 68, 68),
        "Info" => (59, 130, 246),
        _ => (234, 179, 8), // Warning, e qualunque cosa non riconosciuta
    }
}

/// L'opacità finale di un oggetto, messe insieme le tre ragioni che la
/// abbassano.
///
/// L'ordine conta e non è arbitrario: `opacity` dichiarata è il punto di
/// partenza, l'attenuazione da dato vecchio la **sostituisce** (come sul web,
/// dove `st.opacity = 0.55` scrive sopra), e il lampeggio spento vince su
/// tutto. Un oggetto già semitrasparente che lampeggia deve restare leggibile
/// nella fase piena, non diventare due volte invisibile.
pub fn opa_finale(base: u8, attenuato: bool, lampeggio_spento: bool) -> u8 {
    if lampeggio_spento {
        return OPA_LAMPEGGIO_SPENTO;
    }
    if attenuato {
        return OPA_ATTENUATO;
    }
    base
}

// ── luminosità e lampeggio sfumato (26-09-2026) ─────────────────────────────
//
// Piano `docs/archive/2026-09-26-pannello-luce-forme.md`, Fase B. Le formule
// sono quelle di `editor/src/canvas/luce.ts`, con gli stessi numeri nei
// test (`luminosita_come_il_web`): negativa verso il nero (moltiplica),
// positiva verso il bianco (c + (255 − c) × k).

/// Come lampeggia un oggetto: a scatti (acceso/spento) o sfumato (la
/// luminosità respira). `blink_style` assente vale «a scatti», come prima.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StileLampeggio {
    Scatti,
    Sfumato,
}

pub fn stile_lampeggio_di(obj: &SynopticObject) -> StileLampeggio {
    match obj.blink_style.as_deref() {
        Some("fade") => StileLampeggio::Sfumato,
        _ => StileLampeggio::Scatti,
    }
}

/// La profondità di default del respiro, −60 % (scelta del 26-09-2026).
pub const PROFONDITA_RESPIRO_DEFAULT: f64 = -60.0;

/// La luminosità dentro −100…+100; NaN vale 0.
pub fn luminosita_valida(v: f64) -> f64 {
    if v.is_finite() {
        v.clamp(-100.0, 100.0)
    } else {
        0.0
    }
}

/// Pendenza e intercetta (su 0..1) del filtro lineare per la luminosità `b`:
/// gli stessi due numeri del `feComponentTransfer` del web. `None` a 0.
pub fn parametri_luminosita(b: f64) -> Option<(f64, f64)> {
    let v = luminosita_valida(b);
    if v == 0.0 {
        None
    } else if v < 0.0 {
        Some((1.0 + v / 100.0, 0.0))
    } else {
        let k = v / 100.0;
        Some((1.0 - k, k))
    }
}

/// Il fattore al fondo del respiro per una profondità −100…0 % (default −60):
/// è il `brightness()` del keyframe `sws-obj-fade` sul web.
pub fn fattore_fondo_respiro(profondita: Option<f64>) -> f64 {
    let p = profondita
        .filter(|v| v.is_finite())
        .unwrap_or(PROFONDITA_RESPIRO_DEFAULT)
        .clamp(-100.0, 0.0);
    1.0 + p / 100.0
}

/// Il fattore del respiro in questo istante: 1 all'inizio e alla fine del
/// periodo, `fondo` a metà, morbido in mezzo (coseno — sul web è `ease-in-out`
/// fra 0 %, 50 % e 100 %). Guarda l'orologio comune, come `fase_accesa`, così
/// gli oggetti che respirano allo stesso ritmo restano in fase.
pub fn fattore_respiro(now_ms: u64, rate_ms: u32, fondo: f64) -> f64 {
    let periodo = rate_ms.max(2) as u64;
    let t = (now_ms % periodo) as f64 / periodo as f64;
    let s = (1.0 - (2.0 * std::f64::consts::PI * t).cos()) / 2.0; // 0 → 1 → 0
    1.0 - (1.0 - fondo) * s
}

/// Lo stesso filtro, ma per un oggetto disegnato come **immagine**, dove il
/// color filter di LVGL non arriva.
///
/// # Perché serve (29-09-2026)
///
/// Il maintainer, guardando un demo sul WP630: «un oggetto polilinea che aveva
/// il fade abilitato... si è fermato ed è acceso fisso». Misurato: il blink **a
/// scatti** funziona su quegli oggetti e il **fade** no. I due passano per
/// strade diverse — a scatti spegne l'opacità dell'oggetto, che vale anche per
/// un'immagine; il fade passa dal `color_filter_cb` dello stile, che tocca i
/// colori disegnati da LVGL e non i pixel di una `lv_img`. Polilinee, poligoni,
/// simboli e path sono bitmap SVG rasterizzate: il filtro non li vedeva.
///
/// Per un'immagine la strada è `img_recolor` + `img_recolor_opa`, che fa un
/// mix uniforme `out = in·(1−a) + C·a`. Questa funzione ricava `C` e `a`
/// **dal filtro stesso**, invece di reinventare la formula: applica
/// [`colore_filtrato`] al nero e al bianco e risolve le due equazioni che ne
/// escono, canale per canale. Per luminosità e respiro — che agiscono su ogni
/// canale per conto suo — il risultato è **esatto**, non un'approssimazione:
/// scurire di `f` è mescolare col nero ad alpha `1−f`, schiarire di `k` è
/// mescolare col bianco ad alpha `k`.
///
/// L'unico che resta fuori è il **grigio** dello stale: desaturare mescola i
/// canali fra loro, e un recolor uniforme non lo sa fare. Lì si ripiega sul
/// grigio medio, che sullo schermo dice la stessa cosa — «questo dato è
/// vecchio» — anche se non è la stessa matematica.
///
/// `None` quando non c'è niente da applicare: il chiamante spegne il recolor
/// invece di scrivere un mix a zero.
pub fn recolor_per(grigio: bool, luminosita: f64, respiro: f64) -> Option<((u8, u8, u8), u8)> {
    let n = colore_filtrato((0, 0, 0), grigio, luminosita, respiro);
    let b = colore_filtrato((255, 255, 255), grigio, luminosita, respiro);
    let canali = [(n.0, b.0), (n.1, b.1), (n.2, b.2)];
    // a_c = 1 − (bianco_c − nero_c)/255, cioè quanto il filtro ha compresso
    // l'intervallo fra nero e bianco.
    let somma: f64 = canali
        .iter()
        .map(|(nc, bc)| 1.0 - (*bc as f64 - *nc as f64) / 255.0)
        .sum();
    let a = (somma / 3.0).clamp(0.0, 1.0);
    if a <= 0.002 {
        // Il grigio non comprime nulla fra nero e bianco: se è lui l'unico
        // effetto, va trattato a parte o non si vedrebbe.
        if !grigio {
            return None;
        }
        return Some(((128, 128, 128), FILTRO_GRIGIO_OPA));
    }
    let colore = |nc: u8| ((nc as f64 / a).round().clamp(0.0, 255.0)) as u8;
    Some((
        (colore(n.0), colore(n.1), colore(n.2)),
        (a * 255.0).round().clamp(0.0, 255.0) as u8,
    ))
}

/// Un canale 0..255 con la luminosità `b` applicata.
fn canale_con_luminosita(c: u8, b: f64) -> u8 {
    match parametri_luminosita(b) {
        None => c,
        Some((pendenza, intercetta)) => {
            let v = c as f64 / 255.0 * pendenza + intercetta;
            (v.clamp(0.0, 1.0) * 255.0).round() as u8
        }
    }
}

/// Il colore come lo vede lo schermo, messi insieme i tre effetti che passano
/// dal filtro colore dell'oggetto — uno slot solo per oggetto in LVGL, quindi
/// un solo callback che li combina, nello stesso ordine del web: il grigio del
/// dato vecchio (`filter` sul `<g>` esterno), la luminosità di progetto (il
/// filtro dell'involucro interno) e il respiro del lampeggio sfumato.
pub fn colore_filtrato(
    rgb: (u8, u8, u8),
    grigio: bool,
    luminosita: f64,
    respiro: f64,
) -> (u8, u8, u8) {
    let (mut r, mut g, mut b) = rgb;
    if grigio {
        let lum = ((3 * r as u32 + b as u32 + 4 * g as u32) / 8).min(255);
        let a = FILTRO_GRIGIO_OPA as u32;
        let mix = |orig: u8| (((orig as u32 * (255 - a)) + (lum * a)) / 255).min(255) as u8;
        (r, g, b) = (mix(r), mix(g), mix(b));
    }
    r = canale_con_luminosita(r, luminosita);
    g = canale_con_luminosita(g, luminosita);
    b = canale_con_luminosita(b, luminosita);
    if respiro < 1.0 {
        let f = respiro.clamp(0.0, 1.0);
        let m = |c: u8| (c as f64 * f).round() as u8;
        (r, g, b) = (m(r), m(g), m(b));
    }
    (r, g, b)
}

// ── The Bad mark (part C, 24-11-2026) ─────────────────────────────────────
//
// Plan docs/archive/2026-11-24-residui-rc30-e-bad-di-default.md, decisions
// B2-B4. A Bad value shows by default on every object with a tag: the object
// goes grey and a "?" in full colour, out of the grey, sits on the top left
// corner of its box. An object gives it up with `bad_value_style: "none"`.
// Uncertain keeps only the yellow quality dot. Twin of
// `editor/src/canvas/badMark.ts`: change both together.

/// The look of the "?": a dark disc with a light border, so it reads on a
/// light and on a dark page.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BadgeBad {
    pub r: f32,
    pub fondo: (u8, u8, u8),
    pub bordo: (u8, u8, u8),
    pub testo: (u8, u8, u8),
    pub px: u16,
}

/// The same numbers as `BAD_MARK` on the web.
pub const BADGE_BAD: BadgeBad = BadgeBad {
    r: 7.0,
    fondo: (0x0f, 0x17, 0x2a),
    bordo: (0xf8, 0xfa, 0xfc),
    testo: (0xf8, 0xfa, 0xfc),
    px: 11,
};

/// The grey of a Bad value in a table cell (`BAD_CELL_GREY` on the web).
pub const GRIGIO_BAD: (u8, u8, u8) = (0x94, 0xa3, 0xb8);

/// Does an object show the Bad mark? Yes, unless it says `"none"`. `"gray"`,
/// the old opt-in, means the same as the default.
pub fn segno_bad_attivo(bad_value_style: Option<&str>) -> bool {
    bad_value_style != Some("none")
}

/// The estimated box of a text without wrap, whose `y` is the baseline: the
/// same formula as `riquadroTestoSemplice` on the web.
fn riquadro_testo_semplice(obj: &SynopticObject, contenuto: &str) -> (f64, f64, f64, f64) {
    let size = obj.font_size.unwrap_or(14.0);
    let larga = (contenuto.chars().count() as f64 * size * 0.6).max(40.0);
    let dx = match obj.text_anchor.as_deref() {
        Some("middle") => -larga / 2.0,
        Some("end") => -larga,
        _ => 0.0,
    };
    let x = obj.x.unwrap_or(0.0);
    let y = obj.y.unwrap_or(0.0);
    (x + dx - 2.0, y - size + 2.0, larga + 4.0, size + 6.0)
}

/// The centre of the "?": the top left corner of the object's box. For a text
/// without wrap, the box its letters take (`badMarkCentre` on the web); aligned
/// to the start, its top right corner, because the quality dot is on the left.
pub fn centro_segno_bad(obj: &SynopticObject, contenuto: &str) -> (f64, f64) {
    if obj.obj_type.as_deref() == Some("text") && obj.text_wrap != Some(true) {
        let (x, y, w, _) = riquadro_testo_semplice(obj, contenuto);
        let inizio = matches!(obj.text_anchor.as_deref(), None | Some("start"));
        return (if inizio { x + w } else { x }, y);
    }
    if obj.obj_type.as_deref() == Some("text") {
        if let Some((x, y, _, _)) = riga_del_testo_a_capo(obj, contenuto) {
            return (x, y);
        }
    }
    let bb = obj.bbox();
    (bb.x1, bb.y1)
}

/// `text` with every `{…}` placeholder written as `0.0`.
fn senza_segnaposto(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut dentro = false;
    for c in text.chars() {
        match (c, dentro) {
            ('{', false) => dentro = true,
            ('}', true) => {
                dentro = false;
                out.push_str("0.0");
            }
            (_, true) => {}
            (c, false) => out.push(c),
        }
    }
    out
}

/// The box the letters of a text with `text_wrap` take, when they fit on one
/// line: placed by `text_anchor` and `text_valign`. `None` for a text of more
/// lines: there the box of the object is the right place. Collaudo of the
/// dev.7 (28-11-2026): the "?" of a value aligned to the right of a 336 px box
/// sat at the left corner of the box, far from its letters. Twin of
/// `wrappedLineBox` in `editor/src/canvas/badMark.ts`.
pub fn riga_del_testo_a_capo(
    obj: &SynopticObject,
    contenuto: &str,
) -> Option<(f64, f64, f64, f64)> {
    let size = obj.font_size.unwrap_or(14.0);
    let bw = obj.width.unwrap_or(160.0);
    let bh = obj.height.unwrap_or(60.0);
    // The panel draws the mark before the first value: the content here is
    // the static text or the format. A `{…}` placeholder counts as «0.0», near
    // what a value takes (`{value:.1f} °C` → `0.0 °C`, as on the web).
    let w = senza_segnaposto(contenuto).chars().count() as f64 * size * 0.6;
    if contenuto.contains('\n') || w > bw {
        return None;
    }
    let h = bh.min(size * obj.line_height.unwrap_or(1.25));
    let x0 = obj.x.unwrap_or(0.0);
    let y0 = obj.y.unwrap_or(0.0);
    let x = match obj.text_anchor.as_deref() {
        Some("end") => x0 + bw - w,
        Some("middle") => x0 + (bw - w) / 2.0,
        _ => x0,
    };
    let y = match obj.text_valign.as_deref() {
        Some("bottom") => y0 + bh - h,
        Some("middle") => y0 + (bh - h) / 2.0,
        _ => y0,
    };
    Some((x, y, w, h))
}

// ── The quality of a faceplate (collaudo of the dev.7, 28-11-2026) ─────────
//
// Plan docs/archive/2026-11-28-correzioni-collaudo-dev7.md. A faceplate has no
// `tag` of its own: it reads its tags through its parameters. It shows the
// worst quality of its tags: the parameters of type `tag` and the `tag` of each
// child, after the parameters are substituted. A tag never received does not
// count. Twin of `editor/src/canvas/faceplateQuality.ts`.

/// The tags whose quality a faceplate shows, without repeats, in order.
/// `dichiarati` are the parameters of the definition, `params` the values in
/// force, `figli` the children after substitution.
pub fn tag_del_faceplate(
    dichiarati: Option<&serde_json::Value>,
    params: &HashMap<String, String>,
    figli: &[serde_json::Value],
) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut add = |t: &str| {
        if !t.is_empty() && !t.contains('{') && !out.iter().any(|o| o == t) {
            out.push(t.to_string());
        }
    };
    for p in dichiarati.and_then(|d| d.as_array()).into_iter().flatten() {
        let tipo = p.get("type").and_then(|t| t.as_str());
        let nome = p.get("name").and_then(|n| n.as_str());
        if let (Some("tag"), Some(nome)) = (tipo, nome) {
            if let Some(v) = params.get(nome) {
                add(v);
            }
        }
    }
    for f in figli {
        if let Some(t) = f.get("tag").and_then(|t| t.as_str()) {
            add(t);
        }
    }
    out
}

/// The worst state among `tags`: Bad before Uncertain before Good. Tags with no
/// value and tags never received (`ts` 0 and Uncertain) do not count.
pub fn qualita_peggiore<'a>(
    tags: &[String],
    snap: &'a TagSnapshot,
) -> Option<&'a TagSnapshotValue> {
    let rango = |q: &TagQuality| match q {
        TagQuality::Bad => 2,
        TagQuality::Uncertain => 1,
        _ => 0,
    };
    tags.iter()
        .filter_map(|t| snap.get(t))
        .filter(|v| !(v.ts == 0 && v.quality == TagQuality::Uncertain))
        .fold(
            None,
            |peggiore: Option<&TagSnapshotValue>, v| match peggiore {
                Some(p) if rango(&p.quality) >= rango(&v.quality) => Some(p),
                _ => Some(v),
            },
        )
}

/// The nine types that draw the quality dot by default on the web
/// (`QDOT_BUILTIN_TYPES` in SvgCanvas.tsx). Since part C (B4) the panel draws
/// it by default on them too; `quality_dot: false` turns it off.
pub const TIPI_PALLINO_INTEGRATO: [&str; 9] = [
    "rect",
    "ellipse",
    "pipe",
    "text",
    "state_lamp",
    "progress_bar",
    "gauge",
    "text_list",
    "kpi_tile",
];

/// Does the object draw the quality dot? On the nine types by default, on
/// the others only with `quality_dot: true`; always with a tag to read.
pub fn vuole_pallino(obj: &SynopticObject) -> bool {
    let tipo = obj.obj_type.as_deref().unwrap_or("");
    let integrato = TIPI_PALLINO_INTEGRATO.contains(&tipo);
    let acceso = if integrato {
        obj.quality_dot != Some(false)
    } else {
        obj.quality_dot == Some(true)
    };
    acceso && tag_del_pallino(obj).is_some()
}

/// The tag whose quality the dot shows: the fill level tag on a pipe, as on
/// the web, `tag` on everything else.
pub fn tag_del_pallino(obj: &SynopticObject) -> Option<&String> {
    if obj.obj_type.as_deref() == Some("pipe") {
        obj.fill_level_tag.as_ref()
    } else {
        obj.tag.as_ref()
    }
}

/// The centre of the quality dot, type by type as the web draws it.
pub fn centro_pallino(obj: &SynopticObject, contenuto: &str) -> (f64, f64) {
    let x = obj.x.unwrap_or(0.0);
    let y = obj.y.unwrap_or(0.0);
    let w = |d: f64| obj.width.unwrap_or(d);
    let h = |d: f64| obj.height.unwrap_or(d);
    match obj.obj_type.as_deref().unwrap_or("") {
        "rect" => (x + w(100.0) - 8.0, y + 8.0),
        "ellipse" => (x + w(100.0) - 8.0, y + 8.0),
        "progress_bar" => (x + w(200.0) - 8.0, y + 8.0),
        "gauge" => (x + w(160.0) - 10.0, y + 10.0),
        "kpi_tile" => (x + w(180.0) - 8.0, y + h(100.0) - 8.0),
        "text_list" => (x + 2.0, y + 2.0),
        "state_lamp" => (x, y),
        "pipe" => {
            let punti = obj.points.as_deref().unwrap_or(&[]);
            match punti.get(punti.len().saturating_sub(1) / 2) {
                Some(p) => (p.x + 7.0, p.y - 7.0),
                None => (x, y),
            }
        }
        "text" if obj.text_wrap == Some(true) => {
            if obj.text_anchor.as_deref() == Some("end") {
                (x + 8.0, y + 8.0)
            } else {
                (x + w(160.0) - 8.0, y + 8.0)
            }
        }
        "text" => {
            let size = obj.font_size.unwrap_or(14.0);
            let larga = (contenuto.chars().count() as f64 * size * 0.6).max(40.0);
            let px = match obj.text_anchor.as_deref() {
                Some("end") => x + 8.0,
                Some("middle") => x + larga / 2.0 + 8.0,
                _ => x - 10.0,
            };
            (px, y - size / 2.0)
        }
        // The other types: the top right corner, as the universal dot of the
        // web (`obj.x + objW - 8`).
        _ => (x + w(100.0) - 8.0, y + 8.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::{AlarmDefLite, TagSnapshotValue};

    fn tag_bool(v: bool) -> TagSnapshotValue {
        TagSnapshotValue {
            value: TagValue::Bool(v),
            quality: TagQuality::Good,
            ts: 1_000,
        }
    }

    fn allarme(id: &str, tag: &str, sev: &str, attivo: bool, ack: bool) -> AlarmStateLite {
        AlarmStateLite {
            def: AlarmDefLite {
                id: id.to_string(),
                message: String::new(),
                severity: sev.to_string(),
                tag: tag.to_string(),
            },
            isa_state: match (attivo, ack) {
                (true, false) => "active_unacked",
                (true, true) => "active_acked",
                (false, false) => "normal_unacked",
                (false, true) => "normal",
            }
            .to_string(),
            active: attivo,
            acknowledged: ack,
            activated_at_ms: None,
            // `None` = il runtime non manda il livello in vigore, quindi vale
            // la definizione: è il caso di un pannello che parla con un
            // runtime anteriore al 23-09-2026.
            severity: None,
            message: None,
        }
    }

    fn mappa(v: Vec<AlarmStateLite>) -> HashMap<String, AlarmStateLite> {
        v.into_iter().map(|a| (a.def.id.clone(), a)).collect()
    }

    // ── lampeggio ─────────────────────────────────────────────────────────

    #[test]
    fn un_blink_mode_tag_senza_tag_non_lampeggia_per_sempre() {
        let obj = SynopticObject {
            blink_mode: Some("tag".into()),
            blink_tag: None,
            ..Default::default()
        };
        assert_eq!(
            lampeggio_di(&obj),
            Lampeggio::Mai,
            "un progetto incompleto non deve diventare un allarme permanente"
        );
    }

    #[test]
    fn lampeggia_finche_il_tag_e_vero() {
        let l = Lampeggio::SeTag("p".into());
        let mut t = TagSnapshot::new();
        let vuoto = HashMap::new();
        assert!(
            !deve_lampeggiare(&l, None, &t, &vuoto),
            "tag assente: fermo"
        );
        t.insert("p".into(), tag_bool(true));
        assert!(deve_lampeggiare(&l, None, &t, &vuoto));
        t.insert("p".into(), tag_bool(false));
        assert!(!deve_lampeggiare(&l, None, &t, &vuoto));
    }

    #[test]
    fn lallarme_riconosciuto_smette_di_lampeggiare() {
        let l = Lampeggio::SeAllarme;
        let t = TagSnapshot::new();
        let vivo = mappa(vec![allarme("a1", "pompa.stato", "Critical", true, false)]);
        assert!(deve_lampeggiare(&l, Some("pompa.stato"), &t, &vivo));
        let visto = mappa(vec![allarme("a1", "pompa.stato", "Critical", true, true)]);
        assert!(!deve_lampeggiare(&l, Some("pompa.stato"), &t, &visto));
        let spento = mappa(vec![allarme("a1", "pompa.stato", "Critical", false, false)]);
        assert!(!deve_lampeggiare(&l, Some("pompa.stato"), &t, &spento));
    }

    /// Fra due allarmi sullo stesso tag vince quello non riconosciuto: uno già
    /// visto non deve zittire quello che nessuno ha ancora guardato.
    #[test]
    fn fra_due_allarmi_sullo_stesso_tag_vince_quello_non_riconosciuto() {
        for ordine in [
            vec![("a1", true), ("a2", false)],
            vec![("a1", false), ("a2", true)],
        ] {
            let m = mappa(
                ordine
                    .iter()
                    .map(|(id, ack)| allarme(id, "t", "Warning", true, *ack))
                    .collect(),
            );
            let a = allarme_su_tag(&m, "t").expect("uno c'è");
            assert!(!a.riconosciuto, "ordine {ordine:?}");
        }
    }

    #[test]
    fn un_allarme_su_un_altro_tag_non_conta() {
        let m = mappa(vec![allarme("a1", "altro", "Critical", true, false)]);
        assert_eq!(allarme_su_tag(&m, "mio"), None);
    }

    // ── fase ──────────────────────────────────────────────────────────────

    #[test]
    fn londa_quadra_sta_accesa_meta_periodo() {
        assert!(fase_accesa(0, 800));
        assert!(fase_accesa(399, 800));
        assert!(!fase_accesa(400, 800));
        assert!(!fase_accesa(799, 800));
        assert!(fase_accesa(800, 800), "il periodo dopo riparte acceso");
    }

    /// Due oggetti guardano lo stesso orologio, quindi lampeggiano insieme:
    /// un gruppo di allarmi che pulsa a caso sembra un guasto del pannello.
    #[test]
    fn oggetti_diversi_allo_stesso_ritmo_restano_in_fase() {
        for t in [0u64, 137, 400, 999, 12_345] {
            assert_eq!(fase_accesa(t, 800), fase_accesa(t, 800));
        }
    }

    #[test]
    fn un_periodo_assurdo_non_divide_per_zero() {
        let _ = fase_accesa(12_345, 0);
        let _ = fase_accesa(12_345, 1);
    }

    // ── dato vecchio ──────────────────────────────────────────────────────

    #[test]
    fn il_dato_diventa_vecchio_dopo_il_tempo_dichiarato() {
        assert!(!stantio(Some(10.0), 100_000, 105_000), "5 s su 10: fresco");
        assert!(stantio(Some(10.0), 100_000, 111_000), "11 s su 10: vecchio");
        assert!(
            !stantio(None, 100_000, 999_999),
            "non dichiarato: mai vecchio"
        );
        assert!(!stantio(Some(0.0), 100_000, 999_999), "zero = disattivato");
    }

    /// Un timestamp che non conosciamo non autorizza a dire "vecchio": sarebbe
    /// un allarme inventato, e costa quanto uno mancato.
    #[test]
    fn un_timestamp_sconosciuto_non_e_un_dato_vecchio() {
        assert!(!stantio(Some(1.0), 0, 9_999_999));
    }

    #[test]
    fn un_orologio_che_va_indietro_non_esplode() {
        assert!(
            !stantio(Some(1.0), 500_000, 100),
            "now < ts: saturating, non panico"
        );
    }

    // ── attenuazione ──────────────────────────────────────────────────────

    #[test]
    fn il_segno_bad_e_di_default_e_none_lo_toglie() {
        assert!(segno_bad_attivo(None), "default: on (B2, 24-11-2026)");
        assert!(
            segno_bad_attivo(Some("gray")),
            "the old opt-in means the same"
        );
        assert!(!segno_bad_attivo(Some("none")));
    }

    #[test]
    fn il_pallino_e_di_default_sui_nove_tipi_con_un_tag() {
        let o = |tipo: &str, dot: Option<bool>| SynopticObject {
            obj_type: Some(tipo.into()),
            tag: Some("t".into()),
            quality_dot: dot,
            ..Default::default()
        };
        assert!(vuole_pallino(&o("rect", None)));
        assert!(!vuole_pallino(&o("rect", Some(false))));
        assert!(!vuole_pallino(&o("led", None)), "another type: opt-in");
        assert!(vuole_pallino(&o("led", Some(true))));
        let senza_tag = SynopticObject {
            obj_type: Some("gauge".into()),
            ..Default::default()
        };
        assert!(!vuole_pallino(&senza_tag));
    }

    #[test]
    fn il_segno_sta_nell_angolo_in_alto_a_sinistra() {
        let rett = SynopticObject {
            obj_type: Some("rect".into()),
            x: Some(10.0),
            y: Some(20.0),
            width: Some(50.0),
            height: Some(30.0),
            ..Default::default()
        };
        assert_eq!(centro_segno_bad(&rett, ""), (10.0, 20.0));
        // A text without wrap: the top of its letters, not the baseline; aligned
        // to the start, the right end, away from the quality dot.
        let testo = SynopticObject {
            obj_type: Some("text".into()),
            x: Some(100.0),
            y: Some(50.0),
            font_size: Some(14.0),
            ..Default::default()
        };
        assert_eq!(centro_segno_bad(&testo, "abc"), (142.0, 38.0));
        let a_destra = SynopticObject {
            text_anchor: Some("end".into()),
            ..testo.clone()
        };
        assert_eq!(centro_segno_bad(&a_destra, "abc"), (58.0, 38.0));
        // A text with wrap of one line (collaudo of the dev.7, 28-11-2026): the
        // top left corner of its letters, not of the box. Clima, Lavanderia:
        // 336×40, size 28, aligned to the right, in the middle.
        let a_capo = SynopticObject {
            obj_type: Some("text".into()),
            x: Some(400.0),
            y: Some(738.0),
            width: Some(336.0),
            height: Some(40.0),
            font_size: Some(28.0),
            text_wrap: Some(true),
            text_anchor: Some("end".into()),
            text_valign: Some("middle".into()),
            ..Default::default()
        };
        let (x, y) = centro_segno_bad(&a_capo, "{value:.1f} °C");
        assert!((x - (400.0 + 336.0 - 6.0 * 28.0 * 0.6)).abs() < 1e-9, "{x}");
        assert!((y - (738.0 + (40.0 - 35.0) / 2.0)).abs() < 1e-9, "{y}");
        // More than one line: the box of the object, as before.
        assert_eq!(
            centro_segno_bad(
                &a_capo,
                "a long text that does not fit in one line of the box"
            ),
            (400.0, 738.0)
        );
    }

    #[test]
    fn il_faceplate_mostra_la_qualita_peggiore() {
        use serde_json::json;
        // The light of CasaDemo: a parameter of type tag, read by a child.
        let dichiarati = json!([
            {"name": "nome", "type": "string"},
            {"name": "stato", "type": "tag"}
        ]);
        let params: HashMap<String, String> = [
            ("nome".to_string(), "Mansarda".to_string()),
            ("stato".to_string(), "attic_relay.state".to_string()),
        ]
        .into();
        let figli = vec![
            json!({"id": "stato", "tag": "attic_relay.state"}),
            json!({"id": "x"}),
        ];
        assert_eq!(
            tag_del_faceplate(Some(&dichiarati), &params, &figli),
            vec!["attic_relay.state".to_string()]
        );
        // The thermostat: a root of type string, the children read `{radice}.…`.
        let figli = vec![
            json!({"tag": "thermostat_study.on"}),
            json!({"tag": "thermostat_study.temperature"}),
            json!({"tag": "{radice}.left"}),
        ];
        assert_eq!(
            tag_del_faceplate(None, &HashMap::new(), &figli),
            vec![
                "thermostat_study.on".to_string(),
                "thermostat_study.temperature".to_string()
            ]
        );
        // The worst state, without the tags never received.
        let v = |quality, ts| TagSnapshotValue {
            value: TagValue::Float(0.0),
            quality,
            ts,
        };
        let snap: TagSnapshot = [
            ("a".to_string(), v(TagQuality::Good, 1)),
            ("b".to_string(), v(TagQuality::Uncertain, 1)),
            ("c".to_string(), v(TagQuality::Bad, 1)),
            ("mai".to_string(), v(TagQuality::Uncertain, 0)),
        ]
        .into();
        let q = |t: &[&str]| {
            let t: Vec<String> = t.iter().map(|s| s.to_string()).collect();
            qualita_peggiore(&t, &snap).map(|v| v.quality.clone())
        };
        assert_eq!(q(&["a", "b", "c"]), Some(TagQuality::Bad));
        assert_eq!(q(&["a", "b"]), Some(TagQuality::Uncertain));
        assert_eq!(q(&["a", "mai"]), Some(TagQuality::Good));
        assert_eq!(q(&["mai", "x"]), None);
    }

    #[test]
    fn la_qualita_cattiva_attenua_solo_se_richiesto() {
        let cattivo = TagSnapshotValue {
            value: TagValue::Float(1.0),
            quality: TagQuality::Bad,
            ts: 1_000,
        };
        assert!(
            !attenuato(None, false, Some(&cattivo), 1_100),
            "with bad_value_style: \"none\" it does not grey"
        );
        assert!(attenuato(None, true, Some(&cattivo), 1_100));
    }

    #[test]
    fn senza_tag_non_ce_niente_da_attenuare() {
        assert!(!attenuato(Some(1.0), true, None, 9_999_999));
    }

    /// Le due ragioni sono indipendenti: un dato vecchio attenua anche se la
    /// qualità è ottima, ed è il caso che conta davvero — una sorgente che ha
    /// smesso di rispondere continua a mandare l'ultimo valore buono.
    #[test]
    fn un_dato_vecchio_attenua_anche_con_qualita_buona() {
        let buono_ma_fermo = TagSnapshotValue {
            value: TagValue::Float(1.0),
            quality: TagQuality::Good,
            ts: 1_000,
        };
        assert!(attenuato(Some(5.0), false, Some(&buono_ma_fermo), 20_000));
    }

    /// «Dati in ritardo» (09-11-2026): un oggetto che non ha chiesto
    /// `stale_after_s`, col suo dato appena arrivato, diventa grigio lo stesso.
    /// L'opacità la toglie il velo, una volta per tutti.
    #[test]
    fn in_ritardo_ogni_oggetto_e_grigio_e_il_velo_fa_il_resto() {
        let fresco = TagSnapshotValue {
            value: TagValue::Float(1.0),
            quality: TagQuality::Good,
            ts: 19_900,
        };
        let a = attenuato(None, false, Some(&fresco), 20_000);
        assert_eq!(non_aggiornato(a, true), (true, false));
        assert_eq!(
            non_aggiornato(true, true),
            (true, false),
            "uno già stantio non si attenua due volte"
        );
        // Senza fascia resta lo stale di sempre.
        assert_eq!(non_aggiornato(true, false), (true, true));
        assert_eq!(non_aggiornato(a, false), (false, false));
    }

    // ── opacità risultante ────────────────────────────────────────────────

    #[test]
    fn il_lampeggio_spento_vince_su_tutto() {
        assert_eq!(opa_finale(255, false, true), OPA_LAMPEGGIO_SPENTO);
        assert_eq!(opa_finale(255, true, true), OPA_LAMPEGGIO_SPENTO);
        assert_eq!(opa_finale(100, true, true), OPA_LAMPEGGIO_SPENTO);
    }

    #[test]
    fn lattenuazione_sostituisce_lopacita_dichiarata() {
        assert_eq!(opa_finale(255, true, false), OPA_ATTENUATO);
        assert_eq!(
            opa_finale(200, true, false),
            OPA_ATTENUATO,
            "come sul web, dove 0.55 scrive sopra invece di moltiplicare"
        );
    }

    /// Nella fase piena un oggetto semitrasparente che lampeggia resta come
    /// l'ha voluto il progettista: il lampeggio toglie luce solo da spento.
    #[test]
    fn nella_fase_piena_lopacita_dichiarata_sopravvive() {
        assert_eq!(opa_finale(120, false, false), 120);
    }

    // ── colori ────────────────────────────────────────────────────────────

    #[test]
    fn i_colori_di_qualita_sono_quelli_del_web() {
        assert_eq!(
            colore_qualita(&TagQuality::Good, None, None, None),
            (0x22, 0xc5, 0x5e)
        );
        assert_eq!(
            colore_qualita(&TagQuality::Bad, None, None, None),
            (0xef, 0x44, 0x44)
        );
        assert_eq!(
            colore_qualita(&TagQuality::Good, Some("#000000"), None, None),
            (0, 0, 0),
            "il colore dichiarato dall'oggetto vince"
        );
    }

    #[test]
    fn un_colore_illeggibile_non_fa_sparire_il_pallino() {
        assert_eq!(
            colore_qualita(&TagQuality::Good, Some("verde acqua"), None, None),
            (148, 163, 184),
            "ripiega su un grigio, non su niente"
        );
    }

    #[test]
    fn le_severita_hanno_i_colori_del_web() {
        assert_eq!(colore_severita("Critical"), (0xef, 0x44, 0x44));
        assert_eq!(colore_severita("Warning"), (0xea, 0xb3, 0x08));
        assert_eq!(colore_severita("Info"), (0x3b, 0x82, 0xf6));
        assert_eq!(
            colore_severita("boh"),
            (0xea, 0xb3, 0x08),
            "l'ignoto vale Warning"
        );
    }

    // ── luminosità e respiro: gli stessi numeri di `luce.test.ts` ──────────

    #[test]
    fn luminosita_come_il_web() {
        assert_eq!(parametri_luminosita(0.0), None);
        let (p, i) = parametri_luminosita(-40.0).unwrap();
        assert!((p - 0.6).abs() < 1e-9 && i == 0.0);
        let (p, i) = parametri_luminosita(25.0).unwrap();
        assert!((p - 0.75).abs() < 1e-9 && (i - 0.25).abs() < 1e-9);
        assert_eq!(luminosita_valida(250.0), 100.0);
        assert_eq!(luminosita_valida(-300.0), -100.0);
        assert_eq!(luminosita_valida(f64::NAN), 0.0);
        assert!((fattore_fondo_respiro(None) - 0.4).abs() < 1e-9);
        assert!((fattore_fondo_respiro(Some(-25.0)) - 0.75).abs() < 1e-9);
        assert_eq!(fattore_fondo_respiro(Some(30.0)), 1.0);
    }

    #[test]
    fn colore_filtrato_scurisce_schiarisce_e_respira() {
        assert_eq!(
            colore_filtrato((200, 100, 0), false, 0.0, 1.0),
            (200, 100, 0)
        );
        assert_eq!(
            colore_filtrato((200, 100, 0), false, -50.0, 1.0),
            (100, 50, 0)
        );
        assert_eq!(
            colore_filtrato((0, 0, 0), false, 100.0, 1.0),
            (255, 255, 255)
        );
        assert_eq!(
            colore_filtrato((200, 100, 0), false, 0.0, 0.5),
            (100, 50, 0)
        );
        // Il grigio viene prima: un rosso puro scolora verso la sua luminanza.
        let (r, g, b) = colore_filtrato((255, 0, 0), true, 0.0, 1.0);
        assert!(r < 255 && g > 0 && b > 0, "{r} {g} {b}");
    }

    #[test]
    fn il_respiro_va_da_uno_al_fondo_e_torna() {
        assert!((fattore_respiro(0, 800, 0.4) - 1.0).abs() < 1e-9);
        assert!((fattore_respiro(400, 800, 0.4) - 0.4).abs() < 1e-9);
        let quarto = fattore_respiro(200, 800, 0.4);
        assert!(quarto > 0.4 && quarto < 1.0, "{quarto}");
    }
    /// Il fade su un oggetto disegnato come immagine: la polilinea del demo
    /// sul WP630, ferma e accesa fissa (29-09-2026).
    #[test]
    fn il_respiro_diventa_un_velo_nero_della_stessa_forza() {
        // Respiro a 0,4 = il colore vale il 40 %: mescolare col nero al 60 %.
        let ((r, g, b), a) = recolor_per(false, 0.0, 0.4).unwrap();
        assert_eq!((r, g, b), (0, 0, 0), "si scurisce col nero");
        assert_eq!(a, 153, "0,6 × 255");
        // E il conto torna davvero: il recolor su un colore qualunque dà lo
        // stesso risultato del filtro. È la prova che non è un'imitazione.
        for c in [(255u8, 0u8, 0u8), (74, 144, 217), (10, 200, 30)] {
            let atteso = colore_filtrato(c, false, 0.0, 0.4);
            let mix = |orig: u8, rec: u8| {
                (((orig as u32 * (255 - a as u32)) + rec as u32 * a as u32) / 255) as u8
            };
            let avuto = (mix(c.0, r), mix(c.1, g), mix(c.2, b));
            for (x, y) in [
                (avuto.0, atteso.0),
                (avuto.1, atteso.1),
                (avuto.2, atteso.2),
            ] {
                assert!(
                    (x as i32 - y as i32).abs() <= 1,
                    "recolor {avuto:?} contro filtro {atteso:?} su {c:?}"
                );
            }
        }
    }

    #[test]
    fn schiarire_e_un_velo_bianco_scurire_uno_nero() {
        let ((r, g, b), a) = recolor_per(false, 50.0, 1.0).unwrap();
        assert_eq!((r, g, b), (255, 255, 255));
        assert_eq!(a, 128, "k = 0,5");
        let ((r, _, _), a) = recolor_per(false, -50.0, 1.0).unwrap();
        assert_eq!(r, 0);
        // 127 e non 128: scurire e schiarire non sono simmetrici su 255
        // livelli, e mezzo punto si perde nell'arrotondamento. Su uno schermo
        // è invisibile; fissare 128 vorrebbe dire scrivere un test che
        // pretende più precisione di quanta ne esista.
        assert_eq!(a, 127);
    }

    #[test]
    fn senza_effetti_non_si_dipinge_niente() {
        // Un mix a zero costa comunque un ridisegno: meglio spegnere il
        // recolor del tutto.
        assert_eq!(recolor_per(false, 0.0, 1.0), None);
    }

    #[test]
    fn lo_stale_ripiega_sul_grigio_medio() {
        // La desaturazione un recolor uniforme non la sa fare: si accetta il
        // grigio medio, che sullo schermo dice la stessa cosa.
        let ((r, g, b), a) = recolor_per(true, 0.0, 1.0).unwrap();
        assert_eq!((r, g, b), (128, 128, 128));
        assert_eq!(a, FILTRO_GRIGIO_OPA);
    }

    #[test]
    fn respiro_e_luminosita_insieme_si_compongono() {
        // −50 % di luminosità e respiro a 0,5: il colore vale 0,5 × 0,5.
        let ((_, _, _), a) = recolor_per(false, -50.0, 0.5).unwrap();
        assert_eq!(a, 191, "1 − 0,25 = 0,75 → 191");
    }
}
