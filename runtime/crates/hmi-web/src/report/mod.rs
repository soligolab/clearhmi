//! I report programmati (P3, 26-10-2026; piano
//! `docs/archive/2026-10-26-report-programmati.md`).
//!
//! Un report raccoglie dallo storico i tag che dichiara e gli allarmi del
//! periodo, ne fa tre tabelle (`dati`) e le scrive in PDF (`pdf`) ed Excel
//! (`xlsx`), salvate in `<progetto>/reports/<id>/` e mandate per email con
//! l'SMTP delle notifiche. Partono da sole secondo il loro cron, nell'ora locale
//! del pannello, o a mano dall'IDE («Genera ora»).
//!
//! **Solo dove gira l'impianto**: nell'IDE e nel cloud lo storico non c'è (le
//! sorgenti non partono), e un report vuoto mandato per email ogni mattina
//! sarebbe peggio di nessun report.

mod chart;
pub mod dati;
pub mod pdf;
pub mod xlsx;

use crate::router::AppState;
use chrono::{Local, LocalResult, TimeZone};
use hmi_core::{PeriodoReport, Project, ReportDef};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use tracing::{info, warn};

/// La cartella dei report, dentro il progetto.
pub const CARTELLA: &str = "reports";
const CONSERVA_PREDEFINITO: u32 = 30;

fn locale(ms: u64) -> chrono::DateTime<Local> {
    match Local.timestamp_millis_opt(ms as i64) {
        LocalResult::Single(t) | LocalResult::Ambiguous(t, _) => t,
        LocalResult::None => Local.timestamp_millis_opt(0).unwrap(),
    }
}

fn ora_locale(ms: u64) -> String {
    locale(ms).format("%d/%m/%Y %H:%M").to_string()
}

/// The file of a logo inside the project. `None` for an absolute path or
/// one that goes out of the project with `..`.
fn percorso_logo(progetto: &Path, logo: &str) -> Option<PathBuf> {
    let rel = Path::new(logo.trim());
    let dentro = rel.components().all(|c| {
        matches!(
            c,
            std::path::Component::Normal(_) | std::path::Component::CurDir
        )
    });
    (dentro && !logo.trim().is_empty()).then(|| progetto.join(rel))
}

/// The most pixels of a logo in the PDF: 4 pixels for each point of the
/// space it takes on the page.
const LOGO_PX: (u32, u32) = (640, 176);

/// The pixels of a PNG or JPEG logo, made smaller when it is large, with the
/// transparent parts on white (the page).
pub fn leggi_logo(byte: &[u8]) -> Option<dati::Logo> {
    let img = image::load_from_memory(byte).ok()?;
    let img = if img.width() > LOGO_PX.0 || img.height() > LOGO_PX.1 {
        img.thumbnail(LOGO_PX.0, LOGO_PX.1)
    } else {
        img
    };
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    if w == 0 || h == 0 {
        return None;
    }
    let mut rgb = Vec::with_capacity((w * h * 3) as usize);
    for p in rgba.pixels() {
        let a = p[3] as u32;
        for c in 0..3 {
            rgb.push(((p[c] as u32 * a + 255 * (255 - a)) / 255) as u8);
        }
    }
    Some(dati::Logo { w, h, rgb })
}

/// The local midnight at or before an instant.
fn inizio_giorno(ms: u64) -> u64 {
    let d = locale(ms).date_naive();
    d.and_hms_opt(0, 0, 0)
        .and_then(|n| Local.from_local_datetime(&n).earliest())
        .map(|t| t.timestamp_millis().max(0) as u64)
        .unwrap_or(ms)
}

/// L'inizio della finestra che finisce in `a_ms`. Il mese va dallo stesso
/// giorno del mese prima, col calendario locale: 31 giorni a marzo, 28 a
/// febbraio.
pub fn inizio_finestra(periodo: PeriodoReport, a_ms: u64) -> u64 {
    const ORA: u64 = 3_600_000;
    match periodo {
        PeriodoReport::Turno => a_ms.saturating_sub(8 * ORA),
        PeriodoReport::Giorno => a_ms.saturating_sub(24 * ORA),
        PeriodoReport::Settimana => a_ms.saturating_sub(7 * 24 * ORA),
        PeriodoReport::Mese => locale(a_ms)
            .checked_sub_months(chrono::Months::new(1))
            .map(|t| t.timestamp_millis().max(0) as u64)
            .unwrap_or_else(|| a_ms.saturating_sub(30 * 24 * ORA)),
    }
}

