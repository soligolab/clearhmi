//! Email notification + escalation for alarm activation.
//!
//! `NotificationSupervisor` subscribes to the AlarmDb broadcast channel and:
//! 1. Sends email to `def.notify_email` recipients on transition to ActiveUnacked.
//! 2. Sends a Telegram message per `def.telegram_routing()` — global chats
//!    (the default, and what alarms did before the setting existed), the
//!    alarm's own chats, or nothing.
//! 3. Sends a «suppressed by design» message when an inhibition makes an
//!    active alarm return to normal (decision 4 of 18-12-2026): the same
//!    channels (the «scatto» row) and recipients as the activation.
//!    A shelve by an operator sends nothing (ISA-18.2, 18-12-2026): the
//!    alarm returns to normal with `shelved` set. At the unshelve, an alarm
//!    whose condition is still true is a new activation, notified as such.
//! 4. Every 60 s, scans for ActiveUnacked alarms past `escalate_after_s` and
//!    sends escalation email to `def.escalate_to` recipients (once per activation).
//!
//! The supervisor is started by `open_project` and stopped on `close_project`.
//! SMTP credentials are read from `NotificationConfig.smtp`.

use crate::telegram::TelegramMessage;
use hmi_core::now_ms;
use hmi_core::{
    AlarmDb, AlarmEmailMode, AlarmState, CanaliEvento, Destinatario, IsaState, LanguageTable,
    NotificationConfig, SmtpConfig, TabellaEventi, TagValue, TelegramRouting,
};
use lettre::{
    message::header::ContentType, transport::smtp::authentication::Credentials, Message,
    SmtpTransport, Transport,
};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    sync::Arc,
};
use tokio::sync::{broadcast, mpsc, RwLock};
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};

/// La posta con cui un progetto spedisce (10-11-2026): quella **del progetto**
/// se ce l'ha, altrimenti `smtp.yaml` della configurazione dell'istanza.
///
/// È la catena progetto → azienda → installazione vista da dentro il
/// progetto. Nel cloud `smtp.yaml` lo scrive il gateway quando apre il
/// container, con la posta dell'azienda o quella dell'installazione
/// (`gateway::progetti::scrivi_posta_del_container`). Sul pannello quel file
/// non c'è (il PUT della posta d'installazione vuole identità e piattaforma):
/// `None`, cioè il comportamento di prima.
///
/// Misurato il 10-11-2026: nel cloud il supervisore delle notifiche non parte
/// (`ide_only`, `projects.rs` e `riavvia_notifiche`), e report e telefono
/// girano solo con il ruolo d'impianto. Per gli allarmi il ripiego è
/// predisposto per il giorno in cui il cloud farà girare impianti; oggi lo
/// usa davvero la prova delle Notifiche (`test_email`). Il supervisore
/// fotografa la posta quando parte: un cambio vale dal suo prossimo avvio,
/// mentre eventi di sistema, report e prova la rileggono a ogni invio.
pub(crate) async fn smtp_effettivo(
    s: &crate::router::AppState,
    del_progetto: Option<&SmtpConfig>,
) -> Option<SmtpConfig> {
    match del_progetto {
        Some(c) if !c.host.trim().is_empty() => Some(c.clone()),
        _ => crate::amministrazione::leggi_smtp(s).await,
    }
}

/// Build a lettre `SmtpTransport` from the project's `SmtpConfig`.
pub(crate) fn build_transport(cfg: &SmtpConfig) -> anyhow::Result<SmtpTransport> {
    let port = cfg.port.unwrap_or(587);
    let use_starttls = cfg.starttls.unwrap_or(true);

    let builder = if use_starttls {
        SmtpTransport::starttls_relay(&cfg.host)
            .map_err(|e| anyhow::anyhow!("SMTP STARTTLS: {e}"))?
            .port(port)
    } else {
        SmtpTransport::relay(&cfg.host)
            .map_err(|e| anyhow::anyhow!("SMTP relay: {e}"))?
            .port(port)
    };

    let transport = if let (Some(user), Some(pass)) = (&cfg.username, &cfg.password) {
        builder
            .credentials(Credentials::new(user.clone(), pass.clone()))
            .build()
    } else {
        builder.build()
    };
    Ok(transport)
}

/// Send a single email synchronously (lettre sync transport).
/// Called from `spawn_blocking` to avoid blocking the async runtime.
fn send_email_sync(
    cfg: &SmtpConfig,
    to: &[String],
    subject: &str,
    body: &str,
) -> anyhow::Result<()> {
    if to.is_empty() {
        return Ok(());
    }
    let transport = build_transport(cfg)?;
    for addr in to {
        let msg = Message::builder()
            .from(
                cfg.from
                    .parse()
                    .map_err(|e| anyhow::anyhow!("invalid From: {e}"))?,
            )
            .to(addr
                .parse()
                .map_err(|e| anyhow::anyhow!("invalid To {addr}: {e}"))?)
            .subject(subject)
            .header(ContentType::TEXT_PLAIN)
            .body(body.to_string())
            .map_err(|e| anyhow::anyhow!("build message: {e}"))?;
        transport
            .send(&msg)
            .map_err(|e| anyhow::anyhow!("send to {addr}: {e}"))?;
    }
    Ok(())
}

/// Render a `TagValue` as plain text for a human, not the `{:?}` derive
/// (which would show e.g. `Float(230.6)` instead of `230.6`).
fn fmt_value(v: &TagValue) -> String {
    match v {
        TagValue::Bool(b) => {
            if *b {
                "true".into()
            } else {
                "false".into()
            }
        }
        TagValue::Int(i) => i.to_string(),
        TagValue::Float(f) => f.to_string(),
        TagValue::Str(s) => s.clone(),
        // Fase 1b: in una notifica un composito si legge come JSON. Un
        // allarme sta su una foglia, quindi in pratica non ci arriva.
        v @ (TagValue::Array(_) | TagValue::Struct(_)) => {
            serde_json::to_string(v).unwrap_or_default()
        }
    }
}

/// `dd/mm/yyyy hh:mm:ss UTC` — the `time` crate is built with only the
/// `std` feature here (no `formatting`/`local-offset`), so this hand-rolls
/// the same accessor-based pattern already used in `log_file.rs`/`backups.rs`
/// instead of pulling in more of the crate. UTC, not local time, for the
/// same reason: no `local-offset` feature enabled.
fn fmt_activated_at(ms: Option<u64>) -> String {
    match ms.and_then(|ms| time::OffsetDateTime::from_unix_timestamp((ms / 1000) as i64).ok()) {
        Some(dt) => format!(
            "{:02}/{:02}/{:04} {:02}:{:02}:{:02} UTC",
            dt.day(),
            u8::from(dt.month()),
            dt.year(),
            dt.hour(),
            dt.minute(),
            dt.second(),
        ),
        None => "—".into(),
    }
}

