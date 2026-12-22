//! L'avviso di aggiornamento sullo schermo del pannello (decisioni 41, 44 e
//! 52-54 del piano `docs/archive/2026-09-27-aggiornamento-runtime-e-bus-utente.md`).
//!
//! È il gemello di `editor/src/runtime-view/AvvisoAggiornamento.tsx`: la
//! decisione 41 dice «in web **e** in LVGL», e fino al 29-09-2026 era fatta
//! solo a metà. Una funzione a metà è peggio di una assente — chi ha un
//! pannello LVGL non sapeva di non essere avvisato.
//!
//! # Cosa sta qui e cosa no
//!
//! Qui: **quando** mostrare qualcosa, **cosa** ricordare fra un avvio e
//! l'altro, e il controllo periodico. Tutte funzioni pure o rete, zero LVGL —
//! il disegno è in `lvgl_render.rs`. La separazione non è estetica: nel crate
//! non c'è una rete di test a schermo (solo `#[cfg(test)]` in-file, e
//! `--istantanea` non esercita la rete, `main.rs`), quindi tutto ciò che si
//! può decidere fuori dallo schermo va deciso fuori dallo schermo, dove un
//! test lo raggiunge.
//!
//! # Solo su un pannello senza utenti
//!
//! Senza utenti chiunque stia davanti al vetro è già Admin, e il pulsante non
//! dà un potere che non avrebbe già. Con utenti definiti l'aggiornamento resta
//! il percorso dell'Admin dall'IDE, e sullo schermo non compare niente: il
//! runtime risponde 403 e `client::stato_aggiornamento` lo traduce in
//! `Ok(None)`, che **spegne** il controllo invece di ritentare ogni minuto.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::client::{
    self, DomandaSistema, EventoAggiornamento, NovitaVersione, QuadletSistema, StatoAggiornamento,
};

/// Ogni quanto si guarda se il runtime è ripartito. Gemello di
/// `CONTROLLO_RIAVVIO_MS` nel web.
///
/// **Non è ogni quanto si chiede al registry.** Quello si chiede all'avvio e a
/// ogni riavvio del runtime, e basta: è la regola del web, riconfermata dal
/// maintainer per LVGL il 29-09-2026 con la sua conseguenza sotto gli occhi —
/// un pannello acceso da mesi, a cui nessuno ricarica niente, una versione
/// nuova la scopre solo quando il runtime riparte. Succede comunque ogni
/// tanto (aggiornamenti, pilota automatico, corrente), e chi vuole saperlo
/// subito guarda dall'IDE, che interroga il registry appena si apre la
/// scheda. L'alternativa — un ricontrollo a orologio — è stata valutata e
/// scartata: non è un difetto da correggere, è una scelta.
pub const CONTROLLO_RIAVVIO: Duration = Duration::from_secs(60);
/// Ogni quanto si richiede lo stato mentre un aggiornamento è in corso:
/// l'esito «riuscito» si scrive solo dopo un paio di minuti di vita della
/// versione nuova. Gemello di `RICHIESTA_ESITO_MS`.
pub const RICHIESTA_ESITO: Duration = Duration::from_secs(30);

/// Il runtime è ripartito se il suo `uptime_s` è sceso.
///
/// Porta `ripartito()` del gemello web, e serve per la stessa ragione: un
/// pannello acceso da mesi non ricarica niente quando il runtime si riavvia,
/// e senza questo l'avviso lo vedrebbe solo chi spegne e riaccende. È anche
/// il modo in cui il pannello si accorge che l'aggiornamento che ha chiesto è
/// andato in porto — nessuno glielo dice, il suo interlocutore è stato
/// sostituito.
pub fn ripartito(prima: Option<u64>, adesso: u64) -> bool {
    matches!(prima, Some(p) if adesso < p)
}

/// Quel che sopravvive allo spegnimento. Il web usa `localStorage`; qui il
/// file accanto a `lvgl_session.json`, nella stessa convenzione
/// (`~/.config/sws/`) e non in un percorso nuovo inventato.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Visto {
    /// La versione che qualcuno ha scelto di ignorare, con «Ignora questa
    /// versione».
    #[serde(default)]
    pub ignorata: Option<String>,
    /// L'id dell'ultimo esito chiuso: «chiuso una volta, non ricompare per
    /// quell'aggiornamento» (decisione 54).
    #[serde(default)]
    pub esito_chiuso: Option<i64>,
}

fn percorso() -> Option<std::path::PathBuf> {
    Some(crate::cartella_stato()?.join("lvgl_aggiornamento.json"))
}

