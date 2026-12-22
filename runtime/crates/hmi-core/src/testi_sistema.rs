//! Il testo di sistema: le parole che il **runtime** scrive da sé dentro una
//! pagina o dentro una notifica, in una lingua che non è né quella dell'editor
//! né un contenuto d'autore.
//!
//! **È una terza categoria**, e finché non le si dà un nome si finisce per
//! trattarla come una delle altre due, sbagliando:
//!
//!   1. i **contenuti di progetto** stanno nella tabella lingue e li scrive
//!      l'autore (`resolve_msg`);
//!   2. l'**interfaccia dell'editor** sta in `editor/src/i18n/*.json` e vive
//!      nel browser;
//!   3. questo: intestazioni di colonna, «sì»/«no», «N/D», il titolo di una
//!      notifica — parole che nessun progetto contiene e che nessun editor
//!      mostra, ma che un operatore legge sul vetro o nella posta.
//!
//! **Perché sta in `hmi-core` e non nel viewer.** Fino al 18-09-2026 queste
//! parole vivevano in tre posti che non si conoscevano: il viewer LVGL (5, in
//! cinque lingue), le notifiche (8, cinque lingue) e il web (8, **due** lingue,
//! e seguivano la lingua dell'IDE invece di quella dei contenuti). Un operatore
//! tedesco leggeva «Zeit» sul pannello e «Time» nel browser. Ora la tabella è
//! **una**, `tests/fixtures/testi-sistema.json`, letta dal test di questo
//! modulo, dal test TypeScript e da una guardia statica che verifica che le due
//! implementazioni la contengano parola per parola.
//!
//! Perché una tabella in chiaro e non un file di traduzione: sono sedici parole.
//! Un meccanismo per sedici parole costa più di quanto renda.
//!
//! La lingua è quella dei **contenuti** — quella scelta col `lang_button` sul
//! pannello, `notify_lang` per una notifica — e mai quella dell'editor: usare
//! un'altra lingua vorrebbe dire una riga tradotta accanto a una no, nella
//! stessa tabella.

/// Le parole che il runtime scrive da sé. I nomi in `da_nome` sono le chiavi
/// della fixture condivisa.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Testo {
    Ora,
    Allarme,
    Confermato,
    Si,
    No,
    Messaggio,
    Severita,
    Tag,
    Valore,
    Attivato,
    Dati,
    Unita,
    Altro,
    Nd,
    AllarmeAttivo,
    EscalationNonRiconosciuta,
    // Il rientro di un allarme, per le notifiche (29-09-2026: la tabella
    // eventi × canali ha una riga «rientro», che prima non esisteva).
    AllarmeRientrato,
    /// The title of the notification sent when an inhibition suppresses an
    /// active alarm (decision 4 of 18-12-2026): «suppressed by design».
    AllarmeSoppresso,
    /// The label of the inhibit tag in that notification.
    InibitoDa,
    // La colonna «Stato» dello storico allarmi su LVGL (25-09-2026): da quando
    // la riga nasce allo scatto, una riga può essere ancora aperta.
    Stato,
    Attivo,
    DaConfermare,
    Chiuso,
    Interrotto,
    /// The row closed by a suppression by design (inhibit condition true
    /// while the alarm was active, 17-12-2026).
    Suppressed,
    /// The row closed by a shelve of the operator (ISA-18.2, 18-12-2026).
    Shelved,
    // Le frasi dell'avviso di aggiornamento sullo schermo del pannello
    // (29-09-2026): le uniche con un segnaposto — `{a}` la versione nuova,
    // `{da}` quella che gira — che si sostituisce con `testo_con`.
    AggTitolo,
    AggDa,
    AggNovita,
    AggAggiorna,
    AggPiuTardi,
    AggServeAdmin,
    /// Il pannellino d'accesso aperto da un comando rifiutato (25-10-2026).
    CmdServeAccesso,
    AggIgnora,
    AggInCorso,
    /// Dal tocco su «Aggiorna ora» alla partenza, login compreso (09-11-2026).
    AggInAvvio,
    /// La scritta della campanella e la lista vuota degli allarmi (11-11-2026):
    /// prima fisse in italiano su LVGL e nella lingua dell'IDE sul web.
    Allarmi,
    NessunAllarmeAttivo,
    /// Le scritte dei faceplate di sistema (`{{sys:…}}`, 12-11-2026).
    Velocita,
    Guasto,
    /// La fascia del viewer quando i valori a schermo sono vecchi (09-11-2026, `{n}` i secondi).
    DatiInRitardo,
    EsitoTitoloOk,
    EsitoTitoloKo,
    EsitoVersioni,
    EsitoSpiega,
    EsitoChiudi,
    // I bottoni della Finestra di avviso nel viewer web (F3, 05-11-2026).
    Annulla,
    Conferma,
    // Il trend senza dati (30-09-2026): lo scrive il motore dentro il grafico,
    // sul web e sul pannello LVGL.
    TrendNessunTag,
    TrendInAttesa,
    /// A trace whose live quality is Bad (test of the rc.29, 23-11-2026): before,
    /// a Bad tag was drawn as a valid flat line.
    TrendBadQuality,
    /// «Attuale:» nel setpoint (22-10-2026). Era in `viewer.currentValue` di
    /// `it.json`/`en.json`: **due lingue, e la lingua dell'IDE** invece di
    /// quella dei contenuti — un operatore tedesco leggeva «Current:». È lo
    /// stesso difetto che questa tabella esiste per chiudere, e serviva
    /// comunque per farla comparire sul pannello.
    SpAttuale,
    // La configurazione del servizio da aggiornare (02-10-2026, il quadlet che
    // viaggia): l'avviso sullo schermo del pannello, con `{da}` e `{a}`.
    QuadletTitolo,
    QuadletSpiega,
    // Dopo un aggiornamento: confermare, rimandare o tornare indietro
    // (03-10-2026). `{da}` è la versione di prima, `{a}` quella che gira.
    ConfTitolo,
    ConfSpiega,
    ConfDati,
    ConfPulisci,
    ConfDopoRiavvio,
    ConfRitorna,
    ConfRitornaSicuro,
    ConfAnnulla,
    ConfAccedi,
    ConfUtente,
    ConfPassword,
    // Le attese del login sul pannello (09-11-2026, come il web): dopo 10 s
    // senza risposta, e a 60 s, quando si rinuncia.
    AccessoLento,
    AccessoSenzaRisposta,
    /// Il viewer partito mentre il runtime non risponde (10-11-2026).
    PannelloInRiavvio,
    // The password change on the LVGL panel (18-11-2026, decision D17 of the
    // CRA sessions): the web viewer has its own page, in the IDE's languages.
    PasswordChangeTitle,
    PasswordNew,
    PasswordRepeat,
    PasswordChange,
    PasswordLater,
    PasswordMismatch,
    PasswordTooShort,
    PasswordFactory,
    PasswordSessionLost,
    // The numeric keypad of the setpoint (19-11-2026): it was `keypad.*` of the IDE, two languages and the
    // IDE's language, and the LVGL panel needs it too. `{min}`, `{max}` are the limits.
    KeypadInvalid,
    KeypadBelowMin,
    KeypadAboveMax,
    // The role of who is signed in, for `{{user.role}}` (22-11-2026).
    RoleViewer,
    RoleOperator,
    RoleSupervisor,
    RoleAdmin,
    // The time-weighted mean under the value of a `kpi_tile` (29-11-2026, `show_mean`).
    KpiMean,
    // The object «Energy» (`energy_view`, 06-12-2026).
    EnergyDay,
    EnergyMonth,
    EnergyYear,
    EnergyToday,
    EnergyConsumption,
    EnergyImport,
    EnergyExport,
    EnergyProduction,
    EnergySelfConsumption,
    EnergySelfSufficiency,
    EnergyUnattributed,
    EnergyGrid,
    EnergyStorage,
    EnergyHouse,
    EnergyPrevious,
    EnergyNone,
    EnergyCharge,
    EnergyDischarge,
    /// «Back» of a page navigator that goes down the tree (`nav_source:
    /// drill`, 13-12-2026).
    NavBack,
}