/// Le etichette del corpo di una notifica.
///
/// **Non** sono contenuto di progetto: un progetto non deve poter rompere il
/// formato di una notifica. E non sono nemmeno l'i18n dell'editor, che vive nel
/// browser e qui non arriva. Sono una terza categoria — testo di sistema del
/// runtime — e dal 18-09-2026 stanno in `hmi_core::testi_sistema`, la tabella
/// condivisa con il pannello LVGL e con il viewer web.
///
/// Fino al 15-09-2026 erano **italiano cablato** dentro la `format!`, quindi un
/// impianto tedesco riceveva «Severità:» comunque. Le lingue non elencate
/// ripiegano sull'inglese, che è la scelta onesta per un destinatario ignoto —
/// e non sull'italiano, che era italiano solo perché lo era chi ha scritto il
/// codice.
struct EtichetteNotifica {
    allarme: &'static str,
    messaggio: &'static str,
    severita: &'static str,
    tag: &'static str,
    valore: &'static str,
    attivato: &'static str,
    /// Il titolo della notifica quando un allarme scatta. Fino al 18-09-2026
    /// era «🔴 ALLARME ATTIVO» cablato nel chiamante, fuori da qui: le sei
    /// etichette seguivano la lingua e il titolo no.
    attivo: &'static str,
    /// Il titolo dell'escalation. Stessa storia.
    escalation: &'static str,
    /// Il titolo del rientro (29-09-2026: prima il rientro non si notificava).
    rientro: &'static str,
    /// The title of the suppression by design (18-12-2026).
    soppresso: &'static str,
    /// The label of the inhibit tag, in the body of a suppression.
    inibito_da: &'static str,
}

fn etichette(lingua: &str) -> EtichetteNotifica {
    // Dal 18-09-2026 le parole non stanno più qui: stanno in
    // `hmi_core::testi_sistema`, che è la stessa tabella del pannello LVGL e del
    // viewer web — una notifica in tedesco e un pannello in tedesco dicono
    // «Schweregrad» dallo stesso posto. Questa struct resta solo per dare un nome
    // ai campi nella `format!` del corpo.
    use hmi_core::testi_sistema::{testo, Testo};
    EtichetteNotifica {
        allarme: testo(Testo::Allarme, lingua),
        messaggio: testo(Testo::Messaggio, lingua),
        severita: testo(Testo::Severita, lingua),
        tag: testo(Testo::Tag, lingua),
        valore: testo(Testo::Valore, lingua),
        attivato: testo(Testo::Attivato, lingua),
        attivo: testo(Testo::AllarmeAttivo, lingua),
        escalation: testo(Testo::EscalationNonRiconosciuta, lingua),
        rientro: testo(Testo::AllarmeRientrato, lingua),
        soppresso: testo(Testo::AllarmeSoppresso, lingua),
        inibito_da: testo(Testo::InibitoDa, lingua),
    }
}

/// `lingua`/`table`: il messaggio dell'allarme è testo d'autore e può essere un
/// token `{{chiave}}`. Fino al 15-09-2026 partiva **grezzo** verso Telegram e
/// per email — un progetto tradotto bene mandava letteralmente
/// `{{allarme_pressione}}` al telefono di chi era di turno.
/// Cosa è successo: un allarme è scattato, o non è stato riconosciuto in tempo.
/// Il titolo che ne deriva viene da `etichette()`, nella lingua del canale —
/// non più da una stringa cablata nel chiamante.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Evento {
    Attivazione,
    Escalation,
    /// L'allarme è tornato normale (riga «rientro» della tabella eventi × canali).
    Rientro,
    /// An inhibition made the active alarm return to normal: «suppressed by
    /// design» (ISA-18.2, decision 4 of 18-12-2026). It goes to whoever got
    /// the activation: the «scatto» row of the table, the same recipients.
    Soppressione,
}

impl Evento {
    fn titolo(self, e: &EtichetteNotifica) -> &'static str {
        match self {
            Evento::Attivazione => e.attivo,
            Evento::Escalation => e.escalation,
            Evento::Rientro => e.rientro,
            Evento::Soppressione => e.soppresso,
        }
    }
    /// Il marcatore nell'oggetto dell'email. **Fisso in ogni lingua**, di
    /// proposito: è ciò su cui un filtro di posta smista, e un filtro che deve
    /// conoscere cinque lingue non è più un filtro.
    /// Since the ClearHMI rename (20-12-2026) it starts with the product name,
    /// from `product.env`: a filter on «[SWS ALARM]» must change (a
    /// compatibility entry of the 2.29.0 says so).
    fn marcatore(self) -> String {
        let evento = match self {
            Evento::Attivazione => "ALARM",
            Evento::Escalation => "ESCALATION",
            Evento::Rientro => "CLEARED",
            Evento::Soppressione => "SUPPRESSED",
        };
        format!("[{} {evento}]", hmi_core::prodotto::product_name())
    }
    /// The channels of this event in the events × channels table. A
    /// suppression uses the row of the activation: the decision of 18-12-2026
    /// is «a message to whoever received the activation».
    fn canali(self, tabella: &TabellaEventi) -> CanaliEvento {
        match self {
            Evento::Attivazione | Evento::Soppressione => tabella.scatto,
            Evento::Escalation => tabella.escalation,
            Evento::Rientro => tabella.rientro,
        }
    }
}

/// The alarm notification that one broadcast of the alarm engine starts, if
/// any. `era_attivo`: the alarm was active at its previous broadcast, or when
/// the supervisor started (an alarm resumed from the history after a restart
/// was announced by the run before).
///
/// A suppression goes out only for an alarm that was active, so only for an
/// alarm whose activation was announced: an alarm inhibited while normal, or
/// while «returned and not acknowledged», sends nothing.
///
/// A shelve sends nothing (ISA-18.2, decision 8 of 18-12-2026): the operator
/// took the alarm out of the list on purpose. It is not a return to normal
/// either: the condition can still be true.
fn evento_da_notificare(state: &AlarmState, era_attivo: bool) -> Option<Evento> {
    if state.isa_state == IsaState::ActiveUnacked {
        Some(Evento::Attivazione)
    } else if state.shelved {
        None
    } else if era_attivo && !state.active && state.suppressed {
        // A suppression by design is not a return to normal: the condition
        // can still be true. It has its own message.
        Some(Evento::Soppressione)
    } else if era_attivo && !state.active {
        Some(Evento::Rientro)
    } else {
        None
    }
}

/// L'oggetto dell'email.
///
/// Fino al 18-09-2026 era `format!("[SWS ALARM] {} — {}", id, def.message)` —
/// col messaggio **grezzo**. Il corpo lo risolveva da tre giorni; l'oggetto no,
/// quindi un progetto tradotto bene mandava un'email con il corpo in tedesco e
/// `{{pressione_alta}}` nell'oggetto, che è la prima cosa che si legge.
fn alarm_subject(
    evento: Evento,
    state: &AlarmState,
    lingua: &str,
    table: &LanguageTable,
) -> String {
    format!(
        "{} {} — {}",
        evento.marcatore(),
        state.def.id,
        hmi_core::project::resolve_msg(&state.message, lingua, table),
    )
}