/// Il nome di un file: `<id>-<aaaammgg-hhmm>.<ext>`, che si ordina per data.
fn nome_file(id: &str, a_ms: u64, ext: &str) -> String {
    format!("{id}-{}.{ext}", locale(a_ms).format("%Y%m%d-%H%M"))
}

/// Un file salvato di un report.
#[derive(serde::Serialize, Debug, Clone)]
pub struct FileReport {
    pub nome: String,
    pub dimensione: u64,
    pub quando_ms: u64,
}

/// I file di un report, dal più recente.
pub fn file_di(progetto: &Path, id: &str) -> Vec<FileReport> {
    let Ok(voci) = std::fs::read_dir(progetto.join(CARTELLA).join(id)) else {
        return Vec::new();
    };
    let mut out: Vec<FileReport> = voci
        .flatten()
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            m.is_file().then(|| FileReport {
                nome: e.file_name().to_string_lossy().to_string(),
                dimensione: m.len(),
                quando_ms: m
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_millis() as u64)
                    .unwrap_or(0),
            })
        })
        .collect();
    out.sort_by(|a, b| b.nome.cmp(&a.nome));
    out
}

/// Tiene le ultime `conserva` generazioni (una generazione = i suoi file, PDF ed
/// Excel, con lo stesso nome senza estensione).
fn pota(cartella: &Path, conserva: u32) {
    let Ok(voci) = std::fs::read_dir(cartella) else {
        return;
    };
    let mut nomi: Vec<String> = voci
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    nomi.sort();
    let mut generazioni: Vec<String> = nomi
        .iter()
        .filter_map(|n| n.rsplit_once('.').map(|(s, _)| s.to_string()))
        .collect();
    generazioni.dedup();
    let via = generazioni.len().saturating_sub(conserva.max(1) as usize);
    for g in &generazioni[..via] {
        for n in nomi
            .iter()
            .filter(|n| n.rsplit_once('.').map(|(s, _)| s) == Some(g.as_str()))
        {
            let _ = std::fs::remove_file(cartella.join(n));
        }
    }
}