impl Visto {
    /// Mai un errore fatale: un file assente, illeggibile o scritto da una
    /// versione futura vuol dire «non ho memoria», non «non parto».
    pub fn carica() -> Visto {
        percorso()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    /// Scrittura best-effort, come `SessionState::save`: se il disco è pieno
    /// o `$HOME` non c'è, l'avviso ricomparirà al prossimo avvio — fastidioso,
    /// non rotto.
    pub fn salva(&self) {
        let Some(p) = percorso() else { return };
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(j) = serde_json::to_vec_pretty(self) {
            let _ = std::fs::write(&p, j);
        }
    }
}

/// Cosa deve comparire sullo schermo adesso.
#[derive(Debug, Clone, PartialEq)]
pub enum Avviso {
    /// Niente: nessuna versione nuova, o già rimandata, o un pannello con utenti.
    Niente,
    /// L'esito dell'ultimo aggiornamento, finché non lo si chiude.
    Esito {
        evento: EventoAggiornamento,
        /// Le Novità della versione che gira, per «Aggiornato alla Y: cosa cambia».
        novita: Option<NovitaVersione>,
    },
    /// La configurazione del servizio è più vecchia di quella della versione
    /// che gira, e il pannello la sa aggiornare (02-10-2026).
    Quadlet { da: String, a: String },
    /// Dopo un aggiornamento: confermarlo, rimandare o tornare alla versione
    /// di prima (03-10-2026). `ritorno_chiesto`: si è premuto «Torna», e si
    /// chiede se davvero.
    Conferma {
        da: String,
        a: String,
        istantanea: bool,
        ritorno_chiesto: bool,
    },
    /// Serve un amministratore per applicare quello che si è appena chiesto
    /// (20-10-2026). L'avviso **si vede sempre**, anche senza essere entrati:
    /// le credenziali si chiedono qui, al momento di agire.
    ///
    /// Il pannellino vive dentro la radice dell'avviso, che sta già sul layer
    /// superiore: il login della pagina (`render_auth_widget`) è figlio dello
    /// schermo e finirebbe **sotto**, e il suo callback fa un `block_on` che
    /// non si può toccare (vedi il commento a `lvgl_render.rs`).
    Accesso {
        /// Perché stiamo chiedendo: lo si scrive in cima al pannellino.
        motivo: String,
        /// L'ultimo tentativo è stato rifiutato.
        errore: Option<String>,
        /// Una richiesta è in volo: i pulsanti si spengono.
        in_corso: bool,
        /// In volo da più di [`ACCESSO_LENTO`]: la card lo dice.
        lento: bool,
    },
    /// C'è una versione più nuova.
    VersioneNuova {
        /// Quella che gira adesso.
        da: String,
        /// Quella disponibile.
        a: String,
        novita: Vec<NovitaVersione>,
    },
}

/// La regola di comparsa, tutta in un posto e senza toccare niente.
///
/// **L'esito viene prima della versione nuova**, come nel web: con il pilota
/// automatico l'esito è l'unico modo, davanti al pannello, di sapere che è
/// cambiato qualcosa, e sovrapporgli un avviso di *un'altra* versione nuova
/// renderebbe incomprensibili tutti e due.
///
/// `rimandato` è «Più tardi»: vive in memoria e muore al riavvio del runtime,
/// che è appunto quello che «fino al prossimo avvio» significa. `visto.ignorata`
/// invece sopravvive — altrimenti non sarebbe un ignorare, sarebbe un
/// rimandare (decisione 44).
pub fn da_mostrare(stato: Option<&StatoAggiornamento>, rimandato: bool, visto: &Visto) -> Avviso {
    let Some(st) = stato else {
        return Avviso::Niente;
    };
    if let Some(e) = &st.evento {
        if visto.esito_chiuso != Some(e.id) {
            return Avviso::Esito {
                evento: e.clone(),
                novita: st.novita_installata.clone(),
            };
        }
    }
    let Some(a) = &st.disponibile else {
        return Avviso::Niente;
    };
    if rimandato || visto.ignorata.as_deref() == Some(a.as_str()) {
        return Avviso::Niente;
    }
    Avviso::VersioneNuova {
        da: st.versione.clone(),
        a: a.clone(),
        novita: st.novita.clone(),
    }
}

/// La regola completa: [`da_mostrare`] più la configurazione del servizio,
/// che sta **dopo l'esito e prima della versione nuova**, come sul web —
/// dopo un aggiornamento che porta quadlet nuovi è il passo che resta.
#[allow(clippy::too_many_arguments)]
pub fn da_mostrare_tutto(
    stato: Option<&StatoAggiornamento>,
    rimandato: bool,
    visto: &Visto,
    quadlet: Option<&QuadletSistema>,
    quadlet_rimandato: bool,
    conferma: Option<&DomandaSistema>,
    ritorno_chiesto: bool,
) -> Avviso {
    let base = da_mostrare(stato, rimandato, visto);
    if matches!(base, Avviso::Esito { .. }) {
        return base;
    }
    match quadlet {
        Some(q) if q.da_aggiornare && q.si_puo_aggiornare && !quadlet_rimandato => {
            return Avviso::Quadlet {
                da: q
                    .installata
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "?".into()),
                a: q.attesa
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "?".into()),
            }
        }
        _ => {}
    }
    // Poi la domanda dopo un aggiornamento, come sul web (03-10-2026).
    match conferma {
        Some(d) => Avviso::Conferma {
            da: d.da.clone(),
            a: d.a.clone(),
            istantanea: d.istantanea,
            ritorno_chiesto,
        },
        None => base,
    }
}

/// Le novità nella lingua dei contenuti, con ripiego sull'italiano quando la
/// versione inglese non c'è — stessa regola di `novitaNellaLingua` nel web
/// (decisione 57). Torna `(testo, compatibilità)`.
pub fn novita_nella_lingua(n: &NovitaVersione, lingua: &str) -> (String, String) {
    let inglese = lingua != "it";
    let scegli = |en: &str, it: &str| {
        if inglese && !en.is_empty() {
            en.to_string()
        } else {
            it.to_string()
        }
    };
    (
        scegli(&n.testo_en, &n.testo),
        scegli(&n.compatibilita_en, &n.compatibilita),
    )
}

/// Che cosa fare appena l'accesso riesce.
///
/// Si tiene qui e non nel pulsante perché fra il clic e il token passa un giro
/// di rete: il pulsante che l'ha chiesto, nel frattempo, è stato distrutto e
/// ricostruito dal loop di disegno.
#[derive(Debug, Clone, PartialEq)]
pub enum AzioneRichiesta {
    Aggiorna,
    Quadlet,
    Conferma(String),
    /// Un comando della pagina rifiutato dal server (401/403, 25-10-2026): si
    /// chiede di entrare, e **non** lo si ripete da soli — lo ripete chi sta
    /// davanti al pannello, guardando l'impianto.
    Comando,
    /// Il bottone «Accedi» del progetto (29-10-2026): si entra e basta.
    Accesso,
}

/// Le attese del login (decisione del maintainer, 09-11-2026, come
/// `LoginScreen.tsx` sul web). Sul WP630 in affanno la card dell'accesso
/// restava ferma per minuti, e sembrava bloccata: dopo 10 s dice che il
/// pannello è lento, a 60 s si rinuncia e lo dice, e si può riprovare.
pub const ACCESSO_LENTO: Duration = Duration::from_secs(10);
pub const ACCESSO_MASSIMO: Duration = Duration::from_secs(60);

/// L'accesso chiesto dall'avviso, in corso.
#[derive(Debug, Clone, Default)]
pub struct Accesso {
    pub azione: Option<AzioneRichiesta>,
    pub errore: Option<String>,
    pub in_corso: bool,
    /// Quando sono partite le credenziali: l'orologio delle due attese.
    pub partito: Option<Instant>,
    /// In volo da più di [`ACCESSO_LENTO`].
    pub lento: bool,
    /// Logged in, and the server asks for a new password first: the same
    /// screen asks for it, and the action waits (18-11-2026, decision D17 of
    /// the CRA sessions).
    pub password_change: Option<PasswordChange>,
}

/// What the password change needs: the password just typed, which the server
/// asks again, and the session. In memory only, as long as the screen.
#[derive(Clone, Default)]
pub struct PasswordChange {
    pub old_password: String,
    pub token: String,
}

impl std::fmt::Debug for PasswordChange {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PasswordChange { .. }")
    }
}