fn alarm_body(state: &AlarmState, evento: Evento, lingua: &str, table: &LanguageTable) -> String {
    let e = etichette(lingua);
    let kind = evento.titolo(&e);
    let mut body = format!(
        "{kind}\n\n{}:   {}\n{}: {}\n{}:  {:?}\n{}:       {}\n{}:    {}\n{}:  {}\n",
        e.allarme,
        state.def.id,
        e.messaggio,
        hmi_core::project::resolve_msg(&state.message, lingua, table),
        e.severita,
        state.severity,
        e.tag,
        state.def.tag,
        e.valore,
        state
            .last_value
            .as_ref()
            .map(fmt_value)
            .unwrap_or_else(|| "—".into()),
        e.attivato,
        fmt_activated_at(state.activated_at_ms),
    );
    // A suppression says which tag inhibits the alarm: «suppressed by design:
    // inhibited by <tag>».
    if evento == Evento::Soppressione {
        if let Some(tag) = state.def.inhibit_tag.as_deref() {
            body.push_str(&format!("{}: {tag}\n", e.inibito_da));
        }
    }
    body
}

/// Queue `body` for Telegram according to the alarm's own routing.
///
/// The empty-`Chats` case is reported, not silently patched: it means the user
/// picked "specific chats" and hasn't listed any, and either alternative —
/// dropping without a word, or falling back to every chat — hides a
/// half-finished setting behind behaviour they didn't ask for.
fn send_telegram(tx: &mpsc::UnboundedSender<TelegramMessage>, state: &AlarmState, body: String) {
    match state.def.telegram_routing() {
        TelegramRouting::Skip => {}
        TelegramRouting::GlobalChats => {
            let _ = tx.send(TelegramMessage::global(body));
        }
        TelegramRouting::Chats(chats) if chats.is_empty() => {
            warn!(
                alarm = %state.def.id,
                "telegram: modo 'chat specifiche' senza nessuna chat — nessun messaggio inviato",
            );
        }
        TelegramRouting::Chats(chats) => {
            let _ = tx.send(TelegramMessage::to_chats(body, chats));
        }
    }
}

/// A chi va l'email di un allarme (29-09-2026): il modo dell'allarme, come
/// per Telegram. `Progetto` → i destinatari di progetto; `Propri` → i suoi
/// `notify_email`; `Off` → nessuno.
fn destinatari_allarme(
    def: &hmi_core::AlarmDef,
    di_progetto: &[Destinatario],
) -> Vec<Destinatario> {
    match def.modo_email() {
        AlarmEmailMode::Progetto => di_progetto.to_vec(),
        AlarmEmailMode::Propri => def.notify_email.clone().unwrap_or_default(),
        AlarmEmailMode::Off => Vec::new(),
    }
}

/// I destinatari raggruppati per lingua: la loro, altrimenti quella del canale.
/// Un messaggio si compone una volta per lingua, non una per indirizzo.
fn per_lingua(destinatari: &[Destinatario], lingua_canale: &str) -> BTreeMap<String, Vec<String>> {
    let mut gruppi: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for d in destinatari {
        let indirizzo = d.indirizzo.trim();
        if indirizzo.is_empty() {
            continue;
        }
        let lingua = d
            .lingua
            .clone()
            .unwrap_or_else(|| lingua_canale.to_string());
        gruppi
            .entry(lingua)
            .or_default()
            .push(indirizzo.to_string());
    }
    gruppi
}

/// Compone (oggetto, corpo) per ogni lingua e spedisce, senza bloccare il
/// runtime. Gli errori si registrano e basta.
fn spedisci_email(
    smtp: &Arc<SmtpConfig>,
    destinatari: &[Destinatario],
    lingua_canale: &str,
    cosa: &str,
    componi: impl Fn(&str) -> (String, String),
) {
    for (lingua, to) in per_lingua(destinatari, lingua_canale) {
        let (subject, body) = componi(&lingua);
        let smtp = Arc::clone(smtp);
        let cosa = cosa.to_string();
        tokio::spawn(async move {
            match tokio::task::spawn_blocking(move || send_email_sync(&smtp, &to, &subject, &body))
                .await
            {
                Ok(Ok(())) => info!(%cosa, %lingua, "email sent"),
                Ok(Err(e)) => warn!(%cosa, "email failed: {e}"),
                Err(e) => warn!("email task panicked: {e}"),
            }
        });
    }
}

/// Un invio **sincrono** di prova, con l'errore vero al chiamante.
///
/// È `send_email_sync` esposta apposta per il pulsante di prova della scheda
/// Notifiche (30-09-2026): tutto il resto del modulo spedisce e dimentica,
/// qui invece l'errore è il prodotto — è quello che dice se host, porta,
/// credenziali e STARTTLS sono giusti. Da chiamare dentro `spawn_blocking`:
/// il trasporto di `lettre` è sincrono e bloccherebbe il runtime async.
pub fn invia_una_prova(
    cfg: &SmtpConfig,
    to: &[String],
    subject: &str,
    body: &str,
) -> anyhow::Result<()> {
    send_email_sync(cfg, to, subject, body)
}

/// Un evento di sistema da notificare (non un allarme).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventoSistema {
    EsitoAggiornamento,
    VersioneNuova,
}

/// Manda un evento di sistema sui canali che la tabella eventi × canali del
/// progetto aperto sceglie per lui: Telegram alle chat globali, email ai
/// destinatari di progetto, ognuno nella sua lingua. `testo(lingua)` compone il
/// messaggio. Restituisce se è partito su almeno un canale.
pub async fn invia_sistema(
    s: &crate::router::AppState,
    evento: EventoSistema,
    testo: impl Fn(&str) -> String,
) -> bool {
    let Ok(dir) = crate::router::active_dir(s).await else {
        return false;
    };
    let Ok(project) = hmi_core::project::Project::load(&dir) else {
        return false;
    };
    let Some(cfg) = project.notifications.clone() else {
        return false;
    };
    let tabella = cfg.tabella();
    let riga = match evento {
        EventoSistema::EsitoAggiornamento => tabella.esito_aggiornamento,
        EventoSistema::VersioneNuova => tabella.versione_nuova,
    };
    let ripiego = project.languages.default.clone();
    let mut partito = false;
    if riga.telegram {
        if let Some(t) = s.telegram_sender.read().await.as_ref() {
            let lingua = cfg.lingua_per(hmi_core::CanaleNotifica::Telegram, &ripiego);
            partito |= t
                .message_sender()
                .send(TelegramMessage::global(testo(&lingua)))
                .is_ok();
        }
    }
    if riga.email && !cfg.destinatari_email.is_empty() {
        if let Some(smtp) = smtp_effettivo(s, cfg.smtp.as_ref()).await.map(Arc::new) {
            let lingua = cfg.lingua_per(hmi_core::CanaleNotifica::Email, &ripiego);
            spedisci_email(
                &smtp,
                &cfg.destinatari_email,
                &lingua,
                "evento di sistema",
                |l| {
                    let t = testo(l);
                    (format!("[{}] {t}", hmi_core::prodotto::product_name()), t)
                },
            );
            partito = true;
        }
    }
    partito
}

