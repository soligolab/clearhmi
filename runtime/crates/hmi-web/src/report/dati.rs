//! Dai campioni dello storico ai blocchi del report (P3, 26-10-2026) — puro.
//!
//! Since 15-12-2026 (plan docs/archive/2026-12-15-report-a-sezioni.md, phase R1)
//! a report is a list of sections, and each section becomes a block. Without
//! `sections` the report has the three tables of before: the **statistics**
//! (min, max, mean and number of samples of each tag), the **trend table**
//! (the mean of each tag for each interval) and the **alarms** of the period.
//! The PDF and Excel writers lay the blocks out and do not know where they
//! come from.

use hmi_core::{AlarmEvent, ReportChartKind, ReportMeasure, ReportSection, ReportSummaryRow};
use hmi_historian::Sample;
use std::collections::HashMap;

/// Una cella: un numero resta un numero (in Excel si somma), un testo un testo.
#[derive(Debug, Clone, PartialEq)]
pub enum Cella {
    Testo(String),
    Numero(f64, u8),
    Vuota,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tabella {
    pub titolo: String,
    pub colonne: Vec<String>,
    pub righe: Vec<Vec<Cella>>,
}

/// One part of the document, in the order of the sections.
#[derive(Debug, Clone, PartialEq)]
pub enum Blocco {
    Tabella(Tabella),
    /// A chart. `tabella` holds its data: the first column is the start of
    /// each interval, then one column for each tag. Up to phase R2 the
    /// writers show the table.
    Grafico {
        kind: ReportChartKind,
        tabella: Tabella,
    },
    Testo {
        titolo: String,
        testo: String,
    },
}

impl Blocco {
    /// The block as a table: what a writer shows when it cannot draw it.
    pub fn tabella(&self) -> Tabella {
        match self {
            Blocco::Tabella(t) | Blocco::Grafico { tabella: t, .. } => t.clone(),
            Blocco::Testo { titolo, testo } => Tabella {
                titolo: titolo.clone(),
                colonne: vec![String::new()],
                righe: testo
                    .lines()
                    .map(|l| vec![Cella::Testo(l.to_string())])
                    .collect(),
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct DatiReport {
    pub titolo: String,
    pub progetto: String,
    /// «dal … al …», già nell'ora locale del pannello.
    pub periodo: String,
    pub generato: String,
    pub blocchi: Vec<Blocco>,
    /// `,` in italiano, `.` in inglese: il PDF scrive i numeri come testo.
    pub virgola: bool,
    pub parole_pagina: &'static str,
    /// The look (phase R2). The default is the look of before.
    pub aspetto: Aspetto,
}

/// The look of the document, from `ReportLook`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Aspetto {
    /// The colour of the title and of the table headers.
    pub accento: Option<(u8, u8, u8)>,
    pub sottotitolo: String,
    /// A4 portrait. The default is landscape, as before.
    pub verticale: bool,
    pub logo: Option<Logo>,
}

/// The pixels of the logo: `w * h * 3` bytes, RGB, from the top row.
#[derive(Debug, Clone, PartialEq)]
pub struct Logo {
    pub w: u32,
    pub h: u32,
    pub rgb: Vec<u8>,
}

/// `#rrggbb`.
pub fn colore(hex: &str) -> Option<(u8, u8, u8)> {
    let h = hex.strip_prefix('#')?;
    if h.len() != 6 {
        return None;
    }
    let n = u32::from_str_radix(h, 16).ok()?;
    Some(((n >> 16) as u8, (n >> 8) as u8, n as u8))
}

impl DatiReport {
    /// Every block as a table, in order.
    pub fn tabelle(&self) -> Vec<Tabella> {
        self.blocchi.iter().map(Blocco::tabella).collect()
    }
}

/// Quello che il report sa di un tag, dal progetto.
#[derive(Debug, Clone, Default)]
pub struct InfoTag {
    pub descrizione: String,
    pub unita: String,
    pub decimali: u8,
}

/// Le parole del report, nella lingua dei contenuti del progetto.
pub struct Parole {
    pub riepilogo: &'static str,
    pub andamento: &'static str,
    pub allarmi: &'static str,
    pub tag: &'static str,
    pub descrizione: &'static str,
    pub unita: &'static str,
    pub min: &'static str,
    pub max: &'static str,
    pub media: &'static str,
    pub campioni: &'static str,
    pub inizio: &'static str,
    pub allarme: &'static str,
    pub messaggio: &'static str,
    pub gravita: &'static str,
    pub attivato: &'static str,
    pub rientrato: &'static str,
    pub riconosciuto: &'static str,
    pub nessuno: &'static str,
    pub dal: &'static str,
    pub al: &'static str,
    pub generato: &'static str,
    pub progetto: &'static str,
    pub pagina: &'static str,
    pub grafico: &'static str,
    pub testo: &'static str,
    pub misura: &'static str,
    pub valore: &'static str,
    pub quando: &'static str,
    pub consumo: &'static str,
    pub ultimo: &'static str,
    pub tempo_sopra: &'static str,
    pub tempo_sotto: &'static str,
    pub tempo_acceso: &'static str,
    pub max_del_giorno: &'static str,
    pub energia: &'static str,
    pub ripartizione: &'static str,
    pub voce: &'static str,
    pub prelievo: &'static str,
    pub immissione: &'static str,
    pub produzione: &'static str,
    pub autoconsumo: &'static str,
    pub autosufficienza: &'static str,
    pub utilizzatore: &'static str,
    pub quota: &'static str,
    pub non_attribuito: &'static str,
    pub nessuna_energia: &'static str,
}

pub fn parole(lingua: &str) -> Parole {
    if lingua.starts_with("en") {
        Parole {
            riepilogo: "Summary",
            andamento: "Trend",
            allarmi: "Alarms",
            tag: "Tag",
            descrizione: "Description",
            unita: "Unit",
            min: "Min",
            max: "Max",
            media: "Average",
            campioni: "Samples",
            inizio: "From",
            allarme: "Alarm",
            messaggio: "Message",
            gravita: "Severity",
            attivato: "Activated",
            rientrato: "Cleared",
            riconosciuto: "Acknowledged by",
            nessuno: "None in the period",
            dal: "from",
            al: "to",
            generato: "Generated",
            progetto: "Project",
            pagina: "Page",
            grafico: "Chart",
            testo: "Notes",
            misura: "Measure",
            valore: "Value",
            quando: "When",
            consumo: "Consumption",
            ultimo: "Last",
            tempo_sopra: "Time above",
            tempo_sotto: "Time below",
            tempo_acceso: "Time on",
            max_del_giorno: "Max of the day",
            energia: "Energy",
            ripartizione: "breakdown",
            voce: "Item",
            prelievo: "Import",
            immissione: "Export",
            produzione: "Production",
            autoconsumo: "Self-consumption",
            autosufficienza: "Self-sufficiency",
            utilizzatore: "Consumer",
            quota: "Share",
            non_attribuito: "Not attributed",
            nessuna_energia: "No energy data",
        }
    } else {
        Parole {
            riepilogo: "Riepilogo",
            andamento: "Andamento",
            allarmi: "Allarmi",
            tag: "Tag",
            descrizione: "Descrizione",
            unita: "Unità",
            min: "Min",
            max: "Max",
            media: "Media",
            campioni: "Campioni",
            inizio: "Dalle",
            allarme: "Allarme",
            messaggio: "Messaggio",
            gravita: "Gravità",
            attivato: "Attivato",
            rientrato: "Rientrato",
            riconosciuto: "Riconosciuto da",
            nessuno: "Nessuno nel periodo",
            dal: "dal",
            al: "al",
            generato: "Generato",
            progetto: "Progetto",
            pagina: "Pagina",
            grafico: "Grafico",
            testo: "Note",
            misura: "Misura",
            valore: "Valore",
            quando: "Quando",
            consumo: "Consumo",
            ultimo: "Ultimo",
            tempo_sopra: "Tempo sopra",
            tempo_sotto: "Tempo sotto",
            tempo_acceso: "Tempo acceso",
            max_del_giorno: "Max del giorno",
            energia: "Energia",
            ripartizione: "ripartizione",
            voce: "Voce",
            prelievo: "Prelievo",
            immissione: "Immissione",
            produzione: "Produzione",
            autoconsumo: "Autoconsumo",
            autosufficienza: "Autosufficienza",
            utilizzatore: "Utilizzatore",
            quota: "Quota",
            non_attribuito: "Non attribuito",
            nessuna_energia: "Nessun dato di energia",
        }
    }
}

/// Min, max, media e numero di campioni di un tag in `[da, a)`, **pesati sul
/// tempo** (28-11-2026, `hmi_historian::statistiche_nel_tempo`): ogni valore conta
/// per quanto è durato, e `campioni` può cominciare prima di `da` col valore in
/// vigore all'inizio. Prima era la media semplice dei campioni.
fn statistiche(campioni: &[Sample], da: u64, a: u64) -> Option<(f64, f64, f64, u64)> {
    hmi_historian::statistiche_nel_tempo(campioni, da, a)
        .map(|s| (s.min, s.max, s.media, s.campioni))
}

/// What the sections read: the project, the history, the clock of the panel.
pub struct Fonti<'a> {
    pub info: &'a HashMap<String, InfoTag>,
    pub campioni: &'a HashMap<String, Vec<Sample>>,
    /// The alarm events of the period, when a section asks for them.
    pub allarmi: Option<&'a [AlarmEvent]>,
    pub da_ms: u64,
    pub a_ms: u64,
    /// The interval of a table or of a chart that gives none.
    pub passo_ms: u64,
    /// Writes an instant in the local time of the panel (injected: the tests
    /// do not depend on the time zone of the machine).
    pub ora: &'a dyn Fn(u64) -> String,
    /// The local midnight at or before an instant: `daily_max` cuts the
    /// period in days with it.
    pub inizio_giorno: &'a dyn Fn(u64) -> u64,
    /// The energy of the period, when a section asks for it and the project
    /// has an energy engine.
    pub energia: Option<&'a Energia>,
}

/// The energy of the period: the answers of `energy::api::period_totals`,
/// in the structs that the object «Energy» reads too.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Energia {
    pub riepilogo: hmi_core::energy_view_model::Summary,
    pub ripartizione: hmi_core::energy_view_model::Breakdown,
}

impl Fonti<'_> {
    fn di(&self, tag: &str) -> &[Sample] {
        self.campioni.get(tag).map(Vec::as_slice).unwrap_or(&[])
    }
    fn info(&self, tag: &str) -> InfoTag {
        self.info.get(tag).cloned().unwrap_or_default()
    }
}

fn titolo_o(titolo: &str, parola: &str) -> String {
    if titolo.trim().is_empty() {
        parola.to_string()
    } else {
        titolo.to_string()
    }
}

/// Min, max, mean and number of samples: one row for each tag.
fn statistiche_tabella(titolo: &str, tags: &[String], f: &Fonti, p: &Parole) -> Tabella {
    let mut t = Tabella {
        titolo: titolo_o(titolo, p.riepilogo),
        colonne: [
            p.tag,
            p.descrizione,
            p.unita,
            p.min,
            p.max,
            p.media,
            p.campioni,
        ]
        .map(String::from)
        .to_vec(),
        righe: Vec::new(),
    };
    for tag in tags {
        let i = f.info(tag);
        let mut riga = vec![
            Cella::Testo(tag.clone()),
            Cella::Testo(i.descrizione.clone()),
            Cella::Testo(i.unita.clone()),
        ];
        match statistiche(f.di(tag), f.da_ms, f.a_ms) {
            Some((mi, ma, me, n)) => riga.extend([
                Cella::Numero(mi, i.decimali),
                Cella::Numero(ma, i.decimali),
                Cella::Numero(me, i.decimali),
                Cella::Numero(n as f64, 0),
            ]),
            None => riga.extend([
                Cella::Vuota,
                Cella::Vuota,
                Cella::Vuota,
                Cella::Numero(0.0, 0),
            ]),
        }
        t.righe.push(riga);
    }
    t
}

/// The mean of each tag for each interval, from the start of the window (not
/// from the epoch: a report «hour by hour» starts at the hour of the shift).
fn andamento_tabella(
    titolo: String,
    tags: &[String],
    passo_ms: u64,
    f: &Fonti,
    p: &Parole,
) -> Tabella {
    let mut t = Tabella {
        titolo,
        colonne: std::iter::once(p.inizio.to_string())
            .chain(tags.iter().cloned())
            .collect(),
        righe: Vec::new(),
    };
    let passo = passo_ms.max(60_000);
    let mut inizio = f.da_ms;
    while inizio < f.a_ms {
        let fine = (inizio + passo).min(f.a_ms);
        let mut riga = vec![Cella::Testo((f.ora)(inizio))];
        for tag in tags {
            let dec = f.info.get(tag).map(|i| i.decimali).unwrap_or(2);
            riga.push(match statistiche(f.di(tag), inizio, fine) {
                Some((_, _, me, _)) => Cella::Numero(me, dec),
                None => Cella::Vuota,
            });
        }
        t.righe.push(riga);
        inizio = fine;
    }
    t
}

/// Writes the messages of the alarm events in a language of the project. In
/// a project with languages the message of an alarm is a key (`{{t1416}}`):
/// a report has no screen that resolves it, so it is done here (15-12-2026).
pub fn translate_alarm_messages(
    events: &mut [AlarmEvent],
    lang: &str,
    table: &hmi_core::LanguageTable,
) {
    for e in events {
        e.alarm_message = hmi_core::project::resolve_msg(&e.alarm_message, lang, table);
    }
}

fn allarmi_tabella(titolo: &str, f: &Fonti, p: &Parole) -> Tabella {
    let mut t = Tabella {
        titolo: titolo_o(titolo, p.allarmi),
        colonne: [
            p.attivato,
            p.allarme,
            p.messaggio,
            p.gravita,
            p.rientrato,
            p.riconosciuto,
        ]
        .map(String::from)
        .to_vec(),
        righe: Vec::new(),
    };
    let mut ordinati: Vec<&AlarmEvent> = f
        .allarmi
        .unwrap_or(&[])
        .iter()
        .filter(|e| e.ts_activated_ms >= f.da_ms && e.ts_activated_ms < f.a_ms)
        .collect();
    ordinati.sort_by_key(|e| e.ts_activated_ms);
    for e in ordinati {
        t.righe.push(vec![
            Cella::Testo((f.ora)(e.ts_activated_ms)),
            Cella::Testo(e.alarm_id.clone()),
            Cella::Testo(e.alarm_message.clone()),
            Cella::Testo(format!("{:?}", e.severity).to_lowercase()),
            e.ts_normalized_ms
                .map(|x| Cella::Testo((f.ora)(x)))
                .unwrap_or(Cella::Vuota),
            e.acked_by.clone().map(Cella::Testo).unwrap_or(Cella::Vuota),
        ]);
    }
    if t.righe.is_empty() {
        t.righe.push(vec![Cella::Testo(p.nessuno.into())]);
    }
    t
}

/// The result of one measure: the value, its unit when it is not the unit of
/// the tag, and the instant when the measure has one.
#[derive(Debug, Clone, PartialEq)]
pub struct Misurato {
    pub valore: f64,
    pub decimali: Option<u8>,
    pub unita: Option<&'static str>,
    pub quando_ms: Option<u64>,
}

const ORA_MS: f64 = 3_600_000.0;

/// One measure of a tag in `[da, a)`. `None` when the tag has no value in the
/// period: the report leaves the cell empty and invents no zero. A time is in
/// hours. The rules of the values are those of `hmi_historian::segments_in`.
pub fn misura(
    campioni: &[Sample],
    measure: ReportMeasure,
    threshold: Option<f64>,
    da: u64,
    a: u64,
) -> Option<Misurato> {
    let seg = hmi_historian::segments_in(campioni, da, a);
    let (first, last) = (seg.first()?, seg.last()?);
    let plain = |v: f64| Misurato {
        valore: v,
        decimali: None,
        unita: None,
        quando_ms: None,
    };
    let hours = |test: &dyn Fn(f64) -> bool| {
        let ms: u64 = seg
            .iter()
            .filter(|(_, v, _)| test(*v))
            .map(|(s, _, e)| e - s)
            .sum();
        Misurato {
            valore: ms as f64 / ORA_MS,
            decimali: Some(2),
            unita: Some("h"),
            quando_ms: None,
        }
    };
    // The first of the highest (lowest) values, with its instant.
    let extreme = |higher: bool| {
        let mut best = *first;
        for s in &seg[1..] {
            if (higher && s.1 > best.1) || (!higher && s.1 < best.1) {
                best = *s;
            }
        }
        best
    };
    Some(match measure {
        ReportMeasure::Min => plain(extreme(false).1),
        ReportMeasure::Max | ReportMeasure::DailyMax => plain(extreme(true).1),
        ReportMeasure::Mean => plain(statistiche(campioni, da, a)?.2),
        ReportMeasure::Last => plain(last.1),
        ReportMeasure::Consumption => {
            // A counter keeps its value for any time: the value at the start
            // is the last sample at or before `da`, however old it is. The
            // segments drop it when it is older than the validity of a value.
            let number = |s: &Sample| match &s.value {
                hmi_core::TagValue::Float(v) => Some(*v),
                hmi_core::TagValue::Int(v) => Some(*v as f64),
                _ => None,
            };
            let start = campioni
                .iter()
                .filter(|s| s.ts_ms <= da)
                .filter_map(number)
                .next_back()
                .unwrap_or(first.1);
            plain(last.1 - start)
        }
        ReportMeasure::MaxWithTime | ReportMeasure::MinWithTime => {
            let (t, v, _) = extreme(measure == ReportMeasure::MaxWithTime);
            Misurato {
                quando_ms: Some(t),
                ..plain(v)
            }
        }
        ReportMeasure::TimeAbove => {
            let th = threshold?;
            hours(&|v| v > th)
        }
        ReportMeasure::TimeBelow => {
            let th = threshold?;
            hours(&|v| v < th)
        }
        ReportMeasure::TimeOn => hours(&|v| v != 0.0),
    })
}

fn nome_misura(r: &ReportSummaryRow, p: &Parole) -> String {
    let soglia = |parola: &str| match r.threshold {
        Some(t) => format!("{parola} {t}"),
        None => parola.to_string(),
    };
    match r.measure {
        ReportMeasure::Min | ReportMeasure::MinWithTime => p.min.to_string(),
        ReportMeasure::Max | ReportMeasure::MaxWithTime => p.max.to_string(),
        ReportMeasure::Mean => p.media.to_string(),
        ReportMeasure::Last => p.ultimo.to_string(),
        ReportMeasure::Consumption => p.consumo.to_string(),
        ReportMeasure::TimeAbove => soglia(p.tempo_sopra),
        ReportMeasure::TimeBelow => soglia(p.tempo_sotto),
        ReportMeasure::TimeOn => p.tempo_acceso.to_string(),
        ReportMeasure::DailyMax => p.max_del_giorno.to_string(),
    }
}

/// One measure for each row; `daily_max` gives one row for each day.
fn riepilogo_tabella(titolo: &str, rows: &[ReportSummaryRow], f: &Fonti, p: &Parole) -> Tabella {
    let mut t = Tabella {
        titolo: titolo_o(titolo, p.riepilogo),
        colonne: [p.descrizione, p.misura, p.valore, p.unita, p.quando]
            .map(String::from)
            .to_vec(),
        righe: Vec::new(),
    };
    for r in rows {
        let i = f.info(&r.tag);
        let nome = if !r.label.trim().is_empty() {
            r.label.clone()
        } else if !i.descrizione.trim().is_empty() {
            i.descrizione.clone()
        } else {
            r.tag.clone()
        };
        // The periods of the row: the whole window, or its days.
        let mut periodi: Vec<(u64, u64, Option<u64>)> = Vec::new();
        if r.measure == ReportMeasure::DailyMax {
            let mut da = f.da_ms;
            while da < f.a_ms {
                // 36 hours after a midnight is always inside the next day,
                // with a day of 23 or of 25 hours too.
                let domani = (f.inizio_giorno)((f.inizio_giorno)(da) + 36 * 3_600_000);
                let a = if domani > da {
                    domani.min(f.a_ms)
                } else {
                    f.a_ms
                };
                periodi.push((da, a, Some(da)));
                da = a;
            }
        } else {
            periodi.push((f.da_ms, f.a_ms, None));
        }
        for (da, a, giorno) in periodi {
            let m = misura(f.di(&r.tag), r.measure, r.threshold, da, a);
            let quando = m
                .as_ref()
                .and_then(|m| m.quando_ms)
                .or(giorno)
                .map(|ms| Cella::Testo((f.ora)(ms)))
                .unwrap_or(Cella::Vuota);
            let (valore, unita) = match &m {
                Some(m) => (
                    Cella::Numero(m.valore, m.decimali.unwrap_or(i.decimali)),
                    m.unita.map(String::from).unwrap_or_else(|| i.unita.clone()),
                ),
                // A time is in hours with or without a value.
                None => (
                    Cella::Vuota,
                    match r.measure {
                        ReportMeasure::TimeAbove
                        | ReportMeasure::TimeBelow
                        | ReportMeasure::TimeOn => "h".to_string(),
                        _ => i.unita.clone(),
                    },
                ),
            };
            t.righe.push(vec![
                Cella::Testo(nome.clone()),
                Cella::Testo(nome_misura(r, p)),
                valore,
                Cella::Testo(unita),
                quando,
            ]);
        }
    }
    t
}

/// The section `energy` (phase R3): the totals of the period by role, then
/// the breakdown of the house by consumer. A role that the project does not
/// have gives no row. Without an energy engine the table says so.
fn energia_tabelle(titolo: &str, f: &Fonti, p: &Parole) -> Vec<Tabella> {
    let titolo = titolo_o(titolo, p.energia);
    let mut totali = Tabella {
        titolo: titolo.clone(),
        colonne: [p.voce, p.valore, p.unita].map(String::from).to_vec(),
        righe: Vec::new(),
    };
    let Some(e) = f.energia else {
        totali
            .righe
            .push(vec![Cella::Testo(p.nessuna_energia.into())]);
        return vec![totali];
    };
    let s = &e.riepilogo;
    let kwh = |nome: &str, v: f64| {
        vec![
            Cella::Testo(nome.to_string()),
            Cella::Numero(v, 2),
            Cella::Testo("kWh".into()),
        ]
    };
    totali.righe.push(kwh(p.consumo, s.house));
    for (nome, v) in [
        (p.prelievo, s.grid_import),
        (p.immissione, s.grid_export),
        (p.produzione, s.production),
        (p.autoconsumo, s.self_consumption),
    ] {
        if let Some(v) = v {
            totali.righe.push(kwh(nome, v));
        }
    }
    if let Some(pct) = s.self_sufficiency_pct {
        totali.righe.push(vec![
            Cella::Testo(p.autosufficienza.into()),
            Cella::Numero(pct, 0),
            Cella::Testo("%".into()),
        ]);
    }
    let righe = hmi_core::energy_view_model::breakdown_rows(&e.ripartizione, p.non_attribuito);
    if righe.is_empty() {
        return vec![totali];
    }
    let ripartizione = Tabella {
        titolo: format!("{titolo} — {}", p.ripartizione),
        colonne: [p.utilizzatore, "kWh", p.quota, p.unita]
            .map(String::from)
            .to_vec(),
        righe: righe
            .iter()
            .map(|r| {
                vec![
                    Cella::Testo(r.name.clone()),
                    Cella::Numero(r.kwh, 2),
                    Cella::Numero(r.pct, 0),
                    Cella::Testo("%".into()),
                ]
            })
            .collect(),
    };
    vec![totali, ripartizione]
}

/// The blocks of the report, one or more for each section, in order.
pub fn componi(
    titolo: &str,
    progetto: &str,
    sections: &[ReportSection],
    f: &Fonti,
    generato_ms: u64,
    lingua: &str,
) -> DatiReport {
    let p = parole(lingua);
    let passo_di = |min: &Option<u32>| min.map(|m| m as u64 * 60_000).unwrap_or(f.passo_ms);
    let mut blocchi = Vec::new();
    for s in sections {
        match s {
            ReportSection::Statistics { title, tags } => {
                blocchi.push(Blocco::Tabella(statistiche_tabella(title, tags, f, &p)))
            }
            ReportSection::Summary { title, rows } => {
                blocchi.push(Blocco::Tabella(riepilogo_tabella(title, rows, f, &p)))
            }
            ReportSection::Table {
                title,
                tags,
                interval_min,
            } => blocchi.push(Blocco::Tabella(andamento_tabella(
                titolo_o(title, p.andamento),
                tags,
                passo_di(interval_min),
                f,
                &p,
            ))),
            ReportSection::Chart {
                title,
                kind,
                tags,
                interval_min,
            } => blocchi.push(Blocco::Grafico {
                kind: *kind,
                tabella: andamento_tabella(
                    titolo_o(title, p.grafico),
                    tags,
                    passo_di(interval_min),
                    f,
                    &p,
                ),
            }),
            ReportSection::Alarms { title } => {
                blocchi.push(Blocco::Tabella(allarmi_tabella(title, f, &p)))
            }
            ReportSection::Text { title, text } => blocchi.push(Blocco::Testo {
                titolo: titolo_o(title, p.testo),
                testo: text.clone(),
            }),
            ReportSection::Energy { title } => blocchi.extend(
                energia_tabelle(title, f, &p)
                    .into_iter()
                    .map(Blocco::Tabella),
            ),
        }
    }
    DatiReport {
        titolo: titolo.into(),
        progetto: progetto.into(),
        periodo: format!(
            "{} {} {} {}",
            p.dal,
            (f.ora)(f.da_ms),
            p.al,
            (f.ora)(f.a_ms)
        ),
        generato: (f.ora)(generato_ms),
        blocchi,
        virgola: !lingua.starts_with("en"),
        parole_pagina: p.pagina,
        aspetto: Aspetto::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hmi_core::TagValue;
    use hmi_core::{AlarmSeverity, TagQuality};

    fn s(ts: u64, v: f64) -> Sample {
        Sample {
            ts_ms: ts,
            value: TagValue::Float(v),
            quality: TagQuality::Good,
        }
    }

    /// Un turno di due ore a passo di un'ora: riepilogo sull'intero periodo,
    /// andamento per ora allineato all'inizio, un campione fuori finestra che
    /// non conta, un tag senza dati che resta vuoto e non inventa zeri.
    #[test]
    fn il_report_di_un_turno() {
        let h = 3_600_000;
        let da = 10 * h;
        let campioni: HashMap<String, Vec<Sample>> = [(
            "temp".to_string(),
            vec![
                s(da - 1, 999.0),
                s(da, 20.0),
                s(da + h / 2, 22.0),
                s(da + h, 30.0),
                s(da + 2 * h, 999.0),
            ],
        )]
        .into();
        let info: HashMap<String, InfoTag> = [(
            "temp".to_string(),
            InfoTag {
                descrizione: "Caldaia".into(),
                unita: "°C".into(),
                decimali: 1,
            },
        )]
        .into();
        let eventi = vec![AlarmEvent {
            alarm_id: "alta".into(),
            alarm_message: "Temperatura alta".into(),
            severity: AlarmSeverity::Critical,
            ts_activated_ms: da + h + 5,
            ts_acked_ms: None,
            ts_normalized_ms: None,
            duration_s: None,
            acked_by: None,
            interrotto: false,
            suppressed: false,
            shelved: false,
        }];
        let ora = |ms: u64| format!("h{}", ms / h);
        let giorno = |ms: u64| ms - ms % (24 * h);
        let def = report("tags: [temp, vuoto]\nintervallo_min: 60\n");
        let f = Fonti {
            info: &info,
            campioni: &campioni,
            allarmi: Some(&eventi),
            da_ms: da,
            a_ms: da + 2 * h,
            passo_ms: h,
            ora: &ora,
            inizio_giorno: &giorno,
            energia: None,
        };
        let r = componi(
            "Turno",
            "Casa",
            &def.effective_sections(),
            &f,
            da + 2 * h,
            "it",
        );
        assert_eq!(r.periodo, "dal h10 al h12");
        let tabelle = r.tabelle();
        assert_eq!(
            tabelle
                .iter()
                .map(|t| t.titolo.as_str())
                .collect::<Vec<_>>(),
            ["Riepilogo", "Andamento", "Allarmi"],
            "without `sections` the report has the three tables of before"
        );
        let riep = &tabelle[0];
        assert_eq!(
            riep.righe[0][3..],
            [
                Cella::Numero(20.0, 1),
                Cella::Numero(30.0, 1),
                Cella::Numero(24.0, 1),
                Cella::Numero(3.0, 0)
            ]
        );
        assert_eq!(
            riep.righe[1][3],
            Cella::Vuota,
            "un tag senza dati non inventa uno zero"
        );
        let and = &tabelle[1];
        assert_eq!(and.righe.len(), 2);
        assert_eq!(
            and.righe[0][..2],
            [Cella::Testo("h10".into()), Cella::Numero(21.0, 1)]
        );
        assert_eq!(and.righe[1][1], Cella::Numero(30.0, 1));
        assert_eq!(tabelle[2].righe[0][1], Cella::Testo("alta".into()));
    }

    fn report(yaml: &str) -> hmi_core::ReportDef {
        serde_yaml::from_str(&format!("id: r\n{yaml}")).expect("a report")
    }

    const H: u64 = 3_600_000;

    /// A counter that grows, a power with a peak, a switch.
    fn storia() -> HashMap<String, Vec<Sample>> {
        let b = |ts: u64, v: bool| Sample {
            ts_ms: ts,
            value: TagValue::Bool(v),
            quality: TagQuality::Good,
        };
        [
            (
                "kwh".to_string(),
                // The sample before the window gives the value at its start.
                vec![
                    s(23 * H, 100.0),
                    s(30 * H, 104.0),
                    s(40 * H, 110.5),
                    s(70 * H, 121.0),
                ],
            ),
            (
                // One sample each 10 minutes: a value holds only for the
                // validity of the history, 11 minutes.
                "w".to_string(),
                (24 * 6..72 * 6)
                    .map(|i| {
                        let v = match i / 6 {
                            26 => 900.0,
                            50 => 700.0,
                            51 => 100.0,
                            24 | 25 => 200.0,
                            _ => 300.0,
                        };
                        s(i * H / 6, v)
                    })
                    .collect(),
            ),
            (
                "pump".to_string(),
                (24 * 6..30 * 6)
                    .map(|i| b(i * H / 6, (25..28).contains(&(i / 6))))
                    .collect(),
            ),
        ]
        .into()
    }

    #[test]
    fn the_measures_of_a_summary() {
        let c = storia();
        let (da, a) = (24 * H, 72 * H);
        let m = |tag: &str, measure, th| misura(&c[tag], measure, th, da, a);
        // Consumption: the last value minus the value in force at the start.
        assert_eq!(
            m("kwh", ReportMeasure::Consumption, None).unwrap().valore,
            21.0
        );
        assert_eq!(m("kwh", ReportMeasure::Last, None).unwrap().valore, 121.0);
        let max = m("w", ReportMeasure::MaxWithTime, None).unwrap();
        assert_eq!((max.valore, max.quando_ms), (900.0, Some(26 * H)));
        let min = m("w", ReportMeasure::MinWithTime, None).unwrap();
        assert_eq!((min.valore, min.quando_ms), (100.0, Some(51 * H)));
        // Above 500 W: from 26 to 27, and from 50 to 51.
        let sopra = m("w", ReportMeasure::TimeAbove, Some(500.0)).unwrap();
        assert_eq!((sopra.valore, sopra.unita), (2.0, Some("h")));
        // Without a threshold the measure has no value.
        assert_eq!(m("w", ReportMeasure::TimeAbove, None), None);
        // The pump is on from 25 to 28.
        assert_eq!(m("pump", ReportMeasure::TimeOn, None).unwrap().valore, 3.0);
        // A tag without values invents no zero.
        assert_eq!(misura(&[], ReportMeasure::Consumption, None, da, a), None);
    }

    /// The section `energy`: the totals by role (only the roles that the
    /// project has), then the breakdown, from the largest, with the part not
    /// attributed last.
    #[test]
    fn the_energy_section_has_the_totals_and_the_breakdown() {
        use hmi_core::energy_view_model::{Breakdown, ChildEnergy, Summary};
        let e = Energia {
            riepilogo: Summary {
                house: 60.0,
                grid_import: Some(40.0),
                grid_export: None,
                production: Some(25.0),
                self_consumption: Some(20.0),
                self_sufficiency_pct: Some(33.4),
            },
            ripartizione: Breakdown {
                kwh_in: 60.0,
                children: vec![
                    ChildEnergy {
                        id: "tv".into(),
                        name: "TV".into(),
                        kwh: 6.0,
                    },
                    ChildEnergy {
                        id: "room".into(),
                        name: "Room".into(),
                        kwh: 24.0,
                    },
                ],
                unattributed: Some(30.0),
            },
        };
        let (info, campioni) = (HashMap::new(), HashMap::new());
        let ora = |ms: u64| format!("h{}", ms / H);
        let giorno = |ms: u64| ms - ms % (24 * H);
        let f = Fonti {
            info: &info,
            campioni: &campioni,
            allarmi: None,
            da_ms: 0,
            a_ms: 24 * H,
            passo_ms: H,
            ora: &ora,
            inizio_giorno: &giorno,
            energia: Some(&e),
        };
        let def = report("sections:\n- { type: energy }\n- { type: energy, title: Casa }\n");
        let r = componi("T", "P", &def.sections, &f, 24 * H, "it");
        let t = r.tabelle();
        assert_eq!(
            t.iter().map(|x| x.titolo.as_str()).collect::<Vec<_>>(),
            [
                "Energia",
                "Energia — ripartizione",
                "Casa",
                "Casa — ripartizione"
            ]
        );
        let voci: Vec<&Cella> = t[0].righe.iter().map(|r| &r[0]).collect();
        assert_eq!(
            voci,
            [
                "Consumo",
                "Prelievo",
                "Produzione",
                "Autoconsumo",
                "Autosufficienza"
            ]
            .map(|s| Cella::Testo(s.into()))
            .iter()
            .collect::<Vec<_>>(),
            "no row for the export: the project has none"
        );
        assert_eq!(
            t[0].righe[0][1..],
            [Cella::Numero(60.0, 2), Cella::Testo("kWh".into())]
        );
        assert_eq!(
            t[0].righe[4][1..],
            [Cella::Numero(33.4, 0), Cella::Testo("%".into())]
        );
        assert_eq!(
            t[1].righe.iter().map(|r| r[0].clone()).collect::<Vec<_>>(),
            ["Room", "TV", "Non attribuito"].map(|s| Cella::Testo(s.into()))
        );
        assert_eq!(
            t[1].righe[0][1..3],
            [Cella::Numero(24.0, 2), Cella::Numero(40.0, 0)]
        );
    }

    #[test]
    fn a_report_with_sections_follows_their_order() {
        let c = storia();
        let info: HashMap<String, InfoTag> = [(
            "kwh".to_string(),
            InfoTag {
                descrizione: "Heat pump".into(),
                unita: "kWh".into(),
                decimali: 1,
            },
        )]
        .into();
        let def = report(
            "sections:
- type: text
  title: Intro
  text: \"line one\\nline two\"
- type: summary
  title: Energy
  rows:
  - { tag: kwh, measure: consumption }
  - { tag: w, measure: max_with_time, label: Peak }
  - { tag: w, measure: time_above, threshold: 500 }
  - { tag: w, measure: daily_max }
- type: chart
  kind: bars
  tags: [w]
  interval_min: 1440
- type: energy
",
        );
        assert_eq!(def.all_tags(), ["kwh", "w"]);
        let ora = |ms: u64| format!("h{}", ms / H);
        let giorno = |ms: u64| ms - ms % (24 * H);
        let f = Fonti {
            info: &info,
            campioni: &c,
            allarmi: None,
            da_ms: 24 * H,
            a_ms: 72 * H,
            passo_ms: H,
            ora: &ora,
            inizio_giorno: &giorno,
            energia: None,
        };
        let r = componi("T", "P", &def.sections, &f, 72 * H, "en");
        // Without an energy engine the section says so, in one table.
        assert_eq!(r.blocchi.len(), 4);
        assert_eq!(
            r.blocchi[3].tabella().righe,
            [[Cella::Testo("No energy data".into())]]
        );
        assert_eq!(
            r.blocchi[0].tabella().righe,
            [
                [Cella::Testo("line one".into())],
                [Cella::Testo("line two".into())]
            ]
        );
        let Blocco::Tabella(t) = &r.blocchi[1] else {
            panic!("a table")
        };
        assert_eq!(t.titolo, "Energy");
        assert_eq!(
            t.colonne,
            ["Description", "Measure", "Value", "Unit", "When"]
        );
        assert_eq!(
            t.righe[0],
            [
                Cella::Testo("Heat pump".into()),
                Cella::Testo("Consumption".into()),
                Cella::Numero(21.0, 1),
                Cella::Testo("kWh".into()),
                Cella::Vuota,
            ]
        );
        assert_eq!(t.righe[1][0], Cella::Testo("Peak".into()));
        assert_eq!(t.righe[1][4], Cella::Testo("h26".into()));
        assert_eq!(t.righe[2][1], Cella::Testo("Time above 500".into()));
        assert_eq!(
            t.righe[2][2..4],
            [Cella::Numero(2.0, 2), Cella::Testo("h".into())]
        );
        // `daily_max`: two days, each with its maximum and its date.
        assert_eq!(t.righe.len(), 5);
        assert_eq!(t.righe[3][2], Cella::Numero(900.0, 0));
        assert_eq!(t.righe[3][4], Cella::Testo("h24".into()));
        assert_eq!(t.righe[4][2], Cella::Numero(700.0, 0));
        assert_eq!(t.righe[4][4], Cella::Testo("h48".into()));
        let Blocco::Grafico { kind, tabella } = &r.blocchi[2] else {
            panic!("a chart")
        };
        assert_eq!(*kind, ReportChartKind::Bars);
        assert_eq!((tabella.titolo.as_str(), tabella.righe.len()), ("Chart", 2));
    }

    /// The message of an alarm is a key in a project with languages: the
    /// report shows the text, in the language asked. A plain message stays.
    #[test]
    fn the_alarm_messages_are_written_in_the_language_of_the_project() {
        use hmi_core::{LangEntry, LanguageTable};
        let table = LanguageTable {
            default: "en".into(),
            langs: vec!["en".into(), "it".into()],
            entries: vec![LangEntry {
                key: "t1416".into(),
                values: [
                    ("en".to_string(), "Temperature high".to_string()),
                    ("it".to_string(), "Temperatura alta".to_string()),
                ]
                .into_iter()
                .collect(),
                ..Default::default()
            }],
        };
        let event = |m: &str| AlarmEvent {
            alarm_id: "a".into(),
            alarm_message: m.into(),
            severity: AlarmSeverity::Warning,
            ts_activated_ms: 1,
            ts_acked_ms: None,
            ts_normalized_ms: None,
            duration_s: None,
            acked_by: None,
            interrotto: false,
            suppressed: false,
            shelved: false,
        };
        let mut events = vec![event("{{t1416}}"), event("Plain text")];
        translate_alarm_messages(&mut events, "it", &table);
        assert_eq!(events[0].alarm_message, "Temperatura alta");
        assert_eq!(events[1].alarm_message, "Plain text");
        let mut events = vec![event("{{t1416}}")];
        translate_alarm_messages(&mut events, "en", &table);
        assert_eq!(events[0].alarm_message, "Temperature high");
    }
}