/// Tutte le voci, per i test che devono iterarle senza ripetere l'elenco a
/// mano — che è come si dimentica l'ultima aggiunta.
pub const TUTTI: &[Testo] = &[
    Testo::Ora,
    Testo::Allarme,
    Testo::Confermato,
    Testo::Si,
    Testo::No,
    Testo::Messaggio,
    Testo::Severita,
    Testo::Tag,
    Testo::Valore,
    Testo::Attivato,
    Testo::Dati,
    Testo::Unita,
    Testo::Altro,
    Testo::Nd,
    Testo::AllarmeAttivo,
    Testo::EscalationNonRiconosciuta,
    Testo::AllarmeRientrato,
    Testo::AllarmeSoppresso,
    Testo::InibitoDa,
    Testo::Stato,
    Testo::Attivo,
    Testo::DaConfermare,
    Testo::Chiuso,
    Testo::Interrotto,
    Testo::Suppressed,
    Testo::Shelved,
    Testo::AggTitolo,
    Testo::AggDa,
    Testo::AggNovita,
    Testo::AggAggiorna,
    Testo::AggPiuTardi,
    Testo::AggServeAdmin,
    Testo::CmdServeAccesso,
    Testo::AggIgnora,
    Testo::AggInCorso,
    Testo::AggInAvvio,
    Testo::Allarmi,
    Testo::NessunAllarmeAttivo,
    Testo::Velocita,
    Testo::Guasto,
    Testo::DatiInRitardo,
    Testo::EsitoTitoloOk,
    Testo::EsitoTitoloKo,
    Testo::EsitoVersioni,
    Testo::EsitoSpiega,
    Testo::EsitoChiudi,
    Testo::Annulla,
    Testo::Conferma,
    Testo::TrendNessunTag,
    Testo::TrendInAttesa,
    Testo::TrendBadQuality,
    Testo::SpAttuale,
    Testo::QuadletTitolo,
    Testo::QuadletSpiega,
    Testo::ConfTitolo,
    Testo::ConfSpiega,
    Testo::ConfDati,
    Testo::ConfPulisci,
    Testo::ConfDopoRiavvio,
    Testo::ConfRitorna,
    Testo::ConfRitornaSicuro,
    Testo::ConfAnnulla,
    Testo::ConfAccedi,
    Testo::ConfUtente,
    Testo::ConfPassword,
    Testo::AccessoLento,
    Testo::AccessoSenzaRisposta,
    Testo::PannelloInRiavvio,
    Testo::PasswordChangeTitle,
    Testo::PasswordNew,
    Testo::PasswordRepeat,
    Testo::PasswordChange,
    Testo::PasswordLater,
    Testo::PasswordMismatch,
    Testo::PasswordTooShort,
    Testo::PasswordFactory,
    Testo::PasswordSessionLost,
    Testo::KeypadInvalid,
    Testo::KeypadBelowMin,
    Testo::KeypadAboveMax,
    Testo::RoleViewer,
    Testo::RoleOperator,
    Testo::RoleSupervisor,
    Testo::RoleAdmin,
    Testo::KpiMean,
    Testo::EnergyDay,
    Testo::EnergyMonth,
    Testo::EnergyYear,
    Testo::EnergyToday,
    Testo::EnergyConsumption,
    Testo::EnergyImport,
    Testo::EnergyExport,
    Testo::EnergyProduction,
    Testo::EnergySelfConsumption,
    Testo::EnergySelfSufficiency,
    Testo::EnergyUnattributed,
    Testo::EnergyGrid,
    Testo::EnergyStorage,
    Testo::EnergyHouse,
    Testo::EnergyPrevious,
    Testo::EnergyNone,
    Testo::EnergyCharge,
    Testo::EnergyDischarge,
    Testo::NavBack,
];