pub struct NotificationSupervisor {
    cancel: CancellationToken,
}

impl NotificationSupervisor {
    /// `telegram_tx` is a handle onto the shared `TelegramSender` channel
    /// (created once per open project). When present, each alarm activation and
    /// escalation is routed by `AlarmDef::telegram_routing()`.
    /// `languages`: fotografata all'apertura del progetto, come `config`. Le
    /// notifiche partono da qui e non da uno schermo, quindi la lingua è quella
    /// del progetto (`notifications.notify_lang`, con ripiego sul `default`
    /// della tabella) e non quella scelta da un operatore sul vetro.
    pub fn start(
        alarm_db: Arc<AlarmDb>,
        config: NotificationConfig,
        telegram_tx: Option<mpsc::UnboundedSender<TelegramMessage>>,
        languages: LanguageTable,
    ) -> Self {
        // Due task async distinti (attivazione ed escalation) prendono ognuno
        // la propria copia: sono `move`, e condividerne una sola non
        // compilerebbe. E due lingue, una per canale (Q57): la risoluzione
        // sta in `NotificationConfig::lingua_per`, non qui.
        let lingua_email = std::sync::Arc::new(
            config.lingua_per(hmi_core::CanaleNotifica::Email, &languages.default),
        );
        let lingua_tg = std::sync::Arc::new(
            config.lingua_per(hmi_core::CanaleNotifica::Telegram, &languages.default),
        );
        let languages = std::sync::Arc::new(languages);
        let cancel = CancellationToken::new();
        let cancel_clone = cancel.clone();
        let destinatari_progetto: Arc<Vec<Destinatario>> =
            Arc::new(config.destinatari_email.clone());
        let tabella = config.tabella();
        let smtp: Option<Arc<SmtpConfig>> = config.smtp.map(Arc::new);
        let telegram = telegram_tx;

        // No channel configured at all → run a cancellable no-op so lifecycle
        // (stop) stays uniform.
        if smtp.is_none() && telegram.is_none() {
            tokio::spawn(async move {
                loop {
                    tokio::select! {
                        _ = tokio::time::sleep(std::time::Duration::from_secs(60)) => {}
                        _ = cancel_clone.cancelled() => break,
                    }
                }
            });
            return Self { cancel };
        }

        tokio::spawn(async move {
            // Task A: subscribe to alarm broadcasts, notify on activation,
            // (29-09-2026) on return to normal and (18-12-2026) on a
            // suppression by design, per la tabella eventi × canali.
            let mut alarm_rx = alarm_db.subscribe();
            // The alarms already active when the task starts: those resumed
            // from the history after a restart (30-11-2026) are not broadcast,
            // and without this their return to normal would not be notified.
            let attivi_iniziali: HashMap<String, bool> = alarm_db
                .snapshot()
                .await
                .into_iter()
                .map(|s| (s.def.id.clone(), s.active))
                .collect();
            let smtp_a = smtp.clone();
            let tg_a = telegram.clone();
            let cancel_a = cancel_clone.clone();
            let lingua_email_a = lingua_email.clone();
            let lingua_tg_a = lingua_tg.clone();
            let lingue_attiva = languages.clone();
            let dest_a = destinatari_progetto.clone();
            let tab_a = tabella.clone();
            tokio::spawn(async move {
                // Chi era attivo: il rientro è il passaggio da attivo a non attivo.
                let mut attivi: HashMap<String, bool> = attivi_iniziali;
                loop {
                    tokio::select! {
                        res = alarm_rx.recv() => {
                            match res {
                                Ok(state) => {
                                    let era_attivo = attivi.insert(state.def.id.clone(), state.active).unwrap_or(false);
                                    let Some(evento) = evento_da_notificare(&state, era_attivo) else {
                                        continue;
                                    };
                                    let canali = evento.canali(&tab_a);
                                    // Email: i destinatari secondo il modo dell'allarme, ognuno nella sua lingua.
                                    if canali.email {
                                        if let Some(smtp) = &smtp_a {
                                            let dest = destinatari_allarme(&state.def, &dest_a);
                                            let (st, tab) = (state.clone(), lingue_attiva.clone());
                                            spedisci_email(smtp, &dest, &lingua_email_a, &state.def.id, |l| {
                                                (alarm_subject(evento, &st, l, &tab), alarm_body(&st, evento, l, &tab))
                                            });
                                        }
                                    }
                                    // Telegram, instradato dal singolo allarme, nella SUA lingua.
                                    if canali.telegram {
                                        if let Some(tx) = &tg_a {
                                            send_telegram(tx, &state, alarm_body(&state, evento, &lingua_tg_a, &lingue_attiva));
                                        }
                                    }
                                }
                                Err(broadcast::error::RecvError::Lagged(n)) => {
                                    warn!("notification alarm subscriber lagged by {n}");
                                }
                                Err(broadcast::error::RecvError::Closed) => break,
                            }
                        }
                        _ = cancel_a.cancelled() => break,
                    }
                }
            });

            // Task B: escalation checker — runs every 60 s. Fires once per
            // activation when past `escalate_after_s`.
            let smtp_b = smtp.clone();
            let tg_b = telegram.clone();
            let lingua_email_b = lingua_email.clone();
            let lingua_tg_b = lingua_tg.clone();
            let lingue_esc = languages.clone();
            let escalated: Arc<RwLock<HashSet<(String, u64)>>> =
                Arc::new(RwLock::new(HashSet::new()));
            loop {
                tokio::select! {
                    _ = tokio::time::sleep(std::time::Duration::from_secs(60)) => {}
                    _ = cancel_clone.cancelled() => break,
                }
                let now = now_ms();
                let snapshot = alarm_db.snapshot().await;
                let mut guard = escalated.write().await;
                for state in &snapshot {
                    if state.isa_state != IsaState::ActiveUnacked {
                        continue;
                    }
                    // Timing gate: escalation only makes sense with a delay set.
                    let delay_s = match state.def.escalate_after_s {
                        Some(d) if d > 0.0 => d,
                        _ => continue,
                    };
                    let act_ms = match state.activated_at_ms {
                        Some(ms) => ms,
                        None => continue,
                    };
                    if now < act_ms + (delay_s * 1000.0) as u64 {
                        continue;
                    }
                    let key = (state.def.id.clone(), act_ms);
                    if guard.contains(&key) {
                        continue;
                    }
                    guard.insert(key);
                    // Email escalation ai suoi `escalate_to`, ognuno nella sua lingua.
                    if tabella.escalation.email {
                        if let Some(smtp) = &smtp_b {
                            let dest = state.def.escalate_to.clone().unwrap_or_default();
                            let (st, tab) = (state.clone(), lingue_esc.clone());
                            spedisci_email(smtp, &dest, &lingua_email_b, &state.def.id, |l| {
                                (
                                    alarm_subject(Evento::Escalation, &st, l, &tab),
                                    alarm_body(&st, Evento::Escalation, l, &tab),
                                )
                            });
                        }
                    }
                    // Telegram escalation, con lo stesso instradamento, nella SUA lingua.
                    if let (true, Some(tx)) = (tabella.escalation.telegram, &tg_b) {
                        send_telegram(
                            tx,
                            state,
                            alarm_body(state, Evento::Escalation, &lingua_tg_b, &lingue_esc),
                        );
                    }
                }
            }
        });

        Self { cancel }
    }