/// The `motivo` of the access card while it asks for the new password.
pub const PASSWORD_CHANGE: &str = "password_change";
/// Reasons the screen translates (`lvgl_avviso`): the factory password cannot
/// be postponed, and the session ended while the change was asked.
pub const ERROR_FACTORY_PASSWORD: &str = "factory_password";
pub const ERROR_SESSION_LOST: &str = "session_lost";

/// La risposta di un tentativo d'accesso che non si aspetta più: rinunciato
/// a 60 s, annullato da chi stava davanti, o superato da un tentativo nuovo.
/// **Non fa entrare**: sul web la richiesta si annulla, qui la si ignora.
#[derive(Debug, PartialEq)]
pub struct RispostaTardiva;

/// Quel che il thread di controllo aggiorna e il disegno legge, con lo stesso
/// `Arc<Mutex<_>>` di `SharedSession`/`SharedAlarms`.
#[derive(Debug, Default)]
pub struct StatoAvviso {
    pub stato: Option<StatoAggiornamento>,
    /// Il pannellino di accesso, quando serve un Admin per procedere.
    pub accesso: Option<Accesso>,
    /// «Più tardi»: in memoria, muore col processo e col riavvio del runtime.
    pub rimandato: bool,
    pub visto: Visto,
    /// «Aggiorna ora» è stato premuto: il pulsante cambia testo e si spegne.
    pub avvio_chiesto: bool,
    /// Dal tocco su «Aggiorna ora» alla risposta di `/api/update/apply`,
    /// accesso compreso (09-11-2026, come il web): il pulsante dice
    /// «Aggiornamento in avvio…», e non «avviato» prima che lo sia.
    pub avvio_in_volo: bool,
    /// La configurazione del servizio, da `/api/system` (02-10-2026).
    pub quadlet: Option<QuadletSistema>,
    /// «Più tardi» sulla configurazione: fino al prossimo avvio del runtime.
    pub quadlet_rimandato: bool,
    /// La domanda dopo un aggiornamento, da `/api/system` (03-10-2026); `None`
    /// anche dopo una risposta, finché il runtime non ne apre un'altra.
    pub conferma: Option<DomandaSistema>,
    /// Si è risposto: la domanda non si mostra più fino al prossimo avvio.
    pub conferma_chiusa: bool,
    /// «Torna alla …» premuto una volta: si chiede conferma.
    pub ritorno_chiesto: bool,
    /// Cresce a ogni cambiamento: il disegno ridisegna l'overlay solo quando
    /// serve, invece di ricostruirlo a ogni frame.
    pub generazione: u64,
    /// Il numero dell'ultimo tentativo d'accesso partito. La risposta porta
    /// il suo, e conta solo se è ancora quello che si aspetta.
    pub tentativo_accesso: u64,
}

pub type SharedAvviso = Arc<Mutex<StatoAvviso>>;

impl StatoAvviso {
    fn cambiato(&mut self) {
        self.generazione = self.generazione.wrapping_add(1);
    }

    /// «Aggiorna ora» non si può premere: lo si è già premuto, o il runtime
    /// dice (`/api/update/status`) che un aggiornamento è già in corso, partito
    /// da qui prima di un riavvio del viewer o da un altro schermo.
    pub fn aggiornamento_spento(&self) -> bool {
        self.avvio_chiesto || self.stato.as_ref().is_some_and(|s| s.in_corso)
    }

    pub fn avviso(&self) -> Avviso {
        // L'accesso vince su tutto: è stato chiesto da un gesto esplicito, e
        // finché non si risolve non si può fare altro.
        if let Some(a) = &self.accesso {
            return Avviso::Accesso {
                motivo: match &a.azione {
                    _ if a.password_change.is_some() => PASSWORD_CHANGE.into(),
                    Some(AzioneRichiesta::Quadlet) => "agg_accesso_quadlet".into(),
                    Some(AzioneRichiesta::Conferma(_)) => "agg_accesso_conferma".into(),
                    Some(AzioneRichiesta::Comando) => "cmd_serve_accesso".into(),
                    Some(AzioneRichiesta::Accesso) => "conf_accedi".into(),
                    _ => "agg_accesso_aggiorna".into(),
                },
                errore: a.errore.clone(),
                in_corso: a.in_corso,
                lento: a.lento,
            };
        }
        da_mostrare_tutto(
            self.stato.as_ref(),
            self.rimandato,
            &self.visto,
            self.quadlet.as_ref(),
            self.quadlet_rimandato,
            if self.conferma_chiusa {
                None
            } else {
                self.conferma.as_ref()
            },
            self.ritorno_chiesto,
        )
    }

    /// L'orologio delle attese del login, a ogni giro del loop di disegno: a
    /// [`ACCESSO_LENTO`] la card dice che il pannello è lento, a
    /// [`ACCESSO_MASSIMO`] si rinuncia. La schermata delle credenziali torna
    /// con `senza_risposta` in cima e «Accedi» di nuovo premibile; la
    /// risposta di quel tentativo, se arriva dopo, non conta più.
    pub fn avanza_attesa(&mut self, adesso: Instant, senza_risposta: &str) {
        let Some(a) = self.accesso.as_mut().filter(|a| a.in_corso) else {
            return;
        };
        let Some(partito) = a.partito else {
            return;
        };
        let atteso = adesso.saturating_duration_since(partito);
        if atteso >= ACCESSO_MASSIMO {
            a.in_corso = false;
            a.lento = false;
            a.partito = None;
            a.errore = Some(senza_risposta.to_string());
            self.cambiato();
        } else if atteso >= ACCESSO_LENTO && !a.lento {
            a.lento = true;
            self.cambiato();
        }
    }

    /// Il tentativo `n` è quello che il pannellino sta aspettando?
    fn attende(&self, n: u64) -> bool {
        self.tentativo_accesso == n && self.accesso.as_ref().is_some_and(|a| a.in_corso)
    }

    fn accesso_fallito(&mut self, motivo: String) {
        if let Some(a) = self.accesso.as_mut() {
            a.in_corso = false;
            a.lento = false;
            a.partito = None;
            a.errore = Some(motivo);
        }
        self.cambiato();
    }
}

/// Serve un Admin: si apre il pannellino e si ricorda cosa fare dopo.
pub fn chiedi_accesso(s: &SharedAvviso, azione: AzioneRichiesta) {
    if let Ok(mut g) = s.lock() {
        // Il web accende «in avvio» al tocco, prima dell'accesso.
        if azione == AzioneRichiesta::Aggiorna {
            g.avvio_in_volo = true;
        }
        g.accesso = Some(Accesso {
            azione: Some(azione),
            ..Default::default()
        });
        g.cambiato();
    }
}