/// Dal nome nella fixture alla voce. `None` = la fixture ha una voce che
/// questo modulo non conosce: il test lo dice, e la si aggiunge qui.
pub fn da_nome(nome: &str) -> Option<Testo> {
    Some(match nome {
        "ora" => Testo::Ora,
        "allarme" => Testo::Allarme,
        "confermato" => Testo::Confermato,
        "si" => Testo::Si,
        "no" => Testo::No,
        "messaggio" => Testo::Messaggio,
        "severita" => Testo::Severita,
        "tag" => Testo::Tag,
        "valore" => Testo::Valore,
        "attivato" => Testo::Attivato,
        "dati" => Testo::Dati,
        "unita" => Testo::Unita,
        "altro" => Testo::Altro,
        "nd" => Testo::Nd,
        "allarme_attivo" => Testo::AllarmeAttivo,
        "escalation_non_riconosciuta" => Testo::EscalationNonRiconosciuta,
        "allarme_rientrato" => Testo::AllarmeRientrato,
        "allarme_soppresso" => Testo::AllarmeSoppresso,
        "inibito_da" => Testo::InibitoDa,
        "stato" => Testo::Stato,
        "attivo" => Testo::Attivo,
        "da_confermare" => Testo::DaConfermare,
        "chiuso" => Testo::Chiuso,
        "interrotto" => Testo::Interrotto,
        "suppressed" => Testo::Suppressed,
        "shelved" => Testo::Shelved,
        "agg_titolo" => Testo::AggTitolo,
        "agg_da" => Testo::AggDa,
        "agg_novita" => Testo::AggNovita,
        "agg_aggiorna" => Testo::AggAggiorna,
        "agg_piu_tardi" => Testo::AggPiuTardi,
        "agg_serve_admin" => Testo::AggServeAdmin,
        "cmd_serve_accesso" => Testo::CmdServeAccesso,
        "agg_ignora" => Testo::AggIgnora,
        "agg_in_corso" => Testo::AggInCorso,
        "agg_in_avvio" => Testo::AggInAvvio,
        "allarmi" => Testo::Allarmi,
        "nessun_allarme_attivo" => Testo::NessunAllarmeAttivo,
        "velocita" => Testo::Velocita,
        "guasto" => Testo::Guasto,
        "dati_in_ritardo" => Testo::DatiInRitardo,
        "esito_titolo_ok" => Testo::EsitoTitoloOk,
        "esito_titolo_ko" => Testo::EsitoTitoloKo,
        "esito_versioni" => Testo::EsitoVersioni,
        "esito_spiega" => Testo::EsitoSpiega,
        "esito_chiudi" => Testo::EsitoChiudi,
        "annulla" => Testo::Annulla,
        "conferma" => Testo::Conferma,
        "trend_nessun_tag" => Testo::TrendNessunTag,
        "trend_in_attesa" => Testo::TrendInAttesa,
        "trend_bad_quality" => Testo::TrendBadQuality,
        "sp_attuale" => Testo::SpAttuale,
        "quadlet_titolo" => Testo::QuadletTitolo,
        "quadlet_spiega" => Testo::QuadletSpiega,
        "conf_titolo" => Testo::ConfTitolo,
        "conf_spiega" => Testo::ConfSpiega,
        "conf_dati" => Testo::ConfDati,
        "conf_pulisci" => Testo::ConfPulisci,
        "conf_dopo_riavvio" => Testo::ConfDopoRiavvio,
        "conf_ritorna" => Testo::ConfRitorna,
        "conf_ritorna_sicuro" => Testo::ConfRitornaSicuro,
        "conf_annulla" => Testo::ConfAnnulla,
        "conf_accedi" => Testo::ConfAccedi,
        "conf_utente" => Testo::ConfUtente,
        "conf_password" => Testo::ConfPassword,
        "accesso_lento" => Testo::AccessoLento,
        "accesso_senza_risposta" => Testo::AccessoSenzaRisposta,
        "pannello_in_riavvio" => Testo::PannelloInRiavvio,
        "password_change_title" => Testo::PasswordChangeTitle,
        "password_new" => Testo::PasswordNew,
        "password_repeat" => Testo::PasswordRepeat,
        "password_change" => Testo::PasswordChange,
        "password_later" => Testo::PasswordLater,
        "password_mismatch" => Testo::PasswordMismatch,
        "password_too_short" => Testo::PasswordTooShort,
        "password_factory" => Testo::PasswordFactory,
        "password_session_lost" => Testo::PasswordSessionLost,
        "keypad_invalid" => Testo::KeypadInvalid,
        "keypad_below_min" => Testo::KeypadBelowMin,
        "keypad_above_max" => Testo::KeypadAboveMax,
        "role_viewer" => Testo::RoleViewer,
        "role_operator" => Testo::RoleOperator,
        "role_supervisor" => Testo::RoleSupervisor,
        "role_admin" => Testo::RoleAdmin,
        "kpi_mean" => Testo::KpiMean,
        "energy_day" => Testo::EnergyDay,
        "energy_month" => Testo::EnergyMonth,
        "energy_year" => Testo::EnergyYear,
        "energy_today" => Testo::EnergyToday,
        "energy_consumption" => Testo::EnergyConsumption,
        "energy_import" => Testo::EnergyImport,
        "energy_export" => Testo::EnergyExport,
        "energy_production" => Testo::EnergyProduction,
        "energy_self_consumption" => Testo::EnergySelfConsumption,
        "energy_self_sufficiency" => Testo::EnergySelfSufficiency,
        "energy_unattributed" => Testo::EnergyUnattributed,
        "energy_grid" => Testo::EnergyGrid,
        "energy_storage" => Testo::EnergyStorage,
        "energy_house" => Testo::EnergyHouse,
        "energy_previous" => Testo::EnergyPrevious,
        "energy_none" => Testo::EnergyNone,
        "energy_charge" => Testo::EnergyCharge,
        "energy_discharge" => Testo::EnergyDischarge,
        "nav_back" => Testo::NavBack,
        _ => return None,
    })
}