    pub fn stop(self) {
        self.cancel.cancel();
    }
}

/// Il corpo di una notifica d'allarme.
///
/// Due difetti vivevano qui, entrambi invisibili finché qualcuno non riceveva
/// davvero il messaggio: il testo dell'allarme partiva **grezzo** (un progetto
/// tradotto bene mandava `{{allarme_pressione}}` al telefono di chi era di
/// turno) e le etichette erano **italiano cablato**, quindi un impianto tedesco
/// riceveva «Severità:» comunque.
#[cfg(test)]
mod corpo_notifica_tests {
    use super::*;
    use hmi_core::{AlarmDef, LangEntry};

    fn tabella() -> LanguageTable {
        LanguageTable {
            default: "it".into(),
            langs: vec!["it".into(), "de".into()],
            entries: vec![LangEntry {
                key: "pressione_alta".into(),
                values: [
                    ("it".to_string(), "Pressione serbatoio alta".to_string()),
                    ("de".to_string(), "Kesseldruck zu hoch".to_string()),
                ]
                .into_iter()
                .collect(),
                // `..Default::default()` e non i campi elencati a mano: è la
                // seconda volta in due giorni che aggiungere un campo a
                // `LangEntry` fa passare `cargo build` e fallire `cargo test`,
                // per un letterale in un test che nessuno ricorda.
                ..Default::default()
            }],
        }
    }

    fn stato(messaggio: &str) -> AlarmState {
        let def: AlarmDef = serde_yaml::from_str(&format!(
            "id: A1\ntag: t.pressione\nlevels:\n  - condition: {{ kind: above, threshold: 10.0 }}\n    message: \"{messaggio}\"\n"
        ))
        .expect("AlarmDef di prova");
        AlarmState {
            isa_state: IsaState::Normal,
            active: true,
            acknowledged: false,
            activated_at_ms: Some(1_700_000_000_000),
            ack_at_ms: None,
            normalized_at_ms: None,
            last_value: None,
            // Il messaggio in vigore è quello del livello che sta scattando.
            severity: def.livelli()[0].severity,
            message: def.livelli()[0].message.clone(),
            level: Some(0),
            suppressed: false,
            shelved: false,
            shelved_condition: None,
            last_value_good: false,
            def,
        }
    }

    #[test]
    fn il_messaggio_dell_allarme_si_traduce() {
        let corpo = alarm_body(
            &stato("{{pressione_alta}}"),
            Evento::Attivazione,
            "de",
            &tabella(),
        );
        assert!(
            corpo.contains("Kesseldruck zu hoch"),
            "il token non è stato risolto:\n{corpo}"
        );
        assert!(
            !corpo.contains("{{"),
            "nel corpo è rimasto un token grezzo:\n{corpo}"
        );
    }

    #[test]
    fn le_etichette_seguono_la_lingua_scelta() {
        let de = alarm_body(&stato("x"), Evento::Attivazione, "de", &tabella());
        assert!(de.contains("Schweregrad"), "etichette non tradotte:\n{de}");
        assert!(
            !de.contains("Severità"),
            "l'italiano cablato è ancora lì:\n{de}"
        );
    }

    #[test]
    fn una_lingua_sconosciuta_ripiega_sull_inglese_non_sull_italiano() {
        // L'italiano era italiano solo perché lo era chi ha scritto il codice.
        // Per un destinatario ignoto l'inglese è la scelta onesta.
        let corpo = alarm_body(&stato("x"), Evento::Attivazione, "sv", &tabella());
        assert!(corpo.contains("Severity"), "atteso inglese:\n{corpo}");
    }

    #[test]
    fn un_messaggio_senza_token_passa_invariato() {
        let corpo = alarm_body(
            &stato("Pressione alta"),
            Evento::Attivazione,
            "it",
            &tabella(),
        );
        assert!(corpo.contains("Pressione alta"));
    }

    #[test]
    fn il_soggetto_non_porta_token_grezzi() {
        // Il corpo si risolveva da tre giorni, l'oggetto no: un'email con il
        // corpo in tedesco e `{{pressione_alta}}` nell'oggetto — la prima riga
        // che si legge.
        let s = alarm_subject(
            Evento::Attivazione,
            &stato("{{pressione_alta}}"),
            "de",
            &tabella(),
        );
        assert!(!s.contains("{{"), "token grezzo nell'oggetto: {s}");
        assert!(
            s.contains("Kesseldruck zu hoch"),
            "oggetto non tradotto: {s}"
        );
        // Il marcatore per i filtri di posta resta fisso in ogni lingua.
        assert!(
            s.starts_with(&format!(
                "[{} ALARM] A1 — ",
                hmi_core::prodotto::product_name()
            )),
            "{s}"
        );
        let esc = alarm_subject(Evento::Escalation, &stato("x"), "de", &tabella());
        assert!(
            esc.starts_with(&format!(
                "[{} ESCALATION] ",
                hmi_core::prodotto::product_name()
            )),
            "{esc}"
        );
    }

    #[test]
    fn il_tipo_segue_la_lingua() {
        // «🔴 ALLARME ATTIVO» era cablato nel chiamante, fuori da etichette():
        // le sei etichette seguivano la lingua e il titolo no.
        let de = alarm_body(&stato("x"), Evento::Attivazione, "de", &tabella());
        assert!(!de.contains("ALLARME"), "titolo ancora italiano:\n{de}");
        assert!(de.contains("ALARM AKTIV"), "titolo non tradotto:\n{de}");
        let esc = alarm_body(&stato("x"), Evento::Escalation, "sv", &tabella());
        assert!(
            esc.contains("ESCALATION: alarm not acknowledged"),
            "ripiego inglese atteso:\n{esc}"
        );
        assert!(!esc.contains("non riconosciuto"), "{esc}");
    }

    #[test]
    fn ogni_canale_ha_la_sua_lingua() {
        // Q57, decisione del maintainer: email e Telegram possono parlare due
        // lingue diverse, con ripiego sulla predefinita delle notifiche.
        use hmi_core::{CanaleNotifica, NotificationConfig};
        let cfg = NotificationConfig {
            destinatari_email: Vec::new(),
            eventi: None,
            smtp: None,
            telegram: None,
            notify_lang: Some("it".into()),
            notify_lang_email: Some("de".into()),
            notify_lang_telegram: Some("es".into()),
            twilio: None,
            reperibili: Vec::new(),
            telefono_attesa_min: None,
        };
        assert_eq!(cfg.lingua_per(CanaleNotifica::Email, "en"), "de");
        assert_eq!(cfg.lingua_per(CanaleNotifica::Telegram, "en"), "es");
    }