/// Reads the data of a report that ends at `a_ms` and composes its blocks.
/// It writes nothing: `genera` and the preview of the IDE both start here,
/// so the preview is the report.
async fn prepara(
    s: &AppState,
    dir: &Path,
    progetto: &Project,
    def: &ReportDef,
    a_ms: u64,
) -> dati::DatiReport {
    let da_ms = inizio_finestra(def.periodo, a_ms);
    let passo_ms = def
        .intervallo_min
        .unwrap_or_else(|| def.periodo.passo_predefinito_min()) as u64
        * 60_000;

    // The sections (15-12-2026): without `sections` they are the three
    // tables of before, on `def.tags`.
    let sections = def.effective_sections();
    let tags = def.all_tags();
    let con_allarmi = sections
        .iter()
        .any(|s| matches!(s, hmi_core::ReportSection::Alarms { .. }));
    let mut campioni = HashMap::new();
    if let Some(reg) = s.registry.read().await.as_ref().cloned() {
        for t in &tags {
            let mut c = reg.query(t, Some(da_ms), Some(a_ms)).await;
            // The value in force at the start (28-11-2026): the means are
            // weighted by time, and with the history on change an unchanged
            // value may have no rows in the window.
            if let Some(prima) = s.historian.ultimo_prima(t, da_ms).await {
                c.insert(0, prima);
            }
            campioni.insert(t.clone(), c);
        }
    }
    let lingua = if progetto.languages.default.is_empty() {
        "it".to_string()
    } else {
        progetto.languages.default.clone()
    };
    let mut allarmi = if con_allarmi {
        Some(match s.historian.sqlite_store().await {
            Some(store) => {
                store
                    .query_alarm_events(None, Some(da_ms), Some(a_ms), 10_000)
                    .await
            }
            None => {
                s.alarms
                    .journal_filtrato(None, Some(da_ms), Some(a_ms), 10_000)
                    .await
            }
        })
    } else {
        None
    };
    // The messages of the alarms are keys in a project with languages.
    if let Some(eventi) = allarmi.as_mut() {
        dati::translate_alarm_messages(eventi, &lingua, &progetto.languages);
    }
    let info: HashMap<String, dati::InfoTag> = progetto
        .tags
        .iter()
        .filter(|t| tags.contains(&t.id))
        .map(|t| {
            (
                t.id.clone(),
                dati::InfoTag {
                    descrizione: t.description.clone(),
                    unita: t.unit.clone().unwrap_or_default(),
                    decimali: t.decimals.unwrap_or(2),
                },
            )
        })
        .collect();
    let titolo = if def.titolo.is_empty() {
        def.id.clone()
    } else {
        def.titolo.clone()
    };
    // The energy of the period (phase R3), when a section asks for it and
    // the project has an energy engine.
    let con_energia = sections
        .iter()
        .any(|s| matches!(s, hmi_core::ReportSection::Energy { .. }));
    let mut energia: Option<dati::Energia> = None;
    if con_energia {
        if let Some(cur) = crate::energy::current() {
            let (da, a) = (da_ms as i64, a_ms as i64);
            match tokio::task::spawn_blocking(move || {
                crate::energy::api::period_totals(&cur, da, a)
            })
            .await
            {
                Ok(Ok((riepilogo, ripartizione))) => {
                    energia = Some(dati::Energia {
                        riepilogo: serde_json::from_value(riepilogo).unwrap_or_default(),
                        ripartizione: serde_json::from_value(ripartizione).unwrap_or_default(),
                    })
                }
                Ok(Err(e)) => warn!(report = %def.id, "report: the energy cannot be read: {e}"),
                Err(e) => warn!(report = %def.id, "report: the energy cannot be read: {e}"),
            }
        }
    }
    // The look (phase R2). A logo that is not there, or is not an image,
    // leaves the report without a logo: the report still goes out.
    let mut aspetto = dati::Aspetto::default();
    if let Some(look) = &def.look {
        aspetto.accento = dati::colore(&look.accent_color);
        aspetto.sottotitolo = look.subtitle.clone();
        aspetto.verticale = look.orientation == "portrait";
        if !look.logo.trim().is_empty() {
            match percorso_logo(dir, &look.logo) {
                Some(file) => match tokio::fs::read(&file).await {
                    Ok(byte) => {
                        aspetto.logo = leggi_logo(&byte);
                        if aspetto.logo.is_none() {
                            warn!(report = %def.id, logo = %look.logo, "report: the logo is not a PNG or JPEG image");
                        }
                    }
                    Err(e) => {
                        warn!(report = %def.id, logo = %look.logo, "report: the logo cannot be read: {e}")
                    }
                },
                None => {
                    warn!(report = %def.id, logo = %look.logo, "report: the logo must be a file inside the project")
                }
            }
        }
    }
    // In a block: `Fonti` holds closures, and must not live across an await.
    let mut d = {
        let fonti = dati::Fonti {
            info: &info,
            campioni: &campioni,
            allarmi: allarmi.as_deref(),
            da_ms,
            a_ms,
            passo_ms,
            ora: &ora_locale,
            inizio_giorno: &inizio_giorno,
            energia: energia.as_ref(),
        };
        dati::componi(
            &titolo,
            &progetto.meta.name,
            &sections,
            &fonti,
            hmi_core::now_ms(),
            &lingua,
        )
    };
    d.aspetto = aspetto;
    d
}