/// Le lingue non elencate ripiegano sull'**inglese**, non sull'italiano:
/// l'italiano era italiano solo perché lo era chi ha scritto il codice.
pub fn testo(t: Testo, lingua: &str) -> &'static str {
    use Testo::*;
    match (t, lingua) {
        (Ora, "it") => "Ora",
        (Ora, "de") => "Zeit",
        (Ora, "fr") => "Heure",
        (Ora, "es") => "Hora",
        (Ora, _) => "Time",

        (Allarme, "it") => "Allarme",
        (Allarme, "de") => "Alarm",
        (Allarme, "fr") => "Alarme",
        (Allarme, "es") => "Alarma",
        (Allarme, _) => "Alarm",

        // Abbreviato in tutte le lingue: è l'intestazione di una colonna
        // stretta, e una parola intera la farebbe tagliare — sul vetro si
        // leggerebbe «Confer…».
        (Confermato, "it") => "Conf.",
        (Confermato, "de") => "Best.",
        (Confermato, "fr") => "Acq.",
        (Confermato, "es") => "Conf.",
        (Confermato, _) => "Ack",

        (Si, "it") => "sì",
        (Si, "de") => "ja",
        (Si, "fr") => "oui",
        (Si, "es") => "sí",
        (Si, _) => "yes",

        (No, "it") => "no",
        (No, "de") => "nein",
        (No, "fr") => "non",
        (No, "es") => "no",
        (No, _) => "no",

        (Messaggio, "it") => "Messaggio",
        (Messaggio, "de") => "Meldung",
        (Messaggio, "fr") => "Message",
        (Messaggio, "es") => "Mensaje",
        (Messaggio, _) => "Message",

        (Severita, "it") => "Severità",
        (Severita, "de") => "Schweregrad",
        (Severita, "fr") => "Gravité",
        (Severita, "es") => "Severidad",
        (Severita, _) => "Severity",

        (Tag, _) => "Tag",

        (Valore, "it") => "Valore",
        (Valore, "de") => "Wert",
        (Valore, "fr") => "Valeur",
        (Valore, "es") => "Valor",
        (Valore, _) => "Value",

        (Attivato, "it") => "Attivato",
        (Attivato, "de") => "Ausgelöst",
        (Attivato, "fr") => "Déclenché",
        (Attivato, "es") => "Activado",
        (Attivato, _) => "Triggered",

        (Dati, "it") => "Dati",
        (Dati, "de") => "Daten",
        (Dati, "fr") => "Données",
        (Dati, "es") => "Datos",
        (Dati, _) => "Data",

        (Unita, "it") => "U.M.",
        (Unita, "de") => "Einh.",
        (Unita, "fr") => "Unité",
        (Unita, "es") => "Unidad",
        (Unita, _) => "Unit",

        (Altro, "it") => "altro",
        (Altro, "de") => "andere",
        (Altro, "fr") => "autres",
        (Altro, "es") => "otros",
        (Altro, _) => "other",

        (Nd, "it") => "N/D",
        (Nd, "de") => "k. A.",
        (Nd, "fr") => "N/D",
        (Nd, "es") => "N/D",
        (Nd, _) => "N/A",

        (AllarmeAttivo, "it") => "🔴 ALLARME ATTIVO",
        (AllarmeAttivo, "de") => "🔴 ALARM AKTIV",
        (AllarmeAttivo, "fr") => "🔴 ALARME ACTIVE",
        (AllarmeAttivo, "es") => "🔴 ALARMA ACTIVA",
        (AllarmeAttivo, _) => "🔴 ALARM ACTIVE",

        (EscalationNonRiconosciuta, "it") => "⏫ ESCALATION: allarme non riconosciuto",
        (EscalationNonRiconosciuta, "de") => "⏫ ESKALATION: Alarm nicht quittiert",
        (EscalationNonRiconosciuta, "fr") => "⏫ ESCALADE : alarme non acquittée",
        (EscalationNonRiconosciuta, "es") => "⏫ ESCALADO: alarma no reconocida",
        (EscalationNonRiconosciuta, _) => "⏫ ESCALATION: alarm not acknowledged",
        (AllarmeRientrato, "it") => "🟢 RIENTRATO: allarme tornato normale",
        (AllarmeRientrato, "de") => "🟢 ZURÜCKGEKEHRT: Alarm wieder normal",
        (AllarmeRientrato, "fr") => "🟢 RETOUR : alarme revenue à la normale",
        (AllarmeRientrato, "es") => "🟢 NORMALIZADA: alarma de vuelta a la normalidad",
        (AllarmeRientrato, _) => "🟢 CLEARED: alarm back to normal",
        (AllarmeSoppresso, "it") => "⚪ SOPPRESSO PER PROGETTO: allarme inibito",
        (AllarmeSoppresso, "de") => "⚪ UNTERDRÜCKT: Alarm gesperrt",
        (AllarmeSoppresso, "fr") => "⚪ SUPPRIMÉE : alarme inhibée",
        (AllarmeSoppresso, "es") => "⚪ SUPRIMIDA: alarma inhibida",
        (AllarmeSoppresso, _) => "⚪ SUPPRESSED BY DESIGN: alarm inhibited",
        (InibitoDa, "it") => "Inibito da",
        (InibitoDa, "de") => "Gesperrt durch",
        (InibitoDa, "fr") => "Inhibée par",
        (InibitoDa, "es") => "Inhibida por",
        (InibitoDa, _) => "Inhibited by",
        (Stato, "it") => "Stato",
        (Stato, "de") => "Status",
        (Stato, "fr") => "État",
        (Stato, "es") => "Estado",
        (Stato, _) => "State",
        (Attivo, "it") => "Attivo",
        (Attivo, "de") => "Aktiv",
        (Attivo, "fr") => "Actif",
        (Attivo, "es") => "Activo",
        (Attivo, _) => "Active",
        (DaConfermare, "it") => "Da conf.",
        (DaConfermare, "de") => "Offen",
        (DaConfermare, "fr") => "À acq.",
        (DaConfermare, "es") => "Por conf.",
        (DaConfermare, _) => "To ack",
        (Chiuso, "it") => "Chiuso",
        (Chiuso, "de") => "Beendet",
        (Chiuso, "fr") => "Clos",
        (Chiuso, "es") => "Cerrado",
        (Chiuso, _) => "Closed",
        (Interrotto, "it") => "Interr.",
        (Interrotto, "de") => "Abgebr.",
        (Interrotto, "fr") => "Interr.",
        (Interrotto, "es") => "Interr.",
        (Interrotto, _) => "Interr.",
        (Suppressed, "it") => "Soppr.",
        (Suppressed, "de") => "Unterdr.",
        (Suppressed, "fr") => "Suppr.",
        (Suppressed, "es") => "Supr.",
        (Suppressed, _) => "Suppr.",
        (Shelved, "it") => "Silenz.",
        (Shelved, "de") => "Zurückg.",
        (Shelved, "fr") => "Masqué",
        (Shelved, "es") => "Silenc.",
        (Shelved, _) => "Shelved",

        (AggTitolo, "it") => "Versione {a} disponibile",
        (AggTitolo, "de") => "Version {a} verfügbar",
        (AggTitolo, "fr") => "Version {a} disponible",
        (AggTitolo, "es") => "Versión {a} disponible",
        (AggTitolo, _) => "Version {a} available",

        (AggDa, "it") => "Questo pannello gira la {da}.",
        (AggDa, "de") => "Dieses Panel läuft mit {da}.",
        (AggDa, "fr") => "Ce panneau exécute la {da}.",
        (AggDa, "es") => "Este panel ejecuta la {da}.",
        (AggDa, _) => "This panel runs {da}.",

        (AggNovita, "it") => "Novità",
        (AggNovita, "de") => "Neuerungen",
        (AggNovita, "fr") => "Nouveautés",
        (AggNovita, "es") => "Novedades",
        (AggNovita, _) => "What's new",

        (AggAggiorna, "it") => "Aggiorna ora",
        (AggAggiorna, "de") => "Jetzt aktualisieren",
        (AggAggiorna, "fr") => "Mettre à jour",
        (AggAggiorna, "es") => "Actualizar ahora",
        (AggAggiorna, _) => "Update now",

        (AggPiuTardi, "it") => "Più tardi",
        (AggPiuTardi, "de") => "Später",
        (AggPiuTardi, "fr") => "Plus tard",
        (AggPiuTardi, "es") => "Más tarde",
        (AggPiuTardi, _) => "Later",
        (AggServeAdmin, "it") => "Per aggiornare serve un amministratore del pannello.",
        (AggServeAdmin, "de") => "Zum Aktualisieren wird ein Administrator des Panels benötigt.",
        (AggServeAdmin, "fr") => "La mise à jour nécessite un administrateur du panneau.",
        (AggServeAdmin, "es") => "Para actualizar se necesita un administrador del panel.",
        (AggServeAdmin, _) => "Updating needs a panel administrator.",
        (CmdServeAccesso, "it") => "Per questo comando serve accedere con un utente autorizzato.",
        (CmdServeAccesso, "de") => "Für diesen Befehl ist eine Anmeldung mit einem berechtigten Benutzer erforderlich.",
        (CmdServeAccesso, "fr") => "Cette commande nécessite une connexion avec un utilisateur autorisé.",
        (CmdServeAccesso, "es") => "Para este comando hay que acceder con un usuario autorizado.",
        (CmdServeAccesso, _) => "This command needs a login with an authorized user.",

        (AggIgnora, "it") => "Ignora questa versione",
        (AggIgnora, "de") => "Diese Version überspringen",
        (AggIgnora, "fr") => "Ignorer cette version",
        (AggIgnora, "es") => "Omitir esta versión",
        (AggIgnora, _) => "Skip this version",

        (AggInCorso, "it") => "Aggiornamento avviato…",
        (AggInCorso, "de") => "Aktualisierung gestartet…",
        (AggInCorso, "fr") => "Mise à jour lancée…",
        (AggInCorso, "es") => "Actualización iniciada…",
        (AggInCorso, _) => "Update started…",

        (AggInAvvio, "it") => "Aggiornamento in avvio…",
        (AggInAvvio, "de") => "Aktualisierung wird gestartet…",
        (AggInAvvio, "fr") => "Démarrage de la mise à jour…",
        (AggInAvvio, "es") => "Iniciando la actualización…",
        (AggInAvvio, _) => "Starting the update…",
        (Allarmi, "it") => "Allarmi",
        (Allarmi, "de") => "Alarme",
        (Allarmi, "fr") => "Alarmes",
        (Allarmi, "es") => "Alarmas",
        (Allarmi, _) => "Alarms",
        (NessunAllarmeAttivo, "it") => "Nessun allarme attivo",
        (NessunAllarmeAttivo, "de") => "Keine aktiven Alarme",
        (NessunAllarmeAttivo, "fr") => "Aucune alarme active",
        (NessunAllarmeAttivo, "es") => "Ninguna alarma activa",
        (NessunAllarmeAttivo, _) => "No active alarms",
        (Velocita, "it") => "Velocità",
        (Velocita, "de") => "Drehzahl",
        (Velocita, "fr") => "Vitesse",
        (Velocita, "es") => "Velocidad",
        (Velocita, _) => "Speed",
        (Guasto, "it") => "Guasto",
        (Guasto, "de") => "Störung",
        (Guasto, "fr") => "Défaut",
        (Guasto, "es") => "Avería",
        (Guasto, _) => "Fault",

        (DatiInRitardo, "it") => "Dati in ritardo di {n} s",
        (DatiInRitardo, "de") => "Daten um {n} s verzögert",
        (DatiInRitardo, "fr") => "Données en retard de {n} s",
        (DatiInRitardo, "es") => "Datos con {n} s de retraso",
        (DatiInRitardo, _) => "Data delayed by {n} s",

        (EsitoTitoloOk, "it") => "Aggiornamento completato",
        (EsitoTitoloOk, "de") => "Aktualisierung abgeschlossen",
        (EsitoTitoloOk, "fr") => "Mise à jour terminée",
        (EsitoTitoloOk, "es") => "Actualización completada",
        (EsitoTitoloOk, _) => "Update completed",

        (EsitoTitoloKo, "it") => "Aggiornamento non riuscito",
        (EsitoTitoloKo, "de") => "Aktualisierung fehlgeschlagen",
        (EsitoTitoloKo, "fr") => "Échec de la mise à jour",
        (EsitoTitoloKo, "es") => "Error en la actualización",
        (EsitoTitoloKo, _) => "Update failed",

        (EsitoVersioni, "it") => "Il pannello è passato dalla {da} alla {a}.",
        (EsitoVersioni, "de") => "Das Panel ist von {da} auf {a} gewechselt.",
        (EsitoVersioni, "fr") => "Le panneau est passé de la {da} à la {a}.",
        (EsitoVersioni, "es") => "El panel ha pasado de la {da} a la {a}.",
        (EsitoVersioni, _) => "The panel went from {da} to {a}.",

        (EsitoSpiega, "it") => "Il pannello ha provato a passare alla {a}: la versione nuova non è partita bene, ed è tornato da solo alla {da}. Non c'è niente da fare qui: se ne occupa chi gestisce il pannello.",
        (EsitoSpiega, "de") => "Das Panel hat versucht, auf {a} zu wechseln: die neue Version ist nicht richtig gestartet, und es ist von selbst auf {da} zurückgekehrt. Hier ist nichts zu tun: darum kümmert sich, wer das Panel verwaltet.",
        (EsitoSpiega, "fr") => "Le panneau a tenté de passer à la {a} : la nouvelle version n'a pas démarré correctement, et il est revenu tout seul à la {da}. Rien à faire ici : la personne qui gère le panneau s'en occupe.",
        (EsitoSpiega, "es") => "El panel intentó pasar a la {a}: la versión nueva no arrancó bien, y volvió solo a la {da}. Aquí no hay nada que hacer: se encarga quien gestiona el panel.",
        (EsitoSpiega, _) => "The panel tried to move to {a}: the new version did not start properly, and it went back to {da} by itself. Nothing to do here: whoever manages the panel will take care of it.",

        (EsitoChiudi, "it") => "Chiudi",
        (EsitoChiudi, "de") => "Schließen",
        (EsitoChiudi, "fr") => "Fermer",
        (EsitoChiudi, "es") => "Cerrar",
        (EsitoChiudi, _) => "Close",
        (Annulla, "it") => "Annulla",
        (Annulla, "de") => "Abbrechen",
        (Annulla, "fr") => "Annuler",
        (Annulla, "es") => "Cancelar",
        (Annulla, _) => "Cancel",
        (Conferma, "it") => "Conferma",
        (Conferma, "de") => "Bestätigen",
        (Conferma, "fr") => "Confirmer",
        (Conferma, "es") => "Confirmar",
        (Conferma, _) => "Confirm",

        (TrendNessunTag, "it") => "Tag non configurato",
        (TrendNessunTag, "de") => "Kein Tag konfiguriert",
        (TrendNessunTag, "fr") => "Aucun tag configuré",
        (TrendNessunTag, "es") => "Tag no configurado",
        (TrendNessunTag, _) => "No tag configured",

        (SpAttuale, "it") => "Attuale:",
        (SpAttuale, "de") => "Aktuell:",
        (SpAttuale, "fr") => "Actuel :",
        (SpAttuale, "es") => "Actual:",
        (SpAttuale, _) => "Current:",

        (TrendInAttesa, "it") => "In attesa di campioni…",
        (TrendInAttesa, "de") => "Warte auf Messwerte…",
        (TrendInAttesa, "fr") => "En attente d'échantillons…",
        (TrendInAttesa, "es") => "Esperando muestras…",
        (TrendInAttesa, _) => "Waiting for samples…",

        (TrendBadQuality, "it") => "Dato non valido",
        (TrendBadQuality, "de") => "Ungültige Daten",
        (TrendBadQuality, "fr") => "Donnée non valide",
        (TrendBadQuality, "es") => "Dato no válido",
        (TrendBadQuality, _) => "Invalid data",

        (QuadletTitolo, "it") => "Configurazione del servizio da aggiornare",
        (QuadletTitolo, "de") => "Dienstkonfiguration aktualisieren",
        (QuadletTitolo, "fr") => "Configuration du service à mettre à jour",
        (QuadletTitolo, "es") => "Configuración del servicio por actualizar",
        (QuadletTitolo, _) => "Service configuration needs updating",

        (QuadletSpiega, "it") => "Il pannello ha la configurazione {da}, questa versione vuole la {a}. Aggiornandola il pannello si riavvia.",
        (QuadletSpiega, "de") => "Das Panel hat die Konfiguration {da}, diese Version erwartet {a}. Beim Aktualisieren startet das Panel neu.",
        (QuadletSpiega, "fr") => "Le panneau a la configuration {da}, cette version attend la {a}. La mise à jour redémarre le panneau.",
        (QuadletSpiega, "es") => "El panel tiene la configuración {da}, esta versión espera la {a}. Al actualizarla, el panel se reinicia.",
        (QuadletSpiega, _) => "The panel has configuration {da}, this version expects {a}. Updating it restarts the panel.",

        (ConfTitolo, "it") => "Confermare l'aggiornamento?",
        (ConfTitolo, "de") => "Aktualisierung bestätigen?",
        (ConfTitolo, "fr") => "Confirmer la mise à jour ?",
        (ConfTitolo, "es") => "¿Confirmar la actualización?",
        (ConfTitolo, _) => "Confirm the update?",

        (ConfSpiega, "it") => "Il pannello ora gira con la {a}. Finché non confermi, la {da} resta sul pannello e ci si può tornare.",
        (ConfSpiega, "de") => "Das Panel läuft jetzt mit {a}. Bis zur Bestätigung bleibt {da} auf dem Panel und man kann zurückkehren.",
        (ConfSpiega, "fr") => "Le panneau tourne maintenant avec la {a}. Tant que vous ne confirmez pas, la {da} reste sur le panneau et on peut y revenir.",
        (ConfSpiega, "es") => "El panel funciona ahora con la {a}. Hasta que confirmes, la {da} sigue en el panel y se puede volver a ella.",
        (ConfSpiega, _) => "The panel now runs {a}. Until you confirm, {da} stays on the panel and you can go back to it.",

        (ConfDati, "it") => "Tornando indietro si riprendono anche i dati di prima dell'aggiornamento: quelli scritti dopo si perdono.",
        (ConfDati, "de") => "Beim Zurückkehren werden auch die Daten von vor der Aktualisierung wiederhergestellt: später geschriebene gehen verloren.",
        (ConfDati, "fr") => "En revenant, les données d'avant la mise à jour sont aussi restaurées : celles écrites après sont perdues.",
        (ConfDati, "es") => "Al volver también se recuperan los datos de antes de la actualización: los escritos después se pierden.",
        (ConfDati, _) => "Going back also restores the data from before the update: anything written since is lost.",

        (ConfPulisci, "it") => "Conferma e pulisci",
        (ConfPulisci, "de") => "Bestätigen und aufräumen",
        (ConfPulisci, "fr") => "Confirmer et nettoyer",
        (ConfPulisci, "es") => "Confirmar y limpiar",
        (ConfPulisci, _) => "Confirm and clean up",

        (ConfDopoRiavvio, "it") => "Conferma dopo il riavvio",
        (ConfDopoRiavvio, "de") => "Nach dem Neustart bestätigen",
        (ConfDopoRiavvio, "fr") => "Confirmer après le redémarrage",
        (ConfDopoRiavvio, "es") => "Confirmar tras el reinicio",
        (ConfDopoRiavvio, _) => "Confirm after restart",

        (ConfRitorna, "it") => "Torna alla {da}",
        (ConfRitorna, "de") => "Zurück zu {da}",
        (ConfRitorna, "fr") => "Revenir à la {da}",
        (ConfRitorna, "es") => "Volver a la {da}",
        (ConfRitorna, _) => "Go back to {da}",

        (ConfRitornaSicuro, "it") => "Tornare davvero alla {da}? Il pannello si riavvia.",
        (ConfRitornaSicuro, "de") => "Wirklich zu {da} zurückkehren? Das Panel startet neu.",
        (ConfRitornaSicuro, "fr") => "Revenir vraiment à la {da} ? Le panneau redémarre.",
        (ConfRitornaSicuro, "es") => "¿Volver realmente a la {da}? El panel se reinicia.",
        (ConfRitornaSicuro, _) => "Really go back to {da}? The panel restarts.",

        (ConfAnnulla, "it") => "Annulla",
        (ConfAnnulla, "de") => "Abbrechen",
        (ConfAnnulla, "fr") => "Annuler",
        (ConfAnnulla, "es") => "Cancelar",
        (ConfAnnulla, _) => "Cancel",
        (ConfAccedi, "it") => "Accedi",
        (ConfAccedi, "de") => "Anmelden",
        (ConfAccedi, "fr") => "Se connecter",
        (ConfAccedi, "es") => "Acceder",
        (ConfAccedi, _) => "Log in",
        (ConfUtente, "it") => "Utente",
        (ConfUtente, "de") => "Benutzer",
        (ConfUtente, "fr") => "Utilisateur",
        (ConfUtente, "es") => "Usuario",
        (ConfUtente, _) => "User",
        (ConfPassword, "it") => "Password",
        (ConfPassword, "de") => "Passwort",
        (ConfPassword, "fr") => "Mot de passe",
        (ConfPassword, "es") => "Contraseña",
        (ConfPassword, _) => "Password",
        (AccessoLento, "it") => "Il pannello risponde lentamente…",
        (AccessoLento, "de") => "Das Panel antwortet langsam…",
        (AccessoLento, "fr") => "Le panneau répond lentement…",
        (AccessoLento, "es") => "El panel responde lentamente…",
        (AccessoLento, _) => "The panel is responding slowly…",
        (AccessoSenzaRisposta, "it") => "Nessuna risposta, riprova",
        (AccessoSenzaRisposta, "de") => "Keine Antwort, bitte erneut versuchen",
        (AccessoSenzaRisposta, "fr") => "Pas de réponse, réessayez",
        (AccessoSenzaRisposta, "es") => "Sin respuesta, inténtalo de nuevo",
        (AccessoSenzaRisposta, _) => "No response, try again",

        (PannelloInRiavvio, "it") => "Il pannello si sta riavviando, riprovo…",
        (PannelloInRiavvio, "de") => "Das Panel startet neu, neuer Versuch…",
        (PannelloInRiavvio, "fr") => "Le panneau redémarre, nouvelle tentative…",
        (PannelloInRiavvio, "es") => "El panel se está reiniciando, reintentando…",
        (PannelloInRiavvio, _) => "The panel is restarting, retrying…",
        (PasswordChangeTitle, "it") => "Cambia la password per continuare",
        (PasswordChangeTitle, "de") => "Ändern Sie das Passwort, um fortzufahren",
        (PasswordChangeTitle, "fr") => "Changez le mot de passe pour continuer",
        (PasswordChangeTitle, "es") => "Cambia la contraseña para continuar",
        (PasswordChangeTitle, _) => "Change your password to continue",
        (PasswordNew, "it") => "Nuova password",
        (PasswordNew, "de") => "Neues Passwort",
        (PasswordNew, "fr") => "Nouveau mot de passe",
        (PasswordNew, "es") => "Nueva contraseña",
        (PasswordNew, _) => "New password",
        (PasswordRepeat, "it") => "Ripeti la password",
        (PasswordRepeat, "de") => "Passwort wiederholen",
        (PasswordRepeat, "fr") => "Répétez le mot de passe",
        (PasswordRepeat, "es") => "Repite la contraseña",
        (PasswordRepeat, _) => "Repeat the password",
        (PasswordChange, "it") => "Cambia",
        (PasswordChange, "de") => "Ändern",
        (PasswordChange, "fr") => "Changer",
        (PasswordChange, "es") => "Cambiar",
        (PasswordChange, _) => "Change",
        (PasswordLater, "it") => "Più tardi",
        (PasswordLater, "de") => "Später",
        (PasswordLater, "fr") => "Plus tard",
        (PasswordLater, "es") => "Más tarde",
        (PasswordLater, _) => "Later",
        (PasswordMismatch, "it") => "Le due password non coincidono",
        (PasswordMismatch, "de") => "Die beiden Passwörter stimmen nicht überein",
        (PasswordMismatch, "fr") => "Les deux mots de passe ne correspondent pas",
        (PasswordMismatch, "es") => "Las dos contraseñas no coinciden",
        (PasswordMismatch, _) => "The two passwords do not match",
        (PasswordTooShort, "it") => "La password deve avere almeno 4 caratteri",
        (PasswordTooShort, "de") => "Das Passwort muss mindestens 4 Zeichen haben",
        (PasswordTooShort, "fr") => "Le mot de passe doit avoir au moins 4 caractères",
        (PasswordTooShort, "es") => "La contraseña debe tener al menos 4 caracteres",
        (PasswordTooShort, _) => "The password must have at least 4 characters",
        (PasswordFactory, "it") => "La password di fabbrica va cambiata adesso",
        (PasswordFactory, "de") => "Das Werkspasswort muss jetzt geändert werden",
        (PasswordFactory, "fr") => "Le mot de passe d'usine doit être changé maintenant",
        (PasswordFactory, "es") => "La contraseña de fábrica debe cambiarse ahora",
        (PasswordFactory, _) => "The factory password must be changed now",
        (PasswordSessionLost, "it") => "La sessione è finita: accedi di nuovo",
        (PasswordSessionLost, "de") => "Die Sitzung ist abgelaufen: bitte erneut anmelden",
        (PasswordSessionLost, "fr") => "La session est terminée : reconnectez-vous",
        (PasswordSessionLost, "es") => "La sesión ha terminado: accede de nuevo",
        (PasswordSessionLost, _) => "The session ended: log in again",
        (KeypadInvalid, "it") => "Valore non valido",
        (KeypadInvalid, "de") => "Ungültiger Wert",
        (KeypadInvalid, "fr") => "Valeur non valide",
        (KeypadInvalid, "es") => "Valor no válido",
        (KeypadInvalid, _) => "Invalid value",
        (KeypadBelowMin, "it") => "Sotto il minimo ({min})",
        (KeypadBelowMin, "de") => "Unter dem Minimum ({min})",
        (KeypadBelowMin, "fr") => "Sous le minimum ({min})",
        (KeypadBelowMin, "es") => "Por debajo del mínimo ({min})",
        (KeypadBelowMin, _) => "Below the minimum ({min})",
        (KeypadAboveMax, "it") => "Sopra il massimo ({max})",
        (KeypadAboveMax, "de") => "Über dem Maximum ({max})",
        (KeypadAboveMax, "fr") => "Au-dessus du maximum ({max})",
        (KeypadAboveMax, "es") => "Por encima del máximo ({max})",
        (KeypadAboveMax, _) => "Above the maximum ({max})",
        (RoleViewer, "it") => "Visualizzatore",
        (RoleViewer, "de") => "Betrachter",
        (RoleViewer, "fr") => "Observateur",
        (RoleViewer, "es") => "Observador",
        (RoleViewer, _) => "Viewer",
        (RoleOperator, "it") => "Operatore",
        (RoleOperator, "de") => "Bediener",
        (RoleOperator, "fr") => "Opérateur",
        (RoleOperator, "es") => "Operador",
        (RoleOperator, _) => "Operator",
        (RoleSupervisor, "it") => "Supervisore",
        (RoleSupervisor, "de") => "Supervisor",
        (RoleSupervisor, "fr") => "Superviseur",
        (RoleSupervisor, "es") => "Supervisor",
        (RoleSupervisor, _) => "Supervisor",
        (RoleAdmin, "it") => "Amministratore",
        (RoleAdmin, "de") => "Administrator",
        (RoleAdmin, "fr") => "Administrateur",
        (RoleAdmin, "es") => "Administrador",
        (RoleAdmin, _) => "Administrator",

        (KpiMean, "it") => "media",
        (KpiMean, "de") => "Mittel",
        (KpiMean, "fr") => "moy.",
        (KpiMean, "es") => "media",
        (KpiMean, _) => "avg",

        (EnergyDay, "it") => "Giorno",
        (EnergyDay, "de") => "Tag",
        (EnergyDay, "fr") => "Jour",
        (EnergyDay, "es") => "Día",
        (EnergyDay, _) => "Day",

        (EnergyMonth, "it") => "Mese",
        (EnergyMonth, "de") => "Monat",
        (EnergyMonth, "fr") => "Mois",
        (EnergyMonth, "es") => "Mes",
        (EnergyMonth, _) => "Month",

        (EnergyYear, "it") => "Anno",
        (EnergyYear, "de") => "Jahr",
        (EnergyYear, "fr") => "Année",
        (EnergyYear, "es") => "Año",
        (EnergyYear, _) => "Year",

        (EnergyToday, "it") => "Oggi",
        (EnergyToday, "de") => "Heute",
        (EnergyToday, "fr") => "Aujourd'hui",
        (EnergyToday, "es") => "Hoy",
        (EnergyToday, _) => "Today",

        (EnergyConsumption, "it") => "Consumo",
        (EnergyConsumption, "de") => "Verbrauch",
        (EnergyConsumption, "fr") => "Consommation",
        (EnergyConsumption, "es") => "Consumo",
        (EnergyConsumption, _) => "Consumption",

        (EnergyImport, "it") => "Prelievo",
        (EnergyImport, "de") => "Bezug",
        (EnergyImport, "fr") => "Soutirage",
        (EnergyImport, "es") => "Importación",
        (EnergyImport, _) => "Import",

        (EnergyExport, "it") => "Immissione",
        (EnergyExport, "de") => "Einspeisung",
        (EnergyExport, "fr") => "Injection",
        (EnergyExport, "es") => "Exportación",
        (EnergyExport, _) => "Export",

        (EnergyProduction, "it") => "Produzione",
        (EnergyProduction, "de") => "Erzeugung",
        (EnergyProduction, "fr") => "Production",
        (EnergyProduction, "es") => "Producción",
        (EnergyProduction, _) => "Production",

        (EnergySelfConsumption, "it") => "Autoconsumo",
        (EnergySelfConsumption, "de") => "Eigenverbrauch",
        (EnergySelfConsumption, "fr") => "Autoconsommation",
        (EnergySelfConsumption, "es") => "Autoconsumo",
        (EnergySelfConsumption, _) => "Self-consumption",

        (EnergySelfSufficiency, "it") => "Autosufficienza",
        (EnergySelfSufficiency, "de") => "Autarkie",
        (EnergySelfSufficiency, "fr") => "Autonomie",
        (EnergySelfSufficiency, "es") => "Autosuficiencia",
        (EnergySelfSufficiency, _) => "Self-sufficiency",

        (EnergyUnattributed, "it") => "Non attribuito",
        (EnergyUnattributed, "de") => "Nicht zugeordnet",
        (EnergyUnattributed, "fr") => "Non attribué",
        (EnergyUnattributed, "es") => "No asignado",
        (EnergyUnattributed, _) => "Not attributed",

        (EnergyGrid, "it") => "Rete",
        (EnergyGrid, "de") => "Netz",
        (EnergyGrid, "fr") => "Réseau",
        (EnergyGrid, "es") => "Red",
        (EnergyGrid, _) => "Grid",

        (EnergyStorage, "it") => "Batteria",
        (EnergyStorage, "de") => "Speicher",
        (EnergyStorage, "fr") => "Batterie",
        (EnergyStorage, "es") => "Batería",
        (EnergyStorage, _) => "Battery",

        (EnergyHouse, "it") => "Casa",
        (EnergyHouse, "de") => "Haus",
        (EnergyHouse, "fr") => "Maison",
        (EnergyHouse, "es") => "Casa",
        (EnergyHouse, _) => "House",

        (EnergyPrevious, "it") => "Periodo prima",
        (EnergyPrevious, "de") => "Vorperiode",
        (EnergyPrevious, "fr") => "Période précédente",
        (EnergyPrevious, "es") => "Periodo anterior",
        (EnergyPrevious, _) => "Previous period",

        (EnergyNone, "it") => "Nessun dato di energia",
        (EnergyNone, "de") => "Keine Energiedaten",
        (EnergyNone, "fr") => "Aucune donnée d'énergie",
        (EnergyNone, "es") => "Sin datos de energía",
        (EnergyNone, _) => "No energy data",

        (EnergyCharge, "it") => "Carica",
        (EnergyCharge, "de") => "Laden",
        (EnergyCharge, "fr") => "Charge",
        (EnergyCharge, "es") => "Carga",
        (EnergyCharge, _) => "Charge",

        (EnergyDischarge, "it") => "Scarica",
        (EnergyDischarge, "de") => "Entladen",
        (EnergyDischarge, "fr") => "Décharge",
        (EnergyDischarge, "es") => "Descarga",
        (EnergyDischarge, _) => "Discharge",

        (NavBack, "it") => "‹ Indietro",
        (NavBack, "de") => "‹ Zurück",
        (NavBack, "fr") => "‹ Retour",
        (NavBack, "es") => "‹ Atrás",
        (NavBack, _) => "‹ Back",
    }
}