    #[test]
    fn senza_lingua_di_canale_vale_la_predefinita_e_poi_quella_del_progetto() {
        use hmi_core::{CanaleNotifica, NotificationConfig};
        let solo_predefinita = NotificationConfig {
            destinatari_email: Vec::new(),
            eventi: None,
            smtp: None,
            telegram: None,
            notify_lang: Some("de".into()),
            notify_lang_email: None,
            notify_lang_telegram: Some("  ".into()), // vuota = non dichiarata
            twilio: None,
            reperibili: Vec::new(),
            telefono_attesa_min: None,
        };
        assert_eq!(
            solo_predefinita.lingua_per(CanaleNotifica::Email, "it"),
            "de"
        );
        assert_eq!(
            solo_predefinita.lingua_per(CanaleNotifica::Telegram, "it"),
            "de"
        );
        let niente = NotificationConfig {
            destinatari_email: Vec::new(),
            eventi: None,
            smtp: None,
            telegram: None,
            notify_lang: None,
            notify_lang_email: None,
            notify_lang_telegram: None,
            twilio: None,
            reperibili: Vec::new(),
            telefono_attesa_min: None,
        };
        // È il comportamento di ogni progetto scritto prima di oggi.
        assert_eq!(niente.lingua_per(CanaleNotifica::Email, "it"), "it");
    }
}

#[cfg(test)]
mod destinatari_tests {
    use super::*;

    fn d(i: &str, l: Option<&str>) -> Destinatario {
        Destinatario {
            indirizzo: i.into(),
            lingua: l.map(Into::into),
        }
    }
    fn allarme(yaml: &str) -> hmi_core::AlarmDef {
        serde_yaml::from_str(&format!("id: a\ntag: t\n{yaml}")).unwrap()
    }

    /// Il modo email dell'allarme sceglie i destinatari, come per Telegram.
    #[test]
    fn i_destinatari_seguono_il_modo_dell_allarme() {
        let progetto = vec![d("capo@x.it", None)];
        // Senza modo e senza indirizzi propri: quelli di progetto.
        assert_eq!(destinatari_allarme(&allarme(""), &progetto), progetto);
        // Un allarme vecchio con i suoi indirizzi: solo quelli, come prima.
        let vecchio = allarme("notify_email: [turno@x.it]\n");
        assert_eq!(
            destinatari_allarme(&vecchio, &progetto),
            vec![d("turno@x.it", None)]
        );
        // Spento: nessuno.
        assert!(destinatari_allarme(&allarme("email_mode: off\n"), &progetto).is_empty());
    }

    /// Ognuno nella sua lingua; chi non ne dichiara una, quella del canale.
    #[test]
    fn un_messaggio_per_lingua_non_uno_per_indirizzo() {
        let g = per_lingua(
            &[
                d("a@x.it", None),
                d("hans@y.de", Some("de")),
                d("b@x.it", None),
                d("  ", None),
            ],
            "it",
        );
        assert_eq!(
            g.get("it").unwrap(),
            &vec!["a@x.it".to_string(), "b@x.it".to_string()]
        );
        assert_eq!(g.get("de").unwrap(), &vec!["hans@y.de".to_string()]);
        assert_eq!(g.len(), 2, "un indirizzo vuoto non è un destinatario");
    }
}

/// La catena progetto → posta dell'istanza → niente (10-11-2026).
#[cfg(test)]
mod ripiego_tests {
    use super::*;

    #[tokio::test]
    async fn il_ripiego_va_dal_progetto_al_file_a_niente() {
        let dir = tempfile::tempdir().unwrap();
        let s = crate::router::stato_di_prova(dir.path()).await;
        let del_progetto = SmtpConfig {
            host: "mail.progetto.it".into(),
            port: None,
            from: "p@progetto.it".into(),
            username: None,
            password: None,
            starttls: None,
        };

        // Né l'uno né l'altro: come sul pannello di prima.
        assert!(smtp_effettivo(&s, None).await.is_none());

        std::fs::write(
            s.config_dir.join("smtp.yaml"),
            "host: mail.acme.it\nfrom: a@acme.it\n",
        )
        .unwrap();
        // Quella del progetto viene prima…
        assert_eq!(
            smtp_effettivo(&s, Some(&del_progetto)).await.unwrap().host,
            "mail.progetto.it"
        );
        // …senza, quella che il gateway ha consegnato al container.
        assert_eq!(smtp_effettivo(&s, None).await.unwrap().host, "mail.acme.it");
        // Un progetto con il server vuoto non ha una posta sua.
        let vuota = SmtpConfig {
            host: " ".into(),
            ..del_progetto
        };
        assert_eq!(
            smtp_effettivo(&s, Some(&vuota)).await.unwrap().host,
            "mail.acme.it"
        );
    }
}

/// The return of an alarm resumed after a restart (30-11-2026, plan
/// `docs/plans/2026-11-30-allarmi-che-sopravvivono-al-riavvio.md`, point 5).
/// A resumed alarm is not broadcast, so the task must start knowing it is
/// active: otherwise its return to normal is not seen as a return, and the
/// notification does not go out.
#[cfg(test)]
mod resumed_alarm_tests {
    use super::*;
    use hmi_core::{AlarmEvent, AlarmSeverity, TabellaEventi, TagQuality, TagState, TagValue};
    use std::time::Duration;

    #[tokio::test]
    async fn the_return_of_a_resumed_alarm_is_notified() {
        let db = Arc::new(AlarmDb::new(16));
        let def: hmi_core::AlarmDef = serde_yaml::from_str(
            "id: pump\ntag: pump.power\nlevels:\n- condition: {kind: below, threshold: 0.1}\n  severity: Critical\n  message: pump OFF\n",
        )
        .unwrap();
        db.carica(vec![def], Some("/p".into())).await;
        let resumed = db
            .resume_from_journal(vec![AlarmEvent {
                alarm_id: "pump".into(),
                alarm_message: "pump OFF".into(),
                severity: AlarmSeverity::Critical,
                ts_activated_ms: 1_000,
                ts_acked_ms: Some(1_500),
                ts_normalized_ms: None,
                duration_s: None,
                acked_by: Some("op".into()),
                interrotto: false,
                suppressed: false,
                shelved: false,
            }])
            .await;
        assert_eq!(resumed.len(), 1);

        let mut tabella = TabellaEventi::default();
        tabella.rientro.telegram = true;
        let config = NotificationConfig {
            eventi: Some(tabella),
            ..Default::default()
        };
        let (tx, mut rx) = mpsc::unbounded_channel();
        let supervisor =
            NotificationSupervisor::start(db.clone(), config, Some(tx), LanguageTable::default());
        // The task subscribes and reads the active alarms when it runs.
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(rx.try_recv().is_err(), "resuming sends nothing");

        let back = TagState {
            value: TagValue::Float(5.0),
            quality: TagQuality::Good,
            timestamp_ms: 1,
        };
        db.evaluate("pump.power", &back).await;
        let msg = tokio::time::timeout(Duration::from_secs(2), rx.recv())
            .await
            .expect("the return is notified")
            .expect("the channel is open");
        assert!(msg.text.contains("pump OFF"), "{}", msg.text);
        supervisor.stop();
    }
}