/// Genera un report che finisce in `a_ms`: legge, scrive, pota, manda.
/// Restituisce i file scritti.
pub async fn genera(s: &AppState, def: &ReportDef, a_ms: u64) -> anyhow::Result<Vec<FileReport>> {
    let dir = crate::router::active_dir(s)
        .await
        .map_err(|_| anyhow::anyhow!("nessun progetto aperto"))?;
    let progetto = Project::load(&dir)?;
    let d = prepara(s, &dir, &progetto, def, a_ms).await;
    let titolo = if def.titolo.is_empty() {
        def.id.clone()
    } else {
        def.titolo.clone()
    };

    let cartella = dir.join(CARTELLA).join(&def.id);
    tokio::fs::create_dir_all(&cartella).await?;
    let mut scritti = Vec::new();
    let mut allegati = Vec::new();
    for f in def.formati_effettivi() {
        let (byte, tipo) = match f {
            "pdf" => (pdf::scrivi(&d), "application/pdf"),
            "xlsx" => (
                xlsx::scrivi(&d)?,
                "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            ),
            _ => continue,
        };
        let nome = nome_file(&def.id, a_ms, f);
        tokio::fs::write(cartella.join(&nome), &byte).await?;
        scritti.push(FileReport {
            nome: nome.clone(),
            dimensione: byte.len() as u64,
            quando_ms: hmi_core::now_ms(),
        });
        allegati.push((nome, byte, tipo));
    }
    let conserva = def.conserva.unwrap_or(CONSERVA_PREDEFINITO);
    let c = cartella.clone();
    let _ = tokio::task::spawn_blocking(move || pota(&c, conserva)).await;

    if !def.email.is_empty() {
        // Senza una posta del progetto, quella dell'istanza (10-11-2026).
        let del_progetto = progetto
            .notifications
            .as_ref()
            .and_then(|n| n.smtp.as_ref());
        match crate::notifications::smtp_effettivo(s, del_progetto).await {
            Some(smtp) => {
                let to: Vec<String> = def.email.iter().map(|d| d.indirizzo.clone()).collect();
                let oggetto = format!(
                    "[{}] {titolo} — {}",
                    hmi_core::prodotto::product_name(),
                    d.periodo
                );
                let corpo = format!("{}\n{}\n", d.progetto, d.periodo);
                let r = tokio::task::spawn_blocking(move || {
                    manda(&smtp, &to, &oggetto, &corpo, allegati)
                })
                .await;
                match r {
                    Ok(Ok(())) => info!(report = %def.id, "report: inviato per email"),
                    Ok(Err(e)) => warn!(report = %def.id, "report: email non inviata: {e}"),
                    Err(e) => warn!(report = %def.id, "report: email non inviata: {e}"),
                }
            }
            None => {
                warn!(report = %def.id, "report: ha destinatari email ma né il progetto (Notifiche) né l'azienda o l'installazione hanno l'SMTP configurato")
            }
        }
    }
    info!(report = %def.id, file = scritti.len(), "report generato");
    Ok(scritti)
}

fn manda(
    smtp: &hmi_core::SmtpConfig,
    to: &[String],
    oggetto: &str,
    corpo: &str,
    allegati: Vec<(String, Vec<u8>, &str)>,
) -> anyhow::Result<()> {
    use lettre::message::{header::ContentType, Attachment, MultiPart, SinglePart};
    use lettre::{Message, Transport};
    let transport = crate::notifications::build_transport(smtp)?;
    for addr in to {
        let mut parti = MultiPart::mixed().singlepart(SinglePart::plain(corpo.to_string()));
        for (nome, byte, tipo) in &allegati {
            parti = parti.singlepart(
                Attachment::new(nome.clone()).body(byte.clone(), ContentType::parse(tipo)?),
            );
        }
        let msg = Message::builder()
            .from(
                smtp.from
                    .parse()
                    .map_err(|e| anyhow::anyhow!("From non valido: {e}"))?,
            )
            .to(addr
                .parse()
                .map_err(|e| anyhow::anyhow!("To non valido {addr}: {e}"))?)
            .subject(oggetto)
            .multipart(parti)?;
        transport.send(&msg)?;
    }
    Ok(())
}

/// Questo processo fa girare l'impianto? Né IDE, né gateway, né container di
/// progetto nel cloud: lì lo storico non c'è.
pub(crate) fn ruolo_impianto(s: &AppState) -> bool {
    !s.ide_only && s.segreto_gateway.is_none() && s.regia.is_none()
}

/// Il compito dei report, avviato una volta sola col primo progetto aperto: a
/// ogni minuto rilegge i report del progetto aperto e fa partire quelli il cui
/// cron cade in quel minuto, nell'ora locale. Rileggere il progetto ogni minuto
/// vuol dire che un report salvato dall'IDE vale subito, senza riavvii.
pub fn avvia_una_volta(s: &AppState) {
    static AVVIATO: std::sync::Once = std::sync::Once::new();
    if !ruolo_impianto(s) {
        return;
    }
    let s = s.clone();
    AVVIATO.call_once(move || {
        tokio::spawn(async move {
            let mut ultimo_minuto = 0u64;
            loop {
                let adesso = hmi_core::now_ms();
                let minuto = adesso / 60_000;
                if minuto != ultimo_minuto {
                    ultimo_minuto = minuto;
                    giro(&s, minuto * 60_000).await;
                }
                tokio::time::sleep(std::time::Duration::from_secs(60 - (adesso / 1000) % 60)).await;
            }
        });
    });
}

async fn giro(s: &AppState, minuto_ms: u64) {
    let Ok(dir) = crate::router::active_dir(s).await else {
        return;
    };
    let Ok(p) = Project::load(&dir) else { return };
    if p.reports.is_empty() {
        return;
    }
    // L'ora del pannello, con le stesse regole degli script globali (10-11-2026):
    // prima si sommava lo scarto del fuso e si confrontava, e nell'ora ripetuta
    // di ottobre un report delle 2:30 partiva due volte.
    let istante = locale(minuto_ms);
    for def in &p.reports {
        let (Some(cron), _) = crate::cron::analizza(def.cron()) else {
            continue;
        };
        if cron.scatta(&istante) {
            if let Err(e) = genera(s, def, minuto_ms).await {
                warn!(report = %def.id, "report non generato: {e}");
            }
        }
    }
}

/// I file di un report che si possono scaricare: niente percorsi.
pub fn file_sicuro(nome: &str) -> bool {
    !nome.is_empty()
        && !nome.starts_with('.')
        && !nome.contains(['/', '\\'])
        && !nome.contains("..")
}

pub fn percorso(progetto: &Path, id: &str, nome: &str) -> Option<PathBuf> {
    (file_sicuro(id) && file_sicuro(nome)).then(|| progetto.join(CARTELLA).join(id).join(nome))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_potatura_tiene_le_ultime_generazioni_coi_loro_file() {
        let d = tempfile::tempdir().unwrap();
        for g in ["r-20261020-0600", "r-20261021-0600", "r-20261022-0600"] {
            for e in ["pdf", "xlsx"] {
                std::fs::write(d.path().join(format!("{g}.{e}")), b"x").unwrap();
            }
        }
        pota(d.path(), 2);
        let mut resto: Vec<String> = std::fs::read_dir(d.path())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        resto.sort();
        assert_eq!(
            resto,
            [
                "r-20261021-0600.pdf",
                "r-20261021-0600.xlsx",
                "r-20261022-0600.pdf",
                "r-20261022-0600.xlsx"
            ]
        );
    }

    #[test]
    fn le_finestre_dei_periodi() {
        let a = 1_000 * 3_600_000;
        assert_eq!(a - inizio_finestra(PeriodoReport::Turno, a), 8 * 3_600_000);
        assert_eq!(
            a - inizio_finestra(PeriodoReport::Giorno, a),
            24 * 3_600_000
        );
        let mese = a - inizio_finestra(PeriodoReport::Mese, a);
        assert!(
            (28 * 86_400_000..=31 * 86_400_000 + 3_600_000).contains(&mese),
            "{mese}"
        );
    }

    #[test]
    fn niente_percorsi_nei_nomi() {
        assert!(percorso(Path::new("/p"), "r", "r-1.pdf").is_some());
        assert!(percorso(Path::new("/p"), "r", "../segreti.yaml").is_none());
        assert!(percorso(Path::new("/p"), "..", "x.pdf").is_none());
    }
}

#[cfg(test)]
mod campione {
    /// Scrive un report di prova in `$HMI_REPORT_CAMPIONE` per guardarlo con un
    /// lettore vero (`qpdf --check`, `pdftotext`, LibreOffice). Senza la
    /// variabile non fa niente: non è un test che gira sempre.
    #[test]
    fn scrive_un_campione_se_richiesto() {
        let Ok(dir) = std::env::var("HMI_REPORT_CAMPIONE") else {
            return;
        };
        use super::dati::*;
        use hmi_core::{TagQuality, TagValue};
        use hmi_historian::Sample;
        let h = 3_600_000u64;
        let tags: Vec<String> = (1..=12).map(|i| format!("linea.temperatura_{i}")).collect();
        let campioni = tags
            .iter()
            .enumerate()
            .map(|(k, t)| {
                (
                    t.clone(),
                    (0..96)
                        .map(|i| Sample {
                            ts_ms: i * 15 * 60_000,
                            value: TagValue::Float(20.0 + k as f64 + (i as f64 / 7.0).sin() * 3.0),
                            quality: TagQuality::Good,
                        })
                        .collect(),
                )
            })
            .collect();
        let info = tags
            .iter()
            .map(|t| {
                (
                    t.clone(),
                    InfoTag {
                        descrizione: format!("Temperatura zona {t}"),
                        unita: "°C".into(),
                        decimali: 1,
                    },
                )
            })
            .collect();
        // The report of before 15-12-2026: no `sections`, only `tags`.
        let def: hmi_core::ReportDef = serde_yaml::from_str("id: campione").unwrap();
        let def = hmi_core::ReportDef { tags, ..def };
        let ora = |ms: u64| format!("{:02}:00", ms / h);
        let giorno = |ms: u64| ms - ms % (24 * h);
        let fonti = Fonti {
            info: &info,
            campioni: &campioni,
            allarmi: Some(&[]),
            da_ms: 0,
            a_ms: 24 * h,
            passo_ms: h,
            ora: &ora,
            inizio_giorno: &giorno,
            energia: None,
        };
        let d = componi(
            "Report giornaliero — qualità",
            "Caseificio Soligo",
            &def.effective_sections(),
            &fonti,
            24 * h,
            "it",
        );
        std::fs::write(format!("{dir}/campione.pdf"), super::pdf::scrivi(&d)).unwrap();
        std::fs::write(
            format!("{dir}/campione.xlsx"),
            super::xlsx::scrivi(&d).unwrap(),
        )
        .unwrap();

        // The same data with sections (15-12-2026, phase R1).
        let def: hmi_core::ReportDef = serde_yaml::from_str(
            r#"
id: campione
sections:
- { type: text, title: Note, text: "Report di prova delle sezioni.\nFase R2: il PDF disegna i grafici, il testo, il colore e il logo." }
- type: summary
  title: Zone 1 e 2
  rows:
  - { tag: linea.temperatura_1, measure: max_with_time }
  - { tag: linea.temperatura_1, measure: min_with_time }
  - { tag: linea.temperatura_1, measure: time_above, threshold: 22 }
  - { tag: linea.temperatura_2, measure: mean, label: Media della zona 2 }
  - { tag: linea.temperatura_2, measure: consumption, label: Differenza fine - inizio }
- { type: chart, title: Zone 1-3 ogni ora, tags: [linea.temperatura_1, linea.temperatura_2, linea.temperatura_3], interval_min: 60 }
- { type: statistics, tags: [linea.temperatura_1, linea.temperatura_2] }
- { type: alarms }
"#,
        )
        .unwrap();
        let d = componi(
            "Report a sezioni — prova",
            "Caseificio Soligo",
            &def.sections,
            &fonti,
            24 * h,
            "it",
        );
        // A logo made here: a blue band with a transparent corner.
        let mut png = Vec::new();
        {
            let img = image::RgbaImage::from_fn(320, 80, |x, y| {
                if x + y < 40 {
                    image::Rgba([0, 0, 0, 0])
                } else if (x / 16 + y / 16) % 2 == 0 {
                    image::Rgba([0x25, 0x63, 0xeb, 255])
                } else {
                    image::Rgba([0x1e, 0x40, 0xaf, 255])
                }
            });
            image::DynamicImage::ImageRgba8(img)
                .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
                .unwrap();
        }
        let mut d = d;
        d.aspetto = Aspetto {
            accento: colore("#1e40af"),
            sottotitolo: "Stabilimento di Farra — linea 2".into(),
            verticale: false,
            logo: super::leggi_logo(&png),
        };
        std::fs::write(
            format!("{dir}/campione-sezioni.pdf"),
            super::pdf::scrivi(&d),
        )
        .unwrap();
        // The same in portrait, with the bars.
        let mut v = d.clone();
        v.aspetto.verticale = true;
        for b in &mut v.blocchi {
            if let Blocco::Grafico { kind, .. } = b {
                *kind = hmi_core::ReportChartKind::Bars;
            }
        }
        std::fs::write(
            format!("{dir}/campione-sezioni-verticale.pdf"),
            super::pdf::scrivi(&v),
        )
        .unwrap();
        std::fs::write(
            format!("{dir}/campione-sezioni.xlsx"),
            super::xlsx::scrivi(&d).unwrap(),
        )
        .unwrap();
    }
}

// ── Le rotte ─────────────────────────────────────────────────────────────────

use crate::router::AuthUser;
use axum::{
    body::Body,
    extract::{Path as PathEx, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    Extension, Json,
};

/// Un report del progetto e i suoi file.
#[derive(serde::Serialize)]
pub struct ReportElenco {
    #[serde(flatten)]
    pub def: ReportDef,
    pub file: Vec<FileReport>,
    /// Questo processo li genera da solo? (No nell'IDE e nel cloud: lì si
    /// vedono e si scaricano quelli del pannello.)
    pub programmati: bool,
}

/// `GET /api/reports` — i report del progetto aperto, coi file già generati.
pub async fn elenco_handler(State(s): State<AppState>) -> Response {
    let Ok(dir) = crate::router::active_dir(&s).await else {
        return Json(Vec::<ReportElenco>::new()).into_response();
    };
    let programmati = ruolo_impianto(&s);
    let r = tokio::task::spawn_blocking(move || {
        Project::load(&dir)
            .map(|p| {
                p.reports
                    .into_iter()
                    .map(|def| ReportElenco {
                        file: file_di(&dir, &def.id),
                        def,
                        programmati,
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    })
    .await
    .unwrap_or_default();
    Json(r).into_response()
}

/// `GET /api/reports/:id/:file` — un file generato.
pub async fn scarica_handler(
    State(s): State<AppState>,
    PathEx((id, nome)): PathEx<(String, String)>,
) -> Response {
    let Ok(dir) = crate::router::active_dir(&s).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(p) = percorso(&dir, &id, &nome) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    match tokio::fs::read(&p).await {
        Ok(b) => {
            let tipo = if nome.ends_with(".pdf") {
                "application/pdf"
            } else if nome.ends_with(".xlsx") {
                "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
            } else {
                "application/octet-stream"
            };
            Response::builder()
                .header("Content-Type", tipo)
                .header(
                    "Content-Disposition",
                    format!("attachment; filename=\"{nome}\""),
                )
                .body(Body::from(b))
                .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
        }
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

/// `POST /api/reports/preview` — the PDF of a report that is not saved yet
/// (phase R4, 15-12-2026). The body is the `ReportDef` of the form. The window
/// ends now, as for «Genera ora». Nothing is written and nothing is sent.
pub async fn preview_handler(State(s): State<AppState>, Json(def): Json<ReportDef>) -> Response {
    let Ok(dir) = crate::router::active_dir(&s).await else {
        return (StatusCode::CONFLICT, "nessun progetto aperto").into_response();
    };
    let Ok(p) = Project::load(&dir) else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let d = prepara(&s, &dir, &p, &def, hmi_core::now_ms()).await;
    Response::builder()
        .header("Content-Type", "application/pdf")
        .header("Cache-Control", "no-store")
        .body(Body::from(pdf::scrivi(&d)))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

/// `POST /api/reports/:id/genera` — «Genera ora»: la finestra finisce adesso.
pub async fn genera_handler(
    State(s): State<AppState>,
    Extension(user): Extension<AuthUser>,
    PathEx(id): PathEx<String>,
) -> Response {
    s.audit.log(
        "report.generate",
        Some(user.username),
        serde_json::json!({ "id": id }),
    );
    let Ok(dir) = crate::router::active_dir(&s).await else {
        return (StatusCode::CONFLICT, "nessun progetto aperto").into_response();
    };
    let Ok(p) = Project::load(&dir) else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let Some(def) = p.reports.iter().find(|r| r.id == id).cloned() else {
        return (StatusCode::NOT_FOUND, "report sconosciuto").into_response();
    };
    match genera(&s, &def, hmi_core::now_ms()).await {
        Ok(f) => Json(f).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}