/// La stessa parola, con i segnaposto sostituiti: `{a}`, `{da}`.
///
/// Esiste perché le frasi dell'avviso di aggiornamento sono le prime voci non
/// atomiche della tabella («Versione {a} disponibile»). La sostituzione è
/// letterale e non un motore di template: due segnaposto in undici frasi non
/// giustificano nient'altro, e il gemello TypeScript (`testoSistemaCon`) fa la
/// stessa identica cosa — condizione perché le due copie restino confrontabili
/// a occhio e dalla guardia.
pub fn testo_con(t: Testo, lingua: &str, valori: &[(&str, &str)]) -> String {
    let mut s = testo(t, lingua).to_string();
    for (nome, v) in valori {
        s = s.replace(&format!("{{{nome}}}"), v);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[derive(serde::Deserialize)]
    struct Fixture {
        ripiego: String,
        voci: BTreeMap<String, BTreeMap<String, String>>,
    }

    fn fixture() -> Fixture {
        let percorso = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../tests/fixtures/testi-sistema.json"
        );
        let testo = std::fs::read_to_string(percorso)
            .unwrap_or_else(|e| panic!("la tabella condivisa manca ({percorso}): {e}"));
        serde_json::from_str(&testo).expect("tabella condivisa non valida")
    }

    /// La stessa tabella la legge il test TypeScript (`tests/testiSistema.test.ts`):
    /// non una copia, **lo stesso file**. È così che «Zeit» sul pannello e
    /// «Time» nel browser non possono più succedere senza che qualcosa diventi
    /// rosso.
    #[test]
    fn la_tabella_condivisa_col_web() {
        let f = fixture();
        let mut rotti = Vec::new();
        for (nome, lingue) in &f.voci {
            let Some(t) = da_nome(nome) else {
                rotti.push(format!("  la fixture ha «{nome}», questo modulo no: aggiungilo a `Testo` e a `da_nome`"));
                continue;
            };
            for (lingua, atteso) in lingue {
                let avuto = testo(t, lingua);
                if avuto != atteso {
                    rotti.push(format!(
                        "  {nome}/{lingua}: atteso {atteso:?}, avuto {avuto:?}"
                    ));
                }
            }
            // Una lingua che nessuno ha elencato: il ripiego dichiarato.
            let ripiego = &lingue[&f.ripiego];
            let avuto = testo(t, "sv");
            if avuto != ripiego {
                rotti.push(format!(
                    "  {nome}/sv: atteso il ripiego {ripiego:?}, avuto {avuto:?}"
                ));
            }
        }
        // E nel verso opposto: ogni voce di questo modulo sta nella fixture.
        for t in TUTTI {
            let nome = f.voci.keys().find(|n| da_nome(n) == Some(*t));
            if nome.is_none() {
                rotti.push(format!("  {t:?} non ha una voce nella fixture"));
            }
        }
        assert!(
            rotti.is_empty(),
            "{} divergenze dalla tabella condivisa:\n{}",
            rotti.len(),
            rotti.join("\n")
        );
    }

    #[test]
    fn nessuna_parola_e_vuota() {
        // Un'intestazione vuota su una tabella non si distingue da una colonna
        // rotta, e il motore LVGL non ha modo di segnalarlo.
        for t in TUTTI {
            for l in ["it", "de", "fr", "es", "sv", ""] {
                assert!(!testo(*t, l).is_empty(), "{t:?}/{l} è vuoto");
            }
        }
    }

    #[test]
    fn una_lingua_sconosciuta_ripiega_sull_inglese_non_sull_italiano() {
        assert_eq!(testo(Testo::Ora, "sv"), "Time");
        assert_eq!(testo(Testo::Confermato, ""), "Ack");
    }
}