/// The «suppressed by design» notification (decision 4 of 18-12-2026): when an
/// inhibition makes an active alarm return to normal, whoever received the
/// activation gets a «suppressed» message, not a «return». Before it, a
/// suppression sent nothing, and the activation stayed the last word in the
/// chat.
#[cfg(test)]
mod suppression_tests {
    use super::*;
    use hmi_core::{TabellaEventi, TagQuality, TagState, TagValue};
    use std::time::Duration;

    fn pump(extra: &str) -> hmi_core::AlarmDef {
        serde_yaml::from_str(&format!(
            "id: pump\ntag: pump.power\ninhibit_tag: pump.rest\n{extra}levels:\n- condition: {{kind: below, threshold: 0.1}}\n  severity: Critical\n  message: pump OFF\n"
        ))
        .expect("test AlarmDef")
    }

    fn good(value: TagValue) -> TagState {
        TagState {
            value,
            quality: TagQuality::Good,
            timestamp_ms: 1,
        }
    }

    fn state_of(def: hmi_core::AlarmDef, isa: IsaState, suppressed: bool) -> AlarmState {
        AlarmState {
            isa_state: isa,
            active: isa.is_active(),
            acknowledged: false,
            activated_at_ms: Some(1_700_000_000_000),
            ack_at_ms: None,
            normalized_at_ms: None,
            last_value: Some(TagValue::Float(0.0)),
            severity: def.livelli()[0].severity,
            message: def.livelli()[0].message.clone(),
            level: Some(0),
            suppressed,
            shelved: false,
            shelved_condition: None,
            last_value_good: true,
            def,
        }
    }

    /// A project whose «scatto» and «rientro» rows are on Telegram only.
    fn telegram_only(scatto: bool, rientro: bool) -> NotificationConfig {
        let mut tabella = TabellaEventi::default();
        tabella.scatto.email = false;
        tabella.scatto.telegram = scatto;
        tabella.rientro.telegram = rientro;
        NotificationConfig {
            eventi: Some(tabella),
            ..Default::default()
        }
    }

    async fn loaded(def: hmi_core::AlarmDef) -> Arc<AlarmDb> {
        let db = Arc::new(AlarmDb::new(16));
        db.carica(vec![def], Some("/p".into())).await;
        db.evaluate("pump.rest", &good(TagValue::Bool(false))).await;
        db
    }

    async fn next(
        rx: &mut mpsc::UnboundedReceiver<TelegramMessage>,
        what: &str,
    ) -> TelegramMessage {
        tokio::time::timeout(Duration::from_secs(2), rx.recv())
            .await
            .unwrap_or_else(|_| panic!("{what}: no message"))
            .expect("the channel is open")
    }

    async fn nothing(rx: &mut mpsc::UnboundedReceiver<TelegramMessage>, what: &str) {
        tokio::time::sleep(Duration::from_millis(200)).await;
        if let Ok(m) = rx.try_recv() {
            panic!("{what}: unexpected message\n{}", m.text);
        }
    }

    #[test]
    fn a_suppression_of_an_active_alarm_is_its_own_event() {
        let suppressed = state_of(pump(""), IsaState::Normal, true);
        assert_eq!(
            evento_da_notificare(&suppressed, true),
            Some(Evento::Soppressione)
        );
        // Never active (inhibited while normal, or while «returned and not
        // acknowledged»): its activation was not announced, or the return was.
        assert_eq!(evento_da_notificare(&suppressed, false), None);
        let unacked = state_of(pump(""), IsaState::NormalUnacked, true);
        assert_eq!(evento_da_notificare(&unacked, false), None);
        // The other events do not change.
        let normal = state_of(pump(""), IsaState::Normal, false);
        assert_eq!(evento_da_notificare(&normal, true), Some(Evento::Rientro));
        let active = state_of(pump(""), IsaState::ActiveUnacked, false);
        assert_eq!(
            evento_da_notificare(&active, false),
            Some(Evento::Attivazione)
        );
    }

    #[test]
    fn a_suppression_uses_the_channels_of_the_activation() {
        let mut tabella = TabellaEventi::default();
        tabella.scatto.email = false;
        tabella.scatto.telegram = true;
        tabella.rientro.email = true;
        tabella.rientro.telegram = false;
        assert_eq!(Evento::Soppressione.canali(&tabella), tabella.scatto);
        assert_eq!(Evento::Rientro.canali(&tabella), tabella.rientro);
    }

    #[test]
    fn the_text_says_suppressed_by_design_and_the_inhibit_tag() {
        let st = state_of(pump(""), IsaState::Normal, true);
        let table = LanguageTable::default();
        let it = alarm_body(&st, Evento::Soppressione, "it", &table);
        assert!(it.starts_with("⚪ SOPPRESSO PER PROGETTO"), "{it}");
        assert!(it.contains("Inibito da: pump.rest"), "{it}");
        assert!(it.contains("pump OFF"), "{it}");
        let en = alarm_body(&st, Evento::Soppressione, "en", &table);
        assert!(en.starts_with("⚪ SUPPRESSED BY DESIGN"), "{en}");
        assert!(en.contains("Inhibited by: pump.rest"), "{en}");
        let subject = alarm_subject(Evento::Soppressione, &st, "it", &table);
        assert_eq!(
            subject,
            format!(
                "[{} SUPPRESSED] pump — pump OFF",
                hmi_core::prodotto::product_name()
            )
        );
        // The line of the inhibit tag is only in a suppression.
        let active = alarm_body(&st, Evento::Attivazione, "it", &table);
        assert!(!active.contains("Inibito da"), "{active}");
    }

    /// The whole path: activation, suppression, and at the end of the
    /// inhibition a new activation, because the condition is still true.
    #[tokio::test]
    async fn whoever_got_the_activation_gets_the_suppression() {
        let db = loaded(pump("")).await;
        // «rientro» is on: the suppression must not come out as a return.
        let (tx, mut rx) = mpsc::unbounded_channel();
        let supervisor = NotificationSupervisor::start(
            db.clone(),
            telegram_only(true, true),
            Some(tx),
            LanguageTable::default(),
        );
        tokio::time::sleep(Duration::from_millis(100)).await;

        db.evaluate("pump.power", &good(TagValue::Float(0.0))).await;
        let attivo = next(&mut rx, "activation").await;
        assert!(attivo.text.contains("ALARM ACTIVE"), "{}", attivo.text);

        db.evaluate("pump.rest", &good(TagValue::Bool(true))).await;
        assert!(!db.snapshot().await[0].active, "the alarm is suppressed");
        let soppresso = next(&mut rx, "suppression").await;
        assert!(
            soppresso.text.starts_with("⚪ SUPPRESSED BY DESIGN"),
            "{}",
            soppresso.text
        );
        assert!(
            soppresso.text.contains("Inhibited by: pump.rest"),
            "{}",
            soppresso.text
        );
        assert!(!soppresso.text.contains("CLEARED"), "{}", soppresso.text);
        assert_eq!(soppresso.chat_ids, attivo.chat_ids, "the same chats");
        nothing(&mut rx, "one message per suppression").await;

        // Still inhibited: a new value of the tag sends nothing.
        db.evaluate("pump.power", &good(TagValue::Float(0.0))).await;
        nothing(&mut rx, "while inhibited").await;

        // The end of the inhibition with the condition still true: a new
        // activation, with its own message.
        db.evaluate("pump.rest", &good(TagValue::Bool(false))).await;
        let di_nuovo = next(&mut rx, "new activation").await;
        assert!(di_nuovo.text.contains("ALARM ACTIVE"), "{}", di_nuovo.text);
        supervisor.stop();
    }