/// Un comando della pagina è stato rifiutato (25-10-2026): si apre il
/// pannellino d'accesso. `motivo` c'è quando si era già entrati con un utente
/// che non basta, e allora lo si dice — entrando con un altro si riprova.
pub fn chiedi_accesso_per_comando(s: &SharedAvviso, motivo: Option<String>) {
    if let Ok(mut g) = s.lock() {
        g.accesso = Some(Accesso {
            azione: Some(AzioneRichiesta::Comando),
            errore: motivo,
            ..Default::default()
        });
        g.cambiato();
    }
}

/// Annulla: si torna all'avviso di prima, senza fare niente.
pub fn annulla_accesso(s: &SharedAvviso) {
    if let Ok(mut g) = s.lock() {
        g.accesso = None;
        g.avvio_in_volo = false;
        g.cambiato();
    }
}

/// Le credenziali sono partite alle `adesso`: i pulsanti si spengono finché
/// non si sa, e parte l'orologio delle attese. Ritorna il numero del
/// tentativo, che la risposta deve riportare.
pub fn accesso_in_corso(s: &SharedAvviso, adesso: Instant) -> u64 {
    let mut n = 0;
    if let Ok(mut g) = s.lock() {
        g.tentativo_accesso += 1;
        n = g.tentativo_accesso;
        if let Some(a) = g.accesso.as_mut() {
            a.in_corso = true;
            a.errore = None;
            a.partito = Some(adesso);
            a.lento = false;
        }
        g.cambiato();
    }
    n
}

/// Le credenziali non sono nemmeno partite (la tastiera non si apre): si
/// resta nel pannellino, con il motivo scritto.
pub fn accesso_fallito(s: &SharedAvviso, motivo: String) {
    if let Ok(mut g) = s.lock() {
        g.accesso_fallito(motivo);
    }
}

/// Rifiutate, o il runtime non raggiungibile: si resta nel pannellino, con il
/// motivo scritto. Solo se è la risposta che si aspetta: dopo la rinuncia a
/// 60 s il motivo scritto è già «Nessuna risposta, riprova».
pub fn accesso_rifiutato(s: &SharedAvviso, tentativo: u64, motivo: String) {
    if let Ok(mut g) = s.lock() {
        if g.attende(tentativo) {
            g.accesso_fallito(motivo);
        }
    }
}

/// Entrati: il pannellino si chiude e si riprende quel che si stava facendo.
/// Ritorna l'azione da eseguire, se ce n'era una — oppure [`RispostaTardiva`]
/// se il tentativo non è più quello che si aspetta, e allora non si entra.
///
/// Il controllo e la chiusura stanno sotto lo stesso lock: fra i due la
/// rinuncia a 60 s non può infilarsi.
pub fn accesso_riuscito(
    s: &SharedAvviso,
    tentativo: u64,
) -> Result<Option<AzioneRichiesta>, RispostaTardiva> {
    let mut g = s.lock().map_err(|_| RispostaTardiva)?;
    if !g.attende(tentativo) {
        return Err(RispostaTardiva);
    }
    let azione = g.accesso.take().and_then(|a| a.azione);
    g.cambiato();
    Ok(azione)
}

/// Logged in, but the server asks for a new password first: the screen stays,
/// now asking for it, and the action waits for the change or «Later». Only
/// for the attempt being waited for, like [`accesso_riuscito`].
pub fn password_change_needed(
    s: &SharedAvviso,
    tentativo: u64,
    change: PasswordChange,
) -> Result<(), RispostaTardiva> {
    let mut g = s.lock().map_err(|_| RispostaTardiva)?;
    if !g.attende(tentativo) {
        return Err(RispostaTardiva);
    }
    if let Some(a) = g.accesso.as_mut() {
        a.in_corso = false;
        a.lento = false;
        a.partito = None;
        a.errore = None;
        a.password_change = Some(change);
    }
    g.cambiato();
    Ok(())
}

/// The change cannot go on (the session is gone, or «Later» did not reach the
/// runtime): back to the access, with the reason. `false` when the answer is
/// no longer awaited.
pub fn password_change_abandoned(s: &SharedAvviso, tentativo: u64, reason: String) -> bool {
    let Ok(mut g) = s.lock() else {
        return false;
    };
    if !g.attende(tentativo) {
        return false;
    }
    if let Some(a) = g.accesso.as_mut() {
        a.password_change = None;
    }
    g.accesso_fallito(reason);
    true
}

/// The password change being asked, if any: the screen reads it to send.
pub fn password_change(s: &SharedAvviso) -> Option<PasswordChange> {
    s.lock().ok()?.accesso.as_ref()?.password_change.clone()
}

/// «Più tardi».
pub fn rimanda(s: &SharedAvviso) {
    if let Ok(mut g) = s.lock() {
        g.rimandato = true;
        g.cambiato();
    }
}

/// «Più tardi» on the question after an update (29-11-2026, the maintainer:
/// «"Più tardi" chiude solo la finestra»): it only closes the window on this
/// panel, with no login and no request. The question comes back at the next
/// start. Before, it went to the runtime as an Admin answer, and asked a login.
pub fn rimanda_conferma(s: &SharedAvviso) {
    if let Ok(mut g) = s.lock() {
        g.conferma_chiusa = true;
        g.cambiato();
    }
}

/// «Più tardi» sulla configurazione del servizio.
pub fn rimanda_quadlet(s: &SharedAvviso) {
    if let Ok(mut g) = s.lock() {
        g.quadlet_rimandato = true;
        g.cambiato();
    }
}

/// «Aggiorna» sulla configurazione del servizio: la richiesta va al thread di
/// rete, e da lì il pannello si riavvia.
pub fn aggiorna_quadlet(s: &SharedAvviso, base_url: &str, token: Option<String>) {
    if let Ok(mut g) = s.lock() {
        g.avvio_chiesto = true;
        g.cambiato();
    }
    crate::net_worker::invia(crate::net_worker::Comando::AggiornaQuadlet {
        base_url: base_url.to_string(),
        token,
    });
}

/// La risposta alla domanda dopo un aggiornamento: va al thread di rete. Con
/// «ritorna» il pannello si riavvia; con le altre la domanda si chiude.
pub fn rispondi_conferma(s: &SharedAvviso, base_url: &str, token: Option<String>, scelta: &str) {
    if let Ok(mut g) = s.lock() {
        if scelta == "ritorna" {
            g.avvio_chiesto = true;
        } else {
            g.conferma_chiusa = true;
        }
        g.ritorno_chiesto = false;
        g.cambiato();
    }
    crate::net_worker::invia(crate::net_worker::Comando::ConfermaAggiornamento {
        base_url: base_url.to_string(),
        token,
        scelta: scelta.to_string(),
    });
}

/// «Torna alla …» (o il suo annullo): il secondo passo prima del ritorno.
pub fn chiedi_ritorno(s: &SharedAvviso, si: bool) {
    if let Ok(mut g) = s.lock() {
        g.ritorno_chiesto = si;
        g.cambiato();
    }
}

/// «Ignora questa versione»: ricordato su disco.
pub fn ignora(s: &SharedAvviso, versione: &str) {
    if let Ok(mut g) = s.lock() {
        g.visto.ignorata = Some(versione.to_string());
        g.visto.salva();
        g.cambiato();
    }
}

/// «Chiudi» sull'esito.
pub fn chiudi_esito(s: &SharedAvviso, id: i64) {
    if let Ok(mut g) = s.lock() {
        g.visto.esito_chiuso = Some(id);
        g.visto.salva();
        g.cambiato();
    }
}

/// «Aggiorna ora»: mette la richiesta in coda al thread di rete e segna il
/// pulsante come premuto. Da qui il runtime si riavvia e questo processo
/// viene sostituito: non c'è nessun «riuscito» da mostrare dopo, e mostrarlo
/// mentirebbe sul fatto che l'aggiornamento sia finito.
pub fn avvia(s: &SharedAvviso, base_url: &str, token: Option<String>) {
    segna_avvio(s);
    crate::net_worker::invia(crate::net_worker::Comando::AvviaAggiornamento {
        base_url: base_url.to_string(),
        token,
        avviso: Some(s.clone()),
    });
}

/// Il pulsante premuto: spento, e «in avvio» finché il runtime non risponde.
fn segna_avvio(s: &SharedAvviso) {
    if let Ok(mut g) = s.lock() {
        g.avvio_chiesto = true;
        g.avvio_in_volo = true;
        g.cambiato();
    }
}

/// Il runtime ha risposto a `/api/update/apply`. Se ha detto sì,
/// l'aggiornamento è partito e il pulsante dice «avviato»; se ha detto no, il
/// pulsante torna premibile.
pub fn avvio_risposto(s: &SharedAvviso, ok: bool) {
    if let Ok(mut g) = s.lock() {
        g.avvio_in_volo = false;
        if !ok {
            g.avvio_chiesto = false;
        }
        g.cambiato();
    }
}

/// Il thread che tiene aggiornato lo stato.
///
/// Un thread suo con `block_on`, come `net_worker` e per la stessa ragione
/// (Q55): il loop di rendering non aspetta mai la rete. Qui in più il ciclo è
/// lento — un minuto — quindi anche una richiesta che non torna non costa
/// nulla a nessuno.
pub fn avvia_controllo(
    stato: SharedAvviso,
    base_url: String,
    sessione: crate::session::SharedSession,
) {
    std::thread::Builder::new()
        .name("hmi-aggiorna".into())
        .spawn(move || {
            let rt = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(rt) => rt,
                Err(e) => {
                    eprintln!("[aggiornamento] runtime non creato: {e} — nessun avviso a schermo");
                    return;
                }
            };
            let mut ultimo_uptime: Option<u64> = None;
            let mut prima_volta = true;
            loop {
                let token = sessione
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .token
                    .clone();
                let attesa = rt.block_on(giro(
                    &stato,
                    &base_url,
                    token.as_deref(),
                    &mut ultimo_uptime,
                    &mut prima_volta,
                ));
                std::thread::sleep(attesa);
            }
        })
        .expect("thread dell'avviso di aggiornamento non avviabile");
}

/// Un giro del controllo. Torna quanto aspettare prima del prossimo.
async fn giro(
    stato: &SharedAvviso,
    base_url: &str,
    token: Option<&str>,
    ultimo_uptime: &mut Option<u64>,
    prima_volta: &mut bool,
) -> Duration {
    let Ok(sys) = client::fetch_system(base_url).await else {
        return CONTROLLO_RIAVVIO;
    };
    let riavvio = ripartito(*ultimo_uptime, sys.uptime_s);
    *ultimo_uptime = Some(sys.uptime_s);
    if let Ok(mut g) = stato.lock() {
        // «Più tardi» vale fino al prossimo avvio del runtime (decisione 44).
        if riavvio && g.rimandato {
            g.rimandato = false;
            g.cambiato();
        }
        if riavvio && g.quadlet_rimandato {
            g.quadlet_rimandato = false;
            g.cambiato();
        }
        if g.quadlet != sys.quadlet {
            g.quadlet = sys.quadlet.clone();
            g.cambiato();
        }
        let domanda = sys
            .conferma_aggiornamento
            .as_ref()
            .and_then(|c| c.domanda.clone());
        if g.conferma != domanda {
            g.conferma = domanda;
            g.cambiato();
        }
        if riavvio && (g.conferma_chiusa || g.ritorno_chiesto) {
            g.conferma_chiusa = false;
            g.ritorno_chiesto = false;
            g.cambiato();
        }
        // Il riavvio è anche la fine dell'aggiornamento che avevamo chiesto.
        if riavvio && g.avvio_chiesto {
            g.avvio_chiesto = false;
            g.cambiato();
        }
    }
    let da_chiedere = *prima_volta || riavvio;
    *prima_volta = false;
    let in_corso = stato
        .lock()
        .ok()
        .and_then(|g| g.stato.as_ref().map(|s| s.in_corso))
        .unwrap_or(false);
    if !da_chiedere && !in_corso {
        return CONTROLLO_RIAVVIO;
    }
    match client::stato_aggiornamento(base_url, token).await {
        // Niente stato: il runtime è vecchio e non ha la rotta, oppure la
        // rotta è ancora protetta. Non si spegne più niente — fino al
        // 20-10-2026 qui si azzerava `senza_utenti`, cioè ci si auto-zittiva
        // per sempre al primo 401, ed è il motivo per cui l'avviso sul
        // pannello non compariva mai. Dalla 2.16 `/api/update/status` è in
        // lettura anche per chi non è entrato.
        Ok(None) => CONTROLLO_RIAVVIO,
        Ok(Some(s)) => {
            let ancora = s.in_corso;
            if let Ok(mut g) = stato.lock() {
                g.stato = Some(s);
                g.cambiato();
            }
            if ancora {
                RICHIESTA_ESITO
            } else {
                CONTROLLO_RIAVVIO
            }
        }
        // Registry irraggiungibile: nessun avviso, e nessun allarme.
        Err(_) => CONTROLLO_RIAVVIO,
    }
}