    /// An alarm whose activation was never announced gets no suppression.
    #[tokio::test]
    async fn an_alarm_never_announced_gets_no_suppression() {
        let db = loaded(pump("")).await;
        let (tx, mut rx) = mpsc::unbounded_channel();
        let supervisor = NotificationSupervisor::start(
            db.clone(),
            telegram_only(true, true),
            Some(tx),
            LanguageTable::default(),
        );
        tokio::time::sleep(Duration::from_millis(100)).await;

        // Inhibited while normal: nothing to say.
        db.evaluate("pump.rest", &good(TagValue::Bool(true))).await;
        db.evaluate("pump.power", &good(TagValue::Float(0.0))).await;
        nothing(&mut rx, "inhibited while normal").await;
        supervisor.stop();
    }

    /// The filters of the activation hold for the suppression too: the
    /// «scatto» row off, or the alarm's own Telegram routing off.
    #[tokio::test]
    async fn the_filters_of_the_activation_hold() {
        for (def, config, what) in [
            (
                pump(""),
                telegram_only(false, true),
                "the «scatto» row is off on Telegram",
            ),
            (
                pump("telegram_mode: \"off\"\n"),
                telegram_only(true, true),
                "the alarm sends nothing on Telegram",
            ),
        ] {
            let db = loaded(def).await;
            let (tx, mut rx) = mpsc::unbounded_channel();
            let supervisor = NotificationSupervisor::start(
                db.clone(),
                config,
                Some(tx),
                LanguageTable::default(),
            );
            tokio::time::sleep(Duration::from_millis(100)).await;
            db.evaluate("pump.power", &good(TagValue::Float(0.0))).await;
            db.evaluate("pump.rest", &good(TagValue::Bool(true))).await;
            assert!(!db.snapshot().await[0].active, "{what}: suppressed");
            nothing(&mut rx, what).await;
            supervisor.stop();
        }
    }

    /// An alarm resumed from the history after a restart, already
    /// acknowledged: the run before announced it, so its suppression is
    /// notified, as its return would be. The inhibit cache is empty after a
    /// restart: the first value of the inhibit tag decides.
    #[tokio::test]
    async fn a_resumed_acknowledged_alarm_gets_the_suppression() {
        use hmi_core::{AlarmEvent, AlarmSeverity};
        let db = Arc::new(AlarmDb::new(16));
        db.carica(vec![pump("")], Some("/p".into())).await;
        let resumed = db
            .resume_from_journal(vec![AlarmEvent {
                alarm_id: "pump".into(),
                alarm_message: "pump OFF".into(),
                severity: AlarmSeverity::Critical,
                ts_activated_ms: 1_000,
                ts_acked_ms: Some(1_500),
                ts_normalized_ms: None,
                duration_s: None,
                acked_by: Some("op".into()),
                interrotto: false,
                suppressed: false,
                shelved: false,
            }])
            .await;
        assert_eq!(resumed.len(), 1);
        assert_eq!(db.snapshot().await[0].isa_state, IsaState::ActiveAcked);

        let (tx, mut rx) = mpsc::unbounded_channel();
        let supervisor = NotificationSupervisor::start(
            db.clone(),
            telegram_only(true, false),
            Some(tx),
            LanguageTable::default(),
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
        nothing(&mut rx, "resuming").await;

        db.evaluate("pump.rest", &good(TagValue::Bool(true))).await;
        assert!(!db.snapshot().await[0].active, "the alarm is suppressed");
        let soppresso = next(&mut rx, "suppression of a resumed alarm").await;
        assert!(
            soppresso.text.starts_with("⚪ SUPPRESSED BY DESIGN"),
            "{}",
            soppresso.text
        );
        nothing(&mut rx, "one message per suppression").await;
        supervisor.stop();
    }

    #[test]
    fn a_shelve_is_not_notified() {
        let mut shelved = state_of(pump(""), IsaState::Normal, false);
        shelved.shelved = true;
        assert_eq!(evento_da_notificare(&shelved, true), None, "no return");
        shelved.suppressed = true;
        assert_eq!(evento_da_notificare(&shelved, true), None, "no suppression");
    }

    /// The whole path of a shelve (ISA-18.2, decision 8 of 18-12-2026):
    /// activation, a silent shelve, a value while shelved, and at the
    /// unshelve a new activation, because the condition is still true.
    #[tokio::test]
    async fn a_shelve_is_silent_and_the_unshelve_notifies_a_new_activation() {
        let db = loaded(pump("")).await;
        let (tx, mut rx) = mpsc::unbounded_channel();
        let supervisor = NotificationSupervisor::start(
            db.clone(),
            telegram_only(true, true),
            Some(tx),
            LanguageTable::default(),
        );
        tokio::time::sleep(Duration::from_millis(100)).await;

        db.evaluate("pump.power", &good(TagValue::Float(0.0))).await;
        let attivo = next(&mut rx, "activation").await;
        assert!(attivo.text.contains("ALARM ACTIVE"), "{}", attivo.text);

        assert!(
            db.shelve("pump", "maintenance".into(), 0, "op".into())
                .await
        );
        assert!(!db.snapshot().await[0].active, "the alarm is shelved");
        nothing(&mut rx, "the shelve").await;
        db.evaluate("pump.power", &good(TagValue::Float(0.0))).await;
        nothing(&mut rx, "a value while shelved").await;

        assert!(db.unshelve("pump").await);
        let di_nuovo = next(&mut rx, "new activation at the unshelve").await;
        assert!(di_nuovo.text.contains("ALARM ACTIVE"), "{}", di_nuovo.text);
        nothing(&mut rx, "one message").await;

        // A shelve, the condition clears, the unshelve: nothing at all.
        assert!(
            db.shelve("pump", "maintenance".into(), 0, "op".into())
                .await
        );
        db.evaluate("pump.power", &good(TagValue::Float(5.0))).await;
        assert!(db.unshelve("pump").await);
        nothing(&mut rx, "the condition cleared while shelved").await;
        supervisor.stop();
    }
}