/// Uno stato finto per guardare l'avviso senza aspettare una release vera.
///
/// Serve a due cose che altrimenti costerebbero un giro di build e di
/// pubblicazione ciascuna: vedere il **disegno** in un'istantanea PNG
/// (`--istantanea`, che non esercita la rete e quindi non vedrebbe mai un
/// avviso vero) e provare i pulsanti sul pannello prima che una versione
/// nuova esista davvero. Fuori da `--avviso-di-prova` non lo costruisce
/// nessuno.
pub fn stato_di_prova(quale: &str) -> Option<StatoAggiornamento> {
    use crate::client::EsitoAggiornamento;
    let novita = |v: &str| {
        NovitaVersione {
        versione: v.to_string(),
        testo: "Avviso di aggiornamento anche sul pannello LVGL.\nStorico allarmi dallo scatto della riga.".into(),
        compatibilita: "I progetti salvati con la 2.11 vanno riaperti una volta.".into(),
        testo_en: "Update notice on the LVGL panel too.\nAlarm history from when the row starts.".into(),
        compatibilita_en: "Projects saved with 2.11 must be reopened once.".into(),
    }
    };
    let base = StatoAggiornamento {
        versione: hmi_core::project::runtime_version().to_string(),
        ..Default::default()
    };
    Some(match quale {
        "nuova" => StatoAggiornamento {
            disponibile: Some("2.13.0".into()),
            novita: vec![novita("2.12.1"), novita("2.13.0")],
            ..base
        },
        "riuscito" => StatoAggiornamento {
            evento: Some(EventoAggiornamento {
                id: 1,
                da: "2.11.0".into(),
                a: Some(base.versione.clone()),
                esito: EsitoAggiornamento::Riuscito,
            }),
            novita_installata: Some(novita(&base.versione)),
            ..base
        },
        "non-riuscito" => StatoAggiornamento {
            evento: Some(EventoAggiornamento {
                id: 2,
                da: base.versione.clone(),
                a: Some("2.13.0".into()),
                esito: EsitoAggiornamento::NonRiuscito,
            }),
            ..base
        },
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    // ── «Aggiorna ora»: in avvio, avviato, spento (09-11-2026) ──────────────

    fn con_stato(in_corso: bool) -> SharedAvviso {
        let s: SharedAvviso = Default::default();
        s.lock().unwrap().stato = Some(StatoAggiornamento {
            in_corso,
            ..Default::default()
        });
        s
    }

    /// «Più tardi» on the question after an update closes the window here,
    /// with no request (no login): the question comes back at the next start.
    #[test]
    fn later_on_the_question_only_closes_the_window() {
        let s: SharedAvviso = Default::default();
        let prima = s.lock().unwrap().generazione;
        rimanda_conferma(&s);
        let g = s.lock().unwrap();
        assert!(g.conferma_chiusa);
        assert_ne!(g.generazione, prima, "the window is redrawn");
    }

    #[test]
    fn dopo_l_accesso_per_aggiornare_il_pulsante_resta_spento() {
        // Prima l'accesso riuscito mandava la richiesta senza segnare il
        // pulsante: la card tornava con «Aggiorna ora» premibile, e un
        // secondo tocco faceva un secondo apply.
        let s = con_stato(false);
        chiedi_accesso(&s, AzioneRichiesta::Aggiorna);
        assert!(s.lock().unwrap().avvio_in_volo, "«in avvio» dal tocco");
        let n = accesso_in_corso(&s, Instant::now());
        assert_eq!(accesso_riuscito(&s, n), Ok(Some(AzioneRichiesta::Aggiorna)));
        segna_avvio(&s);
        let g = s.lock().unwrap();
        assert!(g.aggiornamento_spento());
        assert!(g.avvio_in_volo);
    }

    #[test]
    fn la_risposta_del_runtime_chiude_l_avvio() {
        let s = con_stato(false);
        segna_avvio(&s);
        avvio_risposto(&s, true);
        {
            let g = s.lock().unwrap();
            assert!(!g.avvio_in_volo);
            assert!(g.aggiornamento_spento(), "partito: resta spento");
        }
        segna_avvio(&s);
        avvio_risposto(&s, false);
        let g = s.lock().unwrap();
        assert!(!g.aggiornamento_spento(), "rifiutato: si può riprovare");
    }

    #[test]
    fn in_corso_dal_server_spegne_aggiorna_ora() {
        assert!(con_stato(true).lock().unwrap().aggiornamento_spento());
        assert!(!con_stato(false).lock().unwrap().aggiornamento_spento());
    }

    #[test]
    fn annullare_l_accesso_spegne_in_avvio() {
        let s = con_stato(false);
        chiedi_accesso(&s, AzioneRichiesta::Aggiorna);
        annulla_accesso(&s);
        assert!(!s.lock().unwrap().avvio_in_volo);
        chiedi_accesso(&s, AzioneRichiesta::Quadlet);
        assert!(!s.lock().unwrap().avvio_in_volo, "solo per «Aggiorna ora»");
    }

    /// Un comando rifiutato apre l'accesso col suo titolo, il motivo solo se
    /// si era già dentro, e dopo l'accesso non si ripete niente da soli
    /// (25-10-2026).
    #[test]
    fn un_comando_rifiutato_chiede_di_entrare_e_non_si_ripete() {
        let s: SharedAvviso = Default::default();
        chiedi_accesso_per_comando(&s, None);
        match s.lock().unwrap().avviso() {
            Avviso::Accesso {
                motivo,
                errore,
                in_corso,
                ..
            } => {
                assert_eq!(motivo, "cmd_serve_accesso");
                assert_eq!(errore, None, "anonimi: il titolo basta");
                assert!(!in_corso);
            }
            altro => panic!("atteso l'accesso, arrivato {altro:?}"),
        }
        let n = accesso_in_corso(&s, Instant::now());
        assert_eq!(accesso_riuscito(&s, n), Ok(Some(AzioneRichiesta::Comando)));
        chiedi_accesso_per_comando(&s, Some("403".into()));
        assert!(matches!(
            s.lock().unwrap().avviso(),
            Avviso::Accesso {
                errore: Some(_),
                ..
            }
        ));
    }

    use super::*;
    use crate::client::EsitoAggiornamento;

    // ── Le attese del login: 10 s «lento», 60 s si rinuncia (09-11-2026) ──

    const NESSUNA: &str = "Nessuna risposta, riprova";

    /// Il pannellino con le credenziali appena partite alle `t0`.
    fn accesso_partito(t0: Instant) -> (SharedAvviso, u64) {
        let s: SharedAvviso = Default::default();
        chiedi_accesso(&s, AzioneRichiesta::Accesso);
        let n = accesso_in_corso(&s, t0);
        (s, n)
    }

    fn al(s: &SharedAvviso, adesso: Instant) -> Avviso {
        let mut g = s.lock().unwrap();
        g.avanza_attesa(adesso, NESSUNA);
        g.avviso()
    }

    #[test]
    fn dopo_10_s_l_accesso_dice_che_il_pannello_e_lento() {
        let t0 = Instant::now();
        let (s, _) = accesso_partito(t0);
        let lento = |a: Avviso| {
            matches!(
                a,
                Avviso::Accesso {
                    in_corso: true,
                    lento: true,
                    ..
                }
            )
        };
        assert!(!lento(al(&s, t0 + Duration::from_millis(9_999))));
        let prima = s.lock().unwrap().generazione;
        assert!(lento(al(&s, t0 + ACCESSO_LENTO)), "a 10 s lo dice");
        // La card si ridisegna solo a generazione cambiata.
        assert_ne!(
            s.lock().unwrap().generazione,
            prima,
            "la card va ridisegnata"
        );
    }

    #[test]
    fn a_60_s_si_rinuncia_e_si_puo_riprovare() {
        let t0 = Instant::now();
        let (s, _) = accesso_partito(t0);
        assert!(matches!(
            al(&s, t0 + Duration::from_millis(59_999)),
            Avviso::Accesso { in_corso: true, .. }
        ));
        // Le credenziali tornano a schermo, col motivo in cima e «Accedi»
        // premibile: è la stessa forma di un rifiuto.
        match al(&s, t0 + ACCESSO_MASSIMO) {
            Avviso::Accesso {
                in_corso,
                lento,
                errore,
                ..
            } => {
                assert!(!in_corso, "«Accedi» torna premibile");
                assert!(!lento);
                assert_eq!(errore.as_deref(), Some(NESSUNA));
            }
            altro => panic!("atteso l'accesso, arrivato {altro:?}"),
        }
    }

    #[test]
    fn una_risposta_dopo_la_rinuncia_non_fa_entrare() {
        let t0 = Instant::now();
        let (s, n) = accesso_partito(t0);
        al(&s, t0 + ACCESSO_MASSIMO);
        assert_eq!(accesso_riuscito(&s, n), Err(RispostaTardiva));
        accesso_rifiutato(&s, n, "401".into());
        assert!(
            matches!(s.lock().unwrap().avviso(), Avviso::Accesso { errore: Some(e), .. } if e == NESSUNA),
            "il pannellino resta com'era"
        );
        // Si riprova: la risposta vecchia resta tardiva, quella nuova fa entrare.
        let m = accesso_in_corso(&s, t0 + ACCESSO_MASSIMO);
        assert_eq!(accesso_riuscito(&s, n), Err(RispostaTardiva));
        assert_eq!(accesso_riuscito(&s, m), Ok(Some(AzioneRichiesta::Accesso)));
    }

    /// Come sul web: un login riuscito dopo «Annulla» farebbe entrare chi ha
    /// rinunciato.
    #[test]
    fn dopo_annulla_una_risposta_non_fa_entrare() {
        let (s, n) = accesso_partito(Instant::now());
        annulla_accesso(&s);
        assert_eq!(accesso_riuscito(&s, n), Err(RispostaTardiva));
        // E un pannellino aperto dopo non si prende la risposta di prima.
        chiedi_accesso(&s, AzioneRichiesta::Accesso);
        assert_eq!(accesso_riuscito(&s, n), Err(RispostaTardiva));
    }

    fn novita(v: &str) -> NovitaVersione {
        NovitaVersione {
            versione: v.into(),
            testo: "cose nuove".into(),
            ..Default::default()
        }
    }

    fn con_nuova() -> StatoAggiornamento {
        StatoAggiornamento {
            versione: "2.12.0-rc.9".into(),
            disponibile: Some("2.12.0-rc.10".into()),
            novita: vec![novita("2.12.0-rc.10")],
            ..Default::default()
        }
    }

    fn evento(id: i64) -> EventoAggiornamento {
        EventoAggiornamento {
            id,
            da: "2.12.0-rc.8".into(),
            a: Some("2.12.0-rc.9".into()),
            esito: EsitoAggiornamento::Riuscito,
        }
    }

    #[test]
    fn il_riavvio_si_riconosce_dall_uptime_che_scende() {
        // Il primo giro non sa niente: non è un riavvio, o l'avviso
        // ricomparirebbe a ogni avvio del viewer.
        assert!(!ripartito(None, 10));
        assert!(!ripartito(Some(10), 70));
        assert!(!ripartito(Some(10), 10));
        assert!(ripartito(Some(3600), 12));
    }

    /// Il test che fissava la regola vecchia, rovesciato (20-10-2026).
    ///
    /// Si chiamava `su_un_pannello_con_utenti_non_compare_niente` e asseriva
    /// esattamente il difetto: dall'11-10 un pannello in servizio ha **sempre**
    /// utenti, quindi quella regola voleva dire «non comparire mai».
    #[test]
    fn su_un_pannello_con_utenti_l_avviso_compare_lo_stesso() {
        let st = con_nuova();
        assert!(matches!(
            da_mostrare(Some(&st), false, &Visto::default()),
            Avviso::VersioneNuova { .. }
        ));
    }

    #[test]
    fn con_una_versione_nuova_compare() {
        let st = con_nuova();
        match da_mostrare(Some(&st), false, &Visto::default()) {
            Avviso::VersioneNuova { da, a, novita } => {
                assert_eq!((da.as_str(), a.as_str()), ("2.12.0-rc.9", "2.12.0-rc.10"));
                assert_eq!(novita.len(), 1);
            }
            altro => panic!("atteso l'avviso di versione nuova, avuto {altro:?}"),
        }
    }

    #[test]
    fn l_esito_viene_prima_della_versione_nuova() {
        // Tutti e due in campo: con il pilota automatico l'esito è l'unico
        // modo di sapere che è cambiato qualcosa, e sovrapporgli l'avviso di
        // *un'altra* versione li renderebbe incomprensibili entrambi.
        let mut st = con_nuova();
        st.evento = Some(evento(7));
        assert!(matches!(
            da_mostrare(Some(&st), false, &Visto::default()),
            Avviso::Esito { .. }
        ));
    }

    #[test]
    fn un_esito_chiuso_non_ricompare_e_lascia_il_posto_alla_versione_nuova() {
        let mut st = con_nuova();
        st.evento = Some(evento(7));
        let visto = Visto {
            esito_chiuso: Some(7),
            ..Default::default()
        };
        assert!(matches!(
            da_mostrare(Some(&st), false, &visto),
            Avviso::VersioneNuova { .. }
        ));
        // Ma un esito *diverso*, più recente, sì.
        st.evento = Some(evento(8));
        assert!(matches!(
            da_mostrare(Some(&st), false, &visto),
            Avviso::Esito { .. }
        ));
    }

    #[test]
    fn piu_tardi_nasconde_fino_al_riavvio_ignora_anche_dopo() {
        let st = con_nuova();
        assert_eq!(
            da_mostrare(Some(&st), true, &Visto::default()),
            Avviso::Niente,
            "«Più tardi» deve nascondere l'avviso"
        );
        let ignorata = Visto {
            ignorata: Some("2.12.0-rc.10".into()),
            ..Default::default()
        };
        assert_eq!(da_mostrare(Some(&st), false, &ignorata), Avviso::Niente);
    }

    #[test]
    fn ignorare_una_versione_non_nasconde_quella_dopo() {
        // Altrimenti «Ignora» diventerebbe «non avvisarmi mai più», che non è
        // quello che dice il pulsante.
        let st = con_nuova();
        let vecchia = Visto {
            ignorata: Some("2.12.0-rc.9".into()),
            ..Default::default()
        };
        assert!(matches!(
            da_mostrare(Some(&st), false, &vecchia),
            Avviso::VersioneNuova { .. }
        ));
    }

    fn q(da: u32, a: u32, si_puo: bool) -> QuadletSistema {
        QuadletSistema {
            installata: Some(da),
            attesa: Some(a),
            da_aggiornare: da < a,
            si_puo_aggiornare: si_puo,
        }
    }

    #[test]
    fn la_configurazione_vecchia_si_offre_dopo_l_esito_e_prima_della_versione_nuova() {
        let v = Visto::default();
        let quad = q(0, 1, true);
        // Prima della versione nuova.
        assert_eq!(
            da_mostrare_tutto(
                Some(&con_nuova()),
                false,
                &v,
                Some(&quad),
                false,
                None,
                false
            ),
            Avviso::Quadlet {
                da: "0".into(),
                a: "1".into()
            }
        );
        // L'esito viene prima di tutto.
        let mut st = con_nuova();
        st.evento = Some(evento(7));
        assert!(matches!(
            da_mostrare_tutto(Some(&st), false, &v, Some(&quad), false, None, false),
            Avviso::Esito { .. }
        ));
        // Anche senza stato dell'aggiornamento (registry irraggiungibile).
        assert!(matches!(
            da_mostrare_tutto(None, false, &v, Some(&quad), false, None, false),
            Avviso::Quadlet { .. }
        ));
    }

    #[test]
    fn la_domanda_dopo_l_aggiornamento_viene_dopo_il_quadlet_e_prima_della_versione_nuova() {
        let v = Visto::default();
        let d = DomandaSistema {
            da: "2.12.0-rc.17".into(),
            a: "2.12.0-rc.18".into(),
            istantanea: true,
        };
        let attesa = Avviso::Conferma {
            da: d.da.clone(),
            a: d.a.clone(),
            istantanea: true,
            ritorno_chiesto: false,
        };
        assert_eq!(
            da_mostrare_tutto(Some(&con_nuova()), false, &v, None, false, Some(&d), false),
            attesa
        );
        // Il quadlet da aggiornare viene prima.
        assert!(matches!(
            da_mostrare_tutto(
                None,
                false,
                &v,
                Some(&q(0, 1, true)),
                false,
                Some(&d),
                false
            ),
            Avviso::Quadlet { .. }
        ));
        // Anche senza niente altro in campo, la domanda si fa: fino al
        // 20-10-2026 qui c'era «con utenti, niente», cioè mai.
        assert!(matches!(
            da_mostrare_tutto(None, false, &v, None, false, Some(&d), false),
            Avviso::Conferma { .. }
        ));
        // Il secondo passo del ritorno.
        assert!(matches!(
            da_mostrare_tutto(None, false, &v, None, false, Some(&d), true),
            Avviso::Conferma {
                ritorno_chiesto: true,
                ..
            }
        ));
    }

    #[test]
    fn la_configurazione_si_offre_salvo_rimandata_o_se_non_si_puo() {
        let v = Visto::default();
        // Si offre: era la prima riga di questo test a dire «con utenti, no».
        assert!(matches!(
            da_mostrare_tutto(None, false, &v, Some(&q(0, 1, true)), false, None, false),
            Avviso::Quadlet { .. }
        ));
        assert_eq!(
            da_mostrare_tutto(None, false, &v, Some(&q(0, 1, true)), true, None, false),
            Avviso::Niente
        );
        assert_eq!(
            da_mostrare_tutto(None, false, &v, Some(&q(0, 1, false)), false, None, false),
            Avviso::Niente
        );
        assert_eq!(
            da_mostrare_tutto(None, false, &v, Some(&q(1, 1, true)), false, None, false),
            Avviso::Niente
        );
    }

    #[test]
    fn senza_versione_nuova_e_senza_esito_non_cè_niente_da_dire() {
        let st = StatoAggiornamento {
            versione: "2.12.0-rc.10".into(),
            ..Default::default()
        };
        assert_eq!(
            da_mostrare(Some(&st), false, &Visto::default()),
            Avviso::Niente
        );
        assert_eq!(da_mostrare(None, false, &Visto::default()), Avviso::Niente);
    }

    #[test]
    fn le_novita_seguono_la_lingua_e_ripiegano_sull_italiano() {
        let n = NovitaVersione {
            versione: "2.12.0".into(),
            testo: "cose nuove".into(),
            compatibilita: "riaprire i progetti".into(),
            testo_en: "what's new".into(),
            compatibilita_en: String::new(),
        };
        assert_eq!(novita_nella_lingua(&n, "it").0, "cose nuove");
        assert_eq!(novita_nella_lingua(&n, "de").0, "what's new");
        // L'inglese che manca ripiega sull'italiano: meglio una riga in una
        // lingua sola che una riga vuota su un avviso di compatibilità.
        assert_eq!(novita_nella_lingua(&n, "de").1, "riaprire i progetti");
    }

    #[test]
    fn un_file_di_memoria_vuoto_o_rotto_vale_nessuna_memoria() {
        assert_eq!(
            serde_json::from_str::<Visto>("{}").unwrap(),
            Visto::default()
        );
        let v = Visto {
            ignorata: Some("2.12.0".into()),
            esito_chiuso: Some(3),
        };
        let giro: Visto = serde_json::from_slice(&serde_json::to_vec(&v).unwrap()).unwrap();
        assert_eq!(giro, v);
    }
}
